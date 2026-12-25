use std::path::PathBuf;

/// The 10 semantic folder classes from Spec v2/v3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum FolderClass {
    Cache = 0,
    TempLog = 1,
    DeadLeftover = 2,
    LiveAppData = 3,
    PortableProgram = 4,
    PersonalData = 5,
    InstallerArchive = 6,
    MediaGameAsset = 7,
    BigBackupVm = 8,
    System = 9,
}

impl FolderClass {
    pub fn from_index(i: usize) -> Option<Self> {
        match i {
            0 => Some(Self::Cache),
            1 => Some(Self::TempLog),
            2 => Some(Self::DeadLeftover),
            3 => Some(Self::LiveAppData),
            4 => Some(Self::PortableProgram),
            5 => Some(Self::PersonalData),
            6 => Some(Self::InstallerArchive),
            7 => Some(Self::MediaGameAsset),
            8 => Some(Self::BigBackupVm),
            9 => Some(Self::System),
            _ => None,
        }
    }

    pub fn is_junk(self) -> bool {
        matches!(self, Self::Cache | Self::TempLog)
    }

    pub fn is_protected_veto(self) -> bool {
        matches!(
            self,
            Self::LiveAppData
                | Self::PortableProgram
                | Self::PersonalData
                | Self::MediaGameAsset
                | Self::System
        )
    }

    pub fn arabic_name(self) -> &'static str {
        match self {
            Self::Cache => "كاش مؤقت",
            Self::TempLog => "ملفات مؤقتة وسجلات",
            Self::DeadLeftover => "بقايا برنامج ممسوح",
            Self::LiveAppData => "بيانات برنامج شغال",
            Self::PortableProgram => "برنامج محمول",
            Self::PersonalData => "ملفات شخصية",
            Self::InstallerArchive => "ملف تثبيت أو أرشيف",
            Self::MediaGameAsset => "ملفات ميديا أو ألعاب",
            Self::BigBackupVm => "نسخة احتياطية أو جهاز وهمي",
            Self::System => "ملفات نظام ويندوز",
        }
    }
}

/// Final UI bucket for an analyzed folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerdictTier {
    /// Guard pass + Rebuild Proof pass (x2) + AI cache/temp >= 0.98 + Internet no veto.
    Safe,
    /// Rule-backed or high-size item requiring user decision (unticked by default).
    Review,
    /// No rule, Guard pass, AI cache/temp >= 0.97, Internet no veto (unticked, REVIEW only).
    FoundByAi,
    /// Vetoed or unknown — never offered for deletion.
    ProtectedOrUnknown,
}

/// Read-only output from fadda-ai (cannot be passed to fadda-exec).
#[derive(Debug, Clone)]
pub struct AiSuggestion {
    pub probs: [f32; 10],
    pub top_class: FolderClass,
    pub top_confidence: f32,
    pub junk_confidence: f32,
    pub veto_confidence: f32,
    pub abstained: bool,
    pub explanation_ar: String,
    pub explanation_en: String,
}

/// Compact persisted AI verdict cached per FRN + mtime + subtree_bytes in index.db.
/// Eliminates re-judging unchanged directories on warm runs (P6 <= 1.0 s gate).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CachedAiVerdict {
    /// Folder's newest_mtime_secs at the time this verdict was computed.
    pub mtime_secs: u64,
    /// Folder's subtree_bytes at the time this verdict was computed.
    pub subtree_bytes: u64,
    /// Predicted top FolderClass index (0..=9).
    pub top_class: u8,
    /// Bit 0 = abstained, Bit 1 = cache entry populated/valid.
    pub flags: u8,
    /// Calibrated junk_confidence in basis points (0..=10000).
    pub junk_conf_bp: u16,
    /// Calibrated veto_confidence in basis points (0..=10000).
    pub veto_conf_bp: u16,
    /// Calibrated top_confidence in basis points (0..=10000).
    pub top_conf_bp: u16,
}

impl CachedAiVerdict {
    pub const FLAG_ABSTAINED: u8 = 1 << 0;
    pub const FLAG_VALID: u8 = 1 << 1;

    pub fn from_suggestion(agg: &DirAggregate, s: &AiSuggestion) -> Self {
        let mut flags = Self::FLAG_VALID;
        if s.abstained {
            flags |= Self::FLAG_ABSTAINED;
        }
        Self {
            mtime_secs: agg.newest_mtime_secs,
            subtree_bytes: agg.subtree_bytes,
            top_class: s.top_class as u8,
            flags,
            junk_conf_bp: (s.junk_confidence.clamp(0.0, 1.0) * 10000.0).round() as u16,
            veto_conf_bp: (s.veto_confidence.clamp(0.0, 1.0) * 10000.0).round() as u16,
            top_conf_bp: (s.top_confidence.clamp(0.0, 1.0) * 10000.0).round() as u16,
        }
    }

    pub fn is_valid_for(&self, agg: &DirAggregate) -> bool {
        (self.flags & Self::FLAG_VALID) != 0
            && !agg.dirty
            && self.mtime_secs == agg.newest_mtime_secs
            && self.subtree_bytes == agg.subtree_bytes
    }

    pub fn to_suggestion(&self, agg: &DirAggregate) -> AiSuggestion {
        let top_class =
            FolderClass::from_index(self.top_class as usize).unwrap_or(FolderClass::System);
        let top_p = (self.top_conf_bp as f32) / 10000.0;
        let junk_confidence = (self.junk_conf_bp as f32) / 10000.0;
        let veto_confidence = (self.veto_conf_bp as f32) / 10000.0;
        let abstained = (self.flags & Self::FLAG_ABSTAINED) != 0;
        let mut probs = [0.0f32; 10];
        probs[top_class as usize] = top_p;

        let mb = (agg.subtree_bytes as f64) / (1024.0 * 1024.0);
        let explanation_ar = if abstained {
            format!(
                "مجلد غير معروف ({} ملف، {:.1} ميجا) — متروك بأمان",
                agg.subtree_files, mb
            )
        } else {
            format!(
                "{} — {} ملف ({:.1} ميجا)، ثقة الذكاء {:.0}%",
                top_class.arabic_name(),
                agg.subtree_files,
                mb,
                top_p * 100.0
            )
        };
        let explanation_en = format!(
            "{:?} ({} files, {:.1} MB, conf {:.1}%)",
            top_class,
            agg.subtree_files,
            mb,
            top_p * 100.0
        );

        AiSuggestion {
            probs,
            top_class,
            top_confidence: top_p,
            junk_confidence,
            veto_confidence,
            abstained,
            explanation_ar,
            explanation_en,
        }
    }
}

/// Read-only label from fadda-netref (cannot grant SAFE).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum NetRefLabel {
    Unknown = 0,
    KnownCache = 1,
    KnownUserData = 2,
    KnownSystem = 3,
}

impl NetRefLabel {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::KnownCache,
            2 => Self::KnownUserData,
            3 => Self::KnownSystem,
            _ => Self::Unknown,
        }
    }

    pub fn is_veto(self) -> bool {
        matches!(self, Self::KnownUserData | Self::KnownSystem)
    }
}

#[derive(Debug, Clone)]
pub struct NetRefVerdict {
    pub label: NetRefLabel,
    pub source: String,
    pub from_live_query: bool,
}

impl Default for NetRefVerdict {
    fn default() -> Self {
        Self {
            label: NetRefLabel::Unknown,
            source: String::new(),
            from_live_query: false,
        }
    }
}

/// Per-folder aggregate stored in index.db (keyed by 64-bit NTFS FRN).
#[derive(Debug, Clone)]
pub struct DirAggregate {
    pub frn: u64,
    pub parent_frn: u64,
    pub name: String,
    pub full_path: PathBuf,
    pub own_bytes: u64,
    pub own_files: u32,
    pub subtree_bytes: u64,
    pub subtree_files: u32,
    pub newest_mtime_secs: u64,
    pub oldest_mtime_secs: u64,
    pub ext_hist: [u32; 16],
    pub has_cache_tag: bool,
    pub has_executables: bool,
    pub dirty: bool,
    pub cached_ai: Option<CachedAiVerdict>,
}

/// Analyzed item displayed in one of the three UI cards.
#[derive(Debug, Clone)]
pub struct AnalyzedItem {
    pub path: PathBuf,
    pub size_bytes: u64,
    pub file_count: u32,
    pub tier: VerdictTier,
    pub rule_id: Option<String>,
    pub owner_app: Option<String>,
    pub reason_ar: String,
    pub reason_en: String,
    pub ai: Option<AiSuggestion>,
    pub netref: NetRefVerdict,
    pub selected: bool,
}

/// Which scan engine produced the current index or analyze pass.
/// Never hidden or silent — always persisted in index.db and last_scan_completeness.json.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum ScanMode {
    /// Direct raw NTFS $MFT volume reader (WizTree-class complete enumeration).
    MftDirect = 1,
    /// Recursive directory walk fallback (non-NTFS, non-admin, or subdirectory scan).
    #[default]
    WalkFallback = 2,
    /// Warm incremental NTFS USN journal delta applied on top of persisted index.db.
    UsnIncremental = 3,
}

impl ScanMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::MftDirect,
            3 => Self::UsnIncremental,
            _ => Self::WalkFallback,
        }
    }

    pub fn from_str_label(s: &str) -> Option<Self> {
        match s {
            "MFT_DIRECT" => Some(Self::MftDirect),
            "WALK_FALLBACK" => Some(Self::WalkFallback),
            "USN_INCREMENTAL" => Some(Self::UsnIncremental),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::MftDirect => "MFT_DIRECT",
            Self::WalkFallback => "WALK_FALLBACK",
            Self::UsnIncremental => "USN_INCREMENTAL",
        }
    }

    pub fn arabic_label(self) -> &'static str {
        match self {
            Self::MftDirect => "فحص MFT مباشر كامل",
            Self::WalkFallback => "فحص مجلدات احتياطي (بدون MFT)",
            Self::UsnIncremental => "تحديث سريع عبر سجل USN",
        }
    }
}

