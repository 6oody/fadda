#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! Fadda (فضّي) v2.0 — Native Windows Smart Disk Cleaner, Multi-Drive $MFT Explorer & NTFS Junction Program Mover.
//! Modes:
//!   (no args)                                : Launches native Rust desktop GUI (Win32 + Direct2D + DirectWrite: Cleaner, AppMove, Undelete, Settings)
//!   --render-preview <DIR> [--demo]          : Renders Direct2D + DirectWrite PNG screenshots of all 4 tabs (WIC offscreen)
//!   --serve [PORT]                           : Opt-in developer API on 127.0.0.1:PORT (not the desktop UI)
//!   --drives                                 : Lists all connected drives (C:, D:, E:, G:, ...) with free/used stats
//!   --move <SRC> <TARGET_DRIVE>              : Moves a program or folder to another drive via NTFS Directory Junction
//!   --restore-app <APP_ID>                   : Restores a moved program back to its original drive
//!   --undelete-quick <DRIVE>                 : Read-only NTFS MFT Quick Scan for deleted files (even after emptied Recycle Bin)
//!   --undelete-deep <DRIVE> [MAX_CLUSTERS]   : Read-only unallocated cluster Deep Carving Scan
//!   --undelete-recover <DRIVE> <ID> <DEST>   : Recovers a deleted file by ID to a DIFFERENT drive (refuses same drive)
//!   --analyze [ROOT]            : Runs warm (USN + cached AI) or cold (MFT + walk fallback) scan + completeness
//!   --recommend-read-only <PROFILE_ROOT> : Bounded cache observations only; no cleanup or storage
//!   --verify-duplicates <ABS_FILE> <ABS_FILE> [...] : Compare main file data read-only; no scan or cleanup
//!   --analyze-all-local        : Ctrl+C-cancellable metadata walk of fixed local drive letters; no MFT or cleanup
//!   --analyze-all-local-fast   : Experimental local NTFS identity/name coverage only; no sizes or cleanup
//!   --delete [ROOT]             : Runs Analyze + Safe Delete (with Guard & Proof x2)
//!   --dry [ROOT]                : Full dry-run (deletes nothing, logs audit + shadow + completeness report)
//!   --completeness              : Prints persisted cold proof & latest scan state
//!   --bench [ROOT]              : P6 Gate harness — 3 warm tap-to-verdict runs
//!   --selftest                  : Verifies Guard, Proof, Model G5 hash+Ed25519, RefPack G7, StorageRoot

mod analyze_all_local;
mod analyze_all_local_fast;
#[cfg(any(windows, test))]
mod no_g_home;
mod recommend_read_only;
mod verify_duplicates;

use fadda_ai::AiJudge;
use fadda_core::{
    AiSuggestion, AnalyzedItem, CachedAiVerdict, FaddaSettings, FxHashSet, ScanCompletenessReport,
    ScanMode, StorageRoot, StorageRootResolver, VerdictTier, EMBEDDED_MODEL_SHA256,
};
use fadda_exec::SafeExecutor;
use fadda_guard::{normalize_path_lower, HardGuard};
use fadda_index::{
    get_volume_filesystem_name, get_volume_space_stats_detailed, probe_locked_file_size,
    PersistentIndex, VolumeSpaceStats,
};
use fadda_netref::ReferenceStore;
use fadda_proof::{ProvenSafeToken, RebuildProof, RebuildRule, SystemDirSizes};
use fadda_ui::state::CleanupSelection;
use fadda_ui::{
    render_preview_pngs, run_desktop_gui, run_native_rtl_window, ActionResult, DesktopGuiBackend,
    UiCallbacks, UiSummary,
};
use fadda_usn::{apply_usn_delta, validate_journal_cursor, FallbackReason};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Embedded signed int8 neural model (verified at startup via SHA-256 + Ed25519 — Gate G5).
const EMBEDDED_MODEL_BYTES: &[u8] = include_bytes!("../../../assets/fadda_model.bin");
/// Embedded signed initial reference pack (verified via Ed25519 — Gate G7).
const EMBEDDED_REFPACK_BYTES: &[u8] = include_bytes!("../../../assets/refpack.bin");

/// Minimum USN delta or newly-judged AI count before rewriting index.db on a warm run.
/// Keeping small warm deltas uncompacted avoids a multi-second HDD write+fsync on every warm tap;
/// the NTFS USN journal replays <2000 records in <5 ms on the next run with 100% accuracy.
const WARM_COMPACT_USN_THRESHOLD: usize = 2000;
const WARM_COMPACT_AI_THRESHOLD: usize = 500;

/// A warm index is valid only for one explicit drive root and its current local volume.
#[derive(Clone, Debug, Eq, PartialEq)]
struct CacheScope {
    key: String,
}

impl CacheScope {
    #[cfg(any(windows, test))]
    fn drive_letter(root: &Path) -> Option<u8> {
        match root.to_str()?.as_bytes() {
            [letter, b':', b'\\' | b'/'] if letter.is_ascii_alphabetic() => {
                Some(letter.to_ascii_uppercase())
            }
            _ => None,
        }
    }

    #[cfg(any(windows, test))]
    fn new(letter: u8, volume_guid: &str) -> Self {
        let digest = fadda_core::sha256_hex(volume_guid.to_ascii_lowercase().as_bytes());
        Self {
            key: format!("{}-{digest}", char::from(letter)),
        }
    }

    fn for_root(root: &Path) -> Option<Self> {
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            extern "system" {
                fn GetVolumeNameForVolumeMountPointW(
                    mount_point: *const u16,
                    volume_name: *mut u16,
                    length: u32,
                ) -> i32;
            }
            let letter = Self::drive_letter(root)?;
            let mount_point = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
            let mut volume_name = [0u16; 64];
            let ok = unsafe {
                GetVolumeNameForVolumeMountPointW(
                    mount_point.as_ptr(),
                    volume_name.as_mut_ptr(),
                    volume_name.len() as u32,
                )
            };
            if ok == 0 {
                return None;
            }
            let len = volume_name.iter().position(|&unit| unit == 0)?;
            if len == 0 {
                return None;
            }
            let volume_guid = String::from_utf16(&volume_name[..len]).ok()?;
            Some(Self::new(letter, &volume_guid))
        }
        #[cfg(not(windows))]
        {
            let _ = root;
            None
        }
    }

    fn index_path(&self, storage: &StorageRoot) -> PathBuf {
        storage.root.join(format!("index-{}.db", self.key))
    }

    fn cold_proof_path(&self, storage: &StorageRoot) -> PathBuf {
        storage
            .root
            .join(format!("last_cold_completeness-{}.json", self.key))
    }
}

struct Engine {
    storage: StorageRoot,
    settings: FaddaSettings,
    ai: Option<AiJudge>,
    netref: ReferenceStore,
    target_root: PathBuf,
    /// Cached in-memory index across repeated analyze calls (GUI & --bench).
    cached_index: Option<PersistentIndex>,
    cached_index_scope: Option<CacheScope>,
    last_gui_cleanup_scope: Option<CacheScope>,
    last_tokens: Vec<ProvenSafeToken>,
    last_inventory: Option<fadda_core::DriveInventoryReport>,
    last_completeness: Option<ScanCompletenessReport>,
    last_cold_completeness: Option<(CacheScope, ScanCompletenessReport)>,
}

mod inventory_order {
    use super::{AiSuggestion, PersistentIndex};

    /// Marks acquisition's return, not completeness or permission to act.
    #[derive(Clone, Copy)]
    pub(super) struct InventoryReturned(());

    impl InventoryReturned {
        pub(super) fn acquire(
            acquire: impl FnOnce() -> PersistentIndex,
            observe: impl FnOnce(&PersistentIndex),
        ) -> (PersistentIndex, Self) {
            let index = acquire();
            observe(&index);
            (index, Self(()))
        }

        pub(super) fn infer(self, infer: impl FnOnce() -> AiSuggestion) -> AiSuggestion {
            infer()
        }
    }
}

/// Properly escape a string for embedding inside a JSON double-quoted string literal.
fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Write deduplicated shadow report lines atomically (temp file -> rename) so each Found-by-AI
/// item is logged exactly once per analyze run without accumulating cross-run duplicates.
fn write_shadow_report_atomic(path: &Path, lines: &[String]) {
    let tmp = path.with_extension("jsonl.tmp");
    if let Ok(f) = File::create(&tmp) {
        let mut w = BufWriter::new(f);
        for line in lines {
            let _ = writeln!(w, "{line}");
        }
        if w.flush().is_ok() {
            let _ = fs::rename(&tmp, path);
        }
    }
}

/// Atomically write a UTF-8 text/JSON file (`tmp -> rename`).
fn write_text_atomic(path: &Path, content: &str) {
    let tmp = path.with_extension("json.tmp");
    if let Ok(mut f) = File::create(&tmp) {
        if f.write_all(content.as_bytes()).is_ok() && f.flush().is_ok() {
            let _ = fs::rename(&tmp, path);
        }
    }
}

/// Opt-in USN fixture index snapshot.
#[cfg(windows)]
fn write_usn_fixture_snapshot(engine: &Engine) -> std::io::Result<()> {
    const NAME: &str = "fadda-usn-fixture";
    let index = engine
        .cached_index
        .as_ref()
        .ok_or_else(|| std::io::Error::other("no analyzed index for the USN fixture snapshot"))?;
    let fixture = normalize_path_lower(&engine.target_root.join(NAME));
    let prefix = format!("{fixture}\\");
    let mut rows = Vec::new();
    for node in index.nodes.values() {
        let path = normalize_path_lower(&node.full_path);
        let relative = if path == fixture {
            "."
        } else if let Some(relative) = path.strip_prefix(prefix.as_str()) {
            relative
        } else {
            continue;
        };
        if rows.len() >= 512
            || !relative.bytes().all(|ch| {
                ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, b'.' | b'-' | b'\\')
            })
        {
            return Err(std::io::Error::other(
                "invalid or oversized USN fixture snapshot",
            ));
        }
        rows.push((relative.to_owned(), node.own_files, node.own_bytes));
    }
    rows.sort_unstable();
    if rows.is_empty() || rows.windows(2).any(|pair| pair[0].0 == pair[1].0) {
        return Err(std::io::Error::other(
            "missing or duplicate USN fixture paths",
        ));
    }
    let mut snapshot = String::new();
    for (relative, files, bytes) in rows {
        use std::fmt::Write as _;
        let _ = writeln!(snapshot, "{relative}\t{files}\t{bytes}");
    }
    let path = engine.storage.root.join("usn_fixture_snapshot.tsv");
    fadda_core::storage::write_guard::write_atomic_replace(&path, snapshot.as_bytes())
}

#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AnalyzePhaseTimes {
    inventory_return_ns: u128,
    terminal_return_ns: u128,
}

#[cfg(any(windows, test))]
struct AnalyzePhaseClock<C> {
    elapsed_ns: C,
    inventory_return_ns: Option<u128>,
}

#[cfg(any(windows, test))]
impl<C: FnMut() -> u128> AnalyzePhaseClock<C> {
    fn new(elapsed_ns: C) -> Self {
        Self {
            elapsed_ns,
            inventory_return_ns: None,
        }
    }

    fn inventory_returned(&mut self) {
        self.inventory_return_ns = Some((self.elapsed_ns)());
    }

    fn terminal_returned(mut self) -> Option<AnalyzePhaseTimes> {
        let terminal_return_ns = (self.elapsed_ns)();
        self.inventory_return_ns
            .filter(|&inventory_return_ns| inventory_return_ns <= terminal_return_ns)
            .map(|inventory_return_ns| AnalyzePhaseTimes {
                inventory_return_ns,
                terminal_return_ns,
            })
    }
}

#[cfg(any(windows, test))]
fn format_analyze_benchmark(
    elapsed_ms: u128,
    working_set: Option<usize>,
    private_commit: Option<usize>,
    phase_times: Option<AnalyzePhaseTimes>,
) -> String {
    fn json_integer(value: Option<impl ToString>) -> String {
        value.map_or_else(|| "null".into(), |value| value.to_string())
    }
    format!(
        concat!(
            "{{\"analyze_elapsed_ms\":{},\"peak_working_set_bytes\":{},",
            "\"peak_private_commit_bytes\":{},\"inventory_return_ns\":{},",
            "\"terminal_return_ns\":{}}}\n",
        ),
        elapsed_ms,
        json_integer(working_set),
        json_integer(private_commit),
        json_integer(phase_times.map(|t| t.inventory_return_ns)),
        json_integer(phase_times.map(|t| t.terminal_return_ns)),
    )
}

/// Opt-in phase timings and process-lifetime memory peaks from one fresh CLI process.
#[cfg(windows)]
fn write_analyze_benchmark(
    storage: &StorageRoot,
    elapsed_ms: u128,
    phase_times: Option<AnalyzePhaseTimes>,
) {
    #[repr(C)]
    #[derive(Default)]
    struct ProcessMemoryCountersEx {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
        private_usage: usize,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(
            process: isize,
            counters: *mut ProcessMemoryCountersEx,
            size: u32,
        ) -> i32;
    }
    let size = std::mem::size_of::<ProcessMemoryCountersEx>() as u32;
    let mut counters = ProcessMemoryCountersEx {
        cb: size,
        ..Default::default()
    };
    // The API reads lifetime peaks synchronously from this process, before it exits.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) };
    let (working_set, private_commit) = if ok != 0 {
        (
            Some(counters.peak_working_set_size),
            Some(counters.peak_pagefile_usage),
        )
    } else {
        (None, None)
    };
    write_text_atomic(
        &storage.root.join("analyze_benchmark.json"),
        &format_analyze_benchmark(elapsed_ms, working_set, private_commit, phase_times),
    );
}

/// Diagnostic only. The harness also verifies the owned VHDX image, GUID and nonce before and
/// after every launch; this extra binding rejects other executable inputs or output directories.
#[cfg(all(windows, feature = "ci-walk-profile"))]
fn begin_ci_walk_profile(
    args: &[String],
    storage: &StorageRoot,
) -> Result<Option<fadda_index::ci_walk_profile::Capture>, &'static str> {
    let Some(environment) = std::env::var_os("FADDA_CI_WALK_PROFILE") else {
        return Ok(None);
    };
    if environment != "github-hosted"
        || std::env::var("GITHUB_ACTIONS").as_deref().ok() != Some("true")
    {
        return Err("Walk profiling requires the hosted fixture harness");
    }
    let [_, mode, target] = args else {
        return Err("Walk profiling requires one explicit fixture profile");
    };
    use fadda_index::ci_walk_profile::{Sampling, Variant};
    let variant = match std::env::var("FADDA_CI_WALK_VARIANT").as_deref() {
        Err(std::env::VarError::NotPresent) | Ok("legacy") => Variant::Legacy,
        Ok("single_handle") => Variant::SingleHandle,
        _ => return Err("Unexpected hosted walk variant"),
    };
    let (letter, source, ordinary_storage) = match (target.as_str(), variant) {
        (r"X:\Users\fadda-recs-a", Variant::Legacy) => (b'X', "a", r"G:\FaddaRecData-a"),
        (r"Y:\Users\fadda-recs-b", Variant::Legacy) => (b'Y', "b", r"G:\FaddaRecData-b"),
        (r"X:\Users\fadda-recs-a", Variant::SingleHandle) => {
            (b'X', "a", r"G:\FaddaRecData-a-single")
        }
        (r"Y:\Users\fadda-recs-b", Variant::SingleHandle) => {
            (b'Y', "b", r"G:\FaddaRecData-b-single")
        }
        _ => return Err("Walk profiling requires an owned synthetic profile scope"),
    };
    let (sampling, expected_storage) = match std::env::var("FADDA_CI_WALK_REPEAT_SLOT") {
        Err(std::env::VarError::NotPresent) => (Sampling::Detailed, ordinary_storage.to_owned()),
        Ok(slot)
            if variant == Variant::SingleHandle
                && matches!(slot.as_bytes(), [b'1' | b'2', b'1'..=b'4']) =>
        {
            (
                Sampling::HitsOnly,
                format!(r"G:\FaddaRecRepeat-{source}-{slot}"),
            )
        }
        _ => return Err("Unexpected walk repeat slot"),
    };
    if mode != "--analyze" || storage.root != Path::new(&expected_storage) {
        return Err("Unexpected walk profiling mode or scratch root");
    }
    let expected_guid = std::env::var("FADDA_CI_WALK_GUID")
        .map_err(|_| "Expected owned source fixture identity")?;
    if !analyze_all_local::fixed_guid(letter)
        .ok()
        .flatten()
        .is_some_and(|guid| {
            guid.trim_end_matches('\\')
                .eq_ignore_ascii_case(expected_guid.trim_end_matches('\\'))
        })
    {
        return Err("Walk profiling fixture identity changed");
    }
    fadda_index::ci_walk_profile::Capture::begin(variant, sampling)
        .map(Some)
        .ok_or("Walk profiling is already active")
}

