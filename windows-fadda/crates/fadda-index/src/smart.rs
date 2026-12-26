//! WizTree-speed full-drive inventory, instant tree drill-down, smart useless-file detection,
//! plus opt-in whole-file duplicate verification for explicitly selected candidates.

use crate::PersistentIndex;
use fadda_core::{
    sha256_hex, AnalyzedItem, DriveInventoryReport, DuplicateGroup, DuplicateScanCoverage,
    FolderClass, FxHashMap, IndexedFileEntry, SmartFileCategory, SmartFinding, SmartReviewOrigin,
    TreeChildrenProjection, TreeNodeSummary, VerdictTier, DUPLICATE_MAX_FILE_BYTES,
};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const DUPLICATE_WHOLE_READ_BUDGET: u64 = 256 * 1024 * 1024;

#[cfg(test)]
std::thread_local! {
    static DUPLICATE_READ_ATTEMPTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Minimum file size (1 MB) tracked in the in-memory top/duplicate index during MFT/walk scan.
pub const MIN_TRACKED_FILE_BYTES: u64 = 1024 * 1024;
/// Minimum size (256 KB) for smart junk extensions (crash dumps, installers, temp logs).
pub const MIN_SMART_CANDIDATE_BYTES: u64 = 256 * 1024;
/// Maximum tracked file candidates retained in RAM per drive scan (keeps memory < 15 MB).
pub const MAX_TRACKED_FILES: usize = 6_000;

/// Fast zero-allocation classifier for a file name & path during the single-pass MFT scan.
pub fn classify_file_candidate(
    name: &str,
    full_path: &Path,
    size_bytes: u64,
) -> Option<SmartFileCategory> {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let path_l = full_path.to_string_lossy().to_ascii_lowercase();

    // Never flag protected OS / system core paths as useless files.
    if is_system_protected_path_lower(&path_l) {
        return None;
    }

    if ext.eq_ignore_ascii_case("dmp")
        || ext.eq_ignore_ascii_case("mdmp")
        || ext.eq_ignore_ascii_case("hdmp")
        || ext.eq_ignore_ascii_case("etl")
        || ext.eq_ignore_ascii_case("log")
        || ext.eq_ignore_ascii_case("tmp")
        || name.starts_with("~$")
    {
        if size_bytes >= MIN_SMART_CANDIDATE_BYTES {
            return Some(SmartFileCategory::LogOrDump);
        }
        return None;
    }

    let is_installer = ext.eq_ignore_ascii_case("msi")
        || ext.eq_ignore_ascii_case("msix")
        || ext.eq_ignore_ascii_case("msixbundle")
        || ext.eq_ignore_ascii_case("iso")
        || ext.eq_ignore_ascii_case("img")
        || ext.eq_ignore_ascii_case("cab")
        || (ext.eq_ignore_ascii_case("exe")
            && (path_l.contains("\\downloads\\")
                || path_l.contains("/downloads/")
                || path_l.contains("\\desktop\\")
                || path_l.contains("/desktop/")
                || path_l.contains("\\temp\\")
                || path_l.contains("/temp/")
                || name.to_ascii_lowercase().contains("setup")
                || name.to_ascii_lowercase().contains("install")
                || name.to_ascii_lowercase().contains("update")));
    if is_installer && size_bytes >= 2 * 1024 * 1024 {
        return Some(SmartFileCategory::OldInstaller);
    }

    let is_archive = ext.eq_ignore_ascii_case("zip")
        || ext.eq_ignore_ascii_case("rar")
        || ext.eq_ignore_ascii_case("7z")
        || ext.eq_ignore_ascii_case("tar")
        || ext.eq_ignore_ascii_case("gz")
        || ext.eq_ignore_ascii_case("bak")
        || ext.eq_ignore_ascii_case("old")
        || ext.eq_ignore_ascii_case("vhd")
        || ext.eq_ignore_ascii_case("vhdx")
        || ext.eq_ignore_ascii_case("vmdk");
    if is_archive && size_bytes >= 5 * 1024 * 1024 {
        return Some(SmartFileCategory::ArchiveOrBackup);
    }

    if size_bytes >= MIN_TRACKED_FILE_BYTES {
        return Some(SmartFileCategory::LargeForgotten);
    }

    None
}

/// Conservative system-path check used so WizTree smart analysis never suggests deleting OS files.
pub fn is_system_protected_path_lower(path_l: &str) -> bool {
    let norm = path_l.replace('/', "\\");
    norm.contains("\\windows\\system32\\")
        || norm.contains("\\windows\\syswow64\\")
        || norm.contains("\\windows\\winsxs\\")
        || norm.contains("\\windows\\servicing\\")
        || norm.contains("\\windows\\boot\\")
        || norm.contains("\\windows\\inf\\")
        || norm.contains("\\windows\\drivers\\")
        || norm.contains("\\windows\\assembly\\")
        || norm.contains("\\windows\\microsoft.net\\")
        || norm.contains("\\system volume information\\")
        || norm.contains("\\program files\\windowsapps\\")
        || norm.contains("\\$extend\\")
        || norm.ends_with("\\pagefile.sys")
        || norm.ends_with("\\hiberfil.sys")
        || norm.ends_with("\\swapfile.sys")
        || norm.ends_with("\\bootmgr")
        || norm.ends_with("\\ntuser.dat")
}

/// Returns true if a file should be retained in the bounded MFT file candidate vector.
#[inline]
pub fn should_track_mft_file(name: &str, size_bytes: u64) -> bool {
    if size_bytes >= MIN_TRACKED_FILE_BYTES {
        return true;
    }
    if size_bytes < MIN_SMART_CANDIDATE_BYTES {
        return false;
    }
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    ext.eq_ignore_ascii_case("dmp")
        || ext.eq_ignore_ascii_case("mdmp")
        || ext.eq_ignore_ascii_case("log")
        || ext.eq_ignore_ascii_case("tmp")
        || ext.eq_ignore_ascii_case("etl")
        || ext.eq_ignore_ascii_case("bak")
}

/// Keep the most valuable tracked files bounded to `MAX_TRACKED_FILES` (largest first).
pub fn compact_tracked_files(files: &mut Vec<IndexedFileEntry>) {
    if files.len() > MAX_TRACKED_FILES {
        files.sort_unstable_by_key(|a| std::cmp::Reverse(a.size_bytes));
        files.truncate(MAX_TRACKED_FILES);
    }
}

/// Confirm duplicates by hashing every byte, after a cheap edge prefilter.
/// Only tracked candidates within fixed file-size and read budgets are checked.
pub fn find_exact_duplicates(files: &[IndexedFileEntry], max_groups: usize) -> Vec<DuplicateGroup> {
    verify_duplicates(files, max_groups, DUPLICATE_WHOLE_READ_BUDGET).0
}

/// Explicit second-phase verification. Never called by inventory construction.
pub fn verify_open_duplicate_candidates(
    files: &[IndexedFileEntry],
    handles: &FxHashMap<PathBuf, File>,
) -> (Vec<DuplicateGroup>, DuplicateScanCoverage) {
    verify_duplicates_with(files, 40, DUPLICATE_WHOLE_READ_BUDGET, |path| {
        handles
            .get(path)
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))?
            .try_clone()
    })
}

pub fn is_duplicate_verification_protected(path: &Path) -> bool {
    let norm = path
        .to_string_lossy()
        .to_ascii_lowercase()
        .replace('/', "\\");
    is_system_protected_path_lower(&norm)
        || norm.contains("\\program files\\")
        || norm.contains("\\program files (x86)\\")
        || norm.contains("\\windows\\")
        || norm.contains("\\.git\\")
}

fn verify_duplicates(
    files: &[IndexedFileEntry],
    max_groups: usize,
    whole_read_bytes_left: u64,
) -> (Vec<DuplicateGroup>, DuplicateScanCoverage) {
    verify_duplicates_with(files, max_groups, whole_read_bytes_left, |path| {
        File::open(path)
    })
}

fn verify_duplicates_with(
    files: &[IndexedFileEntry],
    max_groups: usize,
    whole_read_bytes_left: u64,
    open: impl Fn(&Path) -> std::io::Result<File>,
) -> (Vec<DuplicateGroup>, DuplicateScanCoverage) {
    verify_duplicates_by_digest(
        files,
        max_groups,
        whole_read_bytes_left,
        |path, size_bytes| open(path).and_then(|file| hash_file_edges(file, size_bytes)),
        |path, size_bytes| open(path).and_then(|file| hash_file_full(file, size_bytes)),
    )
}