/// Explicit per-metafile byte accounting for NTFS internal system records (< 16 & $Extend).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NtfsMetadataBreakdown {
    pub mft_bytes: u64,
    pub mft_mirr_bytes: u64,
    pub logfile_bytes: u64,
    pub bitmap_bytes: u64,
    pub secure_bytes: u64,
    pub extend_usnjrnl_bytes: u64,
    /// Actual non-sparse bad-cluster bytes on `$BadClus` (MFT record #8).
    /// Healthy volumes have 0 bytes (sparse `$Bad` runs are never counted as allocated space).
    pub badclus_bytes: u64,
    /// Remaining non-resident metadata files (`$AttrDef`, `$Boot`, `$UpCase`, `$Volume`, etc.).
    pub other_meta_bytes: u64,
}

impl NtfsMetadataBreakdown {
    pub fn total_bytes(&self) -> u64 {
        self.mft_bytes
            .saturating_add(self.mft_mirr_bytes)
            .saturating_add(self.logfile_bytes)
            .saturating_add(self.bitmap_bytes)
            .saturating_add(self.secure_bytes)
            .saturating_add(self.extend_usnjrnl_bytes)
            .saturating_add(self.badclus_bytes)
            .saturating_add(self.other_meta_bytes)
    }
}

/// Verifiable scan completeness & volume-space reconciliation report produced on EVERY analyze run.
/// Cold runs persist to both `last_cold_completeness.json` and `last_scan_completeness.json`;
/// warm runs update `last_scan_completeness.json` while leaving `last_cold_completeness.json` intact.
#[derive(Debug, Clone, Default)]
pub struct ScanCompletenessReport {
    pub scan_mode: ScanMode,
    pub base_index_mode: ScanMode,
    pub filesystem_type: String,
    pub target_root: String,
    pub mft_fallback_reason: Option<String>,
    pub timestamp_unix: u64,
    pub index_schema_version: u32,
    pub index_db_bytes: u64,

    // Indexed tree totals
    pub indexed_dirs: u64,
    pub indexed_files: u64,
    pub indexed_logical_bytes: u64,
    pub indexed_allocated_bytes: u64,

    // MFT record reconciliation (0 when WalkFallback)
    pub mft_total_records: u64,
    pub mft_records_read: u64,
    pub mft_in_use_records: u64,
    pub mft_unused_records: u64,
    pub mft_extension_records: u64,
    pub mft_corrupt_or_bad_usa_records: u64,
    pub mft_wof_files_indexed: u64,

    // Volume-level capacity (primary baseline = unified scan-time snapshot)
    pub volume_sampling_method: String,
    pub volume_total_bytes: u64,
    pub volume_used_bytes: u64,
    pub volume_free_bytes: u64,
    /// NTFS TotalReserved * cluster_size (unallocated in $Bitmap, withheld from GetDiskFreeSpaceExW).
    pub ntfs_reserved_bytes: u64,
    /// OS caller-available free space (GetDiskFreeSpaceExW / Windows Explorer free space).
    pub os_available_free_bytes: u64,

    // Dual-snapshot baseline drift tracking (scan-time vs reconciliation-time)
    pub scan_time_volume_used_bytes: u64,
    pub scan_time_volume_free_bytes: u64,
    pub reconcile_time_volume_used_bytes: u64,
    pub reconcile_time_volume_free_bytes: u64,
    pub volume_baseline_drift_bytes: i64,
    pub volume_baseline_moved: bool,

    // Legitimate exclusions & special accounting (non-overlapping, named and sized)
    pub ntfs_metadata_files: u64,
    pub ntfs_metadata: NtfsMetadataBreakdown,
    /// Non-resident `$INDEX_ALLOCATION` (0xA0) B-tree blocks of reachable directories.
    pub dir_index_allocation_bytes: u64,
    pub reparse_junctions_skipped: u64,
    pub cloud_placeholders_skipped: u64,
    pub cloud_placeholder_logical_bytes: u64,
    pub hardlink_extra_names_deduped: u64,
    pub ads_stream_count: u64,
    pub ads_bytes: u64,
    pub orphan_records_count: u64,
    pub orphan_records_bytes: u64,
    /// Directory-open failures in the walker; the legacy field name does not prove the cause.
    pub permission_denied_dirs: u64,
    /// Errors yielded after a directory opened. None means unmeasured or not a walk.
    pub walk_directory_iteration_errors: Option<u64>,
    /// Entry metadata lookup failures. None means unmeasured or not a walk.
    pub walk_entry_metadata_errors: Option<u64>,

    // Large root OS files (already included in indexed_* when MFT runs; explicitly named for clarity)
    pub pagefile_bytes: u64,
    pub hiberfil_bytes: u64,
    pub swapfile_bytes: u64,

    /// Parsed journal records supplied for the incremental update. The JSON key is historical.
    pub usn_records_applied: u64,
}

fn json_escape_str(s: &str) -> String {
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

/// Find the raw value slice immediately following `"key":` in a JSON object string.
fn json_find_value_start<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let mut search = json;
    while let Some(idx) = search.find(&needle) {
        let after_key = &search[idx + needle.len()..];
        let trimmed = after_key.trim_start();
        if let Some(rest) = trimmed.strip_prefix(':') {
            return Some(rest.trim_start());
        }
        search = after_key;
    }
    None
}

fn json_get_u64(json: &str, key: &str) -> Option<u64> {
    let rest = json_find_value_start(json, key)?;
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    if end == 0 {
        return None;
    }
    rest[..end].parse::<u64>().ok()
}

fn json_get_exact_u64(json: &str, key: &str) -> Option<u64> {
    let raw = json_find_value_start(json, key)?;
    let token = raw.split([',', '}']).next()?.trim_end();
    if (token.len() > 1 && token.starts_with('0')) || !token.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    token.parse().ok()
}

fn json_get_i64(json: &str, key: &str) -> Option<i64> {
    let rest = json_find_value_start(json, key)?;
    let mut end = 0usize;
    for (i, ch) in rest.char_indices() {
        if ch.is_ascii_digit() || (i == 0 && ch == '-') {
            end = i + ch.len_utf8();
        } else {
            break;
        }
    }
    if end == 0 {
        return None;
    }
    rest[..end].parse::<i64>().ok()
}

fn json_get_bool(json: &str, key: &str) -> Option<bool> {
    let rest = json_find_value_start(json, key)?;
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn json_get_opt_string(json: &str, key: &str) -> Option<Option<String>> {
    let rest = json_find_value_start(json, key)?;
    if rest.starts_with("null") {
        return Some(None);
    }
    let bytes = rest.as_bytes();
    if bytes.first().copied() != Some(b'"') {
        return None;
    }
    let mut out = String::new();
    let mut chars = rest[1..].chars();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => return Some(Some(out)),
            '\\' => match chars.next()? {
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let mut hex = String::with_capacity(4);
                    for _ in 0..4 {
                        hex.push(chars.next()?);
                    }
                    if let Ok(code) = u32::from_str_radix(&hex, 16) {
                        if let Some(c) = char::from_u32(code) {
                            out.push(c);
                        }
                    }
                }
                other => out.push(other),
            },
            other => out.push(other),
        }
    }
    None
}

impl ScanCompletenessReport {
    /// Minimum mid-run volume used-space delta (16 MiB) that flags `volume_baseline_moved = true`.
    pub const BASELINE_DRIFT_THRESHOLD_BYTES: i64 = 16 * 1024 * 1024;

    /// Record both scan-time and reconciliation-time volume snapshots and flag mid-run drift.
    pub fn record_volume_baselines(
        &mut self,
        total_bytes: u64,
        scan_used_bytes: u64,
        scan_free_bytes: u64,
        reconcile_used_bytes: u64,
        reconcile_free_bytes: u64,
    ) {
        self.volume_total_bytes = total_bytes;
        self.volume_used_bytes = scan_used_bytes;
        self.volume_free_bytes = scan_free_bytes;
        self.scan_time_volume_used_bytes = scan_used_bytes;
        self.scan_time_volume_free_bytes = scan_free_bytes;
        self.reconcile_time_volume_used_bytes = reconcile_used_bytes;
        self.reconcile_time_volume_free_bytes = reconcile_free_bytes;
        let drift = (reconcile_used_bytes as i128 - scan_used_bytes as i128)
            .clamp(i64::MIN as i128, i64::MAX as i128) as i64;
        self.volume_baseline_drift_bytes = drift;
        self.volume_baseline_moved = drift.abs() >= Self::BASELINE_DRIFT_THRESHOLD_BYTES;
    }

    /// Record unified volume baselines together with the sampling API, NTFS TotalReserved, and
    /// OS caller-available free space (Windows Explorer free space).
    #[allow(clippy::too_many_arguments)]
    pub fn record_volume_baselines_detailed(
        &mut self,
        sampling_method: &str,
        total_bytes: u64,
        scan_used_bytes: u64,
        scan_free_bytes: u64,
        reconcile_used_bytes: u64,
        reconcile_free_bytes: u64,
        ntfs_reserved_bytes: u64,
        os_available_free_bytes: u64,
    ) {
        self.volume_sampling_method = sampling_method.to_string();
        self.ntfs_reserved_bytes = ntfs_reserved_bytes;
        self.os_available_free_bytes = os_available_free_bytes;
        self.record_volume_baselines(
            total_bytes,
            scan_used_bytes,
            scan_free_bytes,
            reconcile_used_bytes,
            reconcile_free_bytes,
        );
    }