/// Both A/B arms run this after Analyze timing and its memory sample. No payload reads.
#[cfg(all(windows, feature = "ci-walk-profile"))]
fn scoped_metadata_digest(engine: &Engine) -> Option<String> {
    let index = engine.cached_index.as_ref()?;
    if index.nodes.len() > 2048 {
        return None;
    }
    let mut dir_rows: Vec<_> = index.nodes.values().collect();
    dir_rows.sort_unstable_by(|a, b| a.full_path.cmp(&b.full_path));
    let mut bytes = Vec::new();
    for node in dir_rows {
        let path = node
            .full_path
            .strip_prefix(&engine.target_root)
            .ok()?
            .to_str()?;
        if path.len() > 512 {
            return None;
        }
        bytes.extend_from_slice(&(path.len() as u32).to_le_bytes());
        bytes.extend_from_slice(path.as_bytes());
        bytes.extend_from_slice(&node.frn.to_le_bytes());
        bytes.extend_from_slice(&node.parent_frn.to_le_bytes());
        bytes.extend_from_slice(&node.own_files.to_le_bytes());
        bytes.extend_from_slice(&node.own_bytes.to_le_bytes());
        bytes.extend_from_slice(&node.subtree_files.to_le_bytes());
        bytes.extend_from_slice(&node.subtree_bytes.to_le_bytes());
        bytes.extend_from_slice(&node.oldest_mtime_secs.to_le_bytes());
        bytes.extend_from_slice(&node.newest_mtime_secs.to_le_bytes());
        for count in node.ext_hist {
            bytes.extend_from_slice(&count.to_le_bytes());
        }
        bytes.push(u8::from(node.has_cache_tag));
        bytes.push(u8::from(node.has_executables));
    }
    Some(fadda_core::sha256_hex(&bytes))
}

/// Persist completeness records atomically:
/// - Always updates `last_scan_completeness.json` with the latest run.
/// - Updates `last_cold_completeness.json` ONLY on full (cold MFT or walk) scans — NEVER
///   overwritten by warm `USN_INCREMENTAL` runs so the cold MFT proof always survives.
fn persist_completeness_records(storage: &StorageRoot, report: &ScanCompletenessReport) {
    let json = report.to_json();
    write_text_atomic(&storage.scan_completeness_path(), &json);
    if report.scan_mode != ScanMode::UsnIncremental {
        write_text_atomic(&storage.cold_completeness_path(), &json);
    }
}

/// Global reports are for --completeness; warm analysis reads only a matching scoped proof.
fn load_cold_proof(path: &Path) -> Option<ScanCompletenessReport> {
    let txt = fs::read_to_string(path).ok()?;
    ScanCompletenessReport::from_json(&txt).filter(|rep| rep.scan_mode != ScanMode::UsnIncremental)
}

/// Fast O(1) probe (`FindFirstFileW` on Windows) of root OS paging/hibernation files so warm runs
/// read kernel-locked `hiberfil.sys` / `pagefile.sys` / `swapfile.sys` accurately without
/// `ERROR_SHARING_VIOLATION` and distinguish absent (`Some(0)`) from inaccessible (`None`).
fn probe_root_os_file_sizes(root: &Path) -> (Option<u64>, Option<u64>, Option<u64>) {
    let pf = probe_locked_file_size(&root.join("pagefile.sys"));
    let hb = probe_locked_file_size(&root.join("hiberfil.sys"));
    let sw = probe_locked_file_size(&root.join("swapfile.sys"));
    (pf, hb, sw)
}

/// Build a warm `USN_INCREMENTAL` completeness report by carrying forward the base cold MFT proof
/// (never zeroing MFT/metadata/ADS/WOF/hardlink counters), adjusting `indexed_allocated_bytes` by
/// the signed logical delta, attributing root OS files, and recording unified volume baselines.
#[allow(clippy::too_many_arguments)]
fn build_warm_completeness_report(
    base_cold: Option<&ScanCompletenessReport>,
    base_index_mode: ScanMode,
    filesystem_type: String,
    target_root: &Path,
    timestamp_unix: u64,
    index_schema_version: u32,
    index_db_bytes: u64,
    indexed_dirs: u64,
    live_files: u64,
    live_logical_bytes: u64,
    mft_total_records: u64,
    usn_records_applied: u64,
    scan_vol: VolumeSpaceStats,
    reconcile_vol: VolumeSpaceStats,
    live_os_files: (Option<u64>, Option<u64>, Option<u64>),
) -> ScanCompletenessReport {
    let mut rep = base_cold.cloned().unwrap_or_default();
    let prev_logical = rep.indexed_logical_bytes;
    let prev_alloc = rep.indexed_allocated_bytes;

    rep.scan_mode = ScanMode::UsnIncremental;
    rep.base_index_mode = base_index_mode;
    if !filesystem_type.is_empty() {
        rep.filesystem_type = filesystem_type;
    }
    rep.target_root = target_root.to_string_lossy().into_owned();
    rep.mft_fallback_reason = None;
    rep.timestamp_unix = timestamp_unix;
    rep.index_schema_version = index_schema_version;
    rep.index_db_bytes = index_db_bytes;
    rep.indexed_dirs = indexed_dirs;
    rep.indexed_files = live_files;
    rep.indexed_logical_bytes = live_logical_bytes;
    if prev_alloc > 0 {
        let delta = live_logical_bytes as i128 - prev_logical as i128;
        let adjusted = (prev_alloc as i128 + delta).max(0);
        rep.indexed_allocated_bytes = adjusted.min(u64::MAX as i128) as u64;
    }
    if mft_total_records > 0 {
        rep.mft_total_records = mft_total_records;
    }
    rep.usn_records_applied = usn_records_applied;

    // Apply live root OS file probe: Some(size) updates (including Some(0) when hibernation was
    // turned off); None falls back to carried-forward cold proof values.
    if let Some(pf) = live_os_files.0 {
        rep.pagefile_bytes = pf;
    }
    if let Some(hb) = live_os_files.1 {
        rep.hiberfil_bytes = hb;
    }
    if let Some(sw) = live_os_files.2 {
        rep.swapfile_bytes = sw;
    }

    let eff_scan = if scan_vol.total_bytes > 0 {
        scan_vol
    } else {
        reconcile_vol
    };
    let eff_rec = if reconcile_vol.total_bytes > 0 {
        reconcile_vol
    } else {
        eff_scan
    };
    if eff_scan.total_bytes > 0 {
        rep.record_volume_baselines_detailed(
            eff_scan.sampling_method,
            eff_scan.total_bytes,
            eff_scan.used_bytes,
            eff_scan.free_bytes,
            eff_rec.used_bytes,
            eff_rec.free_bytes,
            eff_rec.ntfs_reserved_bytes,
            eff_rec.os_available_free_bytes,
        );
    }
    rep
}

/// Zero-allocation ASCII case-insensitive substring check (normalizing `/` -> `\`).
#[inline]
fn path_contains_ascii_ci(haystack: &[u8], needle_lower: &[u8]) -> bool {
    if needle_lower.is_empty() || haystack.len() < needle_lower.len() {
        return false;
    }
    let last = haystack.len() - needle_lower.len();
    'outer: for i in 0..=last {
        for j in 0..needle_lower.len() {
            let mut b = haystack[i + j];
            if b == b'/' {
                b = b'\\';
            } else if b.is_ascii_uppercase() {
                b += 32;
            }
            if b != needle_lower[j] {
                continue 'outer;
            }
        }
        return true;
    }
    false
}

/// Fast zero-allocation pre-filter for directories < 1 MB without `CACHEDIR.TAG`.
/// Returns `true` ONLY if the path could match a `RebuildProof` rule or `SystemDirSizes` entry.
/// Eliminates ~150k redundant `normalize_path_lower` + 70-way `HardGuard` scans on warm runs
/// with 100% mathematically identical candidate selection and zero safety relaxation.
#[inline]
fn may_match_small_rule_or_sys(path: &Path) -> bool {
    let cow = path.to_string_lossy();
    let b = cow.as_bytes();
    path_contains_ascii_ci(b, b"\\appdata\\")
        || path_contains_ascii_ci(b, b"\\windows")
        || path_contains_ascii_ci(b, b"\\.javacpp\\cache")
        || path_contains_ascii_ci(b, b"\\.cargo\\registry\\cache")
        || path_contains_ascii_ci(b, b"\\cargo\\registry\\cache")
        || path_contains_ascii_ci(b, b"\\$recycle.bin")
        || path_contains_ascii_ci(b, b"\\system volume information")
}

#[derive(Debug)]
enum EngineStartupError {
    GuardedWorkspaceUnavailable(std::io::Error),
    Initialization(String),
}

impl std::fmt::Display for EngineStartupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::GuardedWorkspaceUnavailable(error) => write!(f, "{error}"),
            Self::Initialization(error) => write!(f, "{error}"),
        }
    }
}

fn initialize_engine<W, T>(
    resolve_workspace: impl FnOnce() -> std::io::Result<W>,
    initialize: impl FnOnce(W) -> Result<T, String>,
) -> Result<T, EngineStartupError> {
    // Preserve which stage failed without interpreting an error kind or message.
    let workspace = resolve_workspace().map_err(EngineStartupError::GuardedWorkspaceUnavailable)?;
    initialize(workspace).map_err(EngineStartupError::Initialization)
}

impl Engine {
    fn new(target_root: PathBuf) -> Result<Self, String> {
        Self::new_typed(target_root).map_err(|error| error.to_string())
    }

    fn new_typed(target_root: PathBuf) -> Result<Self, EngineStartupError> {
        initialize_engine(StorageRootResolver::resolve, |storage| {
            Self::initialize(target_root, storage)
        })
    }

    fn initialize(target_root: PathBuf, storage: StorageRoot) -> Result<Self, String> {
        // Gate G5: verify model hash + Ed25519; on failure disable AI cleanly (rules-only fallback)
        let ai = match AiJudge::load_verified(EMBEDDED_MODEL_BYTES, true) {
            Ok(j) => Some(j),
            Err(e) => {
                eprintln!("[Fadda G5] AI disabled (running rules-only): {e}");
                None
            }
        };
        let mut netref = ReferenceStore::open(
            storage.refpack_path(),
            storage.refpack_state_path(),
            storage.netref_cache_path(),
        );
        // Install or upgrade embedded signed pack (anti-rollback protected)
        let _ = netref.verify_and_install_pack(EMBEDDED_REFPACK_BYTES);
        let settings = FaddaSettings::load_from(&storage.settings_path());
        Ok(Self {
            storage,
            settings,
            ai,
            netref,
            target_root,
            cached_index: None,
            cached_index_scope: None,
            last_gui_cleanup_scope: None,
            last_tokens: Vec::new(),
            last_inventory: None,
            last_completeness: None,
            last_cold_completeness: None,
        })
    }

    /// Analyze (Warm USN + cached-AI path if index valid & journal intact; MFT cold scan otherwise).
    /// Always runs the completeness self-check, persists `last_scan_completeness.json`, and
    /// preserves the cold proof in `last_cold_completeness.json`.
    fn analyze(&mut self) -> (UiSummary, Vec<AnalyzedItem>) {
        self.analyze_with_inventory_observer(|_, _| {})
    }