// Keep candidate grouping, read-attempt limits and full-read budget identical;
// digest callbacks allow pure fixture coverage without touching a filesystem.
fn verify_duplicates_by_digest(
    files: &[IndexedFileEntry],
    max_groups: usize,
    mut whole_read_bytes_left: u64,
    edge_digest: impl Fn(&Path, u64) -> std::io::Result<String>,
    full_digest: impl Fn(&Path, u64) -> std::io::Result<String>,
) -> (Vec<DuplicateGroup>, DuplicateScanCoverage) {
    let mut coverage = DuplicateScanCoverage::default();
    let mut by_size: FxHashMap<u64, Vec<&IndexedFileEntry>> = FxHashMap::default();
    for f in files {
        if f.size_bytes < MIN_TRACKED_FILE_BYTES {
            continue;
        }
        if is_duplicate_verification_protected(&f.path) {
            continue;
        }
        if f.size_bytes > DUPLICATE_MAX_FILE_BYTES {
            coverage.large_candidates_skipped += 1;
            continue;
        }
        by_size.entry(f.size_bytes).or_default().push(f);
    }

    // Sort by extra matching logical path bytes, not measured reclaimable space.
    let mut size_buckets: Vec<(u64, Vec<&IndexedFileEntry>)> = by_size
        .into_iter()
        .filter(|(_, list)| list.len() >= 2)
        .collect();
    size_buckets.sort_unstable_by(|a, b| {
        let wa = a.0.saturating_mul((a.1.len() - 1) as u64);
        let wb = b.0.saturating_mul((b.1.len() - 1) as u64);
        wb.cmp(&wa)
    });

    let mut groups: Vec<DuplicateGroup> = Vec::new();
    let mut edge_checks_left = 400;

    for (size_bytes, candidates) in size_buckets {
        if groups.len() >= max_groups || edge_checks_left == 0 {
            coverage.limit_reached = true;
            break;
        }
        // Stage 1: edge fingerprint (first 64 KB + last 64 KB)
        let mut by_edge: FxHashMap<String, Vec<&IndexedFileEntry>> = FxHashMap::default();
        for f in candidates {
            if edge_checks_left == 0 {
                coverage.limit_reached = true;
                break;
            }
            edge_checks_left -= 1;
            match edge_digest(&f.path, size_bytes) {
                Ok(edge) => by_edge.entry(edge).or_default().push(f),
                Err(_) => coverage.unverified_candidates += 1,
            }
        }
        // Stage 2: full SHA-256 only for edge matches
        for (_, edge_group) in by_edge {
            if edge_group.len() < 2 {
                continue;
            }
            let mut by_full: FxHashMap<String, Vec<PathBuf>> = FxHashMap::default();
            for f in edge_group {
                if whole_read_bytes_left < size_bytes {
                    coverage.limit_reached = true;
                    break;
                }
                // Charge attempted reads too; an error is not a reason to exceed the budget.
                whole_read_bytes_left -= size_bytes;
                match full_digest(&f.path, size_bytes) {
                    Ok(hash) => by_full.entry(hash).or_default().push(f.path.clone()),
                    Err(_) => coverage.unverified_candidates += 1,
                }
            }
            for (sha, mut paths) in by_full {
                if paths.len() >= 2 {
                    // Stable display order only; path length does not establish ownership or which copy to retain.
                    paths.sort_by(|a, b| {
                        a.as_os_str()
                            .len()
                            .cmp(&b.as_os_str().len())
                            .then_with(|| a.cmp(b))
                    });
                    let wasted = size_bytes.saturating_mul((paths.len() - 1) as u64);
                    groups.push(DuplicateGroup {
                        sha256_hex: sha,
                        file_size: size_bytes,
                        wasted_bytes: wasted,
                        paths,
                    });
                }
            }
        }
    }

    groups.sort_unstable_by_key(|a| std::cmp::Reverse(a.wasted_bytes));
    if groups.len() > max_groups {
        coverage.limit_reached = true;
        groups.truncate(max_groups);
    }
    (groups, coverage)
}

fn hash_file_edges(mut f: File, size_bytes: u64) -> std::io::Result<String> {
    #[cfg(test)]
    DUPLICATE_READ_ATTEMPTS.with(|attempts| attempts.set(attempts.get() + 1));
    const EDGE: usize = 64 * 1024;
    f.seek(SeekFrom::Start(0))?;
    let mut buf = Vec::with_capacity((EDGE * 2).min(size_bytes as usize));
    let head_len = (size_bytes as usize).min(EDGE);
    buf.resize(head_len, 0);
    f.read_exact(&mut buf)?;
    if size_bytes > EDGE as u64 {
        let tail_start = size_bytes.saturating_sub(EDGE as u64);
        f.seek(SeekFrom::Start(tail_start))?;
        let mut tail = vec![0u8; EDGE];
        let n = f.read(&mut tail)?;
        buf.extend_from_slice(&tail[..n]);
    }
    Ok(sha256_hex(&buf))
}

fn hash_file_full(mut file: File, expected_size: u64) -> std::io::Result<String> {
    use std::io::{Error, ErrorKind};

    if expected_size > DUPLICATE_MAX_FILE_BYTES {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "File exceeds duplicate verification size limit",
        ));
    }
    #[cfg(test)]
    DUPLICATE_READ_ATTEMPTS.with(|attempts| attempts.set(attempts.get() + 1));
    let before = file.metadata()?;
    if !before.is_file() || before.len() != expected_size {
        return Err(Error::new(
            ErrorKind::InvalidData,
            "File no longer matches the indexed candidate",
        ));
    }
    file.seek(SeekFrom::Start(0))?;
    let mut bytes = Vec::with_capacity(expected_size as usize);
    (&mut file).take(expected_size).read_to_end(&mut bytes)?;
    let after = file.metadata()?;
    if bytes.len() as u64 != expected_size
        || after.len() != expected_size
        || before.modified()? != after.modified()?
    {
        return Err(Error::new(
            ErrorKind::InvalidData,
            "File changed during duplicate verification",
        ));
    }
    Ok(sha256_hex(&bytes))
}

fn indexed_share_pct(row_bytes: u64, indexed_total_bytes: Option<u64>) -> Option<f32> {
    let total = indexed_total_bytes?;
    if total == 0 || row_bytes > total {
        return None;
    }
    Some((100.0 * (row_bytes as f64 / total as f64)) as f32)
}

impl PersistentIndex {
    /// Returns the root FRN of this index (self-parented node or node with shortest path).
    pub fn root_frn(&self) -> Option<u64> {
        // Prefer explicit NTFS root (#5) or self-parented root with largest subtree
        self.nodes
            .values()
            .filter(|n| n.parent_frn == n.frn || !self.nodes.contains_key(&n.parent_frn))
            .max_by_key(|n| n.subtree_bytes)
            .map(|n| n.frn)
    }

    /// Instant WizTree-style folder + file children listing for any directory FRN, sorted largest first.
    pub fn children_of(&self, parent_frn: u64, total_drive_bytes: u64) -> Vec<TreeNodeSummary> {
        self.tree_children_projection(parent_frn, total_drive_bytes)
            .rows
    }

    /// Keep the eligible index-row count before truncation; never count untracked entries.
    pub fn tree_children_projection(
        &self,
        parent_frn: u64,
        total_drive_bytes: u64,
    ) -> TreeChildrenProjection {
        let indexed_total_bytes = (total_drive_bytes != 0).then_some(total_drive_bytes);
        let mut out: Vec<TreeNodeSummary> = Vec::new();

        for n in self.nodes.values() {
            if n.parent_frn == parent_frn && n.frn != parent_frn && n.subtree_bytes > 0 {
                out.push(TreeNodeSummary {
                    frn: n.frn,
                    parent_frn: n.parent_frn,
                    name: if n.name.is_empty() {
                        n.full_path.to_string_lossy().into_owned()
                    } else {
                        n.name.clone()
                    },
                    full_path: n.full_path.clone(),
                    size_bytes: n.subtree_bytes,
                    pct_of_drive: indexed_share_pct(n.subtree_bytes, indexed_total_bytes),
                    file_count: n.subtree_files,
                    is_dir: true,
                    mtime_secs: n.newest_mtime_secs,
                });
            }
        }

        // Include direct tracked files inside this folder too (just like WizTree!)
        for f in self.recorded_file_candidates() {
            if f.parent_frn == parent_frn && f.size_bytes > 0 {
                out.push(TreeNodeSummary {
                    frn: 0,
                    parent_frn,
                    name: f.name.clone(),
                    full_path: f.path.clone(),
                    size_bytes: f.size_bytes,
                    pct_of_drive: indexed_share_pct(f.size_bytes, indexed_total_bytes),
                    file_count: 1,
                    is_dir: false,
                    mtime_secs: f.mtime_secs,
                });
            }
        }

        let tracked_count = self
            .file_candidate_coverage()
            .retained_count()
            .map(|_| out.len());
        out.sort_unstable_by_key(|a| std::cmp::Reverse(a.size_bytes));
        out.truncate(150);
        TreeChildrenProjection {
            rows: out,
            tracked_count,
        }
    }

    /// Builds inventory and smart findings from indexed metadata without opening file contents.
    pub fn build_inventory_report(
        &self,
        drive_letter: &str,
        elapsed_ms: u64,
        now_secs: u64,
        analyzed_items: &[AnalyzedItem],
    ) -> DriveInventoryReport {
        let root_frn = self.root_frn();
        let total_files: u64 = self.nodes.values().map(|n| n.own_files as u64).sum();
        let total_dirs = self.nodes.len() as u64;
        let total_bytes = root_frn
            .and_then(|r| self.nodes.get(&r))
            .map(|n| n.subtree_bytes)
            .unwrap_or_else(|| self.nodes.values().map(|n| n.own_bytes).sum());

        let mut root_projection = root_frn
            .map(|r| self.tree_children_projection(r, total_bytes))
            .unwrap_or_default();

        // Largest non-system files across the entire drive
        let largest_files = largest_non_system_files(self.recorded_file_candidates());

        // Smart findings combine AI/Review folders and metadata-based file heuristics.
        let mut findings: Vec<SmartFinding> = Vec::new();
        let mut seen_paths: fadda_core::FxHashSet<String> = fadda_core::FxHashSet::default();

        // 1. Surface Review + FoundByAi items from fadda-proof + fadda-ai (no longer hidden!)
        for item in analyzed_items {
            if matches!(item.tier, VerdictTier::Review | VerdictTier::FoundByAi)
                && item.size_bytes >= 512 * 1024
            {
                let key = item.path.to_string_lossy().to_ascii_lowercase();
                if !seen_paths.insert(key) {
                    continue;
                }
                // The Smart projection does not carry tag proof/time-of-action evidence.
                // An unmatched model result or ruleless review is useful only as an observation.
                let observation_only = item.tier == VerdictTier::FoundByAi
                    || item.rule_id.as_deref().is_none_or(str::is_empty);
                // Carry only the actual Review rule directly into this finding.
                // No rematch, inferred provenance, or new cleanup authority.
                let review_origin = match (item.tier, item.rule_id.as_ref()) {
                    (VerdictTier::Review, Some(rule_id)) if !rule_id.is_empty() => {
                        SmartReviewOrigin::RecordedReviewRule {
                            rule_id: rule_id.clone(),
                        }
                    }
                    _ => SmartReviewOrigin::AnalyzedObservation,
                };
                let cat = match item.ai.as_ref().map(|a| a.top_class) {
                    _ if observation_only => SmartFileCategory::ObservationOnly,
                    Some(FolderClass::DeadLeftover) => SmartFileCategory::DeadLeftover,
                    Some(FolderClass::InstallerArchive) => SmartFileCategory::OldInstaller,
                    Some(FolderClass::BigBackupVm) => SmartFileCategory::ArchiveOrBackup,
                    Some(FolderClass::TempLog) => SmartFileCategory::LogOrDump,
                    Some(FolderClass::Cache) => SmartFileCategory::TempOrCache,
                    _ => {
                        if item.rule_id.as_deref().unwrap_or("").starts_with("sys_") {
                            SmartFileCategory::SystemReview
                        } else {
                            SmartFileCategory::DeadLeftover
                        }
                    }
                };
                let name = item
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| item.path.to_string_lossy().into_owned());
                findings.push(SmartFinding {
                    id: format!("dir:{:x}", fnv1a_64(item.path.to_string_lossy().as_bytes())),
                    path: item.path.clone(),
                    name,
                    size_bytes: item.size_bytes,
                    file_count: item.file_count,
                    age_days: 0,
                    category: cat,
                    reason_ar: if observation_only {
                        "الأدلة المتاحة لا تكفي للتنظيف الآمن؛ للعرض فقط".into()
                    } else {
                        item.reason_ar.clone()
                    },
                    review_origin,
                    is_dir: true,
                    selected: false, // Always unticked by default for transparent user control
                });
            }
        }