    /// Total on-disk bytes accounted for by non-overlapping categories:
    /// `indexed_allocated_bytes` (or logical in WalkFallback) + `ntfs_metadata.total_bytes()`
    /// + `dir_index_allocation_bytes` + `ads_bytes` + `orphan_records_bytes`.
    pub fn accounted_bytes(&self) -> u64 {
        let base_files = if self.indexed_allocated_bytes > 0 {
            self.indexed_allocated_bytes
        } else {
            self.indexed_logical_bytes
        };
        base_files
            .saturating_add(self.ntfs_metadata.total_bytes())
            .saturating_add(self.dir_index_allocation_bytes)
            .saturating_add(self.ads_bytes)
            .saturating_add(self.orphan_records_bytes)
    }

    /// Signed difference: `volume_used_bytes - accounted_bytes`.
    /// Positive means space not accounted for (e.g. VSS shadow copies, cluster slack, corrupt MFT records).
    /// Slightly negative can occur due to sparse/compressed cluster sharing or live OS churn.
    pub fn reconciled_gap_bytes(&self) -> i64 {
        if self.volume_used_bytes == 0 {
            return 0;
        }
        (self.volume_used_bytes as i128 - self.accounted_bytes() as i128)
            .clamp(i64::MIN as i128, i64::MAX as i128) as i64
    }

    /// Percentage of `volume_used_bytes` accounted for by this scan (0.0 if volume size unavailable).
    pub fn coverage_pct(&self) -> f64 {
        if self.volume_used_bytes == 0 {
            return 0.0;
        }
        (self.accounted_bytes() as f64 / self.volume_used_bytes as f64) * 100.0
    }

    // Legacy numeric reports use zero as the missing-allocation sentinel.
    fn has_indexed_allocation(&self) -> bool {
        self.scan_mode != ScanMode::WalkFallback && self.indexed_allocated_bytes != 0
    }

    fn walk_iteration_errors(&self) -> Option<u64> {
        if self.scan_mode == ScanMode::WalkFallback {
            self.walk_directory_iteration_errors
        } else {
            None
        }
    }

    fn walk_metadata_errors(&self) -> Option<u64> {
        if self.scan_mode == ScanMode::WalkFallback {
            self.walk_entry_metadata_errors
        } else {
            None
        }
    }

    /// Honest, concise Arabic status line for the UI notice bar.
    pub fn arabic_status_line(&self) -> String {
        let iteration_errors = self.walk_iteration_errors().unwrap_or(0);
        let metadata_errors = self.walk_metadata_errors().unwrap_or(0);
        if self.permission_denied_dirs != 0 || iteration_errors != 0 || metadata_errors != 0 {
            use std::fmt::Write as _;
            let mut status = String::from("فحص جزئي");
            if self.permission_denied_dirs != 0 {
                let _ = write!(status, " • مجلدات لم تُفحص: {}", self.permission_denied_dirs);
            }
            if iteration_errors != 0 {
                let _ = write!(status, " • أخطاء قراءة مدخلات المجلدات: {iteration_errors}");
            }
            if metadata_errors != 0 {
                let _ = write!(status, " • أخطاء قراءة خصائص المدخلات: {metadata_errors}");
            }
            let _ = write!(status, " • ملفات مرصودة: {}", self.indexed_files);
            if !self.has_indexed_allocation() {
                status.push_str(" | التخصيص غير مقاس");
            }
            return status;
        }
        if self.scan_mode == ScanMode::WalkFallback
            && (self.walk_iteration_errors().is_none() || self.walk_metadata_errors().is_none())
        {
            return format!(
                "تغطية الفحص غير معروفة • ملفات مرصودة: {} | التخصيص غير مقاس",
                self.indexed_files
            );
        }
        let summary = format!(
            "{} — {} ملف ({} مجلد)",
            self.scan_mode.arabic_label(),
            self.indexed_files,
            self.indexed_dirs
        );
        if !self.has_indexed_allocation() {
            if self.volume_used_bytes == 0 {
                return format!("{summary} | التخصيص غير مقاس");
            }
            let logical_ratio =
                100.0 * self.indexed_logical_bytes as f64 / self.volume_used_bytes as f64;
            format!(
                "{summary} | الحجم المنطقي مقابل المساحة المستخدمة: {logical_ratio:.1}% (التخصيص غير مقاس)"
            )
        } else if self.volume_used_bytes == 0 {
            summary
        } else if self.scan_mode == ScanMode::UsnIncremental {
            format!(
                "{summary} | تغطية المساحة تقديرية: {:.1}%",
                self.coverage_pct()
            )
        } else {
            format!("{summary} | تغطية المساحة: {:.1}%", self.coverage_pct())
        }
    }

    /// Human-readable CLI completeness self-check for a live scan.
    pub fn format_cli_report(&self) -> String {
        self.format_cli_report_with_reserve_field(true)
    }

    /// Human-readable CLI report from a saved record. Missing legacy fields are not measurements.
    pub fn format_persisted_cli_report(json: &str) -> Option<String> {
        let report = Self::from_json(json)?;
        Some(report.format_cli_report_with_reserve_field(
            json_get_exact_u64(json, "ntfs_reserved_bytes").is_some(),
        ))
    }

    fn format_cli_report_with_reserve_field(&self, reserve_field_present: bool) -> String {
        let gb = |b: u64| (b as f64) / 1_073_741_824.0;
        let mb = |b: u64| (b as f64) / 1_048_576.0;
        let mut s = String::new();
        s.push_str(&format!(
            "[Completeness] scan_mode={} (base_index={}) fs={} root={}\n",
            self.scan_mode.as_str(),
            self.base_index_mode.as_str(),
            if self.filesystem_type.is_empty() {
                "unknown"
            } else {
                &self.filesystem_type
            },
            self.target_root
        ));
        if let Some(ref reason) = self.mft_fallback_reason {
            s.push_str(&format!("[Completeness] mft_fallback_reason={reason}\n"));
        }
        s.push_str(&format!(
            "[Completeness] indexed: dirs={} files={} logical={:.2} GB allocated={:.2} GB (index.db={} B, schema=v{})\n",
            self.indexed_dirs,
            self.indexed_files,
            gb(self.indexed_logical_bytes),
            gb(self.indexed_allocated_bytes),
            self.index_db_bytes,
            self.index_schema_version
        ));
        if self.mft_total_records > 0 {
            s.push_str(&format!(
                "[Completeness] MFT records: total={} read={} in_use={} unused={} ext_merged={} corrupt_usa={} wof_indexed={}\n",
                self.mft_total_records,
                self.mft_records_read,
                self.mft_in_use_records,
                self.mft_unused_records,
                self.mft_extension_records,
                self.mft_corrupt_or_bad_usa_records,
                self.mft_wof_files_indexed
            ));
        }
        if self.volume_used_bytes > 0 {
            let method = if self.volume_sampling_method.is_empty() {
                "unspecified"
            } else {
                &self.volume_sampling_method
            };
            if self.has_indexed_allocation() {
                let label = if self.scan_mode == ScanMode::UsnIncremental {
                    "Volume reconciliation estimate"
                } else {
                    "Volume reconciliation"
                };
                s.push_str(&format!(
                    "[Completeness] {label} ({method}): used={:.2} GB accounted={:.2} GB ({:.2}%) gap={:+.1} MB\n",
                    gb(self.volume_used_bytes),
                    gb(self.accounted_bytes()),
                    self.coverage_pct(),
                    self.reconciled_gap_bytes() as f64 / 1_048_576.0
                ));
            } else {
                s.push_str(&format!(
                    "[Completeness] Volume baseline ({method}): used={:.2} GB; physical reconciliation unavailable\n",
                    gb(self.volume_used_bytes)
                ));
            }
            if self.ntfs_reserved_bytes > 0 || self.os_available_free_bytes > 0 {
                let ntfs_baseline = self.volume_sampling_method == "FSCTL_GET_NTFS_VOLUME_DATA";
                // WALK/USN store the scan-time method but the reconciliation-time reserve.
                // Only direct MFT guarantees that its reserve came from an NTFS sample.
                let direct_ntfs_sample = self.scan_mode == ScanMode::MftDirect
                    && ntfs_baseline
                    && self.volume_total_bytes > 0;
                let other_filesystem = ["FAT", "FAT32", "exFAT", "ReFS", "UDF", "CDFS", "POSIX"]
                    .iter()
                    .any(|name| self.filesystem_type.trim().eq_ignore_ascii_case(name));
                let reserve = if other_filesystem {
                    if ntfs_baseline || self.ntfs_reserved_bytes != 0 {
                        "not measured".into()
                    } else {
                        "not applicable".into()
                    }
                } else if reserve_field_present
                    && (direct_ntfs_sample || self.ntfs_reserved_bytes > 0)
                {
                    format!(
                        "{:.2} GB ({:.1} MB)",
                        gb(self.ntfs_reserved_bytes),
                        mb(self.ntfs_reserved_bytes)
                    )
                } else {
                    "not measured".into()
                };
                s.push_str(&format!(
                    "[Completeness] Volume free breakdown: bitmap_unallocated={:.2} GB | ntfs_reserved={reserve} | os_available_free={:.2} GB ({:.1} MB)\n",
                    gb(self.volume_free_bytes),
                    gb(self.os_available_free_bytes),
                    mb(self.os_available_free_bytes)
                ));
            }
        }
        if self.volume_baseline_moved {
            let drift_mb = (self.volume_baseline_drift_bytes as f64) / 1_048_576.0;
            s.push_str(&format!(
                "[Completeness] WARNING: volume baseline moved mid-run: scan_time used={:.2} GB (free={:.2} GB) -> reconcile_time used={:.2} GB (free={:.2} GB) drift={:+.1} MB\n",
                gb(self.scan_time_volume_used_bytes),
                gb(self.scan_time_volume_free_bytes),
                gb(self.reconcile_time_volume_used_bytes),
                gb(self.reconcile_time_volume_free_bytes),
                drift_mb
            ));
        }
        s.push_str(&format!(
            "[Completeness] Exclusions/special: ntfs_meta={:.1} MB ($MFT={:.1} MB, $LogFile={:.1} MB, $Bitmap={:.1} MB, $Secure={:.1} MB, $Extend/$UsnJrnl={:.1} MB, $BadClus={:.1} MB, other={:.2} MB) | dir_index_alloc={:.1} MB | ADS={} ({:.1} MB) | junctions_skipped={} | cloud_placeholders={} ({:.1} MB logical) | hardlinks_deduped={} | orphans={} ({:.1} MB) | perm_denied_dirs={}\n",
            mb(self.ntfs_metadata.total_bytes()),
            mb(self.ntfs_metadata.mft_bytes),
            mb(self.ntfs_metadata.logfile_bytes),
            mb(self.ntfs_metadata.bitmap_bytes),
            mb(self.ntfs_metadata.secure_bytes),
            mb(self.ntfs_metadata.extend_usnjrnl_bytes),
            mb(self.ntfs_metadata.badclus_bytes),
            mb(self.ntfs_metadata.other_meta_bytes),
            mb(self.dir_index_allocation_bytes),
            self.ads_stream_count,
            mb(self.ads_bytes),
            self.reparse_junctions_skipped,
            self.cloud_placeholders_skipped,
            mb(self.cloud_placeholder_logical_bytes),
            self.hardlink_extra_names_deduped,
            self.orphan_records_count,
            mb(self.orphan_records_bytes),
            self.permission_denied_dirs
        ));
        if self.scan_mode == ScanMode::WalkFallback {
            let errors = self.walk_iteration_errors();
            let metadata = self.walk_metadata_errors();
            let count = errors.map_or_else(|| "unknown".into(), |n| n.to_string());
            let metadata_count = metadata.map_or_else(|| "unknown".into(), |n| n.to_string());
            let coverage = if self.permission_denied_dirs != 0
                || errors.unwrap_or(0) != 0
                || metadata.unwrap_or(0) != 0
            {
                "; walk coverage is partial"
            } else if errors.is_none() || metadata.is_none() {
                "; walk coverage is unknown"
            } else {
                ""
            };
            s.push_str(&format!(
                "[Completeness] Walk directory iteration errors: {count}{coverage}\n"
            ));
            s.push_str(&format!(
                "[Completeness] Walk entry metadata errors: {metadata_count}\n"
            ));
        }
        if self.pagefile_bytes > 0 || self.hiberfil_bytes > 0 || self.swapfile_bytes > 0 {
            s.push_str(&format!(
                "[Completeness] Root OS files (included in indexed bytes on MFT): pagefile.sys={:.1} MB | hiberfil.sys={:.1} MB | swapfile.sys={:.1} MB\n",
                mb(self.pagefile_bytes),
                mb(self.hiberfil_bytes),
                mb(self.swapfile_bytes)
            ));
        }
        if self.usn_records_applied > 0 {
            s.push_str(&format!(
                "[Completeness] Incremental USN records parsed for update: {}\n",
                self.usn_records_applied
            ));
        }
        if !self.has_indexed_allocation() {
            let reason = if self.scan_mode == ScanMode::WalkFallback {
                "directory walk does not measure indexed allocation"
            } else {
                "recorded zero cannot distinguish measured zero from missing data"
            };
            s.push_str(&format!(
                "[Completeness] Allocation basis: unavailable ({reason}); logical bytes are not measured allocation or physical coverage.\n",
            ));
        } else if self.scan_mode == ScanMode::UsnIncremental {
            s.push_str(
                "[Completeness] Allocation basis: estimated from prior allocation and logical-size changes, not freshly measured.\n",
            );
        }
        s
    }