    fn analyze_with_inventory_observer(
        &mut self,
        observe_inventory: impl FnOnce(&PersistentIndex, Option<&CacheScope>),
    ) -> (UiSummary, Vec<AnalyzedItem>) {
        let t0 = Instant::now();
        let scope = CacheScope::for_root(&self.target_root);
        let idx_path = scope.as_ref().map(|s| s.index_path(&self.storage));
        let scan_start_vol = get_volume_space_stats_detailed(&self.target_root);
        let mut warm_path = false;
        let mut cold_ran = false;
        let mut fallback_notice: Option<String> = None;
        let mut usn_changed_records: usize = 0;
        let mut cold_completeness: Option<ScanCompletenessReport> = None;

        // Never reuse a volume-wide journal for a different root or unverified volume.
        // Old unscoped index.db is intentionally ignored.
        let previous_scope = self.cached_index_scope.take();
        let memory_index = self.cached_index.take();
        let loaded_opt = match (scope.as_ref(), idx_path.as_deref()) {
            (Some(scope), Some(path)) => match memory_index {
                Some(index) if previous_scope.as_ref() == Some(scope) => Ok(index),
                _ => PersistentIndex::load_verified(path),
            },
            _ => Err("No verified volume scope for this scan root".into()),
        };

        let acquire = || match loaded_opt {
            Ok(mut loaded) => match self.try_usn_incremental(&mut loaded).and_then(|records| {
                if CacheScope::for_root(&self.target_root) == scope {
                    Ok(records)
                } else {
                    Err(FallbackReason::JournalIdChanged)
                }
            }) {
                Ok(changed_records) => {
                    warm_path = true;
                    usn_changed_records = changed_records;
                    // A V6/USN aggregate result cannot attest current tracked file rows,
                    // including an in-memory warm tap with no dirty directories.
                    loaded.invalidate_file_candidates();
                    loaded
                }
                Err(reason) => {
                    fallback_notice = Some(reason.arabic_notice());
                    cold_ran = true;
                    let (cold_idx, rep, mft_notice) = self.cold_scan();
                    cold_completeness = Some(rep);
                    if mft_notice.is_some() {
                        fallback_notice = mft_notice;
                    }
                    cold_idx
                }
            },
            Err(e) => {
                fallback_notice = scope
                    .as_ref()
                    .map(|_| FallbackReason::IndexCorruptOrVersionMismatch(e).arabic_notice());
                cold_ran = true;
                let (cold_idx, rep, mft_notice) = self.cold_scan();
                cold_completeness = Some(rep);
                if mft_notice.is_some() {
                    fallback_notice = mft_notice;
                }
                cold_idx
            }
        };
        let (mut index, inventory_returned) =
            inventory_order::InventoryReturned::acquire(acquire, |index| {
                observe_inventory(index, scope.as_ref())
            });

        // Invalidate cached AI verdicts automatically if the embedded model changed
        let model_changed = index.sync_model_sha(EMBEDDED_MODEL_SHA256);

        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        // Pass 1: Single-pass candidate filter + system REVIEW directory size capture + live totals.
        // Skips zero-byte dirs and small non-rule/non-sys dirs BEFORE allocating `norm` to keep warm <= 1.0 s.
        let mut candidates: Vec<(u64, String, Option<&'static RebuildRule>)> = Vec::new();
        let mut sys_sizes = SystemDirSizes::default();
        let mut live_files: u64 = 0;
        let mut live_logical_bytes: u64 = 0;

        for (&frn, agg) in &index.nodes {
            live_files = live_files.saturating_add(agg.own_files as u64);
            live_logical_bytes = live_logical_bytes.saturating_add(agg.own_bytes);

            if agg.subtree_bytes == 0 {
                continue;
            }
            if agg.subtree_bytes < 1024 * 1024
                && !agg.has_cache_tag
                && !may_match_small_rule_or_sys(&agg.full_path)
            {
                continue;
            }
            let norm = normalize_path_lower(&agg.full_path);

            // Capture indexed sizes of non-auto-deletable system categories (REVIEW only)
            match norm.as_str() {
                "c:\\windows.old" => sys_sizes.windows_old = agg.subtree_bytes,
                "c:\\windows\\winsxs" => sys_sizes.winsxs = agg.subtree_bytes,
                "c:\\$recycle.bin" => sys_sizes.recycle_bin = agg.subtree_bytes,
                "c:\\windows\\prefetch" => sys_sizes.prefetch = agg.subtree_bytes,
                "c:\\windows\\installer\\$patchcache$" => sys_sizes.patch_cache = agg.subtree_bytes,
                "c:\\system volume information" => sys_sizes.system_volume_info = agg.subtree_bytes,
                _ => {}
            }

            if !HardGuard::check_path_rules_norm(&norm).is_allowed() {
                continue;
            }
            let rule = RebuildProof::match_rule_norm(&norm);
            if rule.is_none() && !agg.has_cache_tag && agg.subtree_bytes < 1024 * 1024 {
                continue;
            }
            candidates.push((frn, norm, rule));
        }

        // Pass 2: Parallel AI judging across CPU cores ONLY for cache-miss candidates.
        let mut fresh_judged_count: usize = 0;
        if let Some(ref judge) = self.ai {
            let uncached_frns: Vec<u64> = candidates
                .iter()
                .filter_map(|(frn, _, _)| {
                    let agg = index.nodes.get(frn)?;
                    match agg.cached_ai {
                        Some(c) if c.is_valid_for(agg) => None,
                        _ => Some(*frn),
                    }
                })
                .collect();

            if !uncached_frns.is_empty() {
                fresh_judged_count = uncached_frns.len();
                let n_threads = std::thread::available_parallelism()
                    .map(|n| n.get())
                    .unwrap_or(1)
                    .min(8)
                    .min(uncached_frns.len());

                let results: Vec<(u64, CachedAiVerdict)> =
                    if n_threads <= 1 || uncached_frns.len() < 32 {
                        uncached_frns
                            .iter()
                            .filter_map(|&frn| {
                                let agg = index.nodes.get(&frn)?;
                                let sug = inventory_returned
                                    .infer(|| judge.judge_dir(agg, now_secs, true));
                                Some((frn, CachedAiVerdict::from_suggestion(agg, &sug)))
                            })
                            .collect()
                    } else {
                        let chunk_size = uncached_frns.len().div_ceil(n_threads);
                        let nodes_ref = &index.nodes;
                        std::thread::scope(|s| {
                            let mut handles = Vec::with_capacity(n_threads);
                            for chunk in uncached_frns.chunks(chunk_size) {
                                handles.push(s.spawn(move || {
                                    let mut local = Vec::with_capacity(chunk.len());
                                    for &frn in chunk {
                                        if let Some(agg) = nodes_ref.get(&frn) {
                                            let sug = inventory_returned
                                                .infer(|| judge.judge_dir(agg, now_secs, true));
                                            local.push((
                                                frn,
                                                CachedAiVerdict::from_suggestion(agg, &sug),
                                            ));
                                        }
                                    }
                                    local
                                }));
                            }
                            let mut all = Vec::with_capacity(uncached_frns.len());
                            for h in handles {
                                if let Ok(part) = h.join() {
                                    all.extend(part);
                                }
                            }
                            all
                        })
                    };

                for (frn, verdict) in results {
                    if let Some(agg) = index.nodes.get_mut(&frn) {
                        agg.cached_ai = Some(verdict);
                        agg.dirty = false;
                    }
                }
            }
        }

        // Pass 3: Merge Guard + Rebuild Proof + AI + NetRef, deduplicating shadow report entries.
        let mut items = Vec::new();
        let mut tokens = Vec::new();
        let mut shadow_lines: Vec<String> = Vec::new();
        let mut seen_shadow_paths: FxHashSet<String> = FxHashSet::default();

        for (frn, norm, prematched_rule) in &candidates {
            let agg = match index.nodes.get(frn) {
                Some(a) => a,
                None => continue,
            };

            let ai_res: Option<AiSuggestion> = if self.ai.is_some() {
                agg.cached_ai.map(|c| c.to_suggestion(agg))
            } else {
                None
            };

            let nr_res = if self.settings.refpack_enabled {
                self.netref.lookup_local(&agg.name)
            } else {
                Default::default()
            };

            let (mut tier, tok, rule) = RebuildProof::evaluate_and_mint_fast(
                &agg.full_path,
                norm,
                *prematched_rule,
                agg.has_cache_tag,
                agg.newest_mtime_secs,
                now_secs,
                ai_res.as_ref(),
                &nr_res,
            );

            // Gate G6 Shadow mode: deduplicate by normalized path so each Found-by-AI item is logged ONCE.
            if tier == VerdictTier::FoundByAi && self.settings.shadow_mode {
                if seen_shadow_paths.insert(norm.clone()) {
                    let conf = ai_res.as_ref().map(|a| a.junk_confidence).unwrap_or(0.0);
                    let escaped = json_escape(&agg.full_path.to_string_lossy());
                    shadow_lines.push(format!(
                        "{{\"path\":\"{}\",\"bytes\":{},\"junk_conf\":{:.4}}}",
                        escaped, agg.subtree_bytes, conf
                    ));
                }
                tier = VerdictTier::ProtectedOrUnknown;
            }

            if tier == VerdictTier::ProtectedOrUnknown {
                continue;
            }

            let (reason_ar, reason_en) = if let Some(r) = rule {
                (r.reason_ar.to_string(), r.reason_en.to_string())
            } else if let Some(ref a) = ai_res {
                (a.explanation_ar.clone(), a.explanation_en.clone())
            } else {
                ("عنصر قابل للمراجعة".into(), "Review candidate".into())
            };

            if let Some(t) = tok {
                tokens.push(t);
            }

            items.push(AnalyzedItem {
                path: agg.full_path.clone(),
                size_bytes: agg.subtree_bytes,
                file_count: agg.subtree_files,
                tier,
                rule_id: rule.map(|r| r.id.to_string()),
                owner_app: rule.map(|r| r.owner.to_string()),
                reason_ar,
                reason_en,
                ai: ai_res,
                netref: nr_res,
                selected: tier == VerdictTier::Safe,
            });
        }

        // Flush deduplicated shadow report atomically (overwrites instead of appending duplicates).
        if self.settings.shadow_mode {
            write_shadow_report_atomic(&self.storage.shadow_report_path(), &shadow_lines);
        }

        // Append non-auto-deletable system categories strictly as REVIEW (never SAFE / no tokens).
        let sys_review = RebuildProof::probe_system_review_items(&self.target_root, &sys_sizes);
        items.extend(sys_review);

        // Persist index ONLY on cold scan, model change, or substantial warm delta.
        // Avoids rewriting ~21 MB + fsync on G: HDD during clean/small-delta warm taps!
        let should_persist = cold_ran
            || model_changed
            || usn_changed_records >= WARM_COMPACT_USN_THRESHOLD
            || fresh_judged_count >= WARM_COMPACT_AI_THRESHOLD;
        // Walk/failed scans remain available to the current GUI, but are not reusable USN bases.
        // Recheck the mount before persisting a cold index, in case its media changed mid-scan.
        let active_scope = scope.as_ref().filter(|_| {
            index.base_scan_mode == ScanMode::MftDirect
                && index.usn_journal_id != 0
                && (!cold_ran || CacheScope::for_root(&self.target_root) == scope)
        });
        #[cfg(all(windows, feature = "ci-walk-profile"))]
        let ci_index_write_attempted =
            active_scope.is_some() && should_persist && idx_path.is_some();
        let saved_index = active_scope.is_some()
            && should_persist
            && idx_path
                .as_deref()
                .is_some_and(|path| index.save_atomic(path).is_ok());

        // Finalize & persist completeness self-check record on EVERY analyze run.
        let index_db_bytes = active_scope
            .and(idx_path.as_deref())
            .and_then(|path| fs::metadata(path).ok())
            .map(|m| m.len())
            .unwrap_or(0);
        let reconcile_vol = get_volume_space_stats_detailed(&self.target_root);
        let completeness = if let Some(mut rep) = cold_completeness {
            rep.timestamp_unix = now_secs;
            rep.index_db_bytes = index_db_bytes;
            rep.index_schema_version = index.schema_version;
            if rep.volume_total_bytes == 0 && reconcile_vol.total_bytes > 0 {
                let eff_scan = if scan_start_vol.total_bytes > 0 {
                    scan_start_vol
                } else {
                    reconcile_vol
                };
                rep.record_volume_baselines_detailed(
                    eff_scan.sampling_method,
                    eff_scan.total_bytes,
                    eff_scan.used_bytes,
                    eff_scan.free_bytes,
                    reconcile_vol.used_bytes,
                    reconcile_vol.free_bytes,
                    reconcile_vol.ntfs_reserved_bytes,
                    reconcile_vol.os_available_free_bytes,
                );
            }
            if let Some(scope) = active_scope {
                if saved_index {
                    write_text_atomic(&scope.cold_proof_path(&self.storage), &rep.to_json());
                }
                self.last_cold_completeness = Some((scope.clone(), rep.clone()));
            } else {
                self.last_cold_completeness = None;
            }
            rep
        } else {
            let base_cold = active_scope.and_then(|scope| {
                self.last_cold_completeness
                    .as_ref()
                    .filter(|(previous, _)| previous == scope)
                    .map(|(_, report)| report.clone())
                    .or_else(|| load_cold_proof(&scope.cold_proof_path(&self.storage)))
            });
            let fs_name = base_cold
                .as_ref()
                .filter(|c| !c.filesystem_type.is_empty())
                .map(|c| c.filesystem_type.clone())
                .unwrap_or_else(|| get_volume_filesystem_name(&self.target_root));
            let live_os = probe_root_os_file_sizes(&self.target_root);
            build_warm_completeness_report(
                base_cold.as_ref(),
                index.base_scan_mode,
                fs_name,
                &self.target_root,
                now_secs,
                index.schema_version,
                index_db_bytes,
                index.nodes.len() as u64,
                live_files,
                live_logical_bytes,
                index.mft_total_records,
                usn_changed_records as u64,
                scan_start_vol,
                reconcile_vol,
                live_os,
            )
        };
        #[cfg(all(windows, feature = "ci-walk-profile"))]
        let ci_report_write_start = fadda_index::ci_walk_profile::is_active().then(Instant::now);
        persist_completeness_records(&self.storage, &completeness);
        #[cfg(all(windows, feature = "ci-walk-profile"))]
        if let Some(start) = ci_report_write_start {
            fadda_index::ci_walk_profile::record_persistence(
                start.elapsed().as_nanos(),
                ci_index_write_attempted,
            );
        }
        let completeness_notice_ar = Some(completeness.arabic_status_line());
        self.last_completeness = Some(completeness);

        // Keep index cached in memory for subsequent GUI / --bench taps
        let drv_letter = self
            .target_root
            .to_string_lossy()
            .chars()
            .next()
            .map(|c| c.to_ascii_uppercase().to_string())
            .unwrap_or_else(|| "C".into());
        let elapsed_so_far = t0.elapsed().as_millis() as u64;
        let inventory = index.build_inventory_report(&drv_letter, elapsed_so_far, now_secs, &items);
        self.last_inventory = Some(inventory);
        self.cached_index = Some(index);
        self.cached_index_scope = active_scope.cloned();

        // O(S * depth) deduplication of nested SAFE items so child dirs of an already-SAFE parent
        // aren't double-counted.
        let safe_norm_set: FxHashSet<String> = items
            .iter()
            .filter(|i| i.tier == VerdictTier::Safe)
            .map(|i| normalize_path_lower(&i.path))
            .collect();
        let is_nested_under_safe = |p: &Path| -> bool {
            let norm = normalize_path_lower(p);
            let bytes = norm.as_bytes();
            for (pos, &b) in bytes.iter().enumerate() {
                if b == b'\\' && pos > 0 && safe_norm_set.contains(&norm[..pos]) {
                    return true;
                }
            }
            false
        };
        items.retain(|i| i.tier != VerdictTier::Safe || !is_nested_under_safe(&i.path));
        tokens.retain(|t| !is_nested_under_safe(t.path()));

        items.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
        let elapsed_ms = t0.elapsed().as_millis();

        let free_bytes = reconcile_vol.os_available_free_bytes;
        let low_disk =
            if free_bytes > 0 && free_bytes < self.settings.critical_free_mb * 1024 * 1024 {
                Some(
                "المساحة حرجة جداً — هنمسح الكاش الآمن مباشرة بدون حجر مؤقت عشان المساحة ترجع فوراً"
                    .into(),
            )
            } else {
                None
            };

        let summary = UiSummary::from_items(
            &items,
            elapsed_ms,
            warm_path,
            fallback_notice,
            low_disk,
            completeness_notice_ar,
        );
        self.last_tokens = tokens;
        (summary, items)
    }

    /// Returns the number of USN change records applied on the warm path.
    fn try_usn_incremental(&self, index: &mut PersistentIndex) -> Result<usize, FallbackReason> {
        #[cfg(windows)]
        {
            let drv = self
                .target_root
                .to_string_lossy()
                .chars()
                .next()
                .unwrap_or('C');
            let root_frn = fadda_index::path_to_frn(&self.target_root);
            if index.base_scan_mode != ScanMode::MftDirect
                || !index.nodes.get(&root_frn).is_some_and(|node| {
                    node.parent_frn == root_frn
                        && CacheScope::drive_letter(&node.full_path)
                            == CacheScope::drive_letter(&self.target_root)
                })
            {
                return Err(FallbackReason::IndexCorruptOrVersionMismatch(
                    "Index root does not match the mounted volume root".into(),
                ));
            }
            let state = fadda_usn::win_usn::query_journal(drv)?;
            validate_journal_cursor(index, &state)?;
            let (recs, next_cursor) =
                fadda_usn::win_usn::read_changes_since(drv, state.journal_id, index.last_usn)?;
            let count = recs.len();
            if count > 0 || next_cursor != index.last_usn {
                apply_usn_delta(index, &self.target_root, &recs, next_cursor)?;
            }
            Ok(count)
        }
        #[cfg(not(windows))]
        {
            let _ = (validate_journal_cursor, apply_usn_delta, index);
            Ok(0)
        }
    }

    /// Primary cold scan: direct NTFS $MFT reader (3–8 s on SSD).
    /// Falls back to complete recursive directory walk only when non-NTFS / non-admin / subdirectory,
    /// ALWAYS recording the exact reason and completeness report (never silent).
    fn cold_scan(&self) -> (PersistentIndex, ScanCompletenessReport, Option<String>) {
        #[cfg(windows)]
        let (jid, next_usn) = {
            let drv = self
                .target_root
                .to_string_lossy()
                .chars()
                .next()
                .unwrap_or('C');
            match fadda_usn::win_usn::query_journal(drv) {
                Ok(st) => (st.journal_id, st.next_usn),
                Err(_) => (0, 0),
            }
        };
        #[cfg(not(windows))]
        let (jid, next_usn) = (1u64, 0i64);

        match PersistentIndex::build_from_mft_with_report(&self.target_root, jid, next_usn) {
            Ok((idx, rep)) => (idx, rep, None),
            Err(e) => {
                let reason_str = e.to_string();
                let notice = if e.kind() == std::io::ErrorKind::Unsupported {
                    Some(FallbackReason::JournalNotActiveOrNonNtfs.arabic_notice())
                } else {
                    Some(FallbackReason::AccessDenied.arabic_notice())
                };
                match PersistentIndex::build_from_walk_with_report(
                    &self.target_root,
                    1,
                    jid,
                    next_usn,
                    Some(reason_str.clone()),
                ) {
                    Ok((idx, rep)) => (idx, rep, notice),
                    Err(we) => {
                        let idx = PersistentIndex::new(1, jid, next_usn);
                        let rep = ScanCompletenessReport {
                            scan_mode: ScanMode::WalkFallback,
                            base_index_mode: ScanMode::WalkFallback,
                            target_root: self.target_root.to_string_lossy().into_owned(),
                            mft_fallback_reason: Some(format!("MFT: {reason_str}; Walk: {we}")),
                            ..Default::default()
                        };
                        (idx, rep, notice)
                    }
                }
            }
        }
    }

    fn delete_safe_outcome(&self, dry_run: bool) -> ActionResult {
        if self.last_tokens.is_empty() {
            return ActionResult::Info("لا توجد مرشحات محددة للتنظيف — شغّل الفحص أولاً".into());
        }
        let exec = SafeExecutor::new(self.storage.clone(), self.settings.critical_free_mb);
        if !dry_run {
            let _ = exec.purge_expired_quarantine(self.settings.quarantine_days);
        }
        let rep = exec.execute_safe(&self.last_tokens, &self.target_root, dry_run);
        if dry_run {
            ActionResult::Info(cleanup_dry_run_receipt_ar(
                rep.estimated_bytes,
                rep.deleted_items,
                rep.skipped_items,
            ))
        } else if rep.deleted_items == 0 && rep.skipped_items > 0 {
            let reason = rep
                .skipped_reasons
                .first()
                .map(|(_, r)| format!(" ({r})"))
                .unwrap_or_default();
            ActionResult::Err(format!(
                "تعذّر تنظيف {} عنصر بسبب قفل الملفات أو الصلاحيات{reason}",
                rep.skipped_items
            ))
        } else if rep.deleted_items == 0 {
            ActionResult::Info("لم يتم حذف أي عناصر — ربما تم تنظيفها مسبقاً".into())
        } else {
            let observed = match rep.observed_free_space_change_bytes() {
                Some(bytes) => {
                    format!("التغيّر المرصود في المساحة المتاحة على قرص المصدر: {bytes:+} بايت")
                }
                None => "تعذّر قياس التغيّر في المساحة المتاحة على قرص المصدر".to_owned(),
            };
            ActionResult::Ok(format!(
                "تم تنظيف {} عنصر بنجاح — {observed} (تم تخطي {} عنصر)",
                rep.deleted_items, rep.skipped_items
            ))
        }
    }

    fn delete_safe(&self, dry_run: bool) -> String {
        self.delete_safe_outcome(dry_run).message().to_string()
    }

    fn undo_outcome(&self) -> ActionResult {
        let exec = SafeExecutor::new(self.storage.clone(), self.settings.critical_free_mb);
        match exec.restore_latest_quarantine() {
            Ok(0) => ActionResult::Info("لا توجد ملفات في الحجر المؤقت للاسترجاع".into()),
            Ok(n) => ActionResult::Ok(format!("تم استرجاع {n} عنصر من الحجر بأمان")),
            Err(e) => ActionResult::Err(format!("تعذر الاسترجاع: {e}")),
        }
    }

    fn has_quarantine_items(&self) -> bool {
        let exec = SafeExecutor::new(self.storage.clone(), self.settings.critical_free_mb);
        exec.has_quarantine_slots()
    }
}

fn legacy_cleanup_callback_refusal_ar() -> &'static str {
    "التنظيف من الواجهة القديمة متوقف. افتح الواجهة الحديثة لفضّي وراجع العناصر المختارة قبل الحجر. لم ينفّذ هذا الطلب أي نقل أو حذف."
}