        // 2. Smart single-file useless analysis (old installers, archives/backups, dumps/logs, large forgotten)
        for f in self.recorded_file_candidates() {
            let age_days = if f.mtime_secs > 0 && now_secs > f.mtime_secs {
                ((now_secs - f.mtime_secs) / 86_400) as u32
            } else {
                0
            };

            let maybe_reason: Option<(SmartFileCategory, String)> = match f.category {
                SmartFileCategory::OldInstaller if f.size_bytes >= 5 * 1024 * 1024 => {
                    Some((
                        SmartFileCategory::OldInstaller,
                        if age_days >= 14 {
                            format!("ملف تثبيت لم يُعدّل منذ {age_days} يوماً؛ مش دليل إنه اتثبت أو مش مطلوب.")
                        } else {
                            "ملف تثبيت/صورة قرص للمراجعة؛ مش دليل إنه زائد.".into()
                        },
                    ))
                }
                SmartFileCategory::LogOrDump if f.size_bytes >= 1024 * 1024 => Some((
                    SmartFileCategory::LogOrDump,
                    "ملف تشخيص للمراجعة؛ ممكن يحتوي بيانات شخصية.".into(),
                )),
                SmartFileCategory::ArchiveOrBackup
                    if f.size_bytes >= 25 * 1024 * 1024 && age_days >= 30 =>
                {
                    Some((
                        SmartFileCategory::ArchiveOrBackup,
                        format!("ملف أرشيف أو نسخة احتياطية قديمة لم تُلمس منذ {age_days} يوماً"),
                    ))
                }
                SmartFileCategory::LargeForgotten
                    if f.size_bytes >= 100 * 1024 * 1024 && age_days >= 60 =>
                {
                    Some((
                        SmartFileCategory::LargeForgotten,
                        format!("حجم منطقي كبير؛ تعديل {age_days} يوم؛ راجع"),
                    ))
                }
                _ => None,
            };

            if let Some((cat, reason_ar)) = maybe_reason {
                // Downloads are personal files; never turn their size or age
                // observation into an offered cleanup action.
                let personal_download = f
                    .path
                    .to_string_lossy()
                    .split(['\\', '/'])
                    .any(|part| part.eq_ignore_ascii_case("downloads"));
                let (cat, reason_ar) = if personal_download {
                    (
                        SmartFileCategory::ObservationOnly,
                        "ملف في التنزيلات الشخصية؛ للعرض فقط، مش ترشيح للحذف.".into(),
                    )
                } else {
                    (cat, reason_ar)
                };
                let key = f.path.to_string_lossy().to_ascii_lowercase();
                if !seen_paths.insert(key) {
                    continue;
                }
                findings.push(SmartFinding {
                    id: format!("file:{:x}", fnv1a_64(f.path.to_string_lossy().as_bytes())),
                    path: f.path.clone(),
                    name: f.name.clone(),
                    size_bytes: f.size_bytes,
                    file_count: 1,
                    age_days,
                    category: cat,
                    reason_ar,
                    review_origin: SmartReviewOrigin::IndexedFileMetadata,
                    is_dir: false,
                    selected: false,
                });
            }
        }

        findings.sort_unstable_by_key(|a| std::cmp::Reverse(a.size_bytes));
        findings.truncate(150);
        compact_smart_report_rows(&mut findings);
        compact_root_report_rows(&mut root_projection.rows);

        DriveInventoryReport {
            drive_letter: drive_letter.to_ascii_uppercase(),
            total_files,
            total_dirs,
            total_bytes,
            elapsed_ms,
            scan_mode: self.base_scan_mode,
            top_dirs: root_projection.rows,
            top_dirs_tracked_count: root_projection.tracked_count,
            file_candidate_coverage: self.file_candidate_coverage(),
            largest_files,
            smart_findings: findings,
            // None is deferred, not a completed search with zero matches.
            duplicate_groups: Vec::new(),
            duplicate_coverage: None,
        }
    }
}

/// The returned root report is retained, unlike its temporary ranking buffer.
/// Release substantial unused backing without changing rows, order, or their
/// owned contents. A refused small replacement allocation keeps the original.
fn compact_root_report_rows(rows: &mut Vec<TreeNodeSummary>) {
    const MIN_UNUSED_BYTES: usize = 1_048_576;
    let unused_bytes = rows
        .capacity()
        .saturating_sub(rows.len())
        .saturating_mul(std::mem::size_of::<TreeNodeSummary>());
    if unused_bytes < MIN_UNUSED_BYTES {
        return;
    }
    let mut packed = Vec::new();
    if packed.try_reserve_exact(rows.len()).is_err() {
        return;
    }
    packed.append(rows);
    *rows = packed;
}

/// Keep only substantial retained Smart row backing. This moves existing
/// findings after the original ranking/cap, with no new review decisions.
fn compact_smart_report_rows(rows: &mut Vec<SmartFinding>) {
    const MIN_UNUSED_BYTES: usize = 1_048_576;
    let unused_bytes = rows
        .capacity()
        .saturating_sub(rows.len())
        .saturating_mul(std::mem::size_of::<SmartFinding>());
    if unused_bytes < MIN_UNUSED_BYTES {
        return;
    }
    let mut packed = Vec::new();
    if packed.try_reserve_exact(rows.len()).is_err() {
        return;
    }
    packed.append(rows);
    *rows = packed;
}