    /// Serialize to pretty JSON for persistent operator verification.
    pub fn to_json(&self) -> String {
        let reason_json = match &self.mft_fallback_reason {
            Some(r) => format!("\"{}\"", json_escape_str(r)),
            None => "null".to_string(),
        };
        format!(
            concat!(
                "{{\n",
                "  \"scan_mode\": \"{}\",\n",
                "  \"base_index_mode\": \"{}\",\n",
                "  \"filesystem_type\": \"{}\",\n",
                "  \"target_root\": \"{}\",\n",
                "  \"mft_fallback_reason\": {},\n",
                "  \"timestamp_unix\": {},\n",
                "  \"index_schema_version\": {},\n",
                "  \"index_db_bytes\": {},\n",
                "  \"indexed_dirs\": {},\n",
                "  \"indexed_files\": {},\n",
                "  \"indexed_logical_bytes\": {},\n",
                "  \"indexed_allocated_bytes\": {},\n",
                "  \"mft_total_records\": {},\n",
                "  \"mft_records_read\": {},\n",
                "  \"mft_in_use_records\": {},\n",
                "  \"mft_unused_records\": {},\n",
                "  \"mft_extension_records\": {},\n",
                "  \"mft_corrupt_or_bad_usa_records\": {},\n",
                "  \"mft_wof_files_indexed\": {},\n",
                "  \"volume_sampling_method\": \"{}\",\n",
                "  \"volume_total_bytes\": {},\n",
                "  \"volume_used_bytes\": {},\n",
                "  \"volume_free_bytes\": {},\n",
                "  \"ntfs_reserved_bytes\": {},\n",
                "  \"os_available_free_bytes\": {},\n",
                "  \"scan_time_volume_used_bytes\": {},\n",
                "  \"scan_time_volume_free_bytes\": {},\n",
                "  \"reconcile_time_volume_used_bytes\": {},\n",
                "  \"reconcile_time_volume_free_bytes\": {},\n",
                "  \"volume_baseline_drift_bytes\": {},\n",
                "  \"volume_baseline_moved\": {},\n",
                "  \"accounted_bytes\": {},\n",
                "  \"reconciled_gap_bytes\": {},\n",
                "  \"coverage_pct\": {:.2},\n",
                "  \"ntfs_metadata_files\": {},\n",
                "  \"ntfs_metadata_total_bytes\": {},\n",
                "  \"ntfs_metadata_breakdown\": {{\n",
                "    \"mft_bytes\": {},\n",
                "    \"mft_mirr_bytes\": {},\n",
                "    \"logfile_bytes\": {},\n",
                "    \"bitmap_bytes\": {},\n",
                "    \"secure_bytes\": {},\n",
                "    \"extend_usnjrnl_bytes\": {},\n",
                "    \"badclus_bytes\": {},\n",
                "    \"other_meta_bytes\": {}\n",
                "  }},\n",
                "  \"dir_index_allocation_bytes\": {},\n",
                "  \"reparse_junctions_skipped\": {},\n",
                "  \"cloud_placeholders_skipped\": {},\n",
                "  \"cloud_placeholder_logical_bytes\": {},\n",
                "  \"hardlink_extra_names_deduped\": {},\n",
                "  \"ads_stream_count\": {},\n",
                "  \"ads_bytes\": {},\n",
                "  \"ads_policy\": \"explicitly_counted_and_reconciled_excluded_from_regular_file_count\",\n",
                "  \"orphan_records_count\": {},\n",
                "  \"orphan_records_bytes\": {},\n",
                "  \"permission_denied_dirs\": {},\n",
                "  \"walk_directory_iteration_errors\": {},\n",
                "  \"walk_entry_metadata_errors\": {},\n",
                "  \"pagefile_bytes\": {},\n",
                "  \"hiberfil_bytes\": {},\n",
                "  \"swapfile_bytes\": {},\n",
                "  \"usn_records_applied\": {}\n",
                "}}\n"
            ),
            self.scan_mode.as_str(),
            self.base_index_mode.as_str(),
            json_escape_str(&self.filesystem_type),
            json_escape_str(&self.target_root),
            reason_json,
            self.timestamp_unix,
            self.index_schema_version,
            self.index_db_bytes,
            self.indexed_dirs,
            self.indexed_files,
            self.indexed_logical_bytes,
            self.indexed_allocated_bytes,
            self.mft_total_records,
            self.mft_records_read,
            self.mft_in_use_records,
            self.mft_unused_records,
            self.mft_extension_records,
            self.mft_corrupt_or_bad_usa_records,
            self.mft_wof_files_indexed,
            json_escape_str(&self.volume_sampling_method),
            self.volume_total_bytes,
            self.volume_used_bytes,
            self.volume_free_bytes,
            self.ntfs_reserved_bytes,
            self.os_available_free_bytes,
            self.scan_time_volume_used_bytes,
            self.scan_time_volume_free_bytes,
            self.reconcile_time_volume_used_bytes,
            self.reconcile_time_volume_free_bytes,
            self.volume_baseline_drift_bytes,
            self.volume_baseline_moved,
            self.accounted_bytes(),
            self.reconciled_gap_bytes(),
            self.coverage_pct(),
            self.ntfs_metadata_files,
            self.ntfs_metadata.total_bytes(),
            self.ntfs_metadata.mft_bytes,
            self.ntfs_metadata.mft_mirr_bytes,
            self.ntfs_metadata.logfile_bytes,
            self.ntfs_metadata.bitmap_bytes,
            self.ntfs_metadata.secure_bytes,
            self.ntfs_metadata.extend_usnjrnl_bytes,
            self.ntfs_metadata.badclus_bytes,
            self.ntfs_metadata.other_meta_bytes,
            self.dir_index_allocation_bytes,
            self.reparse_junctions_skipped,
            self.cloud_placeholders_skipped,
            self.cloud_placeholder_logical_bytes,
            self.hardlink_extra_names_deduped,
            self.ads_stream_count,
            self.ads_bytes,
            self.orphan_records_count,
            self.orphan_records_bytes,
            self.permission_denied_dirs,
            self.walk_iteration_errors().map_or_else(|| "null".into(), |n| n.to_string()),
            self.walk_metadata_errors().map_or_else(|| "null".into(), |n| n.to_string()),
            self.pagefile_bytes,
            self.hiberfil_bytes,
            self.swapfile_bytes,
            self.usn_records_applied
        )
    }