impl UiCallbacks for Engine {
    fn on_analyze(&mut self) -> (UiSummary, Vec<AnalyzedItem>) {
        self.analyze()
    }
    fn on_delete(&mut self) -> String {
        legacy_cleanup_callback_refusal_ar().to_owned()
    }
    fn on_undo(&mut self) -> String {
        self.undo_outcome().message().to_string()
    }
    fn settings(&mut self) -> &mut FaddaSettings {
        &mut self.settings
    }
}

fn run_bench(engine: &mut Engine) {
    // The first observation may be cold or warm depending on the on-disk cache.
    let (initial, _) = engine.analyze();
    println!(
        "--bench initial scan: {} ms (warm={})",
        initial.elapsed_ms, initial.warm_path
    );
    let mut times = [0; 3];
    let mut all_warm = true;
    for (i, elapsed) in times.iter_mut().enumerate() {
        let (sum, _) = engine.analyze();
        println!(
            "--bench run {}/3: {} ms (warm={})",
            i + 1,
            sum.elapsed_ms,
            sum.warm_path
        );
        *elapsed = sum.elapsed_ms;
        all_warm &= sum.warm_path;
    }
    if let Some(inventory) = engine.last_inventory.as_ref() {
        println!(
            "[Tracked files] {} (directory aggregate timing only when unavailable)",
            inventory.file_candidate_coverage.cli_status()
        );
    }
    if !all_warm {
        eprintln!("--bench NOT COMPARABLE: one or more timed scans fell back from the warm path");
        std::process::exit(3);
    }
    times.sort_unstable();
    let median = times[1];
    let pass = median <= 1000;
    println!(
        "--bench WARM MEDIAN: {} ms | historical local target (<= 1000 ms): {}",
        median,
        if pass { "PASS" } else { "FAIL" }
    );
    if !pass {
        std::process::exit(2);
    }
}

fn run_completeness_inspect() {
    let st = StorageRootResolver::resolve().expect("StorageRootResolver failed");
    let cold_path = st.cold_completeness_path();
    let last_path = st.scan_completeness_path();
    let cold_txt = fs::read_to_string(&cold_path).ok();
    let last_txt = fs::read_to_string(&last_path).ok();

    if cold_txt.is_none() && last_txt.is_none() {
        eprintln!(
            "No persisted completeness reports at {} or {}. Run --analyze first.",
            cold_path.display(),
            last_path.display()
        );
        std::process::exit(1);
    }

    if let Some(ref txt) = cold_txt {
        println!("=== LAST COLD PROOF ({}) ===", cold_path.display());
        if let Some(report) = ScanCompletenessReport::format_persisted_cli_report(txt) {
            print!("{report}");
        }
        println!("{txt}");
    } else {
        println!(
            "=== LAST COLD PROOF: none at {} (run a cold --analyze to generate) ===",
            cold_path.display()
        );
    }

    if let Some(ref txt) = last_txt {
        println!("=== LAST SCAN / WARM STATE ({}) ===", last_path.display());
        if let Some(report) = ScanCompletenessReport::format_persisted_cli_report(txt) {
            print!("{report}");
        }
        println!("{txt}");
    }
}

fn run_selftest() {
    assert!(
        AiJudge::load_verified(EMBEDDED_MODEL_BYTES, true).is_ok(),
        "G5 model verify failed"
    );
    let st = StorageRootResolver::resolve().expect("StorageRootResolver failed");
    assert!(
        !StorageRootResolver::is_c_drive(&st.root),
        "StorageRoot must NEVER be C:"
    );
    let mut nr = ReferenceStore::open(
        st.refpack_path(),
        st.refpack_state_path(),
        st.netref_cache_path(),
    );
    assert!(
        nr.verify_and_install_pack(EMBEDDED_REFPACK_BYTES).is_ok(),
        "G7 refpack verify failed"
    );
    println!(
        "SELFTEST PASS: G5 model verified, G7 refpack verified, StorageRoot = {}",
        st.root.display()
    );
}