/// Exact legacy largest-file projection, with a borrowed fast path only when
/// every returned size is unique and strictly above the first excluded size.
fn largest_non_system_files(rows: &[IndexedFileEntry]) -> Vec<IndexedFileEntry> {
    const LIMIT: usize = 120;
    let eligible = |f: &&IndexedFileEntry| {
        let pl = f.path.to_string_lossy().to_ascii_lowercase();
        !is_system_protected_path_lower(&pl)
    };
    let mut largest_files: Vec<IndexedFileEntry> = if rows.len() <= LIMIT {
        rows.iter().filter(eligible).cloned().collect()
    } else {
        let original: Vec<&IndexedFileEntry> = rows.iter().filter(eligible).collect();
        if original.len() > LIMIT {
            let mut work = original.clone();
            let (_, excluded, _) =
                work.select_nth_unstable_by_key(LIMIT, |f| std::cmp::Reverse(f.size_bytes));
            let excluded_size = excluded.size_bytes;
            work.truncate(LIMIT);
            work.sort_unstable_by_key(|f| std::cmp::Reverse(f.size_bytes));

            // Sorting references cannot reproduce unspecified equal-key order.
            // Keep the exact old owned sort on original order for ANY such tie.
            if work.windows(2).all(|w| w[0].size_bytes > w[1].size_bytes)
                && work
                    .last()
                    .is_some_and(|last| last.size_bytes > excluded_size)
            {
                return work.iter().copied().cloned().collect();
            }
        }
        original.iter().copied().cloned().collect()
    };
    largest_files.sort_unstable_by_key(|a| std::cmp::Reverse(a.size_bytes));
    largest_files.truncate(LIMIT);
    largest_files
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregate_only_invalidates_file_projection_without_discarding_directories() {
        use fadda_core::{DirAggregate, FileCandidateCoverage};
        let mut index = PersistentIndex::new(1, 2, 3);
        let root = PathBuf::from("fixture");
        let folder = root.join("group");
        let stale = root.join("changed.log");
        let mib = 1024 * 1024;
        let node = |frn: u64,
                    parent: u64,
                    path: &Path,
                    own: u64,
                    sub: u64,
                    own_count: u32,
                    sub_count: u32| DirAggregate {
            frn,
            parent_frn: parent,
            name: path.file_name().unwrap().to_str().unwrap().into(),
            full_path: path.to_path_buf(),
            own_bytes: own,
            own_files: own_count,
            subtree_bytes: sub,
            subtree_files: sub_count,
            newest_mtime_secs: 0,
            oldest_mtime_secs: 0,
            ext_hist: [0; 16],
            has_cache_tag: false,
            has_executables: false,
            dirty: false,
            cached_ai: None,
        };
        index.nodes.insert(5, node(5, 5, &root, mib, 3 * mib, 1, 2));
        index
            .nodes
            .insert(10, node(10, 5, &folder, 2 * mib, 2 * mib, 1, 1));
        let review = AnalyzedItem {
            path: folder.clone(),
            size_bytes: 2 * mib,
            file_count: 1,
            tier: VerdictTier::Review,
            rule_id: Some("fixture_review".into()),
            owner_app: None,
            reason_ar: "مراجعة".into(),
            reason_en: "Review".into(),
            ai: None,
            netref: Default::default(),
            selected: false,
        };
        let entry = IndexedFileEntry {
            path: stale.clone(),
            name: "changed.log".into(),
            size_bytes: mib,
            mtime_secs: 0,
            parent_frn: 5,
            category: SmartFileCategory::LogOrDump,
        };
        index.record_file_candidates(vec![entry.clone()]);
        let cold = index.build_inventory_report("G", 1, 0, std::slice::from_ref(&review));
        assert_eq!(
            cold.file_candidate_coverage,
            FileCandidateCoverage::RecordedBounded { retained: 1 }
        );
        assert_eq!(cold.largest_files.len(), 1);
        assert_eq!(cold.top_dirs_tracked_count, Some(2));
        assert!(cold
            .smart_findings
            .iter()
            .any(|f| !f.is_dir && f.path == stale));
        assert!(index.contains_current_review_path(&stale));
        index.invalidate_file_candidates();
        // Even an erroneous stale vector insertion after invalidation is hidden.
        index.indexed_files.push(entry);
        let warm = index.build_inventory_report("G", 1, 0, std::slice::from_ref(&review));
        assert_eq!(
            warm.file_candidate_coverage,
            FileCandidateCoverage::RequiresFullAnalysis
        );
        assert_eq!(
            (warm.total_files, warm.total_dirs, warm.total_bytes),
            (cold.total_files, cold.total_dirs, cold.total_bytes)
        );
        assert_eq!(warm.top_dirs_tracked_count, None);
        assert_eq!(warm.top_dirs.len(), 1);
        assert_eq!(warm.top_dirs[0].full_path, folder);
        assert!(warm.largest_files.is_empty());
        assert_eq!(warm.smart_findings.len(), 1);
        assert!(warm.smart_findings[0].is_dir);
        assert_eq!(
            warm.smart_findings[0],
            cold.smart_findings
                .iter()
                .find(|f| f.is_dir)
                .unwrap()
                .clone()
        );
        assert!(!index.contains_current_review_path(&stale));
        assert!(index.contains_current_review_path(&folder));
        assert_eq!(
            index.tree_children_projection(10, 3 * mib).tracked_count,
            None
        );
        index.record_file_candidates(Vec::new());
        let known_zero = index.build_inventory_report("G", 1, 0, &[]);
        assert_eq!(
            known_zero.file_candidate_coverage,
            FileCandidateCoverage::RecordedBounded { retained: 0 }
        );
        assert_eq!(known_zero.top_dirs_tracked_count, Some(1));
        assert_eq!(
            index.tree_children_projection(10, 3 * mib).tracked_count,
            Some(0)
        );
    }

    use std::time::{SystemTime, UNIX_EPOCH};

    struct Fixture(PathBuf);

    impl Fixture {
        fn new(label: &str) -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            #[cfg(windows)]
            let root = PathBuf::from(r"G:\");
            #[cfg(not(windows))]
            let root = std::env::temp_dir();
            let path = root.join(format!("fadda_{label}_{}_{nonce}", std::process::id()));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            #[cfg(windows)]
            let _ = fadda_core::storage::write_guard::remove_tree_guarded(&self.0);
            #[cfg(not(windows))]
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn indexed_share_pct_does_not_invent_a_ratio() {
        assert_eq!(indexed_share_pct(4_096, None), None);
        assert_eq!(indexed_share_pct(4_096, Some(0)), None);
        assert_eq!(indexed_share_pct(4_097, Some(4_096)), None);
        assert_eq!(indexed_share_pct(0, Some(4_096)), Some(0.0));
        assert_eq!(indexed_share_pct(1_024, Some(4_096)), Some(25.0));
        assert_eq!(indexed_share_pct(u64::MAX, Some(u64::MAX)), Some(100.0));
    }

    #[test]
    fn tree_children_preserve_observed_sizes_without_a_denominator() {
        let mut idx = PersistentIndex::new(1, 0, 0);
        idx.nodes.insert(
            11,
            fadda_core::DirAggregate {
                frn: 11,
                parent_frn: 10,
                name: "child".into(),
                full_path: PathBuf::from(r"G:\fixture\child"),
                own_bytes: 3_072,
                own_files: 1,
                subtree_bytes: 3_072,
                subtree_files: 1,
                newest_mtime_secs: 0,
                oldest_mtime_secs: 0,
                ext_hist: [0; 16],
                has_cache_tag: false,
                has_executables: false,
                dirty: false,
                cached_ai: None,
            },
        );
        idx.indexed_files.push(IndexedFileEntry {
            path: PathBuf::from(r"G:\fixture\tracked.bin"),
            name: "tracked.bin".into(),
            size_bytes: 1_024,
            mtime_secs: 0,
            parent_frn: 10,
            category: SmartFileCategory::LargeForgotten,
        });

        let captured = std::mem::take(&mut idx.indexed_files);
        idx.record_file_candidates(captured);
        let shares = |total| {
            idx.children_of(10, total)
                .into_iter()
                .map(|row| (row.size_bytes, row.pct_of_drive))
                .collect::<Vec<_>>()
        };
        assert_eq!(shares(0), [(3_072, None), (1_024, None)]);
        assert_eq!(shares(4_096), [(3_072, Some(75.0)), (1_024, Some(25.0))]);
    }

    #[test]
    fn tree_projection_retains_the_pre_cap_count_for_root_and_nested_folders() {
        let mut idx = PersistentIndex::new(1, 0, 0);
        for (frn, parent_frn, name) in [(5, 5, "root"), (10, 5, "nested"), (11, 5, "empty")] {
            let subtree_bytes = if frn == 11 {
                0
            } else {
                64 * 1024 * 1024 * 1024
            };
            idx.nodes.insert(
                frn,
                fadda_core::DirAggregate {
                    frn,
                    parent_frn,
                    name: name.into(),
                    full_path: PathBuf::from(name),
                    // Folder totals may include files absent from the tracked-file vector.
                    own_bytes: 123,
                    own_files: 277,
                    subtree_bytes,
                    subtree_files: 930,
                    newest_mtime_secs: 0,
                    oldest_mtime_secs: 0,
                    ext_hist: [0; 16],
                    has_cache_tag: false,
                    has_executables: false,
                    dirty: false,
                    cached_ai: None,
                },
            );
        }

        for (parent_frn, tracked_files) in [(5, 150_u64), (10, 151)] {
            idx.indexed_files.extend((0..=tracked_files).map(|i| {
                let name = format!("tracked-{parent_frn}-{i}.bin");
                IndexedFileEntry {
                    path: PathBuf::from(&name),
                    name,
                    // The extra zero-byte entry must not count as an eligible row.
                    size_bytes: if i == 0 {
                        0
                    } else {
                        MIN_TRACKED_FILE_BYTES + i
                    },
                    mtime_secs: 0,
                    parent_frn,
                    category: SmartFileCategory::LargeForgotten,
                }
            }));
        }
        let captured = std::mem::take(&mut idx.indexed_files);
        idx.record_file_candidates(captured);
        let inventory = idx.build_inventory_report("G", 0, 0, &[]);
        let nested = idx.tree_children_projection(10, inventory.total_bytes);
        assert_eq!(inventory.top_dirs_tracked_count, Some(151));
        assert_eq!(nested.tracked_count, Some(151));
        assert_eq!(inventory.top_dirs.len(), 150);
        assert_eq!(nested.rows.len(), 150);
        assert!(inventory.top_dirs[0].is_dir);
        assert!(nested
            .rows
            .windows(2)
            .all(|rows| rows[0].size_bytes > rows[1].size_bytes));
        assert!(nested.rows.iter().all(|row| row.size_bytes > 0));
        assert_eq!(
            idx.tree_children_projection(11, inventory.total_bytes)
                .tracked_count,
            Some(0)
        );
        assert_eq!(
            PersistentIndex::new(1, 0, 0)
                .build_inventory_report("G", 0, 0, &[])
                .top_dirs_tracked_count,
            None
        );
    }

    #[test]
    fn pure_duplicate_digest_grouping_keeps_main_stream_and_logical_bytes_distinct() {
        let len = MIN_TRACKED_FILE_BYTES;
        let a_bytes = vec![0x5au8; len as usize];
        let mut b_bytes = a_bytes.clone();
        b_bytes[len as usize / 2] ^= 0xff;
        fn edge(bytes: &[u8]) -> String {
            let mut sample = bytes[..65_536].to_vec();
            sample.extend_from_slice(&bytes[bytes.len() - 65_536..]);
            sha256_hex(&sample)
        }
        assert_eq!(edge(&a_bytes), edge(&b_bytes));
        assert_ne!(sha256_hex(&a_bytes), sha256_hex(&b_bytes));

        // Input #2 is the same-object alias excluded by explicit admission;
        // pass only the four admitted observations. Metadata intentionally differs.
        let entries = [
            ("fixture-1.bin", "first", 100, 11),
            ("fixture-3.bin", "independent", 200, 12),
            ("fixture-4.bin", "different-middle", 300, 13),
            ("fixture-5.bin", "other-volume", 400, 14),
        ]
        .map(|(path, name, mtime_secs, parent_frn)| IndexedFileEntry {
            path: PathBuf::from(path),
            name: name.into(),
            size_bytes: len,
            mtime_secs,
            parent_frn,
            category: SmartFileCategory::DuplicateCopy,
        });
        assert_ne!(entries[0].mtime_secs, entries[1].mtime_secs);
        assert_ne!(entries[0].name, entries[1].name);
        assert_ne!(entries[0].parent_frn, entries[1].parent_frn);
        let edge_attempts = std::cell::Cell::new(0);
        let full_attempts = std::cell::Cell::new(0);
        let (groups, coverage) = verify_duplicates_by_digest(
            &entries,
            40,
            len * 4,
            |path, size| {
                assert_eq!(size, len);
                edge_attempts.set(edge_attempts.get() + 1);
                Ok(edge(if path == Path::new("fixture-4.bin") {
                    &b_bytes
                } else {
                    &a_bytes
                }))
            },
            |path, size| {
                assert_eq!(size, len);
                full_attempts.set(full_attempts.get() + 1);
                Ok(sha256_hex(if path == Path::new("fixture-4.bin") {
                    &b_bytes
                } else {
                    &a_bytes
                }))
            },
        );
        assert_eq!((edge_attempts.get(), full_attempts.get()), (4, 4));
        assert_eq!(groups.len(), 1);
        assert_eq!(
            groups[0].paths,
            vec![
                PathBuf::from("fixture-1.bin"),
                PathBuf::from("fixture-3.bin"),
                PathBuf::from("fixture-5.bin"),
            ]
        );
        assert_eq!(groups[0].sha256_hex, sha256_hex(&a_bytes));
        assert_eq!(groups[0].file_size, len);
        // Legacy counter is extra logical matching PATH bytes only.
        assert_eq!(groups[0].wasted_bytes, len * 2);
        assert_eq!(coverage, DuplicateScanCoverage::default());
        // Generic digest grouping itself has no identity witness. Passing two
        // alias-named observations directly therefore cannot establish two objects
        // or any reclaimable space. The explicit review excludes aliases upstream.
        let mut alias = entries[0].clone();
        alias.path = PathBuf::from("fixture-2-alias.bin");
        let (unqualified, _) = verify_duplicates_by_digest(
            &[entries[0].clone(), alias],
            40,
            len * 2,
            |_, _| Ok(edge(&a_bytes)),
            |_, _| Ok(sha256_hex(&a_bytes)),
        );
        assert_eq!(unqualified.len(), 1);
        assert_eq!(unqualified[0].wasted_bytes, len);
        println!("DUPLICATE_PURE_DIGEST accepted=4 edge_attempts=4 full_attempts=4 groups=1 matches=3 same_edge_different_middle_excluded=true distinct_metadata_not_compared=true logical_bytes_per_file={} extra_logical_path_bytes={} generic_alias_path_bytes={} physical_reclaim_measured=false", len, len * 2, len);
    }

    #[test]
    fn duplicate_detector_finds_exact_byte_duplicates_and_preserves_shortest_original() {
        let fixture = Fixture::new("smart_dup_test");
        let base = &fixture.0;
        std::fs::create_dir_all(base.join("Downloads")).unwrap();
        std::fs::create_dir_all(base.join("Backup/Old")).unwrap();

        let payload = vec![0x5Au8; 1_200_000]; // > 1 MB
        let p1 = base.join("Downloads/video.bin");
        let p2 = base.join("Backup/Old/video_copy.bin");
        let p3 = base.join("Downloads/different.bin");
        std::fs::write(&p1, &payload).unwrap();
        std::fs::write(&p2, &payload).unwrap();
        let mut diff = payload.clone();
        diff[500_000] ^= 0xFF;
        std::fs::write(&p3, &diff).unwrap();

        let files = vec![
            IndexedFileEntry {
                path: p1.clone(),
                name: "video.bin".into(),
                size_bytes: payload.len() as u64,
                mtime_secs: 100,
                parent_frn: 1,
                category: SmartFileCategory::LargeForgotten,
            },
            IndexedFileEntry {
                path: p2.clone(),
                name: "video_copy.bin".into(),
                size_bytes: payload.len() as u64,
                mtime_secs: 100,
                parent_frn: 2,
                category: SmartFileCategory::LargeForgotten,
            },
            IndexedFileEntry {
                path: p3,
                name: "different.bin".into(),
                size_bytes: payload.len() as u64,
                mtime_secs: 100,
                parent_frn: 1,
                category: SmartFileCategory::LargeForgotten,
            },
        ];

        let mut index = PersistentIndex::new(1, 0, 0);
        index.record_file_candidates(files.clone());
        let before = DUPLICATE_READ_ATTEMPTS.with(std::cell::Cell::get);
        let report = index.build_inventory_report("G", 0, 0, &[]);
        assert_eq!(DUPLICATE_READ_ATTEMPTS.with(std::cell::Cell::get), before);
        assert!(report.duplicate_groups.is_empty());
        assert!(report.duplicate_coverage.is_none());

        let handles = files
            .iter()
            .map(|file| (file.path.clone(), File::open(&file.path).unwrap()))
            .collect();
        let (dups, coverage) = verify_open_duplicate_candidates(&files, &handles);
        assert!(DUPLICATE_READ_ATTEMPTS.with(std::cell::Cell::get) > before);
        assert!(!coverage.limit_reached);
        assert_eq!(dups.len(), 1);
        assert_eq!(dups[0].paths.len(), 2);
        assert_eq!(dups[0].paths[0], p1);
        assert_eq!(dups[0].paths[1], p2);
        assert_eq!(dups[0].wasted_bytes, payload.len() as u64);
        assert_eq!(dups[0].sha256_hex, sha256_hex(&payload));
        assert!(hash_file_full(File::open(&p1).unwrap(), payload.len() as u64 + 1).is_err());
        let (limited, coverage) = verify_duplicates(&files, 10, payload.len() as u64);
        assert!(limited.is_empty());
        assert!(coverage.limit_reached);
    }

    #[test]
    fn large_files_with_matching_legacy_samples_are_not_confirmed_duplicates() {
        use std::io::Write;

        let fixture = Fixture::new("dup_large");
        let len = DUPLICATE_MAX_FILE_BYTES + 1024;
        let mut entries = Vec::new();
        let mut legacy_reads = Vec::new();
        for byte in [1u8, 2] {
            let name = format!("large-{byte}.bin");
            let path = fixture.0.join(&name);
            let mut file = File::create(&path).unwrap();
            file.set_len(len).unwrap();
            file.seek(SeekFrom::Start(len / 2)).unwrap();
            file.write_all(&[byte]).unwrap();
            drop(file);

            // The old four-point "full" hash never read the middle byte.
            let mut file = File::open(&path).unwrap();
            let mut sample = len.to_le_bytes().to_vec();
            for offset in [0, len / 3, len * 2 / 3, len - 256 * 1024] {
                file.seek(SeekFrom::Start(offset)).unwrap();
                let mut chunk = vec![0; 256 * 1024];
                file.read_exact(&mut chunk).unwrap();
                sample.extend_from_slice(&chunk);
            }
            legacy_reads.push(sha256_hex(&sample));
            assert!(hash_file_full(File::open(&path).unwrap(), len).is_err());
            entries.push(IndexedFileEntry {
                path,
                name,
                size_bytes: len,
                mtime_secs: 0,
                parent_frn: 0,
                category: SmartFileCategory::LargeForgotten,
            });
        }
        assert_eq!(legacy_reads[0], legacy_reads[1]);
        let (groups, coverage) = verify_duplicates(&entries, 10, DUPLICATE_WHOLE_READ_BUDGET);
        assert!(groups.is_empty());
        assert_eq!(coverage.large_candidates_skipped, 2);
        assert!(!coverage.limit_reached);
    }

    #[test]
    fn synthetic_cleanup_smart_observations_do_not_imply_deletion() {
        let mut index = PersistentIndex::new(1, 0, 0);
        let now = 1_700_500_000u64;
        let download = PathBuf::from(r"G:\Users\Fixture\Downloads\setup.exe");
        let size = 12 * 1024 * 1024;
        let candidate = IndexedFileEntry {
            category: classify_file_candidate("setup.exe", &download, size).unwrap(),
            path: download.clone(),
            name: "setup.exe".into(),
            size_bytes: size,
            mtime_secs: now - 30 * 86_400,
            parent_frn: 1,
        };
        // Two repeated metadata observations must not become two cleanup findings.
        index.indexed_files.push(candidate.clone());
        index.indexed_files.push(candidate);
        let elsewhere = PathBuf::from(r"G:\Fixture\Installers\setup.exe");
        index.indexed_files.push(IndexedFileEntry {
            category: classify_file_candidate("setup.exe", &elsewhere, size).unwrap(),
            path: elsewhere.clone(),
            name: "setup.exe".into(),
            size_bytes: size,
            mtime_secs: now - 30 * 86_400,
            parent_frn: 2,
        });
        let captured = std::mem::take(&mut index.indexed_files);
        index.record_file_candidates(captured);
        let report = index.build_inventory_report("G", 0, now, &[]);
        let download_rows: Vec<_> = report
            .smart_findings
            .iter()
            .filter(|f| f.path == download)
            .collect();
        assert_eq!(download_rows.len(), 1);
        let personal = download_rows[0];
        assert_eq!(personal.category, SmartFileCategory::ObservationOnly);
        assert_eq!(
            personal.review_origin,
            SmartReviewOrigin::IndexedFileMetadata
        );
        assert!(!personal.selected && !personal.offers_manual_quarantine());
        let installer = report
            .smart_findings
            .iter()
            .find(|f| f.path == elsewhere)
            .unwrap();
        assert!(!installer.selected);
        assert_eq!(
            installer.review_origin,
            SmartReviewOrigin::IndexedFileMetadata
        );
        assert!(installer.reason_ar.contains("مش دليل"));
        assert!(!installer.reason_ar.contains("لم تعد تحتاجه"));
        // A duplicate label is an observation, not authorization. No byte hashes
        // or duplicate-file reads are performed in this fixture.
        let duplicate = SmartFinding {
            category: SmartFileCategory::DuplicateCopy,
            ..installer.clone()
        };
        assert_eq!(
            duplicate.review_origin,
            SmartReviewOrigin::IndexedFileMetadata
        );
        assert!(!duplicate.selected && !duplicate.offers_manual_quarantine());
    }

    #[test]
    fn smart_diagnostic_reason_does_not_promise_safe_cleanup() {
        let mut index = PersistentIndex::new(1, 0, 0);
        index.indexed_files.push(IndexedFileEntry {
            path: PathBuf::from("synthetic-diagnostic"),
            name: "synthetic-diagnostic".into(),
            size_bytes: 2 * 1024 * 1024,
            mtime_secs: 0,
            parent_frn: 0,
            category: SmartFileCategory::LogOrDump,
        });
        let captured = std::mem::take(&mut index.indexed_files);
        index.record_file_candidates(captured);
        let report = index.build_inventory_report("G", 0, 0, &[]);
        let diagnostic = report
            .smart_findings
            .iter()
            .find(|row| row.category == SmartFileCategory::LogOrDump)
            .unwrap();
        assert_eq!(
            diagnostic.reason_ar,
            "ملف تشخيص للمراجعة؛ ممكن يحتوي بيانات شخصية."
        );
        assert_eq!(
            diagnostic.review_origin,
            SmartReviewOrigin::IndexedFileMetadata
        );
    }

    #[test]
    fn smart_report_keeps_unproven_folder_suggestions_observation_only() {
        use fadda_core::{AiSuggestion, NetRefLabel};

        let item = |name: &str, tier, rule_id: Option<&str>, ai| AnalyzedItem {
            path: PathBuf::from(name),
            size_bytes: 2 * 1024 * 1024,
            file_count: 2,
            tier,
            rule_id: rule_id.map(str::to_owned),
            owner_app: None,
            reason_ar: "سبب الترشيح الأصلي".into(),
            reason_en: "original reasoning".into(),
            ai,
            netref: Default::default(),
            selected: false,
        };
        let ai = |abstained, junk_confidence| AiSuggestion {
            top_class: FolderClass::Cache,
            top_confidence: junk_confidence,
            junk_confidence,
            abstained,
            veto_confidence: 0.0,
            probs: [0.0; 10],
            explanation_ar: String::new(),
            explanation_en: String::new(),
        };
        let mut reference_only = item("reference-only", VerdictTier::Review, None, None);
        reference_only.netref.label = NetRefLabel::KnownCache;
        let mut abstained = item("abstained", VerdictTier::Review, None, Some(ai(true, 0.99)));
        abstained.netref.label = NetRefLabel::KnownCache;
        let items = [
            reference_only,
            abstained,
            item(
                "model-only",
                VerdictTier::FoundByAi,
                None,
                Some(ai(false, 0.99)),
            ),
            item(
                "proof-not-carried",
                VerdictTier::Review,
                None,
                Some(ai(false, 0.84)),
            ),
            item(
                "rule-review",
                VerdictTier::Review,
                Some("sys_review_fixture"),
                None,
            ),
            item("protected", VerdictTier::ProtectedOrUnknown, None, None),
            item("safe", VerdictTier::Safe, Some("existing_rule"), None),
        ];
        let report = PersistentIndex::new(1, 0, 0).build_inventory_report("G", 0, 0, &items);
        assert_eq!(report.smart_findings.len(), 5);
        let find = |name: &str| {
            report
                .smart_findings
                .iter()
                .find(|f| f.name == name)
                .unwrap()
        };
        for name in [
            "reference-only",
            "abstained",
            "model-only",
            "proof-not-carried",
        ] {
            let finding = find(name);
            assert_eq!(finding.category, SmartFileCategory::ObservationOnly);
            assert_eq!(
                finding.review_origin,
                SmartReviewOrigin::AnalyzedObservation
            );
            assert_eq!(finding.category.label_ar(), "ملاحظة فقط");
            assert_eq!(finding.size_bytes, 2 * 1024 * 1024);
            assert!(finding.reason_ar.contains("للعرض فقط"));
            assert!(!finding.offers_manual_quarantine());
            assert!(!finding.selected);
        }

        let rule = find("rule-review");
        assert_eq!(rule.category, SmartFileCategory::SystemReview);
        assert_eq!(
            rule.review_origin,
            SmartReviewOrigin::RecordedReviewRule {
                rule_id: "sys_review_fixture".into(),
            }
        );
        assert_eq!(rule.reason_ar, "سبب الترشيح الأصلي");
        assert!(rule.offers_manual_quarantine());
        assert!(!rule.selected);
    }

    #[test]
    fn smart_review_origin_preserves_exact_report_identity_through_dedup_sort_and_cap() {
        let mut items: Vec<_> = (0..155u64)
            .map(|i| AnalyzedItem {
                path: PathBuf::from(format!(r"G:\Fixture\folder-{i}")),
                size_bytes: 512 * 1024 + i * 1024,
                file_count: 2,
                tier: VerdictTier::Review,
                rule_id: Some(format!("fixture_rule_{i}")),
                owner_app: None,
                reason_ar: format!("fixture reason {i}"),
                reason_en: String::new(),
                ai: None,
                netref: Default::default(),
                selected: true,
            })
            .collect();
        items[154].rule_id = Some("cargo_cache".into());
        items[153].rule_id = Some(String::new());
        items[152].tier = VerdictTier::FoundByAi;
        items[152].rule_id = Some("cargo_cache".into());
        items[151].rule_id = Some("Mixed_Rule_ID".into());
        items[150].rule_id = Some("sys_review_windows_old".into());
        items[149].rule_id = Some("electron_cacheddata".into());

        // A later duplicate must not replace the first item's carried identity,
        // even with a higher reported size and a different recorded rule.
        let mut repeated = items[154].clone();
        repeated.size_bytes = u64::MAX;
        repeated.rule_id = Some("other_recorded_rule".into());
        items.push(repeated);

        let report = PersistentIndex::new(1, 0, 0).build_inventory_report("G", 0, 0, &items);
        assert_eq!(report.smart_findings.len(), 150);
        for (finding, item) in report.smart_findings.iter().zip(items[5..155].iter().rev()) {
            assert_eq!(finding.path, item.path);
            assert_eq!(finding.size_bytes, item.size_bytes);
            assert_eq!(finding.file_count, item.file_count);
            assert_eq!(finding.age_days, 0);
            assert!(finding.is_dir);
            assert!(!finding.selected);

            let observation = item.tier == VerdictTier::FoundByAi
                || item.rule_id.as_deref().is_none_or(str::is_empty);
            let expected_origin = if observation {
                SmartReviewOrigin::AnalyzedObservation
            } else {
                SmartReviewOrigin::RecordedReviewRule {
                    rule_id: item.rule_id.clone().unwrap(),
                }
            };
            assert_eq!(finding.review_origin, expected_origin);
            let expected_category = if observation {
                SmartFileCategory::ObservationOnly
            } else if item.rule_id.as_deref().unwrap_or("").starts_with("sys_") {
                SmartFileCategory::SystemReview
            } else {
                SmartFileCategory::DeadLeftover
            };
            assert_eq!(finding.category, expected_category);
            assert_eq!(finding.offers_manual_quarantine(), !observation);
            if observation {
                assert!(finding.reason_ar.contains("للعرض فقط"));
            } else {
                assert_eq!(finding.reason_ar, item.reason_ar);
            }
        }
        println!("SMART_REVIEW_ORIGIN rows=150 considered=156 exact_source_rule=true observations_unpromoted=true first_duplicate_preserved=true sort_cap_unchanged=true no_path_rematch_or_authority=true");
    }

    #[test]
    fn walk_scan_builds_wiztree_inventory_and_smart_findings() {
        let fixture = Fixture::new("inventory_walk_test");
        let base = &fixture.0;
        std::fs::create_dir_all(base.join("Downloads")).unwrap();
        std::fs::create_dir_all(base.join("Logs")).unwrap();

        let installer = base.join("Downloads/AppSetup_v9.msi");
        let dump = base.join("Logs/crash.dmp");
        std::fs::write(&installer, vec![1u8; 5_500_000]).unwrap();
        std::fs::write(&dump, vec![2u8; 1_500_000]).unwrap();

        let (idx, _rep) =
            PersistentIndex::build_from_walk_with_report(base, 1, 0, 0, None).unwrap();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            + 20 * 86_400; // simulate 20 days later
        let inv = idx.build_inventory_report("G", 12, now, &[]);

        assert!(inv.total_files >= 2);
        assert!(!inv.top_dirs.is_empty());
        assert!(!inv.largest_files.is_empty());
        assert!(inv.smart_findings.iter().any(|f| f.category
            == SmartFileCategory::ObservationOnly
            && f.name.eq_ignore_ascii_case("AppSetup_v9.msi")
            && !f.selected
            && !f.offers_manual_quarantine()));
        assert!(inv
            .smart_findings
            .iter()
            .any(|f| f.category == SmartFileCategory::LogOrDump));
    }

    // Held-out producer evidence for a reason-only copy change. Every entry is
    // fabricated metadata; no file acquisition, scan, content, action or IO.
    fn large_review_copy_entry(name: &str, path: &str, size: u64, mtime: u64) -> IndexedFileEntry {
        let path = PathBuf::from(path);
        IndexedFileEntry {
            category: classify_file_candidate(name, &path, size).expect("fixture category"),
            path,
            name: name.into(),
            size_bytes: size,
            mtime_secs: mtime,
            parent_frn: 5,
        }
    }

    fn large_review_copy_report(
        rows: Vec<IndexedFileEntry>,
        items: &[AnalyzedItem],
        now: u64,
        recorded: bool,
    ) -> DriveInventoryReport {
        let mut index = PersistentIndex::new(1, 0, 0);
        let bytes = rows.iter().map(|row| row.size_bytes).sum::<u64>();
        let files = rows.len() as u32;
        index.nodes.insert(
            5,
            fadda_core::DirAggregate {
                frn: 5,
                parent_frn: 5,
                name: "synthetic-root".into(),
                full_path: PathBuf::from(r"G:\"),
                own_bytes: bytes,
                own_files: files,
                subtree_bytes: bytes,
                subtree_files: files,
                newest_mtime_secs: 0,
                oldest_mtime_secs: 0,
                ext_hist: [0; 16],
                has_cache_tag: false,
                has_executables: false,
                dirty: false,
                cached_ai: None,
            },
        );
        index.record_file_candidates(rows);
        if !recorded {
            index.invalidate_file_candidates();
        }
        index.build_inventory_report("G", 13, now, items)
    }

    fn large_review_copy_normalized_signature(
        label: &str,
        mut report: DriveInventoryReport,
        after: bool,
        target_count: usize,
    ) {
        let mut count = 0;
        let offers: Vec<_> = report
            .smart_findings
            .iter()
            .map(|f| (f.id.clone(), f.offers_manual_quarantine()))
            .collect();
        for row in &mut report.smart_findings {
            assert!(!row.selected);
            if row.category == SmartFileCategory::LargeForgotten
                && !row.is_dir
                && row.review_origin == SmartReviewOrigin::IndexedFileMetadata
            {
                let expected = if after {
                    format!("حجم منطقي كبير؛ تعديل {} يوم؛ راجع", row.age_days)
                } else {
                    format!(
                        "ملف ضخم لم يُعدّل منذ {} يوماً — راجعه لتوفير مساحة كبيرة",
                        row.age_days
                    )
                };
                assert_eq!(row.reason_ar, expected);
                assert!(row.offers_manual_quarantine());
                count += 1;
                // Only this one presentation string is excluded from exact
                // before/after signature parity. All other report fields,
                // order, cap, and action offers remain in the signature.
                row.reason_ar = "<large-review-reason-copy>".into();
            }
        }
        assert_eq!(count, target_count, "{label}");
        let normalized = format!("{report:?}|offers={offers:?}");
        println!(
            "LARGE_REVIEW_SIGNATURE label={label} targets={count} smart={} largest={} total={} sha256={}",
            report.smart_findings.len(),
            report.largest_files.len(),
            report.total_bytes,
            sha256_hex(normalized.as_bytes())
        );
    }

    fn large_review_copy_frozen_holdout(after: bool) {
        const MIB: u64 = 1024 * 1024;
        const DAY: u64 = 86_400;
        let now = 1_800_000_000u64;
        let mut rows = vec![
            large_review_copy_entry(
                "threshold.bin",
                r"G:\qa-large\threshold.bin",
                100 * MIB,
                now - 60 * DAY,
            ),
            large_review_copy_entry(
                "size-below.bin",
                r"G:\qa-large\size-below.bin",
                100 * MIB - 1,
                now - 60 * DAY,
            ),
            large_review_copy_entry(
                "age-below.bin",
                r"G:\qa-large\age-below.bin",
                101 * MIB,
                now - 59 * DAY,
            ),
            large_review_copy_entry("future.bin", r"G:\qa-large\future.bin", 102 * MIB, now + 1),
            large_review_copy_entry("unknown.bin", r"G:\qa-large\unknown.bin", 103 * MIB, 0),
            large_review_copy_entry(
                "large.bin",
                r"G:\qa-large\large.bin",
                1024 * 1024 * MIB,
                now - 365 * DAY,
            ),
            large_review_copy_entry(
                "download.bin",
                r"G:\qa-large\Downloads\download.bin",
                110 * MIB,
                now - 61 * DAY,
            ),
            large_review_copy_entry(
                "package.msi",
                r"G:\qa-large\package.msi",
                8 * MIB,
                now - 30 * DAY,
            ),
            large_review_copy_entry(
                "backup.zip",
                r"G:\qa-large\backup.zip",
                32 * MIB,
                now - 45 * DAY,
            ),
            large_review_copy_entry("trace.log", r"G:\qa-large\trace.log", 2 * MIB, now - DAY),
            large_review_copy_entry(
                "shadow.bin",
                r"G:\qa-large\shadow.bin",
                600 * MIB,
                now - 365 * DAY,
            ),
        ];
        rows.push(rows[0].clone());
        let shadow = AnalyzedItem {
            path: PathBuf::from(r"G:\qa-large\shadow.bin"),
            size_bytes: 500 * MIB,
            file_count: 2,
            tier: VerdictTier::Review,
            rule_id: Some("synthetic-review".into()),
            owner_app: None,
            reason_ar: "unchanged folder review".into(),
            reason_en: String::new(),
            ai: None,
            netref: Default::default(),
            selected: true,
        };
        let items = [shadow];
        let threshold = large_review_copy_report(rows.clone(), &items, now, true);
        assert_eq!(threshold.smart_findings.len(), 7);
        let find = |name: &str| threshold.smart_findings.iter().find(|row| row.name == name);
        for absent in [
            "size-below.bin",
            "age-below.bin",
            "future.bin",
            "unknown.bin",
        ] {
            assert!(find(absent).is_none(), "{absent}");
        }
        let exact = find("threshold.bin").unwrap();
        assert_eq!(exact.age_days, 60);
        assert_eq!(exact.size_bytes, 100 * MIB);
        assert_eq!(find("large.bin").unwrap().age_days, 365);
        let personal = find("download.bin").unwrap();
        assert_eq!(personal.category, SmartFileCategory::ObservationOnly);
        assert_eq!(
            personal.reason_ar,
            "ملف في التنزيلات الشخصية؛ للعرض فقط، مش ترشيح للحذف."
        );
        assert!(!personal.offers_manual_quarantine());
        assert_eq!(
            find("shadow.bin").unwrap().reason_ar,
            "unchanged folder review"
        );
        large_review_copy_normalized_signature("thresholds-and-other-kinds", threshold, after, 2);

        let capped_rows = (0..165u64)
            .map(|i| {
                let name = format!("qa-large-cap-{i}.bin");
                large_review_copy_entry(
                    &name,
                    &format!(r"G:\qa-large-cap\{name}"),
                    (100 + i) * MIB,
                    now - (60 + i) * DAY,
                )
            })
            .collect::<Vec<_>>();
        let capped = large_review_copy_report(capped_rows, &[], now, true);
        assert_eq!(capped.smart_findings.len(), 150);
        assert_eq!(capped.largest_files.len(), 120);
        assert_eq!(capped.smart_findings[0].name, "qa-large-cap-164.bin");
        assert_eq!(capped.smart_findings[149].name, "qa-large-cap-15.bin");
        large_review_copy_normalized_signature("ranking-and-caps", capped, after, 150);

        let max_now = u64::from(u32::MAX) * DAY + 1;
        let max_rows = vec![
            large_review_copy_entry("max-age.bin", r"G:\qa-large\max-age.bin", 111 * MIB, 1),
            large_review_copy_entry(
                "ordinary-age.bin",
                r"G:\qa-large\ordinary-age.bin",
                112 * MIB,
                max_now - 60 * DAY,
            ),
        ];
        let max_age = large_review_copy_report(max_rows, &[], max_now, true);
        assert!(max_age
            .smart_findings
            .iter()
            .any(|row| row.age_days == u32::MAX));
        large_review_copy_normalized_signature("age-boundary", max_age, after, 2);

        let unknown = large_review_copy_report(rows, &items, now, false);
        assert!(unknown.largest_files.is_empty());
        assert_eq!(unknown.smart_findings.len(), 1);
        assert!(!unknown.file_candidates_recorded());
        large_review_copy_normalized_signature("unknown-file-coverage", unknown, after, 0);
        println!("LARGE_REVIEW_GATE after={after} reports=4 targets=154 no_acquisition=true");
    }

    #[test]
    #[ignore = "pre-change baseline only; executed on pinned prior branch"]
    fn large_review_copy_before_exact_baseline() {
        large_review_copy_frozen_holdout(false);
    }

    #[test]
    fn large_review_copy_after_reason_truth() {
        large_review_copy_frozen_holdout(true);
    }
}

#[cfg(test)]
#[path = "smart_top120_synthetic_release.rs"]
mod smart_top120_synthetic_release;

#[cfg(test)]
mod root_report_compaction_product_tests {
    use super::*;
    use fadda_core::{DirAggregate, FileCandidateCoverage};

    fn node(frn: u64, parent_frn: u64, path: PathBuf, name: String, bytes: u64) -> DirAggregate {
        DirAggregate {
            frn,
            parent_frn,
            name,
            full_path: path,
            own_bytes: bytes,
            own_files: 1,
            subtree_bytes: bytes,
            subtree_files: 1,
            newest_mtime_secs: 0,
            oldest_mtime_secs: 0,
            ext_hist: [0; 16],
            has_cache_tag: false,
            has_executables: false,
            dirty: false,
            cached_ai: None,
        }
    }

    fn owners(rows: &[TreeNodeSummary]) -> Vec<(usize, usize)> {
        rows.iter()
            .map(|row| {
                (
                    row.name.as_ptr() as usize,
                    row.full_path.as_os_str().as_encoded_bytes().as_ptr() as usize,
                )
            })
            .collect()
    }

    fn assert_exact_rows(a: &[TreeNodeSummary], b: &[TreeNodeSummary]) {
        assert_eq!(a, b);
        for (x, y) in a.iter().zip(b) {
            assert_eq!(
                x.pct_of_drive.map(f32::to_bits),
                y.pct_of_drive.map(f32::to_bits)
            );
        }
    }

    #[test]
    fn root_report_compacts_only_large_unused_backing_preserves_projection() {
        let row_size = std::mem::size_of::<TreeNodeSummary>();
        let mut cases_passed = 0;
        for (label, dirs, fanout, known, ties, expect_pack) in [
            ("small-known", 47usize, 47usize, true, false, false),
            ("large-skew", 20_003, 53, true, false, false),
            ("wide-known-ties", 24_013, 24_013, true, true, true),
            ("wide-unknown-stale", 34_017, 34_017, false, false, true),
        ] {
            let mut index = PersistentIndex::new(0, 0, 0);
            let mut total_bytes = 0u64;
            let mut nested_bytes = 0u64;
            let mut nested_count = 0u32;
            for i in 0..dirs {
                let frn = 100 + i as u64;
                let parent = if i < fanout { 5 } else { 100 };
                let name = format!("عنصر مصطنع 🗂️ {}", i % 17);
                let path = PathBuf::from(format!(r"X:\Fabricated\case-{label}\row-{i}"));
                let bytes = if i.is_multiple_of(39) {
                    0
                } else if ties {
                    8 * 1_048_576
                } else {
                    (1 + (i * 17 % 8191) as u64) * 1_048_576
                };
                total_bytes += bytes;
                if parent != 5 {
                    nested_bytes += bytes;
                    nested_count += 1;
                }
                index
                    .nodes
                    .insert(frn, node(frn, parent, path, name, bytes));
            }
            if nested_count > 0 {
                let group = index.nodes.get_mut(&100).expect("fabricated parent");
                group.subtree_bytes += nested_bytes;
                group.subtree_files += nested_count;
            }
            let files: Vec<_> = (0..5)
                .map(|i: usize| IndexedFileEntry {
                    path: PathBuf::from(format!(r"X:\Fabricated\file-{i}.bin")),
                    name: format!("fabricated-file-{i}"),
                    size_bytes: if i == 0 { 0 } else { 8 * 1_048_576 },
                    mtime_secs: 0,
                    parent_frn: 5,
                    category: SmartFileCategory::OldInstaller,
                })
                .collect();
            let root_file_bytes = files.iter().map(|row| row.size_bytes).sum::<u64>();
            let mut root = node(
                5,
                5,
                PathBuf::from(r"X:\Fabricated"),
                "fabricated-root".into(),
                root_file_bytes,
            );
            root.own_files = files.len() as u32;
            root.subtree_bytes = total_bytes + root_file_bytes;
            root.subtree_files = dirs as u32 + files.len() as u32;
            index.nodes.insert(5, root);
            if known {
                index.record_file_candidates(files);
            } else {
                // Test an unavailable candidate projection despite stale
                // fabricated rows, never an actual acquisition.
                index.indexed_files = files;
            }

            // The direct navigation projection is untouched. Compare its
            // current exact sorted fields against the actual root report.
            let direct = index.tree_children_projection(5, total_bytes + root_file_bytes);
            let direct_capacity = direct.rows.capacity();
            let slack = (direct_capacity - direct.rows.len()) * row_size;
            assert_eq!(slack >= 1_048_576, expect_pack);
            let report = index.build_inventory_report("X", 42, 80_000_000, &[]);
            assert_eq!(report.drive_letter, "X");
            assert_eq!(report.elapsed_ms, 42);
            assert_eq!(report.scan_mode, index.base_scan_mode);
            assert_eq!(report.total_dirs, index.nodes.len() as u64);
            assert_eq!(
                report.total_files,
                index
                    .nodes
                    .values()
                    .map(|row| row.own_files as u64)
                    .sum::<u64>()
            );
            assert_eq!(report.total_bytes, total_bytes + root_file_bytes);
            assert_eq!(report.top_dirs_tracked_count, direct.tracked_count);
            assert_eq!(
                report.file_candidate_coverage,
                index.file_candidate_coverage()
            );
            assert_exact_rows(&report.top_dirs, &direct.rows);
            assert_eq!(direct.rows.capacity(), direct_capacity);
            if known {
                assert_eq!(
                    report.file_candidate_coverage,
                    FileCandidateCoverage::RecordedBounded { retained: 5 }
                );
                assert!(report.top_dirs_tracked_count.is_some());
            } else {
                assert_eq!(
                    report.file_candidate_coverage,
                    FileCandidateCoverage::RequiresFullAnalysis
                );
                assert!(report.top_dirs_tracked_count.is_none());
                assert!(report.largest_files.is_empty());
                assert!(report.top_dirs.iter().all(|row| row.is_dir));
            }

            // Also exercise the actual product helper on the original
            // ownership-bearing rows, verifying path/name buffers move
            // without cloning or changing any value/order.
            let mut direct_rows = direct.rows;
            let original_ptr = direct_rows.as_ptr();
            let original_owners = owners(&direct_rows);
            let original_values = direct_rows.clone();
            compact_root_report_rows(&mut direct_rows);
            assert_exact_rows(&original_values, &direct_rows);
            assert_eq!(owners(&direct_rows), original_owners);
            assert_eq!(direct_rows.capacity(), report.top_dirs.capacity());
            if expect_pack {
                assert_ne!(direct_rows.as_ptr(), original_ptr);
                assert!(direct_rows.capacity() < direct_capacity);
                assert!((direct_capacity - direct_rows.capacity()) * row_size >= 1_048_576);
            } else {
                assert_eq!(direct_rows.as_ptr(), original_ptr);
                assert_eq!(direct_rows.capacity(), direct_capacity);
            }
            cases_passed += 1;
            println!(
                "ROOT_REPORT_ACTUAL {label} tracked={:?} returned={} direct_cap={} \
                 report_cap={} unit_bytes={row_size} packed={expect_pack} \
                 exact_rows_coverage=true direct_projection_unchanged=true moved_owners=true",
                report.top_dirs_tracked_count,
                report.top_dirs.len(),
                direct_capacity,
                report.top_dirs.capacity(),
            );
        }
        assert_eq!(cases_passed, 4);
        println!(
            "ROOT_REPORT_ACTUAL_GATE cases={cases_passed}/4 exact_rows_order_coverage=true \
             direct_projection_unchanged=true below_floor_identity=true moved_owners=true \
             report_only=true no_scan_worker_or_action"
        );
    }

    #[test]
    fn smart_report_compacts_retained_findings_exact() {
        let unit = std::mem::size_of::<SmartFinding>();
        let floor = 1_048_576usize;
        let smart_owners = |rows: &[SmartFinding]| {
            rows.iter()
                .map(|row| {
                    let (rule_ptr, rule_cap) = match &row.review_origin {
                        SmartReviewOrigin::RecordedReviewRule { rule_id } => {
                            (rule_id.as_ptr() as usize, rule_id.capacity())
                        }
                        _ => (0, 0),
                    };
                    [
                        row.id.as_ptr() as usize,
                        row.id.capacity(),
                        row.path.as_os_str().as_encoded_bytes().as_ptr() as usize,
                        row.path.capacity(),
                        row.name.as_ptr() as usize,
                        row.name.capacity(),
                        row.reason_ar.as_ptr() as usize,
                        row.reason_ar.capacity(),
                        rule_ptr,
                        rule_cap,
                    ]
                })
                .collect::<Vec<_>>()
        };
        let mut passed = 0;
        for (count, known, expect_pack) in [
            (47usize, true, false),
            (0, false, false),
            (20_003, true, true),
            (20_003, false, true),
        ] {
            let mut index = PersistentIndex::new(0, 0, 0);
            index.nodes.insert(
                5,
                node(
                    5,
                    5,
                    PathBuf::from("fabricated-smart-root"),
                    String::new(),
                    1 << 40,
                ),
            );
            if known {
                index.record_file_candidates(Vec::new());
            }
            let items: Vec<_> = (0..count)
                .map(|i| AnalyzedItem {
                    path: PathBuf::from(format!("fabricated-smart-row-{i}")),
                    size_bytes: 1_048_576 + i as u64,
                    file_count: 1,
                    tier: if i.is_multiple_of(2) {
                        VerdictTier::Review
                    } else {
                        VerdictTier::FoundByAi
                    },
                    rule_id: i.is_multiple_of(2).then(|| "fixture_rule".into()),
                    owner_app: None,
                    reason_ar: "مراجعة تجريبية".into(),
                    reason_en: "synthetic".into(),
                    ai: None,
                    netref: fadda_core::NetRefVerdict::default(),
                    selected: false,
                })
                .collect();
            let report = index.build_inventory_report("Q", 0, 0, &items);
            assert_eq!(report.file_candidates_recorded(), known);
            assert_eq!(report.smart_findings.len(), count.min(150));
            for (row, item) in report.smart_findings.iter().zip(items.iter().rev()) {
                assert_eq!(row.path.as_os_str(), item.path.as_os_str());
                assert_eq!(row.size_bytes, item.size_bytes);
                assert_eq!(row.file_count, item.file_count);
                assert!(row.is_dir && !row.selected);
                if item.tier == VerdictTier::Review {
                    assert_eq!(row.category, SmartFileCategory::DeadLeftover);
                    assert_eq!(
                        row.review_origin,
                        SmartReviewOrigin::RecordedReviewRule {
                            rule_id: "fixture_rule".into(),
                        }
                    );
                    assert_eq!(row.reason_ar, item.reason_ar);
                } else {
                    assert_eq!(row.category, SmartFileCategory::ObservationOnly);
                    assert_eq!(row.review_origin, SmartReviewOrigin::AnalyzedObservation);
                }
            }
            let mut raw = Vec::new();
            for row in &report.smart_findings {
                raw.push(row.clone());
            }
            if expect_pack {
                assert!(report.smart_findings.capacity() < count);
                assert!(
                    (report.smart_findings.capacity() - report.smart_findings.len()) * unit < floor
                );
                raw.reserve_exact(floor.div_ceil(unit));
            } else {
                assert_eq!(report.smart_findings.capacity(), raw.capacity());
            }
            let cap = raw.capacity();
            let ptr = raw.as_ptr();
            let owned = smart_owners(&raw);
            assert_eq!((cap - raw.len()) * unit >= floor, expect_pack);
            compact_smart_report_rows(&mut raw);
            assert_eq!(raw, report.smart_findings);
            assert_eq!(smart_owners(&raw), owned);
            if expect_pack {
                assert!(raw.capacity() < cap);
                assert_ne!(raw.as_ptr(), ptr);
            } else {
                assert_eq!(raw.capacity(), cap);
                assert_eq!(raw.as_ptr(), ptr);
            }
            passed += 1;
        }
        assert_eq!(passed, 4);
        println!("SMART_REPORT_COMPACTION_GATE reports={passed}/4 exact_order_origins=true moved_owners=true small_unchanged=true no_scan=true");
    }
}