    /// Zero-dependency parser for persisted `last_cold_completeness.json` / `last_scan_completeness.json`.
    /// Allows warm runs in fresh processes to carry forward the cold MFT proof without zeroing counters.
    pub fn from_json(json: &str) -> Option<Self> {
        let scan_mode = json_get_opt_string(json, "scan_mode")??;
        let scan_mode = ScanMode::from_str_label(&scan_mode)?;
        let base_index_mode = json_get_opt_string(json, "base_index_mode")
            .and_then(|o| o)
            .and_then(|s| ScanMode::from_str_label(&s))
            .unwrap_or(scan_mode);

        let vol_used = json_get_u64(json, "volume_used_bytes").unwrap_or(0);
        let vol_free = json_get_u64(json, "volume_free_bytes").unwrap_or(0);
        let scan_used = json_get_u64(json, "scan_time_volume_used_bytes").unwrap_or(vol_used);
        let scan_free = json_get_u64(json, "scan_time_volume_free_bytes").unwrap_or(vol_free);
        let rec_used = json_get_u64(json, "reconcile_time_volume_used_bytes").unwrap_or(vol_used);
        let rec_free = json_get_u64(json, "reconcile_time_volume_free_bytes").unwrap_or(vol_free);

        Some(Self {
            scan_mode,
            base_index_mode,
            filesystem_type: json_get_opt_string(json, "filesystem_type")
                .and_then(|o| o)
                .unwrap_or_default(),
            target_root: json_get_opt_string(json, "target_root")
                .and_then(|o| o)
                .unwrap_or_default(),
            mft_fallback_reason: json_get_opt_string(json, "mft_fallback_reason").unwrap_or(None),
            timestamp_unix: json_get_u64(json, "timestamp_unix").unwrap_or(0),
            index_schema_version: json_get_u64(json, "index_schema_version").unwrap_or(0) as u32,
            index_db_bytes: json_get_u64(json, "index_db_bytes").unwrap_or(0),
            indexed_dirs: json_get_u64(json, "indexed_dirs").unwrap_or(0),
            indexed_files: json_get_u64(json, "indexed_files").unwrap_or(0),
            indexed_logical_bytes: json_get_u64(json, "indexed_logical_bytes").unwrap_or(0),
            indexed_allocated_bytes: json_get_u64(json, "indexed_allocated_bytes").unwrap_or(0),
            mft_total_records: json_get_u64(json, "mft_total_records").unwrap_or(0),
            mft_records_read: json_get_u64(json, "mft_records_read").unwrap_or(0),
            mft_in_use_records: json_get_u64(json, "mft_in_use_records").unwrap_or(0),
            mft_unused_records: json_get_u64(json, "mft_unused_records").unwrap_or(0),
            mft_extension_records: json_get_u64(json, "mft_extension_records").unwrap_or(0),
            mft_corrupt_or_bad_usa_records: json_get_u64(json, "mft_corrupt_or_bad_usa_records")
                .unwrap_or(0),
            mft_wof_files_indexed: json_get_u64(json, "mft_wof_files_indexed").unwrap_or(0),
            volume_sampling_method: json_get_opt_string(json, "volume_sampling_method")
                .and_then(|o| o)
                .unwrap_or_default(),
            volume_total_bytes: json_get_u64(json, "volume_total_bytes").unwrap_or(0),
            volume_used_bytes: vol_used,
            volume_free_bytes: vol_free,
            ntfs_reserved_bytes: json_get_u64(json, "ntfs_reserved_bytes").unwrap_or(0),
            os_available_free_bytes: json_get_u64(json, "os_available_free_bytes").unwrap_or(0),
            scan_time_volume_used_bytes: scan_used,
            scan_time_volume_free_bytes: scan_free,
            reconcile_time_volume_used_bytes: rec_used,
            reconcile_time_volume_free_bytes: rec_free,
            volume_baseline_drift_bytes: json_get_i64(json, "volume_baseline_drift_bytes")
                .unwrap_or(0),
            volume_baseline_moved: json_get_bool(json, "volume_baseline_moved").unwrap_or(false),
            ntfs_metadata_files: json_get_u64(json, "ntfs_metadata_files").unwrap_or(0),
            ntfs_metadata: NtfsMetadataBreakdown {
                mft_bytes: json_get_u64(json, "mft_bytes").unwrap_or(0),
                mft_mirr_bytes: json_get_u64(json, "mft_mirr_bytes").unwrap_or(0),
                logfile_bytes: json_get_u64(json, "logfile_bytes").unwrap_or(0),
                bitmap_bytes: json_get_u64(json, "bitmap_bytes").unwrap_or(0),
                secure_bytes: json_get_u64(json, "secure_bytes").unwrap_or(0),
                extend_usnjrnl_bytes: json_get_u64(json, "extend_usnjrnl_bytes").unwrap_or(0),
                badclus_bytes: json_get_u64(json, "badclus_bytes").unwrap_or(0),
                other_meta_bytes: json_get_u64(json, "other_meta_bytes").unwrap_or(0),
            },
            dir_index_allocation_bytes: json_get_u64(json, "dir_index_allocation_bytes")
                .unwrap_or(0),
            reparse_junctions_skipped: json_get_u64(json, "reparse_junctions_skipped").unwrap_or(0),
            cloud_placeholders_skipped: json_get_u64(json, "cloud_placeholders_skipped")
                .unwrap_or(0),
            cloud_placeholder_logical_bytes: json_get_u64(json, "cloud_placeholder_logical_bytes")
                .unwrap_or(0),
            hardlink_extra_names_deduped: json_get_u64(json, "hardlink_extra_names_deduped")
                .unwrap_or(0),
            ads_stream_count: json_get_u64(json, "ads_stream_count").unwrap_or(0),
            ads_bytes: json_get_u64(json, "ads_bytes").unwrap_or(0),
            orphan_records_count: json_get_u64(json, "orphan_records_count").unwrap_or(0),
            orphan_records_bytes: json_get_u64(json, "orphan_records_bytes").unwrap_or(0),
            permission_denied_dirs: json_get_u64(json, "permission_denied_dirs").unwrap_or(0),
            walk_directory_iteration_errors: if scan_mode == ScanMode::WalkFallback {
                json_get_exact_u64(json, "walk_directory_iteration_errors")
            } else {
                None
            },
            walk_entry_metadata_errors: if scan_mode == ScanMode::WalkFallback {
                json_get_exact_u64(json, "walk_entry_metadata_errors")
            } else {
                None
            },
            pagefile_bytes: json_get_u64(json, "pagefile_bytes").unwrap_or(0),
            hiberfil_bytes: json_get_u64(json, "hiberfil_bytes").unwrap_or(0),
            swapfile_bytes: json_get_u64(json, "swapfile_bytes").unwrap_or(0),
            usn_records_applied: json_get_u64(json, "usn_records_applied").unwrap_or(0),
        })
    }
}

/// User settings stored in non-C: data directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaddaSettings {
    pub refpack_enabled: bool,
    pub live_query_opt_in: bool,
    pub shadow_mode: bool,
    pub quarantine_days: u32,
    pub language_ar: bool,
    pub critical_free_mb: u64,
    pub dark_mode: bool,
}

impl Default for FaddaSettings {
    fn default() -> Self {
        Self {
            refpack_enabled: true,
            live_query_opt_in: false, // Owner Decision 1(c): pack-only default, live query opt-in
            shadow_mode: false, // Surface FoundByAi items for transparent user review (never auto-selected)
            quarantine_days: 30,
            language_ar: true,
            critical_free_mb: 512,
            dark_mode: false,
        }
    }
}

impl FaddaSettings {
    pub fn to_json(&self) -> String {
        format!(
            "{{\n  \"refpack_enabled\": {},\n  \"live_query_opt_in\": {},\n  \"shadow_mode\": {},\n  \"quarantine_days\": {},\n  \"language_ar\": {},\n  \"critical_free_mb\": {},\n  \"dark_mode\": {}\n}}\n",
            self.refpack_enabled,
            self.live_query_opt_in,
            self.shadow_mode,
            self.quarantine_days,
            self.language_ar,
            self.critical_free_mb,
            self.dark_mode
        )
    }

    pub fn from_json(json: &str) -> Self {
        let def = Self::default();
        Self {
            refpack_enabled: json_get_bool(json, "refpack_enabled").unwrap_or(def.refpack_enabled),
            live_query_opt_in: json_get_bool(json, "live_query_opt_in")
                .unwrap_or(def.live_query_opt_in),
            shadow_mode: json_get_bool(json, "shadow_mode").unwrap_or(def.shadow_mode),
            quarantine_days: json_get_u64(json, "quarantine_days")
                .map(|v| (v as u32).clamp(1, 365))
                .unwrap_or(def.quarantine_days),
            language_ar: json_get_bool(json, "language_ar").unwrap_or(def.language_ar),
            critical_free_mb: json_get_u64(json, "critical_free_mb")
                .map(|v| v.clamp(64, 1024 * 64))
                .unwrap_or(def.critical_free_mb),
            dark_mode: json_get_bool(json, "dark_mode").unwrap_or(def.dark_mode),
        }
    }

    pub fn load_from(path: &std::path::Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(txt) => Self::from_json(&txt),
            Err(_) => Self::default(),
        }
    }

    pub fn save_to(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, self.to_json())?;
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
        std::fs::rename(&tmp, path)
    }
}

/// Smart classification for WizTree-speed full-drive useless-file analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SmartFileCategory {
    OldInstaller,
    ArchiveOrBackup,
    LargeForgotten,
    DuplicateCopy,
    DeadLeftover,
    LogOrDump,
    SystemReview,
    TempOrCache,
    /// A suggestion without enough carried evidence to offer a cleanup action.
    ObservationOnly,
}