#[cfg(windows)]
fn attach_parent_console_if_cli() {
    extern "system" {
        fn AttachConsole(dwProcessId: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

// Bind the non-authorizing phase marker to the selected requested root and
// the already sampled acquisition-start scope. No extra mount/volume query.
fn selected_inventory_phase_root_matches(drive: &str, root: &Path) -> bool {
    let bytes = drive.as_bytes();
    bytes.len() == 1
        && bytes[0].is_ascii_alphabetic()
        && root == Path::new(&format!("{}:\\", char::from(bytes[0].to_ascii_uppercase())))
}

fn inventory_phase_source_bound(
    root_matches: bool,
    initial_scope: Option<&CacheScope>,
    acquisition_scope: Option<&CacheScope>,
) -> bool {
    root_matches && initial_scope.is_some() && initial_scope == acquisition_scope
}

impl Engine {
    fn analyze_desktop_selection(
        &mut self,
        drive_letter: &str,
        on_inventory_returned: &mut dyn FnMut(),
    ) -> (UiSummary, Vec<AnalyzedItem>) {
        let drv = drive_letter
            .trim()
            .trim_end_matches(&[':', '\\', '/'][..])
            .to_ascii_uppercase();
        if cfg!(windows) && drv.len() == 1 {
            let new_root = PathBuf::from(format!("{drv}:\\"));
            if self.target_root != new_root {
                self.target_root = new_root;
                self.cached_index = None;
                self.cached_index_scope = None;
            }
        }
        let initial_scope = CacheScope::for_root(&self.target_root);
        let root_matches =
            cfg!(windows) && selected_inventory_phase_root_matches(drive_letter, &self.target_root);
        let output = self.analyze_with_inventory_observer(|_, acquisition_scope| {
            if inventory_phase_source_bound(root_matches, initial_scope.as_ref(), acquisition_scope)
            {
                on_inventory_returned();
            }
        });
        self.last_gui_cleanup_scope = initial_scope
            .filter(|scope| CacheScope::for_root(&self.target_root).as_ref() == Some(scope));
        output
    }
}

// Lexical request admission only. This does not verify the selected volume
// or grant authority to write. Never substitute the storage root.
const ARCHIVE_TARGET_REQUIRED_AR: &str =
    "وجهة الأرشيف مش مؤكدة. اختار قرص غير C: من القائمة. العملية ما بدأتش، ومفيش حفظ على قرص بديل.";
const ARCHIVE_TARGET_UNSUPPORTED_AR: &str =
    "اختيار قرص للأرشيف متاح على ويندوز فقط. العملية ما بدأتش، ومفيش حفظ على قرص بديل.";

fn requested_archive_drive(request: &str, native_windows: bool) -> Result<char, String> {
    if !native_windows {
        return Err(ARCHIVE_TARGET_UNSUPPORTED_AR.into());
    }
    let [letter] = request.as_bytes() else {
        return Err(ARCHIVE_TARGET_REQUIRED_AR.into());
    };
    if !letter.is_ascii_alphabetic() || letter.eq_ignore_ascii_case(&b'C') {
        return Err(ARCHIVE_TARGET_REQUIRED_AR.into());
    }
    Ok(char::from(letter.to_ascii_uppercase()))
}

impl DesktopGuiBackend for Engine {
    #[cfg(windows)]
    fn observe_profile_advisory(
        &self,
        profile: &Path,
        cancel: &fadda_ui::batch_scan::ScanCancel,
    ) -> Result<fadda_ui::profile_advisory::AdvisoryReport, fadda_ui::profile_advisory::AdvisoryError>
    {
        recommend_read_only::observe_for_native(profile, cancel)
    }

    fn verify_explicit_duplicates(
        &self,
        paths: &[PathBuf],
    ) -> Result<fadda_ui::duplicate_review::DuplicateReview, String> {
        verify_duplicates::review(paths)
    }

    fn list_drives(&mut self) -> Vec<fadda_core::drives::NativeDriveInfo> {
        fadda_core::drives::enumerate_drives()
    }

    fn storage_root_display(&self) -> String {
        self.storage.root.to_string_lossy().into_owned()
    }

    fn has_quarantine_items(&self) -> bool {
        Engine::has_quarantine_items(self)
    }

    fn on_analyze(&mut self, drive_letter: &str) -> (UiSummary, Vec<AnalyzedItem>) {
        self.analyze_desktop_selection(drive_letter, &mut || {})
    }

    fn on_analyze_with_inventory_returned(
        &mut self,
        drive_letter: &str,
        returned: &mut dyn FnMut(),
    ) -> (UiSummary, Vec<AnalyzedItem>) {
        self.analyze_desktop_selection(drive_letter, returned)
    }

    fn on_delete_safe(&mut self, selection: &CleanupSelection) -> ActionResult {
        let drive = selection.drive.as_bytes();
        let expected_root = format!(r"{}:\", selection.drive.to_ascii_uppercase());
        let matches_drive = drive.len() == 1
            && drive[0].is_ascii_alphabetic()
            && self.target_root == Path::new(&expected_root);
        let current_scope = CacheScope::for_root(&self.target_root);
        let paths: HashSet<&Path> = selection.paths.iter().map(PathBuf::as_path).collect();
        if !matches_drive
            || current_scope.is_none()
            || current_scope != self.last_gui_cleanup_scope
            || paths.is_empty()
            || paths.len() != selection.paths.len()
            || paths.iter().any(|path| {
                *path == self.target_root.as_path() || !path.starts_with(&self.target_root)
            })
        {
            return ActionResult::Err("الاختيار لا يطابق القرص المفحوص — أعد الفحص".into());
        }
        let tokens: Vec<_> = self
            .last_tokens
            .iter()
            .filter(|token| paths.contains(token.path()))
            .cloned()
            .collect();
        let matched: HashSet<&Path> = tokens.iter().map(ProvenSafeToken::path).collect();
        if matched != paths || tokens.len() != matched.len() {
            return ActionResult::Err("تغيّرت العناصر الآمنة — أعد الفحص قبل الحجر".into());
        }

        let exec = SafeExecutor::new(self.storage.clone(), self.settings.critical_free_mb);
        let report = exec.execute_safe_quarantine_only(&tokens, &self.target_root);
        if report.deleted_items > 0 {
            ActionResult::Ok(format!(
                "تم نقل {} من {} عنصر مختار للحجر؛ لم يتم نقل {}",
                report.deleted_items,
                paths.len(),
                paths.len().saturating_sub(report.deleted_items),
            ))
        } else if let Some((_, reason)) = report.skipped_reasons.first() {
            ActionResult::Err(format!("لم يتم نقل أي عنصر للحجر: {reason}"))
        } else {
            ActionResult::Info("لم يتم نقل أي عنصر للحجر؛ أعد الفحص لتحديث الاختيارات".into())
        }
    }

    fn on_undo(&mut self) -> ActionResult {
        self.undo_outcome()
    }

    fn settings(&mut self) -> &mut FaddaSettings {
        &mut self.settings
    }

    fn discover_apps(&mut self, drive_filter: Option<&str>) -> Vec<fadda_mover::DetectedApp> {
        let mover = fadda_mover::AppMover::new(self.storage.clone());
        mover.discover_apps(drive_filter)
    }

    fn move_app(
        &mut self,
        source_path: &Path,
        app_name: &str,
        target_drive: &str,
    ) -> Result<fadda_mover::MoveOutcome, String> {
        let mover = fadda_mover::AppMover::new(self.storage.clone());
        mover.move_path_to_drive(source_path, app_name, target_drive, "FaddaApps")
    }

    fn restore_app(&mut self, app_id: &str) -> Result<fadda_mover::MoveOutcome, String> {
        let mover = fadda_mover::AppMover::new(self.storage.clone());
        mover.restore_moved_app(app_id)
    }

    fn undelete_quick_scan(
        &mut self,
        drive_letter: &str,
    ) -> Result<fadda_undelete::UndeleteScanReport, String> {
        fadda_undelete::scan_drive_quick(drive_letter, 500)
    }

    fn undelete_deep_scan(
        &mut self,
        drive_letter: &str,
    ) -> Result<fadda_undelete::UndeleteScanReport, String> {
        fadda_undelete::scan_drive_deep(drive_letter, 250_000, 300)
    }

    fn undelete_recover(
        &mut self,
        entry: &fadda_undelete::DeletedFileEntry,
        dest_dir: &Path,
    ) -> Result<fadda_undelete::RecoveryOutcome, String> {
        fadda_undelete::recover_entry_from_drive(entry, dest_dir)
    }

    fn last_drive_inventory(&self) -> Option<fadda_core::DriveInventoryReport> {
        self.last_inventory.clone()
    }

    fn tree_children(
        &self,
        parent_frn: u64,
        total_bytes: u64,
    ) -> fadda_core::TreeChildrenProjection {
        self.cached_index
            .as_ref()
            .map(|idx| idx.tree_children_projection(parent_frn, total_bytes))
            .unwrap_or_default()
    }

    fn quarantine_selected_paths(&mut self, paths: &[PathBuf], drive: &str) -> ActionResult {
        #[cfg(windows)]
        {
            let valid_drive = drive.len() == 1 && drive.as_bytes()[0].is_ascii_alphabetic();
            let expected_root = format!("{}:\\", drive.to_ascii_uppercase());
            if !valid_drive || self.target_root != Path::new(&expected_root) {
                return ActionResult::Err("الاختيار لا يطابق القرص المفحوص — أعد الفحص".into());
            }
            let scope = CacheScope::for_root(&self.target_root);
            if scope.is_none() || scope != self.last_gui_cleanup_scope {
                return ActionResult::Err("الاختيار لا يطابق القرص المفحوص — أعد الفحص".into());
            }
        }
        if !current_manual_review_selection(
            self.cached_index.as_ref(),
            self.last_inventory.as_ref(),
            paths,
            drive,
            &self.target_root,
        ) {
            return ActionResult::Err("العناصر مش موجودة في المراجعة الحالية — أعد الفحص".into());
        }
        let exec = SafeExecutor::new(self.storage.clone(), self.settings.critical_free_mb);
        let vol_root = if cfg!(windows) && drive.len() == 1 {
            PathBuf::from(format!("{drive}:\\"))
        } else {
            self.target_root.clone()
        };
        let batch = exec.quarantine_selected_paths(paths, &vol_root);
        smart_quarantine_receipt(paths.len(), &batch)
    }

    fn save_settings(&mut self) {
        let _ = self.settings.save_to(&self.storage.settings_path());
    }

    fn uninstall_app(&mut self, app: &fadda_mover::DetectedApp) -> Result<String, String> {
        fadda_mover::AppMover::new(self.storage.clone()).uninstall_app(app)
    }

    fn repair_app(&mut self, app: &fadda_mover::DetectedApp) -> Result<String, String> {
        fadda_mover::AppMover::new(self.storage.clone()).repair_app(app)
    }

    fn discover_personal_folders(&mut self) -> Vec<fadda_mover::PersonalFolderInfo> {
        fadda_mover::discover_personal_folders(&self.storage)
    }

    fn move_personal_folder(
        &mut self,
        folder: &fadda_mover::PersonalFolderInfo,
        target_drive: &str,
    ) -> Result<fadda_mover::MoveOutcome, String> {
        fadda_mover::move_personal_folder(&self.storage, folder, target_drive)
    }

    fn list_backups(&mut self) -> Vec<fadda_mover::BackupArchiveSummary> {
        fadda_mover::list_backups(&self.storage)
    }

    fn list_backups_observed(&mut self) -> fadda_mover::BackupListReport {
        fadda_mover::list_backups_observed(&self.storage)
    }

    fn create_personal_backup(
        &mut self,
        target_drive: &str,
    ) -> Result<fadda_mover::BackupOutcome, String> {
        let drv = requested_archive_drive(target_drive, cfg!(windows))?;
        let folders = fadda_mover::discover_personal_folders(&self.storage);
        let sources: Vec<(String, PathBuf)> = folders
            .into_iter()
            .filter(|f| matches!(f.id.as_str(), "documents" | "desktop" | "pictures"))
            .map(|f| (f.id, f.current_path))
            .collect();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let dest = PathBuf::from(format!(r"{drv}:\FaddaData\backups\backup_{now}.faddabak"));
        fadda_mover::create_backup_archive(&sources, &dest, &format!("نسخة شخصية ({now})"))
    }

    fn restore_backup(
        &mut self,
        archive_path: &Path,
        target_drive: &str,
    ) -> Result<fadda_mover::BackupOutcome, String> {
        self.restore_backup_reported(archive_path, target_drive)
            .map_err(fadda_mover::ArchiveRestoreError::into_message_ar)
    }

    fn restore_backup_reported(
        &mut self,
        archive_path: &Path,
        target_drive: &str,
    ) -> Result<fadda_mover::BackupOutcome, fadda_mover::ArchiveRestoreError> {
        self.restore_backup_with_write_prefix(archive_path, target_drive)
            .map_err(fadda_mover::ArchiveRestoreWriteFailure::into_error)
    }

    fn restore_backup_with_write_prefix(
        &mut self,
        archive_path: &Path,
        target_drive: &str,
    ) -> Result<fadda_mover::BackupOutcome, fadda_mover::ArchiveRestoreWriteFailure> {
        let drv = requested_archive_drive(target_drive, cfg!(windows))?;
        let dest_dir = PathBuf::from(format!(r"{drv}:\FaddaRestored"));
        fadda_mover::restore_backup_archive_with_write_prefix(archive_path, &dest_dir)
    }

    fn scan_offline_drive(&mut self, drive_letter: &str) -> Vec<fadda_mover::OfflineProfileEntry> {
        let drv = drive_letter
            .trim()
            .trim_end_matches(&[':', '\\', '/'][..])
            .to_ascii_uppercase();
        let root = if cfg!(windows) && drv.len() == 1 {
            PathBuf::from(format!(r"{drv}:\"))
        } else {
            self.target_root.clone()
        };
        fadda_mover::scan_offline_windows_drive(&drv, &root)
    }

    fn rescue_offline_profile(
        &mut self,
        entry: &fadda_mover::OfflineProfileEntry,
        target_drive: &str,
    ) -> Result<fadda_mover::RescueOutcome, String> {
        let dest = requested_rescue_destination(target_drive)?;
        fadda_mover::rescue_offline_entry(entry, &dest)
    }

    fn discover_product_keys(&mut self) -> Vec<fadda_mover::DiscoveredProductKey> {
        fadda_mover::discover_product_keys()
    }

    fn export_product_keys(
        &mut self,
        keys: &[fadda_mover::DiscoveredProductKey],
        target_drive: &str,
    ) -> Result<PathBuf, String> {
        let drv = target_drive
            .trim()
            .trim_end_matches(&[':', '\\', '/'][..])
            .to_ascii_uppercase();
        let dest = if cfg!(windows) && drv.len() == 1 && drv != "C" {
            PathBuf::from(format!(r"{drv}:\FaddaData\product_keys.txt"))
        } else {
            self.storage.root.join("product_keys.txt")
        };
        fadda_mover::export_product_keys_to_file(keys, &dest)
    }

    fn run_recovery_vault_snapshot(
        &mut self,
    ) -> Result<fadda_undelete::VaultSnapshotSummary, String> {
        let folders = fadda_mover::discover_personal_folders(&self.storage);
        let sources: Vec<(String, PathBuf)> = folders
            .into_iter()
            .filter(|f| matches!(f.id.as_str(), "documents" | "desktop" | "pictures"))
            .map(|f| (f.id, f.current_path))
            .collect();
        // Mirror up to 16 MB per file into <StorageRoot>\recovery_vault (strictly non-C:)
        fadda_undelete::snapshot_folders_to_vault(&self.storage, &sources, 16 * 1024 * 1024)
    }

    fn run_byte_backup(
        &mut self,
        source_drive: &str,
        target_drive: &str,
    ) -> Result<fadda_undelete::ByteBackupOutcome, String> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let drv = target_drive
            .trim()
            .trim_end_matches(&[':', '\\', '/'][..])
            .to_ascii_uppercase();
        let dest = if cfg!(windows) && drv.len() == 1 && drv != "C" {
            PathBuf::from(format!(
                r"{drv}:\FaddaData\disk_images\drive_{}_{now}.img",
                source_drive.to_ascii_uppercase()
            ))
        } else {
            self.storage.root.join(format!("drive_snapshot_{now}.img"))
        };
        // Bounded 512 MB raw sector snapshot (prevents filling user's destination drive)
        fadda_undelete::create_volume_byte_backup(source_drive, &dest, 512 * 1024 * 1024)
    }
}

#[cfg(not(windows))]
fn attach_parent_console_if_cli() {}

fn report_startup_error(message: &str) {
    eprintln!("{message}");
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" {
            fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, kind: u32) -> i32;
        }
        let text: Vec<u16> = message.encode_utf16().chain(Some(0)).collect();
        let title: Vec<u16> = "Fadda - startup error"
            .encode_utf16()
            .chain(Some(0))
            .collect();
        // Release builds have no console, so launch errors must also be visible.
        unsafe {
            MessageBoxW(0, text.as_ptr(), title.as_ptr(), 0x10);
        }
    }
}

// Keep the existing five-field stdout record stable for scripted readers.
fn format_quick_undelete_row(entry: &fadda_undelete::DeletedFileEntry) -> String {
    format!(
        "  {} | {} | {} bytes | {} | {}",
        entry.id,
        entry.recoverability.as_str(),
        entry.size_bytes,
        entry.name,
        entry.original_path.as_deref().unwrap_or("-")
    )
}

fn quick_undelete_name_notice(
    entries: &[fadda_undelete::DeletedFileEntry],
) -> Option<&'static str> {
    entries.iter().any(|entry| entry.original_path.is_none()).then_some(
        "NOTE: '-' in the original-path field means unverified or unavailable. Names on those rows are residual or generated labels, not confirmed originals.",
    )
}

// The receipt writer has no scan/reader dependency. Main selects the process
// exit status from this exact writer; tests inject only inert reports.
fn emit_quick_undelete_receipt(
    result: Result<fadda_undelete::UndeleteScanReport, String>,
    mut stdout: impl FnMut(&str),
    mut stderr: impl FnMut(&str),
) -> i32 {
    match result {
        Ok(rep) => {
            stdout(&format!(
                "UNDELETE QUICK ({}:): recoverable={} partial={} unrecoverable={} ({} ms)",
                rep.drive_letter,
                rep.recoverable_count,
                rep.partial_count,
                rep.unrecoverable_count,
                rep.elapsed_ms
            ));
            for f in &rep.files {
                stdout(&format_quick_undelete_row(f));
            }
            if let Some(note) = quick_undelete_name_notice(&rep.files) {
                stderr(note);
            }
            0
        }
        Err(err) => {
            stderr(&format!("ERR: {err}"));
            1
        }
    }
}

// This is a pure second-stage CLI consumer gate on the current report. The
// public recovery wrapper is not entered for known absent/unsupported data.
fn admitted_undelete_entry<'a>(
    entries: &'a [fadda_undelete::DeletedFileEntry],
    id: &str,
) -> Result<Option<&'a fadda_undelete::DeletedFileEntry>, &'static str> {
    let Some(entry) = entries.iter().find(|entry| entry.id == id) else {
        return Ok(None);
    };
    if entry.recoverability == fadda_undelete::Recoverability::Unrecoverable
        || matches!(&entry.payload, fadda_undelete::PayloadLocation::Missing)
    {
        return Err("Entry is not available for saving from this scan result; no copy was saved");
    }
    Ok(Some(entry))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 {
        attach_parent_console_if_cli();
    }

    if let Some(valid) = analyze_all_local_fast::requested(&args) {
        if !valid {
            eprintln!("{}", analyze_all_local_fast::USAGE);
            std::process::exit(2);
        }
        std::process::exit(analyze_all_local_fast::run());
    }

    if args.get(1).map(String::as_str) == Some("--recommend-read-only") {
        std::process::exit(recommend_read_only::run(&args[2..]));
    }

    if args.get(1).map(String::as_str) == Some("--verify-duplicates") {
        std::process::exit(verify_duplicates::run(&args[2..]));
    }

    if let Some(valid) = analyze_all_local::requested(&args) {
        if !valid {
            eprintln!("{}", analyze_all_local::USAGE);
            std::process::exit(2);
        }
        std::process::exit(analyze_all_local::run());
    }

    if args.iter().any(|a| a == "--selftest") {
        run_selftest();
        return;
    }
    if args.iter().any(|a| a == "--completeness") {
        run_completeness_inspect();
        return;
    }

    match args.get(1).map(|s| s.as_str()) {
        None => {
            let launch_existing = || match Engine::new_typed(if cfg!(windows) {
                PathBuf::from("C:\\")
            } else {
                PathBuf::from(".")
            }) {
                Ok(engine) => {
                    if let Err(e) = run_desktop_gui(Box::new(engine)) {
                        report_startup_error(&format!("Fadda native desktop launch error: {e}"));
                    }
                }
                Err(e) => report_startup_error(&format!("Fadda engine initialization error: {e}")),
            };
            #[cfg(windows)]
            no_g_home::route_native_home(args.len(), launch_existing);
            #[cfg(not(windows))]
            launch_existing();
            return;
        }
        Some("--egui") => {
            let default_root = if cfg!(windows) {
                PathBuf::from("C:\\")
            } else {
                PathBuf::from(".")
            };
            let engine = Engine::new(default_root).expect("Failed to initialize Fadda engine");
            if let Err(e) = run_desktop_gui(Box::new(engine)) {
                eprintln!("Fadda native GUI launch error: {e}");
            }
            return;
        }
        Some("--render-preview") => {
            let Some(out_dir) = args.get(2) else {
                eprintln!("Usage: fadda --render-preview <OUTPUT_DIR> [--demo]");
                std::process::exit(2);
            };
            let include_demo = args.iter().any(|a| a == "--demo");
            let default_root = if cfg!(windows) {
                PathBuf::from("C:\\")
            } else {
                PathBuf::from(".")
            };
            let engine = Engine::new(default_root).expect("Failed to initialize Fadda engine");
            match render_preview_pngs(Box::new(engine), Path::new(out_dir), include_demo) {
                Ok(paths) => {
                    for p in paths {
                        println!("RENDERED: {}", p.display());
                    }
                }
                Err(e) => {
                    eprintln!("Render preview error: {e}");
                    std::process::exit(1);
                }
            }
            return;
        }
        Some("--serve") => {
            let port: u16 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(17845);
            let storage = StorageRootResolver::resolve().expect("Failed to resolve Fadda storage");
            if let Err(e) = fadda_server::run_desktop_app(storage, Some(port)) {
                eprintln!("Fadda server error: {e}");
            }
            return;
        }
        Some("--drives") => {
            let drives = fadda_core::drives::enumerate_drives();
            if drives.is_empty() {
                eprintln!("No local drives were discovered");
                std::process::exit(1);
            }
            for d in drives {
                let capacity = if d.total_bytes == 0 {
                    "capacity unavailable".to_owned()
                } else {
                    format!(
                        "total={:.2} GB free={:.2} GB",
                        d.total_bytes as f64 / 1_073_741_824.0,
                        d.free_bytes as f64 / 1_073_741_824.0,
                    )
                };
                println!(
                    "{}: [{}] {} | {capacity}{}",
                    d.letter,
                    d.filesystem,
                    d.label,
                    if d.is_system_drive { " (SYSTEM)" } else { "" }
                );
            }
            return;
        }
        Some("--move") => {
            let Some(src) = args.get(2) else {
                eprintln!("Usage: fadda --move <SOURCE_FOLDER> <TARGET_DRIVE_LETTER>");
                return;
            };
            let Some(dst) = args.get(3) else {
                eprintln!("Usage: fadda --move <SOURCE_FOLDER> <TARGET_DRIVE_LETTER>");
                return;
            };
            let storage = StorageRootResolver::resolve().expect("Failed to resolve Fadda storage");
            let mover = fadda_mover::AppMover::new(storage);
            match mover.move_path_to_drive(Path::new(src), "", dst, "FaddaApps") {
                Ok(out) => println!(
                    "OK: {} -> {} ({})",
                    out.source_path, out.destination_path, out.message_ar
                ),
                Err(err) => eprintln!("ERR: {err}"),
            }
            return;
        }
        Some("--restore-app") => {
            let Some(id) = args.get(2) else {
                eprintln!("Usage: fadda --restore-app <APP_ID>");
                return;
            };
            let storage = StorageRootResolver::resolve().expect("Failed to resolve Fadda storage");
            let mover = fadda_mover::AppMover::new(storage);
            match mover.restore_moved_app(id) {
                Ok(out) => println!("OK: {}", out.message_ar),
                Err(err) => eprintln!("ERR: {err}"),
            }
            return;
        }
        Some("--undelete-quick") => {
            let drv = args.get(2).map(|s| s.as_str()).unwrap_or("C");
            let status = emit_quick_undelete_receipt(
                fadda_undelete::scan_drive_quick(drv, 200),
                |line| println!("{line}"),
                |line| eprintln!("{line}"),
            );
            if status != 0 {
                let _ = std::io::stderr().flush();
                std::process::exit(status);
            }
            return;
        }
        Some("--undelete-deep") => {
            let drv = args.get(2).map(|s| s.as_str()).unwrap_or("C");
            let max_clusters: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(250_000);
            match fadda_undelete::scan_drive_deep(drv, max_clusters, 200) {
                Ok(rep) => {
                    println!(
                        "UNDELETE DEEP ({}:): carved={} clusters_scanned={} ({} ms)",
                        rep.drive_letter,
                        rep.recoverable_count,
                        rep.records_or_clusters_scanned,
                        rep.elapsed_ms
                    );
                    for f in &rep.files {
                        println!(
                            "  {} | {} | {} bytes | {}",
                            f.id, f.extension, f.size_bytes, f.name
                        );
                    }
                }
                Err(err) => eprintln!("ERR: {err}"),
            }
            return;
        }
        Some("--undelete-recover") => {
            let (Some(drv), Some(entry_id), Some(dest)) = (args.get(2), args.get(3), args.get(4))
            else {
                eprintln!("Usage: fadda --undelete-recover <DRIVE> <ENTRY_ID> <DEST_DIR>");
                return;
            };
            if let Err(err) = fadda_undelete::validate_recovery_destination(drv, Path::new(dest)) {
                eprintln!("ERR: {err}");
                return;
            }
            let scan = if entry_id.starts_with("carve-") {
                fadda_undelete::scan_drive_deep(drv, 250_000, 500)
            } else {
                fadda_undelete::scan_drive_quick(drv, 500)
            };
            match scan {
                Ok(rep) => match admitted_undelete_entry(&rep.files, entry_id) {
                    Ok(Some(entry)) => {
                        match fadda_undelete::recover_entry_from_drive(entry, Path::new(dest)) {
                            Ok(out) => println!(
                                "OK: {} | {} bytes | sha256={}",
                                out.output_path.display(),
                                out.bytes_written,
                                out.sha256
                            ),
                            Err(err) => eprintln!("ERR: {err}"),
                        }
                    }
                    Ok(None) => eprintln!("ERR: Entry {entry_id} not found on drive {drv}:"),
                    Err(err) => eprintln!("ERR: {err}"),
                },
                Err(err) => eprintln!("ERR: {err}"),
            }
            return;
        }
        _ => {}
    }

    let default_root = if cfg!(windows) {
        PathBuf::from("C:\\")
    } else {
        PathBuf::from(".")
    };
    let target = args.get(2).map(PathBuf::from).unwrap_or(default_root);
    let mut engine = Engine::new(target).expect("Failed to initialize Fadda engine");

    match args.get(1).map(|s| s.as_str()) {
        Some("--bench") => run_bench(&mut engine),
        Some("--analyze") => {
            #[cfg(all(windows, feature = "ci-walk-profile"))]
            let walk_capture =
                begin_ci_walk_profile(&args, &engine.storage).unwrap_or_else(|error| {
                    eprintln!("{error}");
                    std::process::exit(3);
                });
            #[cfg(windows)]
            let (sum, _) = if std::env::var_os("FADDA_CAPTURE_ANALYZE_METRICS").as_deref()
                == Some(std::ffi::OsStr::new("1"))
            {
                // A single opt-in clock starts at this call, not at process/model startup.
                let started = Instant::now();
                let mut phase_clock = AnalyzePhaseClock::new(|| started.elapsed().as_nanos());
                let result =
                    engine.analyze_with_inventory_observer(|_, _| phase_clock.inventory_returned());
                let phase_times = phase_clock.terminal_returned();
                write_analyze_benchmark(&engine.storage, result.0.elapsed_ms, phase_times);
                result
            } else {
                engine.analyze()
            };
            #[cfg(not(windows))]
            let (sum, _) = engine.analyze();
            #[cfg(all(windows, feature = "ci-walk-profile"))]
            if let Some(capture) = walk_capture {
                let json = capture
                    .finish()
                    .and_then(|report| {
                        if let Some(receipt) = report.hits_receipt() {
                            Some(receipt)
                        } else {
                            report.to_json(&scoped_metadata_digest(&engine)?)
                        }
                    })
                    .unwrap_or_else(|| {
                        eprintln!("No complete scoped walk profile recorded");
                        std::process::exit(3);
                    });
                let path = engine.storage.root.join("walk_profile.json");
                if fadda_core::storage::write_guard::write_atomic_replace(&path, json.as_bytes())
                    .is_err()
                {
                    eprintln!("Could not write hosted walk profile");
                    std::process::exit(3);
                }
            }
            #[cfg(windows)]
            if std::env::var_os("FADDA_CAPTURE_USN_FIXTURE").as_deref()
                == Some(std::ffi::OsStr::new("1"))
                && std::env::var_os("GITHUB_ACTIONS").as_deref()
                    == Some(std::ffi::OsStr::new("true"))
            {
                write_usn_fixture_snapshot(&engine).unwrap_or_else(|error| {
                    eprintln!("USN fixture snapshot failed: {error}");
                    std::process::exit(3);
                });
            }
            println!("{}", sum.headline_ar());
            if let Some(inventory) = engine.last_inventory.as_ref() {
                println!(
                    "[Tracked files] {}",
                    inventory.file_candidate_coverage.cli_status()
                );
            }
            if let Some(ref rep) = engine.last_completeness {
                print!("{}", rep.format_cli_report());
                println!(
                    "[Completeness] persisted_record={} cold_proof={}",
                    engine.storage.scan_completeness_path().display(),
                    engine.storage.cold_completeness_path().display()
                );
            }
        }
        Some("--dry") => {
            let (sum, _) = engine.analyze();
            println!("DRY-RUN: {}", sum.headline_ar());
            if let Some(inventory) = engine.last_inventory.as_ref() {
                println!(
                    "[Tracked files] {}",
                    inventory.file_candidate_coverage.cli_status()
                );
            }
            if let Some(ref rep) = engine.last_completeness {
                print!("{}", rep.format_cli_report());
            }
            println!("{}", engine.delete_safe(true));
        }
        Some("--delete") => {
            let (sum, _) = engine.analyze();
            println!("{}", sum.headline_ar());
            println!("{}", engine.delete_safe(false));
        }
        Some("--legacy-win32") => {
            if let Err(e) = run_native_rtl_window(Box::new(engine)) {
                eprintln!("{e}");
            }
        }
        _ => {
            report_startup_error(
                "Unknown option. Start fadda.exe without arguments for the native desktop UI.",
            );
        }
    }
}