impl SmartFileCategory {
    pub fn label_ar(self) -> &'static str {
        match self {
            Self::OldInstaller => "ملف تثبيت قديم",
            Self::ArchiveOrBackup => "أرشيف / نسخة احتياطية",
            Self::LargeForgotten => "ملف كبير",
            Self::DuplicateCopy => "نسخة مكررة",
            Self::DeadLeftover => "بقايا برنامج ممسوح",
            Self::LogOrDump => "سجلات وأعطال",
            Self::SystemReview => "مراجعة نظام",
            Self::TempOrCache => "كاش / مؤقت",
            Self::ObservationOnly => "ملاحظة فقط",
        }
    }
}

/// Individual file captured during the single-pass MFT / walk inventory (WizTree-style).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedFileEntry {
    pub path: PathBuf,
    pub name: String,
    pub size_bytes: u64,
    pub mtime_secs: u64,
    pub parent_frn: u64,
    pub category: SmartFileCategory,
}

/// Recorded origin of a Smart finding, for read-only review context only.
/// This does not establish current ownership, regeneration, or cleanup authority.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SmartReviewOrigin {
    /// The exact rule ID carried by a Review result, not a new path match.
    RecordedReviewRule { rule_id: String },
    /// An analyzed suggestion without a carried Review rule.
    AnalyzedObservation,
    /// A finding derived from indexed file metadata.
    IndexedFileMetadata,
    /// Origin not carried, e.g. an older or synthetic finding.
    #[default]
    Unavailable,
}

/// Smart-analysis finding surfaced for review, with quarantine available only when eligible.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmartFinding {
    pub id: String,
    pub path: PathBuf,
    pub name: String,
    pub size_bytes: u64,
    pub file_count: u32,
    pub age_days: u32,
    pub category: SmartFileCategory,
    pub reason_ar: String,
    pub review_origin: SmartReviewOrigin,
    pub is_dir: bool,
    pub selected: bool,
}

impl SmartFinding {
    /// Duplicate matches and uncertain suggestions are observations, not cleanup authority.
    pub fn offers_manual_quarantine(&self) -> bool {
        !matches!(
            self.category,
            SmartFileCategory::DuplicateCopy | SmartFileCategory::ObservationOnly
        )
    }
}

/// Node in the WizTree-style instant drive size tree (folder or file).
#[derive(Debug, Clone, PartialEq)]
pub struct TreeNodeSummary {
    pub frn: u64,
    pub parent_frn: u64,
    pub name: String,
    pub full_path: PathBuf,
    pub size_bytes: u64,
    /// Share of observed indexed logical bytes, not physical volume capacity.
    pub pct_of_drive: Option<f32>,
    pub file_count: u32,
    pub is_dir: bool,
    pub mtime_secs: u64,
}

/// Existing manual Tree offer predicate. This is display eligibility, never
/// authority to move a path; preserve the prior system-path exclusions.
pub fn tree_path_offers_manual_quarantine(path: &std::path::Path) -> bool {
    let path_l = path.to_string_lossy().to_ascii_lowercase();
    !path_l.contains("\\windows") && !path_l.contains("\\program files")
}

/// Bounded listing of immediate index-tracked rows, not a filesystem census.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TreeChildrenProjection {
    pub rows: Vec<TreeNodeSummary>,
    /// Candidates that passed the row filters, before the backend and display caps.
    /// None means unavailable, not a list confirmed empty.
    pub tracked_count: Option<usize>,
}

pub const DUPLICATE_MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;

/// Limitations of the duplicate check, which only examines tracked candidates.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DuplicateScanCoverage {
    pub large_candidates_skipped: usize,
    pub unverified_candidates: usize,
    pub limit_reached: bool,
}

/// Main file data confirmed equal by matching full data-stream SHA-256 digests.
/// Other streams, file metadata and physical allocation are not compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateGroup {
    pub sha256_hex: String,
    /// Logical main-stream length per matched path.
    pub file_size: u64,
    /// Legacy extra matching logical path bytes (file_size * (paths.len() - 1)).
    /// Not reclaimable space, physical allocation, or evidence of distinct file
    /// identities. Explicit Duplicate Review rejects repeated identities upstream.
    pub wasted_bytes: u64,
    pub paths: Vec<PathBuf>,
}

/// Availability of retained, metadata-only file candidates; independent of
/// the directory aggregate and its scan mode. RecordedBounded is not a census.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FileCandidateCoverage {
    #[default]
    RequiresFullAnalysis,
    RecordedBounded {
        retained: usize,
    },
}
impl FileCandidateCoverage {
    pub fn retained_count(self) -> Option<usize> {
        match self {
            Self::RequiresFullAnalysis => None,
            Self::RecordedBounded { retained } => Some(retained),
        }
    }

    pub fn cli_status(self) -> String {
        match self {
            Self::RequiresFullAnalysis => {
                "file_candidates=REQUIRES_FULL_ANALYSIS retained=unavailable".into()
            }
            Self::RecordedBounded { retained } => {
                format!("file_candidates=RECORDED_BOUNDED retained={retained}")
            }
        }
    }
}

/// Drive inventory and bounded review snapshot; candidate coverage is separate.
#[derive(Debug, Clone, Default)]
pub struct DriveInventoryReport {
    pub drive_letter: String,
    pub total_files: u64,
    pub total_dirs: u64,
    pub total_bytes: u64,
    pub elapsed_ms: u64,
    pub scan_mode: ScanMode,
    pub top_dirs: Vec<TreeNodeSummary>,
    pub top_dirs_tracked_count: Option<usize>,
    pub file_candidate_coverage: FileCandidateCoverage,
    pub largest_files: Vec<IndexedFileEntry>,
    pub smart_findings: Vec<SmartFinding>,
    pub duplicate_groups: Vec<DuplicateGroup>,
    pub duplicate_coverage: Option<DuplicateScanCoverage>,
}

impl DriveInventoryReport {
    pub fn file_candidates_recorded(&self) -> bool {
        self.file_candidate_coverage.retained_count().is_some()
    }

    /// Never offer stale file findings from a directory-only aggregate.
    /// Existing independently produced folder review keeps its existing policy.
    pub fn visible_smart_findings(&self) -> impl Iterator<Item = &SmartFinding> {
        self.smart_findings
            .iter()
            .filter(|f| f.is_dir || self.file_candidates_recorded())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_smart_file_label_does_not_infer_user_intent() {
        assert_eq!(SmartFileCategory::LargeForgotten.label_ar(), "ملف كبير");
    }

    #[test]
    fn logical_size_ratio_does_not_claim_physical_coverage() {
        let mut rep = ScanCompletenessReport {
            scan_mode: ScanMode::WalkFallback,
            indexed_logical_bytes: 160,
            volume_used_bytes: 100,
            walk_directory_iteration_errors: Some(0),
            walk_entry_metadata_errors: Some(0),
            ..Default::default()
        };
        let status = rep.arabic_status_line();
        assert!(status.contains("الحجم المنطقي مقابل المساحة المستخدمة: 160.0%"));
        assert!(status.contains("التخصيص غير مقاس"));
        assert!(!status.contains("تغطية المساحة"));
        assert!(rep
            .format_cli_report()
            .contains("Allocation basis: unavailable"));
        assert_eq!(rep.coverage_pct(), 160.0, "legacy metric is unchanged");

        rep.scan_mode = ScanMode::UsnIncremental;
        assert!(rep.arabic_status_line().contains("التخصيص غير مقاس"));
        rep.volume_used_bytes = 0;
        assert!(!rep.arabic_status_line().contains('%'));
    }

    #[test]
    fn denied_directory_is_not_displayed_as_accessible_empty() {
        let accessible = ScanCompletenessReport {
            scan_mode: ScanMode::WalkFallback,
            base_index_mode: ScanMode::WalkFallback,
            indexed_dirs: 2, // Root and one directory, with no observed files.
            volume_used_bytes: 4096,
            walk_directory_iteration_errors: Some(0),
            walk_entry_metadata_errors: Some(0),
            ..Default::default()
        };
        let denied = ScanCompletenessReport {
            permission_denied_dirs: 1,
            ..accessible.clone()
        };

        assert!(!accessible.arabic_status_line().contains("فحص جزئي"));
        assert!(accessible.arabic_status_line().contains("0 ملف"));
        let persisted = ScanCompletenessReport::from_json(&denied.to_json()).unwrap();
        assert_eq!(persisted.permission_denied_dirs, 1);
        let shown = persisted.arabic_status_line();
        assert!(shown.starts_with("فحص جزئي"));
        assert!(shown.contains("مجلدات لم تُفحص: 1"));
        assert!(shown.contains("ملفات مرصودة: 0"));
        assert!(shown.contains("التخصيص غير مقاس"));
        assert!(!shown.contains('%'), "do not suggest whole-volume coverage");
    }

    #[test]
    fn walk_iteration_error_receipts_distinguish_unknown_zero_and_partial() {
        let current = ScanCompletenessReport {
            scan_mode: ScanMode::WalkFallback,
            indexed_files: 2,
            indexed_logical_bytes: 160,
            volume_used_bytes: 100,
            walk_directory_iteration_errors: Some(0),
            walk_entry_metadata_errors: Some(0),
            ..Default::default()
        };
        let field = "  \"walk_directory_iteration_errors\": 0,\n";
        let json = current.to_json();
        assert!(json.contains(field));
        let decoded = ScanCompletenessReport::from_json(&json).unwrap();
        assert_eq!(decoded.walk_directory_iteration_errors, Some(0));
        assert!(decoded.arabic_status_line().contains("160.0%"));
        assert!(decoded
            .format_cli_report()
            .contains("Walk directory iteration errors: 0"));

        let absent = json.replace(field, "");
        let null = json.replace(field, "  \"walk_directory_iteration_errors\": null,\n");
        let malformed = json.replace(field, "  \"walk_directory_iteration_errors\": 0.5,\n");
        for legacy in [absent, null, malformed] {
            let decoded = ScanCompletenessReport::from_json(&legacy).unwrap();
            assert_eq!(decoded.walk_directory_iteration_errors, None);
            assert!(decoded
                .arabic_status_line()
                .contains("تغطية الفحص غير معروفة"));
            assert!(!decoded.arabic_status_line().contains('%'));
            let cli = decoded.format_cli_report();
            assert!(cli.contains("Walk directory iteration errors: unknown"));
            assert!(!cli.contains('%'));
            assert!(decoded
                .to_json()
                .contains("\"walk_directory_iteration_errors\": null"));
        }

        let partial = ScanCompletenessReport {
            walk_directory_iteration_errors: Some(1),
            ..current.clone()
        };
        for open_errors in [0, 2] {
            let input = ScanCompletenessReport {
                permission_denied_dirs: open_errors,
                ..partial.clone()
            };
            let decoded = ScanCompletenessReport::from_json(&input.to_json()).unwrap();
            assert_eq!(decoded.permission_denied_dirs, open_errors);
            assert_eq!(decoded.walk_directory_iteration_errors, Some(1));
            assert_eq!(decoded.indexed_files, current.indexed_files);
            assert_eq!(decoded.indexed_logical_bytes, current.indexed_logical_bytes);
            assert_eq!(decoded.coverage_pct(), current.coverage_pct());
            let status = decoded.arabic_status_line();
            assert!(status.starts_with("فحص جزئي"));
            assert!(status.contains("ملفات مرصودة: 2"));
            assert!(status.contains("أخطاء قراءة مدخلات المجلدات: 1"));
            assert_eq!(status.contains("مجلدات لم تُفحص: 2"), open_errors == 2);
            assert!(!status.contains('%'));
            let cli = decoded.format_cli_report();
            assert!(cli.contains("Walk directory iteration errors: 1; walk coverage is partial"));
            assert!(!cli.contains('%'));
        }
    }

    #[test]
    fn walk_entry_metadata_receipt_distinguishes_known_zero_partial_and_legacy_unknown() {
        let clean = ScanCompletenessReport {
            scan_mode: ScanMode::WalkFallback,
            base_index_mode: ScanMode::WalkFallback,
            filesystem_type: "FAT32".into(),
            indexed_dirs: 1,
            indexed_files: 0,
            indexed_logical_bytes: 0,
            volume_used_bytes: 4096,
            walk_directory_iteration_errors: Some(0),
            walk_entry_metadata_errors: Some(0),
            ..Default::default()
        };
        let clean_json = clean.to_json();
        let metadata_field = "  \"walk_entry_metadata_errors\": 0,\n";
        assert!(clean_json.contains(metadata_field));
        let decoded = ScanCompletenessReport::from_json(&clean_json).unwrap();
        assert_eq!(decoded.walk_entry_metadata_errors, Some(0));
        assert!(decoded.arabic_status_line().contains("0 ملف"));
        assert!(decoded.arabic_status_line().contains("التخصيص غير مقاس"));
        assert!(!decoded.arabic_status_line().contains("فحص جزئي"));
        assert!(!decoded
            .arabic_status_line()
            .contains("تغطية الفحص غير معروفة"));
        assert!(decoded
            .format_cli_report()
            .contains("Walk entry metadata errors: 0"));

        for replacement in [
            "",
            "  \"walk_entry_metadata_errors\": null,\n",
            "  \"walk_entry_metadata_errors\": 0.5,\n",
            "  \"walk_entry_metadata_errors\": -1,\n",
            "  \"walk_entry_metadata_errors\": nulljunk,\n",
            "  \"walk_entry_metadata_errors\": \"0\",\n",
            "  \"walk_entry_metadata_errors\": 00,\n",
        ] {
            let legacy = clean_json.replace(metadata_field, replacement);
            let report = ScanCompletenessReport::from_json(&legacy).unwrap();
            assert_eq!(report.walk_directory_iteration_errors, Some(0));
            assert_eq!(report.walk_entry_metadata_errors, None);
            assert_eq!(report.indexed_files, clean.indexed_files);
            assert!(report
                .arabic_status_line()
                .contains("تغطية الفحص غير معروفة"));
            assert!(!report.arabic_status_line().contains('%'));
            let cli = report.format_cli_report();
            assert!(cli.contains("walk coverage is unknown"));
            assert!(cli.contains("Walk entry metadata errors: unknown"));
            assert!(!cli.contains('%'));
            assert!(report
                .to_json()
                .contains("\"walk_entry_metadata_errors\": null"));
        }

        let partial = ScanCompletenessReport {
            indexed_files: 2,
            indexed_logical_bytes: 8192,
            walk_entry_metadata_errors: Some(3),
            ..clean.clone()
        };
        let restored = ScanCompletenessReport::from_json(&partial.to_json()).unwrap();
        assert_eq!(restored.walk_entry_metadata_errors, Some(3));
        assert_eq!(restored.indexed_logical_bytes, 8192);
        assert_eq!(restored.coverage_pct(), partial.coverage_pct());
        let status = restored.arabic_status_line();
        assert!(status.starts_with("فحص جزئي"));
        assert!(status.contains("أخطاء قراءة خصائص المدخلات: 3"));
        assert!(status.contains("ملفات مرصودة: 2"));
        assert!(!status.contains("أخطاء قراءة مدخلات المجلدات:"));
        assert!(!status.contains('%'));
        let cli = restored.format_cli_report();
        assert!(cli.contains("Walk directory iteration errors: 0; walk coverage is partial"));
        assert!(cli.contains("Walk entry metadata errors: 3"));
        assert!(cli.contains("Allocation basis: unavailable"));
        assert!(!cli.contains('%'));

        let combined = ScanCompletenessReport {
            permission_denied_dirs: 1,
            walk_directory_iteration_errors: Some(2),
            ..partial.clone()
        };
        let status = combined.arabic_status_line();
        assert!(status.contains("مجلدات لم تُفحص: 1"));
        assert!(status.contains("أخطاء قراءة مدخلات المجلدات: 2"));
        assert!(status.contains("أخطاء قراءة خصائص المدخلات: 3"));
        let known_partial = ScanCompletenessReport {
            walk_directory_iteration_errors: None,
            ..partial.clone()
        };
        assert!(known_partial.arabic_status_line().starts_with("فحص جزئي"));
        assert!(known_partial
            .format_cli_report()
            .contains("Walk directory iteration errors: unknown; walk coverage is partial"));

        for mode in [ScanMode::MftDirect, ScanMode::UsnIncremental] {
            let nonwalk = ScanCompletenessReport {
                scan_mode: mode,
                ..partial.clone()
            };
            assert!(nonwalk
                .to_json()
                .contains("\"walk_entry_metadata_errors\": null"));
            let mislabeled = nonwalk.to_json().replace(
                "\"walk_entry_metadata_errors\": null",
                "\"walk_entry_metadata_errors\": 3",
            );
            let parsed = ScanCompletenessReport::from_json(&mislabeled).unwrap();
            assert_eq!(parsed.walk_entry_metadata_errors, None);
            assert!(!parsed
                .format_cli_report()
                .contains("Walk entry metadata errors:"));
            assert!(!parsed
                .arabic_status_line()
                .contains("أخطاء قراءة خصائص المدخلات"));
        }
        println!("WALK_METADATA_JSON measured_zero=true legacy_unknown_variants=7 metadata_only_partial=true combined_error_counts_distinct=true partial_overrides_unknown=true non_walk_null=2 logical_metrics_unchanged=true");
    }

    #[test]
    fn cli_does_not_reconcile_logical_bytes_as_measured_allocation() {
        const MIB: u64 = 1024 * 1024;
        let mut rep = ScanCompletenessReport {
            scan_mode: ScanMode::MftDirect,
            base_index_mode: ScanMode::MftDirect,
            indexed_files: 1,
            indexed_logical_bytes: 8 * MIB,
            volume_used_bytes: 16 * MIB,
            dir_index_allocation_bytes: 16 * MIB,
            ..Default::default()
        };

        for (mode, basis) in [
            (
                ScanMode::MftDirect,
                "recorded zero cannot distinguish measured zero from missing data",
            ),
            (
                ScanMode::WalkFallback,
                "directory walk does not measure indexed allocation",
            ),
            (
                ScanMode::UsnIncremental,
                "recorded zero cannot distinguish measured zero from missing data",
            ),
        ] {
            rep.scan_mode = mode;
            rep.walk_directory_iteration_errors = Some(0);
            rep.walk_entry_metadata_errors = Some(0);
            let json = rep.to_json();
            assert!(json.contains("\"indexed_allocated_bytes\": 0"));
            assert!(json.contains("\"accounted_bytes\": 25165824"));
            assert!(json.contains("\"reconciled_gap_bytes\": -8388608"));
            assert!(json.contains("\"coverage_pct\": 150.00"));
            let cli = ScanCompletenessReport::from_json(&json)
                .unwrap()
                .format_cli_report();
            assert!(cli.contains("logical=0.01 GB allocated=0.00 GB"));
            assert!(cli.contains("physical reconciliation unavailable"));
            assert!(cli.contains(basis));
            for misleading in ["accounted=", "gap=", "%"] {
                assert!(!cli.contains(misleading), "{cli}");
            }
        }
    }

    #[test]
    fn cli_reserve_distinguishes_non_ntfs_unknown_and_measured_zero() {
        const MIB: u64 = 1024 * 1024;
        const NTFS: &str = "FSCTL_GET_NTFS_VOLUME_DATA";
        const FALLBACK: &str = "GetDiskFreeSpaceExW";
        use ScanMode::{MftDirect, UsnIncremental, WalkFallback};

        for (mode, fs, method, bytes, expected) in [
            (WalkFallback, "FaT32", FALLBACK, 0, "not applicable"),
            (WalkFallback, "exFAT", FALLBACK, 0, "not applicable"),
            (WalkFallback, "ReFS", FALLBACK, 0, "not applicable"),
            (WalkFallback, "Unknown", FALLBACK, 0, "not measured"),
            (WalkFallback, "NTFS", FALLBACK, 0, "not measured"),
            (WalkFallback, "NTFS", NTFS, 0, "not measured"),
            (UsnIncremental, "NTFS", NTFS, 0, "not measured"),
            (MftDirect, "NTFS", NTFS, 0, "0.00 GB (0.0 MB)"),
            (MftDirect, "Unknown", NTFS, 0, "0.00 GB (0.0 MB)"),
            (MftDirect, "exFAT", NTFS, 0, "not measured"),
            (MftDirect, "NTFS", NTFS, 32 * MIB, "0.03 GB (32.0 MB)"),
            (
                UsnIncremental,
                "NTFS",
                FALLBACK,
                32 * MIB,
                "0.03 GB (32.0 MB)",
            ),
        ] {
            let rep = ScanCompletenessReport {
                scan_mode: mode,
                filesystem_type: fs.into(),
                volume_sampling_method: method.into(),
                volume_total_bytes: 256 * MIB,
                volume_used_bytes: 128 * MIB,
                volume_free_bytes: 128 * MIB,
                os_available_free_bytes: 64 * MIB,
                ntfs_reserved_bytes: bytes,
                ..Default::default()
            };
            let expected = format!("ntfs_reserved={expected} |");
            let live = rep.format_cli_report();
            assert!(live.contains(&expected), "{live}");
            let json = rep.to_json();
            assert!(json.contains(&format!("\"ntfs_reserved_bytes\": {bytes},")));
            assert_eq!(
                ScanCompletenessReport::format_persisted_cli_report(&json),
                Some(live)
            );
        }
    }

    #[test]
    fn persisted_cli_reserve_does_not_promote_missing_or_malformed_values_to_zero() {
        let report = ScanCompletenessReport {
            scan_mode: ScanMode::MftDirect,
            filesystem_type: "NTFS".into(),
            volume_sampling_method: "FSCTL_GET_NTFS_VOLUME_DATA".into(),
            volume_total_bytes: 8192,
            volume_used_bytes: 4096,
            volume_free_bytes: 4096,
            os_available_free_bytes: 2048,
            ..Default::default()
        };
        let json = report.to_json();
        let field = "  \"ntfs_reserved_bytes\": 0,\n";
        assert!(json.contains(field));
        for replacement in [
            "",
            "  \"ntfs_reserved_bytes\": null,\n",
            "  \"ntfs_reserved_bytes\": 0.5,\n",
            "  \"ntfs_reserved_bytes\": 17.5,\n",
        ] {
            let input = json.replace(field, replacement);
            let output = ScanCompletenessReport::format_persisted_cli_report(&input).unwrap();
            assert!(output.contains("ntfs_reserved=not measured |"), "{output}");
        }
    }

    #[test]
    fn incremental_usn_cli_labels_parsed_records_and_omits_zero() {
        let mut report = ScanCompletenessReport {
            scan_mode: ScanMode::UsnIncremental,
            base_index_mode: ScanMode::MftDirect,
            usn_records_applied: 186,
            ..Default::default()
        };
        let live = report.format_cli_report();
        assert!(live.contains("[Completeness] Incremental USN records parsed for update: 186\n"));

        let json = report.to_json();
        let field = ",\n  \"usn_records_applied\": 186";
        assert!(json.contains(field));
        assert_eq!(
            ScanCompletenessReport::format_persisted_cli_report(&json),
            Some(live)
        );

        report.usn_records_applied = 0;
        assert!(!report
            .format_cli_report()
            .contains("Incremental USN records"));
        let legacy = json.replace(field, "");
        let decoded = ScanCompletenessReport::from_json(&legacy).unwrap();
        assert_eq!(decoded.usn_records_applied, 0);
        assert!(
            !ScanCompletenessReport::format_persisted_cli_report(&legacy)
                .unwrap()
                .contains("Incremental USN records")
        );
    }

    #[test]
    fn warm_allocation_is_labeled_estimated_not_freshly_measured() {
        let mut rep = ScanCompletenessReport {
            scan_mode: ScanMode::MftDirect,
            base_index_mode: ScanMode::MftDirect,
            indexed_allocated_bytes: 80,
            indexed_logical_bytes: 160,
            volume_used_bytes: 100,
            ..Default::default()
        };
        assert!(rep.arabic_status_line().contains("تغطية المساحة: 80.0%"));
        let cli = rep.format_cli_report();
        assert!(!cli.contains("Allocation basis:"));
        assert!(cli.contains("Volume reconciliation (unspecified)"));
        assert!(cli.contains("accounted=0.00 GB (80.00%)"));

        rep.scan_mode = ScanMode::UsnIncremental;
        assert!(rep
            .arabic_status_line()
            .contains("تغطية المساحة تقديرية: 80.0%"));
        let cli = rep.format_cli_report();
        assert!(cli.contains("Allocation basis: estimated"));
        assert!(cli.contains("Volume reconciliation estimate (unspecified)"));
        assert!(cli.contains("allocated="));
        assert_eq!(rep.coverage_pct(), 80.0);
    }

    #[test]
    fn legacy_warm_cli_receipt_reports_bytes_without_startup_timing() {
        // A saved completeness receipt can carry large index totals without
        // recording either process startup or elapsed time.
        let legacy = r#"{
            "scan_mode": "USN_INCREMENTAL",
            "base_index_mode": "MFT_DIRECT",
            "indexed_files": 3,
            "indexed_logical_bytes": 3221225472,
            "indexed_allocated_bytes": 2147483648
        }"#;
        let cli = ScanCompletenessReport::format_persisted_cli_report(legacy).unwrap();
        assert!(cli.contains("scan_mode=USN_INCREMENTAL (base_index=MFT_DIRECT)"));
        assert!(cli.contains("files=3 logical=3.00 GB allocated=2.00 GB"));
        assert!(cli.contains("Allocation basis: estimated"));
        let lower = cli.to_ascii_lowercase();
        for unsupported in ["startup", "elapsed", "throughput", "gb/s", "b/s"] {
            assert!(!lower.contains(unsupported), "{cli}");
        }
    }