// Selection membership, independently of the UI. This gate does not grant
// quarantine authority: the original executor/guards still decide admissibility.
fn current_manual_review_selection(
    index: Option<&PersistentIndex>,
    inventory: Option<&fadda_core::DriveInventoryReport>,
    paths: &[PathBuf],
    drive: &str,
    root: &Path,
) -> bool {
    let (Some(index), Some(inventory)) = (index, inventory) else {
        return false;
    };
    if !inventory.drive_letter.eq_ignore_ascii_case(drive)
        || index.file_candidate_coverage() != inventory.file_candidate_coverage
        || paths.is_empty()
    {
        return false;
    }
    let mut unique = HashSet::new();
    paths.iter().all(|path| {
        path.as_path() != root
            && path.starts_with(root)
            && unique.insert(path.as_path())
            && index.contains_current_review_path(path)
            && (fadda_core::tree_path_offers_manual_quarantine(path)
                || inventory
                    .visible_smart_findings()
                    .any(|finding| finding.path == *path && finding.offers_manual_quarantine()))
    })
}

fn cleanup_dry_run_receipt_ar(
    estimated_bytes: u64,
    candidate_count: usize,
    skipped_count: usize,
) -> String {
    let estimated_mib = estimated_bytes as f64 / 1_048_576.0;
    format!(
        "تقدير فقط (لم يُمسح شيء): {candidate_count} مرشح وفق القواعد — حجم الملفات التقريبي {estimated_mib:.1} MiB (تم تخطي {skipped_count} عنصر)"
    )
}

fn smart_quarantine_receipt(requested: usize, report: &fadda_exec::DeleteReport) -> ActionResult {
    let moved = report.deleted_items;
    let Some(not_moved) = requested.checked_sub(moved) else {
        return ActionResult::Err("أعداد نتيجة الحجر غير متطابقة؛ أعد الفحص لتأكيد النتيجة".into());
    };
    // A path can disappear without an explicit skip reason. The selection is
    // the denominator, and the receipt intentionally does not expose raw errors.
    if moved == 0 {
        let text = format!("لم يتم نقل أي عنصر للحجر (0 من {requested}).");
        if report.skipped_reasons.is_empty() {
            ActionResult::Info(text)
        } else {
            ActionResult::Err(text)
        }
    } else if not_moved > 0 {
        ActionResult::Info(format!(
            "تم نقل {moved} من {requested} عنصر مختار للحجر؛ لم يتم نقل {not_moved}."
        ))
    } else {
        ActionResult::Ok(format!(
            "تم نقل كل العناصر المختارة للحجر ({moved} من {requested})."
        ))
    }
}