    #[test]
    fn completeness_report_json_roundtrip_and_baseline_drift() {
        let mut rep = ScanCompletenessReport {
            scan_mode: ScanMode::MftDirect,
            base_index_mode: ScanMode::MftDirect,
            filesystem_type: "NTFS".into(),
            target_root: "C:\\".into(),
            timestamp_unix: 1_795_300_234,
            index_schema_version: 6,
            index_db_bytes: 21_103_948,
            indexed_dirs: 221_086,
            indexed_files: 864_685,
            indexed_logical_bytes: 125_982_780_889,
            indexed_allocated_bytes: 109_421_244_416,
            mft_total_records: 1_749_760,
            mft_records_read: 1_749_760,
            mft_in_use_records: 1_123_217,
            mft_unused_records: 624_175,
            mft_extension_records: 22_201,
            mft_corrupt_or_bad_usa_records: 2_368,
            mft_wof_files_indexed: 39_011,
            ntfs_metadata_files: 17,
            ntfs_metadata: NtfsMetadataBreakdown {
                mft_bytes: 1_791_754_240,
                mft_mirr_bytes: 4_096,
                logfile_bytes: 67_108_864,
                bitmap_bytes: 3_887_104,
                secure_bytes: 3_026_944,
                extend_usnjrnl_bytes: 33_947_648,
                badclus_bytes: 0,
                other_meta_bytes: 143_360,
            },
            dir_index_allocation_bytes: 128_000_000,
            ads_stream_count: 39_554,
            ads_bytes: 8_853_143_552,
            hardlink_extra_names_deduped: 59_755,
            orphan_records_count: 1_078,
            orphan_records_bytes: 366_122_343,
            pagefile_bytes: 2_147_483_648,
            ..Default::default()
        };
        rep.record_volume_baselines_detailed(
            "FSCTL_GET_NTFS_VOLUME_DATA",
            127_338_229_760,
            121_199_063_040,
            6_139_166_720,
            127_132_545_024,
            205_684_736,
            5_933_481_984,
            205_684_736,
        );
        assert!(rep.volume_baseline_moved);
        assert_eq!(rep.volume_baseline_drift_bytes, 5_933_481_984);

        let json = rep.to_json();
        let parsed =
            ScanCompletenessReport::from_json(&json).expect("from_json must parse to_json");
        assert_eq!(parsed.scan_mode, ScanMode::MftDirect);
        assert_eq!(parsed.target_root, "C:\\");
        assert_eq!(parsed.mft_records_read, 1_749_760);
        assert_eq!(parsed.mft_wof_files_indexed, 39_011);
        assert_eq!(parsed.ntfs_metadata.other_meta_bytes, 143_360);
        assert_eq!(parsed.ntfs_metadata.badclus_bytes, 0);
        assert_eq!(parsed.dir_index_allocation_bytes, 128_000_000);
        assert_eq!(parsed.ads_bytes, 8_853_143_552);
        assert_eq!(parsed.pagefile_bytes, 2_147_483_648);
        assert!(parsed.volume_baseline_moved);
        assert_eq!(parsed.volume_baseline_drift_bytes, 5_933_481_984);
        assert_eq!(parsed.volume_sampling_method, "FSCTL_GET_NTFS_VOLUME_DATA");
        assert_eq!(parsed.ntfs_reserved_bytes, 5_933_481_984);
        assert_eq!(parsed.os_available_free_bytes, 205_684_736);
        assert_eq!(parsed.accounted_bytes(), rep.accounted_bytes());
    }
}