fn requested_rescue_destination(request: &str) -> Result<PathBuf, String> {
    if !request.trim().eq_ignore_ascii_case("G") {
        return Err("حدد القرص G: لحفظ ملفات الإنقاذ؛ مفيش حفظ على قرص بديل".into());
    }
    Ok(PathBuf::from(fadda_mover::RESCUE_DESTINATION_ROOT))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_cleanup_callback_refusal_is_static_guidance() {
        assert_eq!(
            legacy_cleanup_callback_refusal_ar(),
            "التنظيف من الواجهة القديمة متوقف. افتح الواجهة الحديثة لفضّي وراجع العناصر المختارة قبل الحجر. لم ينفّذ هذا الطلب أي نقل أو حذف."
        );
    }

    #[test]
    fn cleanup_dry_run_copy_reports_estimate_not_a_safety_guarantee() {
        for (bytes, candidates, skipped, expected) in [
            (
                0,
                0,
                0,
                "تقدير فقط (لم يُمسح شيء): 0 مرشح وفق القواعد — حجم الملفات التقريبي 0.0 MiB (تم تخطي 0 عنصر)",
            ),
            (
                1_572_864,
                9,
                2,
                "تقدير فقط (لم يُمسح شيء): 9 مرشح وفق القواعد — حجم الملفات التقريبي 1.5 MiB (تم تخطي 2 عنصر)",
            ),
            (
                8_589_934_592,
                12_345,
                9,
                "تقدير فقط (لم يُمسح شيء): 12345 مرشح وفق القواعد — حجم الملفات التقريبي 8192.0 MiB (تم تخطي 9 عنصر)",
            ),
        ] {
            let actual = cleanup_dry_run_receipt_ar(bytes, candidates, skipped);
            assert_eq!(actual, expected);
            assert!(!actual.contains("آمن"));
            assert!(!actual.contains("مساحة متحررة"));
        }
    }

    #[test]
    fn archive_target_request_refuses_invalid_or_c_without_default() {
        for request in [
            "",
            " ",
            "C",
            "c",
            "C:",
            "c:\\",
            "G:",
            "G:\\",
            "G/",
            " G",
            "G ",
            "\tG",
            "G\n",
            "GG",
            "G:\\folder",
            "relative",
            "1",
            "?",
            "É",
            "٣",
            "Ｇ",
            "\0",
            "G\0",
            "\\\\server\\share",
            "\\\\?\\G:\\",
            "\u{00a0}",
        ] {
            assert_eq!(
                requested_archive_drive(request, true).unwrap_err(),
                ARCHIVE_TARGET_REQUIRED_AR,
                "{request:?}"
            );
        }
    }

    #[test]
    fn archive_target_request_preserves_only_explicit_non_c_letter() {
        for letter in b'A'..=b'Z' {
            for byte in [letter, letter.to_ascii_lowercase()] {
                let request = char::from(byte).to_string();
                let actual = requested_archive_drive(&request, true);
                if letter == b'C' {
                    assert_eq!(actual.unwrap_err(), ARCHIVE_TARGET_REQUIRED_AR);
                } else {
                    assert_eq!(actual.unwrap(), char::from(letter));
                }
                assert_eq!(
                    requested_archive_drive(&request, false).unwrap_err(),
                    ARCHIVE_TARGET_UNSUPPORTED_AR
                );
            }
        }
        assert_eq!(
            requested_archive_drive("", false).unwrap_err(),
            ARCHIVE_TARGET_UNSUPPORTED_AR
        );
    }

    #[test]
    fn archive_target_refusal_is_an_uncounted_restore_error() {
        // The same conversion used by the native backend, without calling any
        // Engine, storage resolver, archive operation, or path API.
        fn inert_restore_gate(
            request: &str,
            windows: bool,
        ) -> Result<char, fadda_mover::ArchiveRestoreWriteFailure> {
            let drive = requested_archive_drive(request, windows)?;
            Ok(drive)
        }

        for (request, windows, expected) in [
            ("C", true, ARCHIVE_TARGET_REQUIRED_AR),
            ("", true, ARCHIVE_TARGET_REQUIRED_AR),
            ("G:", true, ARCHIVE_TARGET_REQUIRED_AR),
            ("G", false, ARCHIVE_TARGET_UNSUPPORTED_AR),
        ] {
            let failure = inert_restore_gate(request, windows).unwrap_err();
            let (error, prefix, evidence) = failure.into_native_parts();
            assert!(matches!(
                error,
                fadda_mover::ArchiveRestoreError::Other(ref message) if message == expected
            ));
            assert!(prefix.is_none());
            assert!(evidence.is_none());
        }
        assert_eq!(inert_restore_gate("H", true).unwrap(), 'H');
    }

    #[test]
    fn unknown_candidate_projection_refuses_stale_manual_file_selection() {
        use fadda_core::{
            DirAggregate, DriveInventoryReport, FileCandidateCoverage, IndexedFileEntry,
            SmartFileCategory,
        };
        let root = PathBuf::from("fabricated");
        let folder = root.join("folder");
        let prior = root.join("prior.log");
        let mut index = PersistentIndex::new(1, 2, 3);
        index.nodes.insert(
            10,
            DirAggregate {
                frn: 10,
                parent_frn: 5,
                name: "folder".into(),
                full_path: folder.clone(),
                own_bytes: 100,
                own_files: 1,
                subtree_bytes: 100,
                subtree_files: 1,
                newest_mtime_secs: 1,
                oldest_mtime_secs: 1,
                ext_hist: [0; 16],
                has_cache_tag: false,
                has_executables: false,
                dirty: false,
                cached_ai: None,
            },
        );
        index.indexed_files.push(IndexedFileEntry {
            path: prior.clone(),
            name: "prior.log".into(),
            size_bytes: 1024 * 1024,
            mtime_secs: 1,
            parent_frn: 5,
            category: SmartFileCategory::LogOrDump,
        });
        let inv = DriveInventoryReport {
            drive_letter: "G".into(),
            file_candidate_coverage: FileCandidateCoverage::RequiresFullAnalysis,
            ..Default::default()
        };
        assert!(current_manual_review_selection(
            Some(&index),
            Some(&inv),
            std::slice::from_ref(&folder),
            "G",
            &root
        ));
        assert!(!current_manual_review_selection(
            Some(&index),
            Some(&inv),
            std::slice::from_ref(&prior),
            "G",
            &root
        ));
        assert!(!current_manual_review_selection(
            Some(&index),
            Some(&inv),
            &[folder.clone(), prior.clone()],
            "G",
            &root
        ));
        assert!(!current_manual_review_selection(
            Some(&index),
            Some(&inv),
            std::slice::from_ref(&folder),
            "H",
            &root
        ));
        assert!(!current_manual_review_selection(
            Some(&index),
            None,
            std::slice::from_ref(&folder),
            "G",
            &root
        ));
        assert!(!current_manual_review_selection(
            Some(&index),
            Some(&inv),
            &[folder.clone(), folder.clone()],
            "G",
            &root
        ));
        let missing = root.join("missing.log");
        assert!(!current_manual_review_selection(
            Some(&index),
            Some(&inv),
            std::slice::from_ref(&missing),
            "G",
            &root
        ));
        assert!(!current_manual_review_selection(
            Some(&index),
            Some(&inv),
            std::slice::from_ref(&folder),
            "G",
            Path::new("different")
        ));
        let wrong_projection = DriveInventoryReport {
            file_candidate_coverage: FileCandidateCoverage::RecordedBounded { retained: 0 },
            ..inv.clone()
        };
        assert!(!current_manual_review_selection(
            Some(&index),
            Some(&wrong_projection),
            std::slice::from_ref(&folder),
            "G",
            &root
        ));
        #[cfg(windows)]
        {
            use fadda_core::SmartFinding;
            let hidden = root.join("windows-fixture");
            let mut hidden_node = index.nodes[&10].clone();
            hidden_node.frn = 11;
            hidden_node.name = "windows-fixture".into();
            hidden_node.full_path = hidden.clone();
            index.nodes.insert(11, hidden_node);
            assert!(!current_manual_review_selection(
                Some(&index),
                Some(&inv),
                std::slice::from_ref(&hidden),
                "G",
                &root
            ));
            let mut smart_inv = inv.clone();
            smart_inv.smart_findings.push(SmartFinding {
                id: "fixture-observation".into(),
                path: hidden.clone(),
                name: "windows-fixture".into(),
                size_bytes: 100,
                file_count: 1,
                age_days: 0,
                category: SmartFileCategory::ObservationOnly,
                reason_ar: "مراجعة".into(),
                is_dir: true,
                review_origin: fadda_core::SmartReviewOrigin::Unavailable,
                selected: false,
            });
            assert!(!current_manual_review_selection(
                Some(&index),
                Some(&smart_inv),
                std::slice::from_ref(&hidden),
                "G",
                &root
            ));
            // Existing separately offered directory review is still eligible
            // for the original executor's guards, not permission to move.
            smart_inv.smart_findings[0].category = SmartFileCategory::SystemReview;
            assert!(current_manual_review_selection(
                Some(&index),
                Some(&smart_inv),
                std::slice::from_ref(&hidden),
                "G",
                &root
            ));
        }
        assert_eq!(
            inv.file_candidate_coverage.cli_status(),
            "file_candidates=REQUIRES_FULL_ANALYSIS retained=unavailable"
        );
        assert_eq!(
            FileCandidateCoverage::RecordedBounded { retained: 0 }.cli_status(),
            "file_candidates=RECORDED_BOUNDED retained=0"
        );
    }

    use fadda_core::NtfsMetadataBreakdown;

    mod fat_name_consumer_fixture {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../fadda-undelete/tests/fixtures/name_consumer_fixture.rs"
        ));
    }

    #[test]
    fn quick_cli_residual_names_keep_five_fields_and_separate_notice() {
        use fadda_undelete::Recoverability;
        let [fat, exfat] = fat_name_consumer_fixture::residual_name_reports();
        for (report, expected) in [
            (
                fat,
                [
                    "  fat32-0-3 | recoverable | 12 bytes | _HOTO.jpg | -",
                    "  fat32-1-4 | unrecoverable | 12 bytes | fat32-entry-1 | -",
                ],
            ),
            (
                exfat,
                [
                    "  exfat-0-3 | recoverable | 12 bytes | تقرير.txt | -",
                    "  exfat-3-4 | unrecoverable | 12 bytes | exfat-entry-3 | -",
                ],
            ),
        ] {
            assert_eq!(report.files.len(), 2);
            assert_eq!(report.files[0].recoverability, Recoverability::Recoverable);
            assert_eq!(
                report.files[1].recoverability,
                Recoverability::Unrecoverable
            );
            for (entry, expected) in report.files.iter().zip(expected) {
                let line = format_quick_undelete_row(entry);
                assert_eq!(line, expected);
                assert_eq!(line.split(" | ").count(), 5);
                assert!(entry.original_path.is_none());
            }
            let note = quick_undelete_name_notice(&report.files).unwrap();
            assert!(note.starts_with("NOTE:"));
            assert!(note.contains("unverified") && note.contains("not confirmed originals"));
            // The original ordinary NTFS row contract is byte-for-byte unchanged.
            let mut ordinary = report.files[0].clone();
            ordinary.id = "mft-X-42".into();
            ordinary.name = "synthetic.txt".into();
            ordinary.original_path = Some(r"X:\Synthetic\synthetic.txt".into());
            assert_eq!(
                format_quick_undelete_row(&ordinary),
                r"  mft-X-42 | recoverable | 12 bytes | synthetic.txt | X:\Synthetic\synthetic.txt"
            );
            assert!(quick_undelete_name_notice(&[ordinary]).is_none());
        }
        assert!(quick_undelete_name_notice(&[]).is_none());
    }

    #[test]
    fn quick_cli_failure_receipt_has_nonzero_status_and_no_stdout() {
        for detail in [
            "الكلاستر الأول من الدليل الجذري غير موجود بالكامل في الجزء المقروء؛ لم يُفحص الدليل.",
            "تعذّر حساب نطاق الكلاستر الأول من الدليل الجذري؛ لم يُفحص الدليل.",
            "تعذّرت قراءة بيانات نظام الملفات",
        ] {
            let mut out = Vec::new();
            let mut err = Vec::new();
            let status = emit_quick_undelete_receipt(
                Err(detail.into()),
                |line| out.push(line.to_owned()),
                |line| err.push(line.to_owned()),
            );
            assert!(out.is_empty());
            assert_eq!(err, [format!("ERR: {detail}")]);
            assert_eq!(status, 1);
        }
    }

    #[test]
    fn quick_cli_success_receipt_keeps_exact_header_rows_and_provenance() {
        for mut report in fat_name_consumer_fixture::residual_name_reports() {
            report.elapsed_ms = 7;
            let expected = if report.drive_letter == "E" {
                [
                    "  fat32-0-3 | recoverable | 12 bytes | _HOTO.jpg | -",
                    "  fat32-1-4 | unrecoverable | 12 bytes | fat32-entry-1 | -",
                ]
            } else {
                [
                    "  exfat-0-3 | recoverable | 12 bytes | تقرير.txt | -",
                    "  exfat-3-4 | unrecoverable | 12 bytes | exfat-entry-3 | -",
                ]
            };
            let header = format!(
                "UNDELETE QUICK ({}:): recoverable=1 partial=0 unrecoverable=1 (7 ms)",
                report.drive_letter
            );
            let mut out = Vec::new();
            let mut err = Vec::new();
            let status = emit_quick_undelete_receipt(
                Ok(report.clone()),
                |line| out.push(line.to_owned()),
                |line| err.push(line.to_owned()),
            );
            assert_eq!(status, 0);
            assert_eq!(out, [header, expected[0].into(), expected[1].into()]);
            assert_eq!(err, ["NOTE: '-' in the original-path field means unverified or unavailable. Names on those rows are residual or generated labels, not confirmed originals."]);

            // Ordinary path-bearing row and empty result keep stderr empty.
            let mut ordinary = report.files[0].clone();
            ordinary.id = "mft-X-42".into();
            ordinary.name = "synthetic.txt".into();
            ordinary.original_path = Some(r"X:\Synthetic\synthetic.txt".into());
            report.drive_letter = "X".into();
            report.files = vec![ordinary];
            report.recoverable_count = 1;
            report.unrecoverable_count = 0;
            out.clear();
            err.clear();
            assert_eq!(
                emit_quick_undelete_receipt(
                    Ok(report.clone()),
                    |line| out.push(line.to_owned()),
                    |line| err.push(line.to_owned()),
                ),
                0
            );
            assert_eq!(
                out,
                [
                    "UNDELETE QUICK (X:): recoverable=1 partial=0 unrecoverable=0 (7 ms)",
                    r"  mft-X-42 | recoverable | 12 bytes | synthetic.txt | X:\Synthetic\synthetic.txt",
                ]
            );
            assert!(err.is_empty());

            report.files.clear();
            report.recoverable_count = 0;
            out.clear();
            assert_eq!(
                emit_quick_undelete_receipt(
                    Ok(report),
                    |line| out.push(line.to_owned()),
                    |line| err.push(line.to_owned()),
                ),
                0
            );
            assert_eq!(
                out,
                ["UNDELETE QUICK (X:): recoverable=0 partial=0 unrecoverable=0 (7 ms)"]
            );
            assert!(err.is_empty());
        }
    }

    #[test]
    fn cli_reviewed_lookup_refuses_unavailable_data_before_wrapper() {
        use fadda_undelete::{PayloadLocation, Recoverability};
        for report in fat_name_consumer_fixture::residual_name_reports() {
            let positive = &report.files[0];
            let metadata = &report.files[1];
            assert!(metadata.original_path.is_none());
            assert_eq!(metadata.payload, PayloadLocation::Missing);
            // The former ID-only predicate would locate this unavailable row.
            let former_lookup = report.files.iter().find(|entry| entry.id == metadata.id);
            assert_eq!(
                former_lookup.map(|entry| entry.id.as_str()),
                Some(metadata.id.as_str())
            );
            assert!(admitted_undelete_entry(&report.files, &metadata.id).is_err());
            let admitted = admitted_undelete_entry(&report.files, &positive.id)
                .unwrap()
                .unwrap();
            assert!(std::ptr::eq(admitted, positive));
            assert!(
                admitted_undelete_entry(&report.files, "synthetic-unknown-id")
                    .unwrap()
                    .is_none()
            );

            // Independent guards: deny Missing even with favorable classification,
            // and deny Unrecoverable even when a synthetic payload happens to be present.
            let mut absent = positive.clone();
            absent.payload = PayloadLocation::Missing;
            assert!(admitted_undelete_entry(std::slice::from_ref(&absent), &absent.id).is_err());
            let mut refused = positive.clone();
            refused.recoverability = Recoverability::Unrecoverable;
            assert!(admitted_undelete_entry(std::slice::from_ref(&refused), &refused.id).is_err());
            // Existing uncertain rows with a payload retain the prior CLI eligibility.
            let mut uncertain = positive.clone();
            uncertain.recoverability = Recoverability::PartiallyOverwritten;
            assert!(
                admitted_undelete_entry(std::slice::from_ref(&uncertain), &uncertain.id)
                    .unwrap()
                    .is_some()
            );
        }
        // No scan command, raw reader or recovery wrapper called in this test.
    }

    #[test]
    fn engine_startup_preserves_error_stage_and_exact_existing_message() {
        use std::io::{Error, ErrorKind};

        const DETAIL: &str = "G: write policy denied path";
        let workspace_failure = initialize_engine(
            || Err::<u8, _>(Error::new(ErrorKind::PermissionDenied, DETAIL)),
            |_| -> Result<(), String> { panic!("bootstrap must not run after workspace denial") },
        )
        .unwrap_err();
        assert!(matches!(
            &workspace_failure,
            EngineStartupError::GuardedWorkspaceUnavailable(error)
                if error.kind() == ErrorKind::PermissionDenied
        ));

        let init_failure = initialize_engine(
            || Ok(9_u8),
            |workspace| {
                assert_eq!(workspace, 9);
                Err::<(), _>(DETAIL.into())
            },
        )
        .unwrap_err();
        assert!(matches!(
            &init_failure,
            EngineStartupError::Initialization(detail) if detail == DETAIL
        ));

        for error in [workspace_failure, init_failure] {
            assert_eq!(error.to_string(), DETAIL);
            assert_eq!(
                format!("Fadda engine initialization error: {error}"),
                "Fadda engine initialization error: G: write policy denied path"
            );
        }
    }

    #[test]
    fn engine_startup_passes_the_resolved_workspace_to_bootstrap_once() {
        let workspace = String::from("synthetic token, not a path");
        let resolved_token = workspace.as_ptr();
        let output = initialize_engine(|| Ok(workspace), Ok).unwrap();
        assert_eq!(output.as_ptr(), resolved_token);
        assert_eq!(output, "synthetic token, not a path");
    }

    #[test]
    fn smart_quarantine_receipt_counts_every_selection_without_exposing_reasons() {
        let mut report = fadda_exec::DeleteReport {
            dry_run: false,
            deleted_items: 0,
            skipped_items: 0,
            estimated_bytes: 0,
            volume_free_before: None,
            volume_free_after: None,
            bypassed_quarantine_low_disk: false,
            skipped_reasons: Vec::new(),
        };
        let no_progress = "لم يتم نقل أي عنصر للحجر (0 من 2).";
        assert_eq!(
            smart_quarantine_receipt(2, &report),
            ActionResult::Info(no_progress.into())
        );
        report.skipped_items = 1;
        report.skipped_reasons.push((
            PathBuf::from(r"G:\Private\fixture.txt"),
            "synthetic I/O error, not a protection diagnosis".into(),
        ));
        assert_eq!(
            smart_quarantine_receipt(2, &report),
            ActionResult::Err(no_progress.into())
        );

        let partial = "تم نقل 1 من 2 عنصر مختار للحجر؛ لم يتم نقل 1.";
        report.deleted_items = 1;
        assert_eq!(
            smart_quarantine_receipt(2, &report),
            ActionResult::Info(partial.into())
        );

        // The missing item did not appear in the executor's skip counters.
        report.skipped_items = 0;
        report.skipped_reasons.clear();
        assert_eq!(
            smart_quarantine_receipt(2, &report),
            ActionResult::Info(partial.into())
        );
        report.deleted_items = 2;
        assert_eq!(
            smart_quarantine_receipt(2, &report),
            ActionResult::Ok("تم نقل كل العناصر المختارة للحجر (2 من 2).".into())
        );
    }

    #[test]
    fn analyze_phase_clock_serializes_ordered_samples_without_changing_legacy_fields() {
        let mut samples = [19, 67].into_iter();
        let mut clock = AnalyzePhaseClock::new(|| samples.next().unwrap());
        clock.inventory_returned();
        let times = clock.terminal_returned();
        assert_eq!(samples.next(), None);
        assert_eq!(
            format_analyze_benchmark(2, Some(401), Some(702), times),
            concat!(
                "{\"analyze_elapsed_ms\":2,\"peak_working_set_bytes\":401,",
                "\"peak_private_commit_bytes\":702,\"inventory_return_ns\":19,",
                "\"terminal_return_ns\":67}\n",
            ),
        );
    }

    #[test]
    fn analyze_phase_clock_rejects_missing_or_reversed_samples_but_allows_equal_samples() {
        assert_eq!(AnalyzePhaseClock::new(|| 12).terminal_returned(), None);

        let mut samples = [12, 11].into_iter();
        let mut clock = AnalyzePhaseClock::new(|| samples.next().unwrap());
        clock.inventory_returned();
        let reversed = clock.terminal_returned();
        assert_eq!(reversed, None);
        assert_eq!(
            format_analyze_benchmark(0, None, None, reversed),
            concat!(
                "{\"analyze_elapsed_ms\":0,\"peak_working_set_bytes\":null,",
                "\"peak_private_commit_bytes\":null,\"inventory_return_ns\":null,",
                "\"terminal_return_ns\":null}\n",
            ),
        );

        let mut equal = AnalyzePhaseClock::new(|| 0);
        equal.inventory_returned();
        assert_eq!(
            equal.terminal_returned(),
            Some(AnalyzePhaseTimes {
                inventory_return_ns: 0,
                terminal_return_ns: 0,
            })
        );
    }

    #[test]
    fn selected_inventory_phase_binding_and_acquisition_boundary_are_pure() {
        use std::cell::Cell;
        let root = Path::new(r"G:\");
        assert!(selected_inventory_phase_root_matches("G", root));
        assert!(selected_inventory_phase_root_matches("g", root));
        for (drive, wrong_root) in [
            ("H", root),
            ("G:", root),
            (" G ", root),
            ("", root),
            ("GG", root),
            ("1", root),
            ("G", Path::new(r"H:\")),
            ("G", Path::new("synthetic-relative")),
        ] {
            assert!(!selected_inventory_phase_root_matches(drive, wrong_root));
        }
        let start = CacheScope::new(b'G', "synthetic-volume");
        let other = CacheScope::new(b'G', "other-synthetic-volume");
        assert!(inventory_phase_source_bound(
            true,
            Some(&start),
            Some(&start)
        ));
        assert!(!inventory_phase_source_bound(
            false,
            Some(&start),
            Some(&start)
        ));
        assert!(!inventory_phase_source_bound(true, None, None));
        assert!(!inventory_phase_source_bound(true, Some(&start), None));
        assert!(!inventory_phase_source_bound(true, None, Some(&start)));
        assert!(!inventory_phase_source_bound(
            true,
            Some(&start),
            Some(&other)
        ));

        // Synchronous synthetic acquire/observer. No real index acquisition,
        // drive query, backend, worker or timing measurement.
        let phase = Cell::new(0);
        let (_index, returned) = inventory_order::InventoryReturned::acquire(
            || {
                assert_eq!(phase.get(), 0);
                phase.set(1);
                PersistentIndex::new(1, 0, 0)
            },
            |_| {
                assert_eq!(phase.get(), 1);
                phase.set(2);
            },
        );
        let suggestion = returned.infer(|| {
            assert_eq!(phase.get(), 2);
            phase.set(3);
            AiSuggestion {
                probs: [0.0; 10],
                top_class: fadda_core::FolderClass::Cache,
                top_confidence: 0.0,
                junk_confidence: 0.0,
                veto_confidence: 0.0,
                abstained: true,
                explanation_ar: String::new(),
                explanation_en: String::new(),
            }
        });
        assert!(suggestion.abstained);
        assert_eq!(phase.get(), 3);
        println!("INVENTORY_PHASE_SOURCE requested_root_bound=true missing_changed_scope_withheld=true acquisition_return_before_inference=true no_extra_query_no_worker=true");
    }

    #[test]
    fn pre_inference_boundary_reports_fake_inventory_before_matcher_returns() {
        use fadda_core::DirAggregate;
        use std::{
            sync::mpsc::{self, TryRecvError},
            time::Duration,
        };

        #[derive(Debug, PartialEq, Eq)]
        enum Stage {
            Inventory(ScanMode, u32, u64),
            MatcherEntered,
            MatcherFinished,
        }

        let deadline = Duration::from_secs(5); // Deadlock guard, not a speed assertion.
        let (stage_tx, stage_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let fake_worker = std::thread::spawn(move || {
            let (index, inventory_returned) = inventory_order::InventoryReturned::acquire(
                || {
                    let mut index = PersistentIndex::new(1, 0, 0);
                    index.nodes.insert(
                        42,
                        DirAggregate {
                            frn: 42,
                            parent_frn: 0,
                            name: "Synthetic".into(),
                            full_path: PathBuf::from("Synthetic"),
                            own_bytes: 43_008,
                            own_files: 5,
                            subtree_bytes: 43_008,
                            subtree_files: 5,
                            newest_mtime_secs: 0,
                            oldest_mtime_secs: 0,
                            ext_hist: [0; 16],
                            has_cache_tag: false,
                            has_executables: false,
                            dirty: true,
                            cached_ai: None,
                        },
                    );
                    index
                },
                |index| {
                    let dir = &index.nodes[&42];
                    stage_tx
                        .send(Stage::Inventory(
                            index.base_scan_mode,
                            dir.own_files,
                            dir.own_bytes,
                        ))
                        .unwrap();
                },
            );
            let dir = &index.nodes[&42];
            let suggestion = inventory_returned.infer(|| {
                stage_tx.send(Stage::MatcherEntered).unwrap();
                release_rx
                    .recv_timeout(deadline)
                    .expect("release fake matcher");
                CachedAiVerdict {
                    flags: CachedAiVerdict::FLAG_ABSTAINED,
                    ..Default::default()
                }
                .to_suggestion(dir)
            });
            assert!(suggestion.abstained);
            stage_tx.send(Stage::MatcherFinished).unwrap();
        });

        assert_eq!(
            stage_rx.recv_timeout(deadline).unwrap(),
            Stage::Inventory(ScanMode::WalkFallback, 5, 43_008)
        );
        assert_eq!(
            stage_rx.recv_timeout(deadline).unwrap(),
            Stage::MatcherEntered
        );
        assert_eq!(stage_rx.try_recv(), Err(TryRecvError::Empty));
        release_tx.send(()).unwrap();
        assert_eq!(
            stage_rx.recv_timeout(deadline).unwrap(),
            Stage::MatcherFinished
        );
        fake_worker.join().unwrap();
    }

    #[test]
    fn rescue_destination_cannot_fall_back_to_another_path() {
        for invalid in ["", "C", "D", "H", "G:", r"G:\SomewhereElse"] {
            assert!(
                requested_rescue_destination(invalid).is_err(),
                "{invalid:?}"
            );
        }
        assert_eq!(
            requested_rescue_destination(" g ").unwrap(),
            Path::new(r"G:\FaddaRescue")
        );
    }

    #[test]
    fn only_explicit_full_drive_roots_are_cacheable() {
        assert_eq!(CacheScope::drive_letter(Path::new(r"c:\")), Some(b'C'));
        assert_eq!(CacheScope::drive_letter(Path::new("G:/")), Some(b'G'));
        for target in ["C:", r"C:\Users", r"\\server\share", ".", r"D:\Mount\"] {
            assert_eq!(CacheScope::drive_letter(Path::new(target)), None);
        }
    }

    #[test]
    fn cache_files_are_separated_by_mount_root_and_volume_guid() {
        let storage = StorageRoot {
            root: PathBuf::from("fadda-data"),
        };
        let first = CacheScope::new(b'C', "volume-A");
        let alternate_letter = CacheScope::new(b'G', "volume-A");
        let replacement_media = CacheScope::new(b'C', "volume-B");
        assert_eq!(first, CacheScope::new(b'C', "VOLUME-a"));
        for other in [alternate_letter, replacement_media] {
            assert_ne!(first.index_path(&storage), other.index_path(&storage));
            assert_ne!(
                first.cold_proof_path(&storage),
                other.cold_proof_path(&storage)
            );
        }
        assert_ne!(first.index_path(&storage), storage.index_path());
        assert_ne!(
            first.cold_proof_path(&storage),
            storage.cold_completeness_path()
        );
    }

    #[test]
    fn json_escape_quotes_and_escapes_windows_paths() {
        let raw = r#"C:\Users\bodyz\AppData\Roaming\My "App"\Cache"#;
        let esc = json_escape(raw);
        assert_eq!(
            esc,
            r#"C:\\Users\\bodyz\\AppData\\Roaming\\My \"App\"\\Cache"#
        );
        let line = format!(
            "{{\"path\":\"{}\",\"bytes\":{},\"junk_conf\":{:.4}}}",
            esc, 1234u64, 0.9850f32
        );
        assert!(line.starts_with("{\"path\":\"C:\\\\Users"));
        assert!(line.ends_with(",\"bytes\":1234,\"junk_conf\":0.9850}"));
    }

    #[test]
    fn shadow_report_atomic_write_never_appends_cross_run_duplicates() {
        let dir = std::env::temp_dir().join("fadda_shadow_dedup_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let report = dir.join("shadow_report.jsonl");
        let lines = vec![
            format!(
                "{{\"path\":\"{}\",\"bytes\":100,\"junk_conf\":0.9900}}",
                json_escape(r"C:\A\Cache")
            ),
            format!(
                "{{\"path\":\"{}\",\"bytes\":200,\"junk_conf\":0.9850}}",
                json_escape(r"C:\B\Cache")
            ),
        ];
        write_shadow_report_atomic(&report, &lines);
        write_shadow_report_atomic(&report, &lines);
        let content = fs::read_to_string(&report).unwrap();
        assert_eq!(
            content.lines().count(),
            2,
            "Repeated runs must overwrite atomically, never duplicate lines"
        );
        for line in content.lines() {
            assert!(line.starts_with("{\"path\":\""));
            assert!(line.ends_with('}'));
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn small_dir_prefilter_matches_real_single_backslash_windows_paths() {
        // Regression test for v1.5 Defect 3 (SAFE 7.31 GB -> 7.00 GB caused by double-escaped \\):
        // Real single-backslash Windows paths < 1 MB MUST pass the pre-filter!
        assert!(may_match_small_rule_or_sys(Path::new(
            r"C:\Users\bodyz\AppData\Local\Temp"
        )));
        assert!(may_match_small_rule_or_sys(Path::new(
            r"C:\Users\bodyz\AppData\Local\Google\Chrome\User Data\Default\Cache\Cache_Data"
        )));
        assert!(may_match_small_rule_or_sys(Path::new(
            r"C:\Users\bodyz\AppData\Roaming\discord\Code Cache\js"
        )));
        assert!(may_match_small_rule_or_sys(Path::new(r"C:\Windows\Temp")));
        assert!(may_match_small_rule_or_sys(Path::new(
            r"C:\Users\bodyz\.cargo\registry\cache"
        )));
        assert!(may_match_small_rule_or_sys(Path::new(
            r"C:\Users\bodyz\.javacpp\cache"
        )));
        assert!(may_match_small_rule_or_sys(Path::new(r"C:\$Recycle.Bin")));
        assert!(may_match_small_rule_or_sys(Path::new(
            r"C:\System Volume Information"
        )));
        assert!(!may_match_small_rule_or_sys(Path::new(
            r"C:\Program Files\SomeApp\bin"
        )));

        // Verify normalized system REVIEW paths match single-backslash strings (not double-backslash)
        assert_eq!(
            normalize_path_lower(Path::new(r"C:\Windows\WinSxS")),
            "c:\\windows\\winsxs"
        );
        assert_eq!(
            normalize_path_lower(Path::new(r"C:\Windows\Prefetch")),
            "c:\\windows\\prefetch"
        );
        assert_eq!(
            normalize_path_lower(Path::new(r"C:\$Recycle.Bin")),
            "c:\\$recycle.bin"
        );

        let dir = std::env::temp_dir().join("fadda_completeness_persist_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("last_scan_completeness.json");
        let rep = ScanCompletenessReport {
            scan_mode: ScanMode::MftDirect,
            base_index_mode: ScanMode::MftDirect,
            filesystem_type: "NTFS".into(),
            target_root: "C:\\".into(),
            indexed_dirs: 218_000,
            indexed_files: 650_000,
            ..Default::default()
        };
        write_text_atomic(&p, &rep.to_json());
        let saved = fs::read_to_string(&p).unwrap();
        assert!(saved.contains("\"scan_mode\": \"MFT_DIRECT\""));
        assert!(saved.contains("\"indexed_files\": 650000"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn warm_incremental_persist_preserves_cold_proof_uses_unified_baseline_and_updates_os_files() {
        let dir = std::env::temp_dir().join("fadda_cold_proof_preserve_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let storage = StorageRoot { root: dir.clone() };

        // 1. Cold MFT scan persists both last_cold_completeness.json and last_scan_completeness.json.
        let mut cold = ScanCompletenessReport {
            scan_mode: ScanMode::MftDirect,
            base_index_mode: ScanMode::MftDirect,
            filesystem_type: "NTFS".into(),
            target_root: "C:\\".into(),
            timestamp_unix: 1_795_337_177,
            index_schema_version: 6,
            index_db_bytes: 21_153_169,
            indexed_dirs: 221_698,
            indexed_files: 864_202,
            indexed_logical_bytes: 126_057_377_854,
            indexed_allocated_bytes: 109_541_638_144,
            mft_total_records: 1_749_760,
            mft_records_read: 1_749_760,
            mft_in_use_records: 1_123_367,
            mft_unused_records: 624_108,
            mft_extension_records: 22_219,
            mft_corrupt_or_bad_usa_records: 2_285,
            mft_wof_files_indexed: 38_509,
            ntfs_metadata_files: 17,
            ntfs_metadata: NtfsMetadataBreakdown {
                mft_bytes: 1_791_754_240,
                mft_mirr_bytes: 4_096,
                logfile_bytes: 67_108_864,
                bitmap_bytes: 3_887_104,
                secure_bytes: 3_063_808,
                extend_usnjrnl_bytes: 38_666_240,
                badclus_bytes: 0,
                other_meta_bytes: 143_360,
            },
            dir_index_allocation_bytes: 411_766_784,
            ads_stream_count: 39_052,
            ads_bytes: 8_730_550_272,
            hardlink_extra_names_deduped: 65_548,
            reparse_junctions_skipped: 2_660,
            orphan_records_count: 1_081,
            orphan_records_bytes: 365_760_512,
            hiberfil_bytes: 4_800_000_000,
            ..Default::default()
        };
        cold.record_volume_baselines_detailed(
            "FSCTL_GET_NTFS_VOLUME_DATA",
            127_338_229_760,
            121_201_000_448,
            6_137_229_312,
            121_201_041_408,
            6_137_188_352,
            5_933_510_656,
            203_718_656,
        );
        persist_completeness_records(&storage, &cold);

        // 2. Simulate a fresh process running a warm USN_INCREMENTAL analyze with the SAME
        //    unified FSCTL_GET_NTFS_VOLUME_DATA baseline and hiberfil.sys now disabled (Some(0)).
        let unified_vol = VolumeSpaceStats {
            total_bytes: 127_338_229_760,
            used_bytes: 121_201_000_448,
            free_bytes: 6_137_229_312,
            ntfs_reserved_bytes: 5_933_510_656,
            os_available_free_bytes: 203_718_656,
            sampling_method: "FSCTL_GET_NTFS_VOLUME_DATA",
        };
        let loaded_cold =
            load_cold_proof(&storage.cold_completeness_path()).expect("cold proof must load");
        let warm = build_warm_completeness_report(
            Some(&loaded_cold),
            ScanMode::MftDirect,
            "NTFS".into(),
            Path::new("C:\\"),
            1_795_337_328,
            6,
            21_153_169,
            221_698,
            864_202,
            126_057_223_292,
            1_749_760,
            186,
            unified_vol,
            unified_vol,
            (Some(0), Some(0), Some(0)),
        );
        persist_completeness_records(&storage, &warm);

        // 3. Verify cold proof file was NEVER overwritten by the warm run.
        let cold_on_disk = ScanCompletenessReport::from_json(
            &fs::read_to_string(storage.cold_completeness_path()).unwrap(),
        )
        .expect("cold proof JSON must remain valid");
        assert_eq!(cold_on_disk.scan_mode, ScanMode::MftDirect);
        assert_eq!(cold_on_disk.mft_records_read, 1_749_760);
        assert_eq!(
            cold_on_disk.volume_sampling_method,
            "FSCTL_GET_NTFS_VOLUME_DATA"
        );
        assert_eq!(cold_on_disk.ntfs_reserved_bytes, 5_933_510_656);
        assert_eq!(cold_on_disk.hiberfil_bytes, 4_800_000_000);

        // 4. Verify warm state carries MFT counters forward, matches cold baseline (~99.80%),
        //    attributes NTFS TotalReserved, and clears hiberfil_bytes to 0 when absent.
        let warm_on_disk = ScanCompletenessReport::from_json(
            &fs::read_to_string(storage.scan_completeness_path()).unwrap(),
        )
        .expect("warm state JSON must remain valid");
        assert_eq!(warm_on_disk.scan_mode, ScanMode::UsnIncremental);
        assert_eq!(warm_on_disk.usn_records_applied, 186);
        assert_eq!(warm_on_disk.mft_records_read, 1_749_760);
        assert_eq!(
            warm_on_disk.volume_sampling_method,
            "FSCTL_GET_NTFS_VOLUME_DATA"
        );
        assert_eq!(warm_on_disk.volume_used_bytes, 121_201_000_448);
        assert_eq!(warm_on_disk.ntfs_reserved_bytes, 5_933_510_656);
        assert_eq!(warm_on_disk.os_available_free_bytes, 203_718_656);
        assert_eq!(warm_on_disk.hiberfil_bytes, 0);
        assert!((warm_on_disk.coverage_pct() - 99.80).abs() < 0.01);

        let _ = fs::remove_dir_all(&dir);
    }
}
