//! P2 Persistent Index Store (FRN-keyed directory aggregate tree + USN cursor + AI Verdict Cache + CRC32C).
//! Stored strictly on non-C: storage root (e.g. G:\FaddaData\index.db).
//!
//! Binary format (Schema v6 — compact, topological, ~3.0x smaller than v4 + persistent scan mode):
//!   magic: [u8; 8] = b"FADDAIDX"
//!   schema_version: u32 = 6
//!   volume_serial: u64
//!   usn_journal_id: u64
//!   last_usn: i64
//!   model_sha_prefix: [u8; 8]
//!   base_scan_mode: u8 (1 = MFT_DIRECT, 2 = WALK_FALLBACK)
//!   mft_total_records: u64
//!   node_count: u32
//!   nodes (topological order: parent before child):
//!     frn: u64, parent_frn: u64, parent_idx: u32 (u32::MAX = root/orphan),
//!     own_bytes: u64, own_files: u32, subtree_bytes: u64, subtree_files: u32,
//!     newest_mtime_secs: u64, oldest_mtime_secs: u64,
//!     ext_mask: u16, ext_values: [u32; popcount(ext_mask)],
//!     flags: u8 (bit0=has_cache_tag, bit1=has_executables, bit2=has_cached_ai),
//!     [if bit2 set: 24-byte CachedAiVerdict],
//!     name_len: u16, name_utf8,
//!     [if parent_idx == u32::MAX: path_len: u16, path_utf8]
//!   crc32c: u32 (hardware SSE4.2 / slicing-by-8 over entire payload before crc32c)

#[cfg(all(windows, feature = "ci-walk-profile"))]
pub mod ci_walk_profile;
pub mod mft;
pub mod mft_census;
pub mod smart;

#[cfg(test)]
mod batched_dir_page_fixture;
#[cfg(test)]
mod candidate_cold_observer;
#[cfg(test)]
#[allow(dead_code)] // Standalone witness tests also exercise the relative-path interface.
#[path = "../tests/support/scoped_path_witness.rs"]
mod scoped_path_witness;
#[cfg(test)]
mod walk_path_fixture;

// The ordinary build expands to just the original operation, without clocks or counters.
macro_rules! ci_measure_walk {
    ($stats:expr, $field:ident, $stride:expr, $operation:expr) => {{
        #[cfg(all(windows, feature = "ci-walk-profile"))]
        {
            ci_walk_profile::measure(
                ($stats)
                    .and_then(|stats| stats.ci_profile.as_mut())
                    .filter(|probe| probe.sampling == ci_walk_profile::Sampling::Detailed)
                    .map(|probe| &mut probe.$field),
                $stride,
                || $operation,
            )
        }
        #[cfg(not(all(windows, feature = "ci-walk-profile")))]
        {
            $operation
        }
    }};
}

use fadda_core::{
    crc32c, CachedAiVerdict, DirAggregate, FileCandidateCoverage, FxHashMap, FxHashSet,
    IndexedFileEntry, ScanCompletenessReport, ScanMode,
};
use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub const INDEX_MAGIC: &[u8; 8] = b"FADDAIDX";
pub const INDEX_SCHEMA_VERSION: u32 = 6;

const NODE_FLAG_CACHE_TAG: u8 = 1 << 0;
const NODE_FLAG_EXECUTABLES: u8 = 1 << 1;
const NODE_FLAG_HAS_CACHED_AI: u8 = 1 << 2;

#[derive(Debug, Clone)]
pub struct PersistentIndex {
    pub schema_version: u32,
    pub volume_serial: u64,
    pub usn_journal_id: u64,
    pub last_usn: i64,
    pub model_sha_prefix: [u8; 8],
    pub base_scan_mode: ScanMode,
    pub mft_total_records: u64,
    pub nodes: FxHashMap<u64, DirAggregate>,
    /// Bounded in-memory list of significant / smart-candidate files captured during MFT or walk scan.
    pub indexed_files: Vec<IndexedFileEntry>,
    file_candidate_coverage: FileCandidateCoverage,
}

/// Convert the first 16 hex chars of a SHA-256 string into an 8-byte prefix.
pub fn sha_hex_prefix8(sha_hex: &str) -> [u8; 8] {
    let mut out = [0u8; 8];
    let bytes = sha_hex.as_bytes();
    for (i, slot) in out.iter_mut().enumerate() {
        if i * 2 + 1 < bytes.len() {
            if let Ok(s) = std::str::from_utf8(&bytes[i * 2..i * 2 + 2]) {
                if let Ok(v) = u8::from_str_radix(s, 16) {
                    *slot = v;
                }
            }
        }
    }
    out
}

impl PersistentIndex {
    pub fn new(volume_serial: u64, usn_journal_id: u64, last_usn: i64) -> Self {
        Self {
            schema_version: INDEX_SCHEMA_VERSION,
            volume_serial,
            usn_journal_id,
            last_usn,
            model_sha_prefix: [0u8; 8],
            base_scan_mode: ScanMode::WalkFallback,
            mft_total_records: 0,
            nodes: FxHashMap::default(),
            indexed_files: Vec::new(),
            file_candidate_coverage: FileCandidateCoverage::RequiresFullAnalysis,
        }
    }

    /// V6 does not carry candidate rows. Only current bounded collection can
    /// provide them; an aggregate-only update must retire any old rows.
    pub fn file_candidate_coverage(&self) -> FileCandidateCoverage {
        match self.file_candidate_coverage {
            FileCandidateCoverage::RecordedBounded { retained }
                if retained == self.indexed_files.len() && retained <= smart::MAX_TRACKED_FILES =>
            {
                self.file_candidate_coverage
            }
            _ => FileCandidateCoverage::RequiresFullAnalysis,
        }
    }

    pub fn recorded_file_candidates(&self) -> &[IndexedFileEntry] {
        if self.file_candidate_coverage().retained_count().is_some() {
            &self.indexed_files
        } else {
            &[]
        }
    }

    pub(crate) fn record_file_candidates(&mut self, rows: Vec<IndexedFileEntry>) {
        self.indexed_files = rows;
        self.file_candidate_coverage = FileCandidateCoverage::RecordedBounded {
            retained: self.indexed_files.len(),
        };
    }

    pub fn invalidate_file_candidates(&mut self) {
        self.indexed_files.clear();
        self.file_candidate_coverage = FileCandidateCoverage::RequiresFullAnalysis;
    }

    /// Current indexed row membership only, not deletion permission.
    /// Directory observations are independent of the file candidate projection.
    pub fn contains_current_review_path(&self, path: &Path) -> bool {
        self.nodes
            .values()
            .any(|node| node.frn != node.parent_frn && node.full_path == path)
            || self
                .recorded_file_candidates()
                .iter()
                .any(|row| row.path == path)
    }

    /// If the embedded AI model hash changed, clear all cached AI verdicts and update the prefix.
    /// Returns `true` if cache was invalidated.
    pub fn sync_model_sha(&mut self, model_sha_hex: &str) -> bool {
        let target = sha_hex_prefix8(model_sha_hex);
        if self.model_sha_prefix != target {
            for n in self.nodes.values_mut() {
                n.cached_ai = None;
            }
            self.model_sha_prefix = target;
            true
        } else {
            false
        }
    }

    /// Build a topological (parent-before-child) FRN ordering of all nodes.
    fn topological_order(&self) -> Vec<u64> {
        let mut children: FxHashMap<u64, Vec<u64>> =
            FxHashMap::with_capacity_and_hasher(self.nodes.len() / 2 + 1, Default::default());
        let mut roots = Vec::new();
        for (&frn, n) in &self.nodes {
            if n.parent_frn != frn && self.nodes.contains_key(&n.parent_frn) {
                children.entry(n.parent_frn).or_default().push(frn);
            } else {
                roots.push(frn);
            }
        }
        let mut order = Vec::with_capacity(self.nodes.len());
        let mut stack = roots;
        while let Some(u) = stack.pop() {
            order.push(u);
            if let Some(ch) = children.get(&u) {
                for &v in ch {
                    stack.push(v);
                }
            }
        }
        // Include any disconnected cycle nodes if present so no node is ever dropped
        if order.len() < self.nodes.len() {
            let mut seen: FxHashSet<u64> =
                FxHashSet::with_capacity_and_hasher(order.len(), Default::default());
            for &u in &order {
                seen.insert(u);
            }
            for &frn in self.nodes.keys() {
                if seen.insert(frn) {
                    order.push(frn);
                }
            }
        }
        order
    }

    /// Recompute subtree_bytes and subtree_files bottom-up across all nodes.
    pub fn recompute_subtrees(&mut self) {
        for n in self.nodes.values_mut() {
            n.subtree_bytes = n.own_bytes;
            n.subtree_files = n.own_files;
        }
        let order = self.topological_order();
        for &u in order.iter().rev() {
            let (sb, sf, parent) = {
                let n = &self.nodes[&u];
                (n.subtree_bytes, n.subtree_files, n.parent_frn)
            };
            if parent != u {
                if let Some(pn) = self.nodes.get_mut(&parent) {
                    pn.subtree_bytes = pn.subtree_bytes.saturating_add(sb);
                    pn.subtree_files = pn.subtree_files.saturating_add(sf);
                }
            }
        }
    }

    /// Atomic write (write temp -> fsync -> rename) with compact Schema v6 layout & CRC32C.
    pub fn save_atomic(&self, path: &Path) -> io::Result<()> {
        let order = self.topological_order();
        let mut frn_to_idx: FxHashMap<u64, u32> =
            FxHashMap::with_capacity_and_hasher(order.len(), Default::default());
        for (i, &frn) in order.iter().enumerate() {
            frn_to_idx.insert(frn, i as u32);
        }

        let mut buf = Vec::with_capacity(64 + order.len() * 96);
        buf.extend_from_slice(INDEX_MAGIC);
        buf.extend_from_slice(&self.schema_version.to_le_bytes());
        buf.extend_from_slice(&self.volume_serial.to_le_bytes());
        buf.extend_from_slice(&self.usn_journal_id.to_le_bytes());
        buf.extend_from_slice(&self.last_usn.to_le_bytes());
        buf.extend_from_slice(&self.model_sha_prefix);
        buf.push(self.base_scan_mode as u8);
        buf.extend_from_slice(&self.mft_total_records.to_le_bytes());
        buf.extend_from_slice(&(order.len() as u32).to_le_bytes());

        for (i, &frn) in order.iter().enumerate() {
            let n = &self.nodes[&frn];
            let parent_idx = if n.parent_frn != n.frn {
                match frn_to_idx.get(&n.parent_frn) {
                    Some(&pidx) if (pidx as usize) < i && !n.name.is_empty() => pidx,
                    _ => u32::MAX,
                }
            } else {
                u32::MAX
            };

            buf.extend_from_slice(&n.frn.to_le_bytes());
            buf.extend_from_slice(&n.parent_frn.to_le_bytes());
            buf.extend_from_slice(&parent_idx.to_le_bytes());
            buf.extend_from_slice(&n.own_bytes.to_le_bytes());
            buf.extend_from_slice(&n.own_files.to_le_bytes());
            buf.extend_from_slice(&n.subtree_bytes.to_le_bytes());
            buf.extend_from_slice(&n.subtree_files.to_le_bytes());
            buf.extend_from_slice(&n.newest_mtime_secs.to_le_bytes());
            buf.extend_from_slice(&n.oldest_mtime_secs.to_le_bytes());

            // Sparse ext_hist: 2-byte mask + only non-zero u32 buckets
            let mut ext_mask: u16 = 0;
            for (b, &cnt) in n.ext_hist.iter().enumerate() {
                if cnt != 0 {
                    ext_mask |= 1u16 << b;
                }
            }
            buf.extend_from_slice(&ext_mask.to_le_bytes());
            for &cnt in &n.ext_hist {
                if cnt != 0 {
                    buf.extend_from_slice(&cnt.to_le_bytes());
                }
            }

            let has_cai = n
                .cached_ai
                .map(|c| (c.flags & CachedAiVerdict::FLAG_VALID) != 0)
                .unwrap_or(false);
            let flags = (if n.has_cache_tag {
                NODE_FLAG_CACHE_TAG
            } else {
                0
            }) | (if n.has_executables {
                NODE_FLAG_EXECUTABLES
            } else {
                0
            }) | (if has_cai { NODE_FLAG_HAS_CACHED_AI } else { 0 });
            buf.push(flags);

            if has_cai {
                let cai = n.cached_ai.unwrap();
                buf.extend_from_slice(&cai.mtime_secs.to_le_bytes());
                buf.extend_from_slice(&cai.subtree_bytes.to_le_bytes());
                buf.push(cai.top_class);
                buf.push(cai.flags);
                buf.extend_from_slice(&cai.junk_conf_bp.to_le_bytes());
                buf.extend_from_slice(&cai.veto_conf_bp.to_le_bytes());
                buf.extend_from_slice(&cai.top_conf_bp.to_le_bytes());
            }

            let nb = n.name.as_bytes();
            let nlen = nb.len().min(u16::MAX as usize);
            buf.extend_from_slice(&(nlen as u16).to_le_bytes());
            buf.extend_from_slice(&nb[..nlen]);

            if parent_idx == u32::MAX {
                let pb = n.full_path.to_string_lossy();
                let pbytes = pb.as_bytes();
                let plen = pbytes.len().min(u16::MAX as usize);
                buf.extend_from_slice(&(plen as u16).to_le_bytes());
                buf.extend_from_slice(&pbytes[..plen]);
            }
        }

        let checksum = crc32c(&buf);
        buf.extend_from_slice(&checksum.to_le_bytes());

        let tmp = path.with_extension("db.tmp");
        {
            let f = fs::File::create(&tmp)?;
            let mut w = BufWriter::with_capacity(256 * 1024, f);
            w.write_all(&buf)?;
            w.flush()?;
            w.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        }
        fs::rename(&tmp, path)?;
        Ok(())
    }

    /// Load and verify magic, schema version, and CRC32C. Fails closed on ANY corruption.
    /// Uses zero-copy memory mapping (`MapViewOfFile`) on Windows with `fs::read` fallback.
    pub fn load_verified(path: &Path) -> Result<Self, String> {
        #[cfg(windows)]
        {
            if let Ok(mapped) = MappedFile::open(path) {
                return Self::parse_verified_slice(mapped.as_slice());
            }
        }
        let data = fs::read(path).map_err(|e| format!("Index missing/unreadable: {e}"))?;
        Self::parse_verified_slice(&data)
    }

    fn parse_verified_slice(data: &[u8]) -> Result<Self, String> {
        if data.len() < 61 {
            return Err("Index truncated".into());
        }
        let body = &data[..data.len() - 4];
        let stored_crc = u32::from_le_bytes(data[data.len() - 4..].try_into().unwrap());
        if crc32c(body) != stored_crc {
            return Err("Index CRC32C checksum mismatch (corruption detected)".into());
        }
        if &body[0..8] != INDEX_MAGIC {
            return Err("Index magic mismatch".into());
        }
        let schema_version = u32::from_le_bytes(body[8..12].try_into().unwrap());
        if schema_version != INDEX_SCHEMA_VERSION {
            return Err(format!(
                "Index version mismatch: found {schema_version}, expected {INDEX_SCHEMA_VERSION}"
            ));
        }
        let volume_serial = u64::from_le_bytes(body[12..20].try_into().unwrap());
        let usn_journal_id = u64::from_le_bytes(body[20..28].try_into().unwrap());
        let last_usn = i64::from_le_bytes(body[28..36].try_into().unwrap());
        let mut model_sha_prefix = [0u8; 8];
        model_sha_prefix.copy_from_slice(&body[36..44]);
        let base_scan_mode = ScanMode::from_u8(body[44]);
        let mft_total_records = u64::from_le_bytes(body[45..53].try_into().unwrap());
        let count = u32::from_le_bytes(body[53..57].try_into().unwrap()) as usize;

        let mut pos = 57usize;
        // Decode into a contiguous topological Vec first so parent path reconstruction is an O(1)
        // slice index instead of 221k extra HashMap lookups, then move into a pre-sized FxHashMap.
        let mut decoded: Vec<DirAggregate> = Vec::with_capacity(count);

        for i in 0..count {
            if pos + 63 > body.len() {
                return Err("Index record truncated".into());
            }
            let frn = u64::from_le_bytes(body[pos..pos + 8].try_into().unwrap());
            pos += 8;
            let parent_frn = u64::from_le_bytes(body[pos..pos + 8].try_into().unwrap());
            pos += 8;
            let parent_idx = u32::from_le_bytes(body[pos..pos + 4].try_into().unwrap());
            pos += 4;
            let own_bytes = u64::from_le_bytes(body[pos..pos + 8].try_into().unwrap());
            pos += 8;
            let own_files = u32::from_le_bytes(body[pos..pos + 4].try_into().unwrap());
            pos += 4;
            let subtree_bytes = u64::from_le_bytes(body[pos..pos + 8].try_into().unwrap());
            pos += 8;
            let subtree_files = u32::from_le_bytes(body[pos..pos + 4].try_into().unwrap());
            pos += 4;
            let newest_mtime_secs = u64::from_le_bytes(body[pos..pos + 8].try_into().unwrap());
            pos += 8;
            let oldest_mtime_secs = u64::from_le_bytes(body[pos..pos + 8].try_into().unwrap());
            pos += 8;

            let ext_mask = u16::from_le_bytes(body[pos..pos + 2].try_into().unwrap());
            pos += 2;
            let mut ext_hist = [0u32; 16];
            if ext_mask != 0 {
                let needed = (ext_mask.count_ones() as usize) * 4;
                if pos + needed > body.len() {
                    return Err("Index ext_hist truncated".into());
                }
                for (b, slot) in ext_hist.iter_mut().enumerate() {
                    if (ext_mask & (1u16 << b)) != 0 {
                        *slot = u32::from_le_bytes(body[pos..pos + 4].try_into().unwrap());
                        pos += 4;
                    }
                }
            }

            if pos >= body.len() {
                return Err("Index flags truncated".into());
            }
            let flags = body[pos];
            pos += 1;

            let cached_ai = if (flags & NODE_FLAG_HAS_CACHED_AI) != 0 {
                if pos + 24 > body.len() {
                    return Err("Index cached_ai truncated".into());
                }
                let ai_mtime = u64::from_le_bytes(body[pos..pos + 8].try_into().unwrap());
                pos += 8;
                let ai_subtree = u64::from_le_bytes(body[pos..pos + 8].try_into().unwrap());
                pos += 8;
                let ai_top_class = body[pos];
                pos += 1;
                let ai_flags = body[pos];
                pos += 1;
                let ai_junk_bp = u16::from_le_bytes(body[pos..pos + 2].try_into().unwrap());
                pos += 2;
                let ai_veto_bp = u16::from_le_bytes(body[pos..pos + 2].try_into().unwrap());
                pos += 2;
                let ai_top_bp = u16::from_le_bytes(body[pos..pos + 2].try_into().unwrap());
                pos += 2;
                Some(CachedAiVerdict {
                    mtime_secs: ai_mtime,
                    subtree_bytes: ai_subtree,
                    top_class: ai_top_class,
                    flags: ai_flags,
                    junk_conf_bp: ai_junk_bp,
                    veto_conf_bp: ai_veto_bp,
                    top_conf_bp: ai_top_bp,
                })
            } else {
                None
            };

            if pos + 2 > body.len() {
                return Err("Index name length truncated".into());
            }
            let nlen = u16::from_le_bytes(body[pos..pos + 2].try_into().unwrap()) as usize;
            pos += 2;
            if pos + nlen > body.len() {
                return Err("Index name truncated".into());
            }
            let name = match std::str::from_utf8(&body[pos..pos + nlen]) {
                Ok(s) => s.to_owned(),
                Err(_) => String::from_utf8_lossy(&body[pos..pos + nlen]).into_owned(),
            };
            pos += nlen;

            let full_path = if parent_idx == u32::MAX {
                if pos + 2 > body.len() {
                    return Err("Index root path length truncated".into());
                }
                let plen = u16::from_le_bytes(body[pos..pos + 2].try_into().unwrap()) as usize;
                pos += 2;
                if pos + plen > body.len() {
                    return Err("Index root path truncated".into());
                }
                let pstr = match std::str::from_utf8(&body[pos..pos + plen]) {
                    Ok(s) => s.to_owned(),
                    Err(_) => String::from_utf8_lossy(&body[pos..pos + plen]).into_owned(),
                };
                pos += plen;
                PathBuf::from(pstr)
            } else {
                let pidx = parent_idx as usize;
                if pidx >= i {
                    return Err("Index topological parent_idx out of bounds".into());
                }
                let parent_cow = decoded[pidx].full_path.to_string_lossy();
                let parent = parent_cow.as_ref();
                let needs_sep = !parent.ends_with('\\') && !parent.ends_with('/');
                let mut joined =
                    String::with_capacity(parent.len() + name.len() + usize::from(needs_sep));
                joined.push_str(parent);
                if needs_sep {
                    joined.push(std::path::MAIN_SEPARATOR);
                }
                joined.push_str(&name);
                PathBuf::from(joined)
            };

            decoded.push(DirAggregate {
                frn,
                parent_frn,
                name,
                full_path,
                own_bytes,
                own_files,
                subtree_bytes,
                subtree_files,
                newest_mtime_secs,
                oldest_mtime_secs,
                ext_hist,
                has_cache_tag: (flags & NODE_FLAG_CACHE_TAG) != 0,
                has_executables: (flags & NODE_FLAG_EXECUTABLES) != 0,
                dirty: false,
                cached_ai,
            });
        }
        let mut nodes: FxHashMap<u64, DirAggregate> =
            FxHashMap::with_capacity_and_hasher(decoded.len(), Default::default());
        for agg in decoded {
            nodes.insert(agg.frn, agg);
        }
        Ok(Self {
            schema_version,
            volume_serial,
            usn_journal_id,
            last_usn,
            model_sha_prefix,
            base_scan_mode,
            mft_total_records,
            nodes,
            indexed_files: Vec::new(),
            file_candidate_coverage: FileCandidateCoverage::RequiresFullAnalysis,
        })
    }

    /// Primary fast cold scan: reads the NTFS $MFT directly on Windows (admin) and returns
    /// both the index and its reconciled completeness report.
    pub fn build_from_mft_with_report(
        root: &Path,
        usn_journal_id: u64,
        last_usn: i64,
    ) -> io::Result<(Self, ScanCompletenessReport)> {
        mft::build_from_mft_with_report(root, usn_journal_id, last_usn)
    }

    /// Backward-compatible wrapper returning only `PersistentIndex`.
    pub fn build_from_mft(root: &Path, usn_journal_id: u64, last_usn: i64) -> io::Result<Self> {
        mft::build_from_mft(root, usn_journal_id, last_usn)
    }

    /// Recursive directory-walk fallback (non-NTFS / non-admin / subdirectory).
    /// Handles extended-length (`\\?\`) paths, hidden/system files, junction/cycle prevention,
    /// cloud-placeholder skipping, hardlink deduplication, and separate open/iteration error counts.
    pub fn build_from_walk_with_report(
        root: &Path,
        volume_serial: u64,
        usn_journal_id: u64,
        last_usn: i64,
        mft_fallback_reason: Option<String>,
    ) -> io::Result<(Self, ScanCompletenessReport)> {
        let _ = mft::try_enable_backup_privilege();
        let scan_vol = get_volume_space_stats_detailed(root);
        let mut idx = Self::new(volume_serial, usn_journal_id, last_usn);
        idx.base_scan_mode = ScanMode::WalkFallback;

        #[cfg(not(all(windows, feature = "ci-walk-profile")))]
        let mut stats = WalkStats::default();
        #[cfg(all(windows, feature = "ci-walk-profile"))]
        let mut stats = WalkStats {
            ci_profile: ci_walk_profile::active_config().map(|(variant, sampling)| {
                let mut profile = ci_walk_profile::WalkTiming::default();
                profile.variant = variant;
                profile.sampling = sampling;
                profile
            }),
            ..WalkStats::default()
        };
        let mut visited_dirs: FxHashSet<u64> = FxHashSet::default();
        let mut seen_hardlinks: FxHashSet<u64> = FxHashSet::default();

        #[cfg(all(windows, feature = "ci-walk-profile"))]
        let walk_start = stats
            .ci_profile
            .as_ref()
            .filter(|probe| probe.sampling == ci_walk_profile::Sampling::Detailed)
            .map(|_| std::time::Instant::now());
        let root_frn = ci_measure_walk!(Some(&mut stats), directory_identity, 1, path_to_frn(root));
        #[cfg(all(windows, feature = "ci-walk-profile"))]
        if let Some(probe) = stats.ci_profile.as_mut() {
            if probe.variant == ci_walk_profile::Variant::SingleHandle {
                probe.volume_serial =
                    win_query_file_info(root, WIN_BACKUP_SEMANTICS | WIN_NOFOLLOW)
                        .filter(|info| {
                            info.dw_volume_serial_number != 0
                                && info.dw_file_attributes & WIN_DIRECTORY != 0
                                && info.dw_file_attributes & WIN_SPECIAL == 0
                        })
                        .map(|info| info.dw_volume_serial_number);
            }
        }
        walk_dir_rec_tracked(
            root,
            root_frn,
            root_frn,
            true,
            &mut idx.nodes,
            &mut visited_dirs,
            &mut seen_hardlinks,
            &mut stats,
        )?;
        #[cfg(all(windows, feature = "ci-walk-profile"))]
        let aggregate_start = walk_start.map(|start| {
            if let Some(probe) = stats.ci_profile.as_mut() {
                probe.walk_ns = start.elapsed().as_nanos();
            }
            std::time::Instant::now()
        });
        smart::compact_tracked_files(&mut stats.tracked_files);
        idx.record_file_candidates(std::mem::take(&mut stats.tracked_files));
        idx.recompute_subtrees();
        #[cfg(all(windows, feature = "ci-walk-profile"))]
        if let Some(mut probe) = stats.ci_profile.take() {
            if let Some(start) = aggregate_start {
                probe.aggregate_ns = start.elapsed().as_nanos();
            }
            ci_walk_profile::publish(probe);
        }

        let rec_vol = get_volume_space_stats_detailed(root);
        let fs_type = get_volume_filesystem_name(root);
        let eff_scan = if scan_vol.total_bytes > 0 {
            scan_vol
        } else {
            rec_vol
        };
        let eff_rec = if rec_vol.total_bytes > 0 {
            rec_vol
        } else {
            eff_scan
        };

        let mut report = walk_observed_report(
            &stats,
            fs_type,
            root.to_string_lossy().into_owned(),
            mft_fallback_reason,
            idx.schema_version,
            idx.nodes.len() as u64,
        );
        report.record_volume_baselines_detailed(
            eff_scan.sampling_method,
            eff_scan.total_bytes,
            eff_scan.used_bytes,
            eff_scan.free_bytes,
            eff_rec.used_bytes,
            eff_rec.free_bytes,
            eff_rec.ntfs_reserved_bytes,
            eff_rec.os_available_free_bytes,
        );

        Ok((idx, report))
    }

    /// Backward-compatible wrapper returning only `PersistentIndex`.
    pub fn build_from_walk(
        root: &Path,
        volume_serial: u64,
        usn_journal_id: u64,
        last_usn: i64,
    ) -> io::Result<Self> {
        Self::build_from_walk_with_report(root, volume_serial, usn_journal_id, last_usn, None)
            .map(|(idx, _)| idx)
    }
}

/// Convert long Windows paths (>= 240 chars) to extended-length `\\?\` syntax so Win32 APIs
/// never fail with `ERROR_PATH_NOT_FOUND` past `MAX_PATH` (260 UTF-16 code units).
#[cfg(windows)]
fn to_os_open_path(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if s.len() >= 240 && !s.starts_with("\\\\?\\") && !s.starts_with("\\\\.\\") {
        let bs = s.as_ref().as_bytes();
        if bs.len() >= 2 && bs[1] == b':' {
            return PathBuf::from(format!("\\\\?\\{}", s.replace('/', "\\")));
        }
    }
    path.to_path_buf()
}

#[cfg(not(windows))]
#[inline]
fn to_os_open_path(path: &Path) -> PathBuf {
    path.to_path_buf()
}

/// Unified volume capacity snapshot shared across ALL paths (cold MFT, warm USN, walk, bench, dry).
///
/// On Windows NTFS (when `FSCTL_GET_NTFS_VOLUME_DATA` is accessible), `used_bytes` and `free_bytes`
/// reflect true `$Bitmap` cluster allocation (`(TotalClusters - FreeClusters) * BytesPerCluster`),
/// eliminating the ~5.5 GiB baseline split between `FSCTL_GET_NTFS_VOLUME_DATA` and
/// `GetDiskFreeSpaceExW`. Meanwhile `ntfs_reserved_bytes` (`TotalReserved * BytesPerCluster`) and
/// `os_available_free_bytes` (`GetDiskFreeSpaceExW` caller-available free space) are recorded
/// alongside so low-disk checks and operator reports remain 100% transparent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VolumeSpaceStats {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub free_bytes: u64,
    pub ntfs_reserved_bytes: u64,
    pub os_available_free_bytes: u64,
    pub sampling_method: &'static str,
}

impl Default for VolumeSpaceStats {
    fn default() -> Self {
        Self {
            total_bytes: 0,
            used_bytes: 0,
            free_bytes: 0,
            ntfs_reserved_bytes: 0,
            os_available_free_bytes: 0,
            sampling_method: "unavailable",
        }
    }
}

/// Query unified volume space statistics using ONE consistent method across cold and warm paths.
#[cfg(windows)]
pub fn get_volume_space_stats_detailed(volume: &Path) -> VolumeSpaceStats {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    const GENERIC_READ: u32 = 0x8000_0000;
    const FILE_SHARE_ALL: u32 = 1 | 2 | 4;
    const OPEN_EXISTING: u32 = 3;
    const INVALID_HANDLE_VALUE: isize = -1;
    const FSCTL_GET_NTFS_VOLUME_DATA: u32 = 0x0009_0064;

    #[repr(C)]
    struct NtfsVolumeDataBuffer {
        volume_serial_number: i64,
        number_sectors: i64,
        total_clusters: i64,
        free_clusters: i64,
        total_reserved: i64,
        bytes_per_sector: u32,
        bytes_per_cluster: u32,
        bytes_per_file_record_segment: u32,
        clusters_per_file_record_segment: u32,
        mft_valid_data_length: i64,
        mft_start_lcn: i64,
        mft2_start_lcn: i64,
        mft_zone_start: i64,
        mft_zone_end: i64,
    }

    extern "system" {
        fn GetDiskFreeSpaceExW(
            lpDirectoryName: *const u16,
            lpFreeBytesAvailableToCaller: *mut u64,
            lpTotalNumberOfBytes: *mut u64,
            lpTotalNumberOfFreeBytes: *mut u64,
        ) -> i32;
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
    }

    // 1. Always query GetDiskFreeSpaceExW for OS caller-available free space (Windows Explorer view)
    //    and as the non-NTFS / non-admin fallback.
    let wide_dir: Vec<u16> = volume.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut gdf_avail = 0u64;
    let mut gdf_total = 0u64;
    let mut gdf_free = 0u64;
    let gdf_ok = unsafe {
        GetDiskFreeSpaceExW(
            wide_dir.as_ptr(),
            &mut gdf_avail,
            &mut gdf_total,
            &mut gdf_free,
        )
    } != 0;

    // 2. Prefer FSCTL_GET_NTFS_VOLUME_DATA whenever a drive letter is present and accessible so
    //    cold MFT and warm USN always reconcile against the exact same $Bitmap baseline.
    let raw = volume.to_string_lossy();
    let trimmed = raw.trim_end_matches(['\\', '/']);
    let drive_opt = if trimmed.len() >= 2 && trimmed.as_bytes()[1] == b':' {
        trimmed.chars().next()
    } else {
        None
    };

    if let Some(drv) = drive_opt {
        let vol_path = format!("\\\\.\\{}:", drv);
        let wide_vol: Vec<u16> = std::ffi::OsStr::new(&vol_path)
            .encode_wide()
            .chain(Some(0))
            .collect();
        let h = unsafe {
            CreateFileW(
                wide_vol.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_ALL,
                core::ptr::null_mut(),
                OPEN_EXISTING,
                0,
                core::ptr::null_mut(),
            )
        };
        if h != INVALID_HANDLE_VALUE {
            let mut vd = unsafe { core::mem::zeroed::<NtfsVolumeDataBuffer>() };
            let mut bytes_ret = 0u32;
            let ok = unsafe {
                DeviceIoControl(
                    h,
                    FSCTL_GET_NTFS_VOLUME_DATA,
                    core::ptr::null_mut(),
                    0,
                    &mut vd as *mut _ as *mut c_void,
                    core::mem::size_of::<NtfsVolumeDataBuffer>() as u32,
                    &mut bytes_ret,
                    core::ptr::null_mut(),
                )
            };
            unsafe {
                CloseHandle(h);
            }
            if ok != 0 && vd.bytes_per_cluster > 0 && vd.total_clusters > 0 {
                let cs = vd.bytes_per_cluster as u64;
                let total_bytes = (vd.total_clusters.max(0) as u64).saturating_mul(cs);
                let free_bytes = (vd.free_clusters.max(0) as u64).saturating_mul(cs);
                let used_bytes = total_bytes.saturating_sub(free_bytes);
                let ntfs_reserved_bytes = (vd.total_reserved.max(0) as u64).saturating_mul(cs);
                let os_available_free_bytes = if gdf_ok {
                    gdf_avail
                } else {
                    free_bytes.saturating_sub(ntfs_reserved_bytes)
                };
                return VolumeSpaceStats {
                    total_bytes,
                    used_bytes,
                    free_bytes,
                    ntfs_reserved_bytes,
                    os_available_free_bytes,
                    sampling_method: "FSCTL_GET_NTFS_VOLUME_DATA",
                };
            }
        }
    }

    if gdf_ok {
        VolumeSpaceStats {
            total_bytes: gdf_total,
            used_bytes: gdf_total.saturating_sub(gdf_free),
            free_bytes: gdf_free,
            ntfs_reserved_bytes: 0,
            os_available_free_bytes: gdf_avail,
            sampling_method: "GetDiskFreeSpaceExW",
        }
    } else {
        VolumeSpaceStats::default()
    }
}

#[cfg(not(windows))]
pub fn get_volume_space_stats_detailed(_volume: &Path) -> VolumeSpaceStats {
    VolumeSpaceStats::default()
}

/// Query `(total_bytes, used_bytes, free_bytes)` for a volume root using the unified sampler.
pub fn get_volume_space_stats(volume: &Path) -> (u64, u64, u64) {
    let st = get_volume_space_stats_detailed(volume);
    (st.total_bytes, st.used_bytes, st.free_bytes)
}

/// O(1) size probe that works even on exclusively kernel-locked Windows system files
/// (`C:\hiberfil.sys`, `C:\pagefile.sys`, `C:\swapfile.sys`).
///
/// Returns:
/// - `Some(size_bytes)` when the file exists (`> 0` or `0` for empty file)
/// - `Some(0)` when the file definitively does not exist (e.g. hibernation disabled -> no `hiberfil.sys`)
/// - `None` only when the probe itself failed due to an access/IO error
#[cfg(windows)]
pub fn probe_locked_file_size(path: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;

    const INVALID_HANDLE_VALUE: isize = -1;
    const ERROR_FILE_NOT_FOUND: u32 = 2;
    const ERROR_PATH_NOT_FOUND: u32 = 3;

    #[repr(C)]
    struct Win32FindDataW {
        dw_file_attributes: u32,
        ft_creation_time: [u32; 2],
        ft_last_access_time: [u32; 2],
        ft_last_write_time: [u32; 2],
        n_file_size_high: u32,
        n_file_size_low: u32,
        dw_reserved0: u32,
        dw_reserved1: u32,
        c_file_name: [u16; 260],
        c_alternate_file_name: [u16; 14],
    }

    extern "system" {
        fn FindFirstFileW(lpFileName: *const u16, lpFindFileData: *mut Win32FindDataW) -> isize;
        fn FindClose(hFindFile: isize) -> i32;
        fn GetLastError() -> u32;
    }

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut data = unsafe { core::mem::zeroed::<Win32FindDataW>() };
    let h = unsafe { FindFirstFileW(wide.as_ptr(), &mut data) };
    if h == INVALID_HANDLE_VALUE {
        let err = unsafe { GetLastError() };
        if err == ERROR_FILE_NOT_FOUND || err == ERROR_PATH_NOT_FOUND {
            return Some(0);
        }
        return None;
    }
    unsafe {
        FindClose(h);
    }
    Some(((data.n_file_size_high as u64) << 32) | (data.n_file_size_low as u64))
}

#[cfg(not(windows))]
pub fn probe_locked_file_size(path: &Path) -> Option<u64> {
    match fs::metadata(path) {
        Ok(m) => Some(m.len()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Some(0),
        Err(_) => None,
    }
}

/// Query the filesystem name (e.g. `"NTFS"`, `"exFAT"`, `"FAT32"`) for a volume root on Windows.
#[cfg(windows)]
pub fn get_volume_filesystem_name(volume: &Path) -> String {
    use std::os::windows::ffi::OsStrExt;
    extern "system" {
        fn GetVolumeInformationW(
            lpRootPathName: *const u16,
            lpVolumeNameBuffer: *mut u16,
            nVolumeNameSize: u32,
            lpVolumeSerialNumber: *mut u32,
            lpMaximumComponentLength: *mut u32,
            lpFileSystemFlags: *mut u32,
            lpFileSystemNameBuffer: *mut u16,
            nFileSystemNameSize: u32,
        ) -> i32;
    }
    let s = volume.to_string_lossy();
    let trimmed = s.trim_end_matches(['\\', '/']);
    let root_str = if trimmed.len() >= 2 && trimmed.as_bytes()[1] == b':' {
        format!("{}\\", &trimmed[..2])
    } else {
        s.into_owned()
    };
    let wide: Vec<u16> = std::ffi::OsStr::new(&root_str)
        .encode_wide()
        .chain(Some(0))
        .collect();
    let mut fs_buf = [0u16; 64];
    let ok = unsafe {
        GetVolumeInformationW(
            wide.as_ptr(),
            core::ptr::null_mut(),
            0,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            fs_buf.as_mut_ptr(),
            fs_buf.len() as u32,
        )
    };
    if ok != 0 {
        let len = fs_buf.iter().position(|&c| c == 0).unwrap_or(fs_buf.len());
        String::from_utf16_lossy(&fs_buf[..len])
    } else {
        "Unknown".into()
    }
}

#[cfg(not(windows))]
pub fn get_volume_filesystem_name(_volume: &Path) -> String {
    "POSIX".into()
}

/// Zero-copy read-only memory-mapped file wrapper for Windows (`CreateFileMappingW` + `MapViewOfFile`).
#[cfg(windows)]
struct MappedFile {
    ptr: *const u8,
    len: usize,
    mapping: isize,
    file: isize,
}

#[cfg(windows)]
impl MappedFile {
    fn open(path: &Path) -> io::Result<Self> {
        use std::ffi::c_void;
        use std::os::windows::ffi::OsStrExt;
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
            fn GetFileSizeEx(hFile: isize, lpFileSize: *mut i64) -> i32;
            fn CreateFileMappingW(
                hFile: isize,
                lpAttributes: *mut c_void,
                flProtect: u32,
                dwMaximumSizeHigh: u32,
                dwMaximumSizeLow: u32,
                lpName: *const u16,
            ) -> isize;
            fn MapViewOfFile(
                hFileMappingObject: isize,
                dwDesiredAccess: u32,
                dwFileOffsetHigh: u32,
                dwFileOffsetLow: u32,
                dwNumberOfBytesToMap: usize,
            ) -> *mut c_void;
            fn CloseHandle(hObject: isize) -> i32;
        }
        const GENERIC_READ: u32 = 0x8000_0000;
        const FILE_SHARE_READ: u32 = 1;
        const OPEN_EXISTING: u32 = 3;
        const FILE_FLAG_SEQUENTIAL_SCAN: u32 = 0x0800_0000;
        const PAGE_READONLY: u32 = 0x02;
        const FILE_MAP_READ: u32 = 0x0004;
        const INVALID_HANDLE_VALUE: isize = -1;

        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let file = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ,
                core::ptr::null_mut(),
                OPEN_EXISTING,
                FILE_FLAG_SEQUENTIAL_SCAN,
                core::ptr::null_mut(),
            )
        };
        if file == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let mut size: i64 = 0;
        if unsafe { GetFileSizeEx(file, &mut size) } == 0 || size <= 0 {
            unsafe {
                CloseHandle(file);
            }
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Empty or unreadable file",
            ));
        }
        let mapping = unsafe {
            CreateFileMappingW(
                file,
                core::ptr::null_mut(),
                PAGE_READONLY,
                0,
                0,
                core::ptr::null(),
            )
        };
        if mapping == 0 {
            unsafe {
                CloseHandle(file);
            }
            return Err(io::Error::last_os_error());
        }
        let view = unsafe { MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0) };
        if view.is_null() {
            unsafe {
                CloseHandle(mapping);
                CloseHandle(file);
            }
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            ptr: view as *const u8,
            len: size as usize,
            mapping,
            file,
        })
    }

    fn as_slice(&self) -> &[u8] {
        unsafe { core::slice::from_raw_parts(self.ptr, self.len) }
    }
}

#[cfg(windows)]
impl Drop for MappedFile {
    fn drop(&mut self) {
        use std::ffi::c_void;
        extern "system" {
            fn UnmapViewOfFile(lpBaseAddress: *const c_void) -> i32;
            fn CloseHandle(hObject: isize) -> i32;
        }
        unsafe {
            UnmapViewOfFile(self.ptr as *const c_void);
            CloseHandle(self.mapping);
            CloseHandle(self.file);
        }
    }
}

/// Zero-allocation extension bucket classifier (avoids 1M+ `to_lowercase()` allocations on cold MFT scan).
#[inline]
pub fn ext_bucket(name: &str) -> usize {
    let ext = match name.rsplit_once('.') {
        Some((stem, e)) if !stem.is_empty() && !e.contains('\\') && !e.contains('/') => e,
        _ => "",
    };
    if ext.is_empty()
        || ext.eq_ignore_ascii_case("dat")
        || ext.eq_ignore_ascii_case("bin")
        || ext.eq_ignore_ascii_case("cache")
        || ext.eq_ignore_ascii_case("idx")
    {
        0
    } else if ext.eq_ignore_ascii_case("tmp")
        || ext.eq_ignore_ascii_case("temp")
        || ext.eq_ignore_ascii_case("log")
        || ext.eq_ignore_ascii_case("dmp")
        || ext.eq_ignore_ascii_case("etl")
    {
        1
    } else if ext.eq_ignore_ascii_case("sqlite")
        || ext.eq_ignore_ascii_case("db")
        || ext.eq_ignore_ascii_case("ldb")
        || ext.eq_ignore_ascii_case("json")
        || ext.eq_ignore_ascii_case("ini")
        || ext.eq_ignore_ascii_case("xml")
    {
        2
    } else if ext.eq_ignore_ascii_case("exe")
        || ext.eq_ignore_ascii_case("dll")
        || ext.eq_ignore_ascii_case("sys")
    {
        3
    } else if ext.eq_ignore_ascii_case("docx")
        || ext.eq_ignore_ascii_case("pdf")
        || ext.eq_ignore_ascii_case("xlsx")
        || ext.eq_ignore_ascii_case("pptx")
        || ext.eq_ignore_ascii_case("txt")
        || ext.eq_ignore_ascii_case("md")
    {
        4
    } else if ext.eq_ignore_ascii_case("jpg")
        || ext.eq_ignore_ascii_case("jpeg")
        || ext.eq_ignore_ascii_case("png")
        || ext.eq_ignore_ascii_case("heic")
        || ext.eq_ignore_ascii_case("webp")
        || ext.eq_ignore_ascii_case("psd")
    {
        5
    } else if ext.eq_ignore_ascii_case("mp4")
        || ext.eq_ignore_ascii_case("mkv")
        || ext.eq_ignore_ascii_case("mov")
        || ext.eq_ignore_ascii_case("mp3")
        || ext.eq_ignore_ascii_case("wav")
    {
        6
    } else if ext.eq_ignore_ascii_case("zip")
        || ext.eq_ignore_ascii_case("7z")
        || ext.eq_ignore_ascii_case("rar")
        || ext.eq_ignore_ascii_case("iso")
        || ext.eq_ignore_ascii_case("msi")
    {
        7
    } else if ext.eq_ignore_ascii_case("pak")
        || ext.eq_ignore_ascii_case("sav")
        || ext.eq_ignore_ascii_case("dds")
        || ext.eq_ignore_ascii_case("wem")
    {
        8
    } else if ext.eq_ignore_ascii_case("vdi")
        || ext.eq_ignore_ascii_case("vhdx")
        || ext.eq_ignore_ascii_case("vmdk")
        || ext.eq_ignore_ascii_case("bak")
    {
        9
    } else if ext.eq_ignore_ascii_case("rs")
        || ext.eq_ignore_ascii_case("py")
        || ext.eq_ignore_ascii_case("js")
        || ext.eq_ignore_ascii_case("ts")
        || ext.eq_ignore_ascii_case("c")
        || ext.eq_ignore_ascii_case("cpp")
        || ext.eq_ignore_ascii_case("h")
    {
        10
    } else {
        15
    }
}

#[derive(Default)]
struct WalkStats {
    indexed_files: u64,
    indexed_logical_bytes: u64,
    reparse_junctions_skipped: u64,
    cloud_placeholders_skipped: u64,
    cloud_placeholder_logical_bytes: u64,
    hardlink_extra_names_deduped: u64,
    permission_denied_dirs: u64,
    directory_iteration_errors: u64,
    entry_metadata_errors: u64,
    pagefile_bytes: u64,
    hiberfil_bytes: u64,
    swapfile_bytes: u64,
    tracked_files: Vec<IndexedFileEntry>,
    #[cfg(test)]
    walk_path_witness: Option<walk_path_fixture::Probe>,
    #[cfg(all(windows, feature = "ci-walk-profile"))]
    ci_profile: Option<ci_walk_profile::WalkTiming>,
}

// Pure report construction from the observed Walk counters.
fn walk_observed_report(
    stats: &WalkStats,
    filesystem_type: String,
    target_root: String,
    mft_fallback_reason: Option<String>,
    index_schema_version: u32,
    indexed_dirs: u64,
) -> ScanCompletenessReport {
    ScanCompletenessReport {
        scan_mode: ScanMode::WalkFallback,
        base_index_mode: ScanMode::WalkFallback,
        filesystem_type,
        target_root,
        mft_fallback_reason,
        timestamp_unix: 0,
        index_schema_version,
        index_db_bytes: 0,
        indexed_dirs,
        indexed_files: stats.indexed_files,
        indexed_logical_bytes: stats.indexed_logical_bytes,
        indexed_allocated_bytes: 0,
        ntfs_metadata_files: 0,
        ntfs_metadata: Default::default(),
        reparse_junctions_skipped: stats.reparse_junctions_skipped,
        cloud_placeholders_skipped: stats.cloud_placeholders_skipped,
        cloud_placeholder_logical_bytes: stats.cloud_placeholder_logical_bytes,
        hardlink_extra_names_deduped: stats.hardlink_extra_names_deduped,
        permission_denied_dirs: stats.permission_denied_dirs,
        walk_directory_iteration_errors: Some(stats.directory_iteration_errors),
        walk_entry_metadata_errors: Some(stats.entry_metadata_errors),
        pagefile_bytes: stats.pagefile_bytes,
        hiberfil_bytes: stats.hiberfil_bytes,
        swapfile_bytes: stats.swapfile_bytes,
        ..Default::default()
    }
}

#[cfg(test)]
impl WalkStats {
    fn witnessed_accepted_file(&mut self, path: &Path, logical_len: u64) {
        if let Some(probe) = &mut self.walk_path_witness {
            probe.accepted_file(path, logical_len);
        }
    }

    fn witnessed_input_errors(&mut self, count: usize) {
        if let Some(probe) = &mut self.walk_path_witness {
            probe.record_input_errors(count);
        }
    }
}

#[inline]
fn observed_walk_entry<T>(entry: io::Result<T>, stats: &mut Option<&mut WalkStats>) -> Option<T> {
    match entry {
        Ok(entry) => Some(entry),
        Err(_) => {
            if let Some(st) = stats.as_deref_mut() {
                st.directory_iteration_errors = st.directory_iteration_errors.saturating_add(1);
                #[cfg(test)]
                st.witnessed_input_errors(1);
            }
            None
        }
    }
}

// Metadata lookup failures are distinct from errors yielded by the directory
// iterator and from a directory failing to open. Acceptance is unchanged.
#[inline]
fn observed_walk_metadata<T>(
    result: io::Result<T>,
    stats: &mut Option<&mut WalkStats>,
) -> Option<T> {
    match result {
        Ok(entry) => Some(entry),
        Err(_) => {
            if let Some(st) = stats.as_deref_mut() {
                st.entry_metadata_errors = st.entry_metadata_errors.saturating_add(1);
                #[cfg(test)]
                st.witnessed_input_errors(1);
            }
            None
        }
    }
}

#[inline]
fn is_cloud_placeholder_meta(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTR_OFFLINE: u32 = 0x1000;
        const FILE_ATTR_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
        (meta.file_attributes() & (FILE_ATTR_OFFLINE | FILE_ATTR_RECALL_ON_DATA_ACCESS)) != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

/// If the file has >1 hardlink, returns `Some(unique_file_id)` so callers can count it once.
#[inline]
fn hardlink_dedup_key(path: &Path, meta: &fs::Metadata) -> Option<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let _ = path;
        if meta.nlink() > 1 {
            // Mix device + inode into a single 64-bit key
            return Some(meta.ino() ^ (meta.dev().rotate_left(32)));
        }
        None
    }
    #[cfg(windows)]
    {
        let _ = meta;
        if let Some((frn, nlinks)) = win_get_frn_and_nlinks(path) {
            if nlinks > 1 {
                return Some(frn);
            }
        }
        None
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (path, meta);
        None
    }
}

#[derive(Clone, Copy)]
struct RegularSnapshot {
    len: u64,
    mtime_secs: Option<u64>,
    hardlink_key: Option<u64>,
}

fn stat_single_dir_tracked(
    dir: &Path,
    frn: u64,
    parent_frn: u64,
    is_root: bool,
    mut seen_hardlinks: Option<&mut FxHashSet<u64>>,
    mut stats: Option<&mut WalkStats>,
) -> io::Result<(DirAggregate, Vec<(PathBuf, u64)>)> {
    let mut agg = DirAggregate {
        frn,
        parent_frn,
        name: dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string(),
        full_path: dir.to_path_buf(),
        own_bytes: 0,
        own_files: 0,
        subtree_bytes: 0,
        subtree_files: 0,
        newest_mtime_secs: 0,
        oldest_mtime_secs: u64::MAX,
        ext_hist: [0u32; 16],
        has_cache_tag: false,
        has_executables: false,
        dirty: false,
        cached_ai: None,
    };
    let mut subdirs = Vec::new();
    let open_dir = to_os_open_path(dir);
    let rd = match ci_measure_walk!(
        stats.as_deref_mut(),
        read_dir_open,
        1,
        fs::read_dir(&open_dir)
    ) {
        Ok(r) => r,
        Err(_) => {
            if let Some(st) = stats.as_deref_mut() {
                st.permission_denied_dirs = st.permission_denied_dirs.saturating_add(1);
                #[cfg(test)]
                st.witnessed_input_errors(1);
            }
            return Ok((agg, subdirs));
        }
    };
    #[cfg(all(windows, feature = "ci-walk-profile"))]
    let (mut next_timing, capture_next) = (
        ci_walk_profile::Calls::default(),
        stats
            .as_ref()
            .and_then(|stats| stats.ci_profile.as_ref())
            .is_some_and(|probe| probe.sampling == ci_walk_profile::Sampling::Detailed),
    );
    #[cfg(all(windows, feature = "ci-walk-profile"))]
    let mut raw_read_dir = rd;
    // Includes the final EOF call. A local counter avoids tying the iterator to WalkStats.
    #[cfg(all(windows, feature = "ci-walk-profile"))]
    let rd = std::iter::from_fn(|| {
        if capture_next {
            ci_walk_profile::measure(
                Some(&mut next_timing),
                ci_walk_profile::FILE_SAMPLE_STRIDE,
                || raw_read_dir.next(),
            )
        } else {
            raw_read_dir.next()
        }
    });
    for item in rd {
        let Some(entry) = observed_walk_entry(item, &mut stats) else {
            continue;
        };
        let fname = entry.file_name();
        let canonical_child = dir.join(&fname);
        let open_child = entry.path();
        #[cfg(all(windows, feature = "ci-walk-profile"))]
        let single = {
            let volume = stats
                .as_ref()
                .and_then(|stats| stats.ci_profile.as_ref())
                .and_then(|probe| probe.volume_serial);
            // Enumeration metadata is only an eligibility hint. Never consume its size, kind,
            // attributes, mtime or identity as accepted scan evidence.
            if let Some(volume) = volume.filter(|_| ordinary_enumeration_hint(&entry)) {
                let candidate = ci_measure_walk!(
                    stats.as_deref_mut(),
                    single_handle,
                    ci_walk_profile::FILE_SAMPLE_STRIDE,
                    win_query_file_info(&open_child, WIN_NOFOLLOW)
                        .and_then(|info| projected_regular(info, volume))
                );
                if candidate.is_some() {
                    if let Some(probe) = stats.as_deref_mut().and_then(|s| s.ci_profile.as_mut()) {
                        probe.single_handle_hits += 1;
                    }
                }
                candidate
            } else {
                None
            }
        };
        #[cfg(not(all(windows, feature = "ci-walk-profile")))]
        let single: Option<RegularSnapshot> = None;

        let meta = if single.is_some() {
            None
        } else {
            let result = ci_measure_walk!(
                stats.as_deref_mut(),
                path_metadata,
                ci_walk_profile::FILE_SAMPLE_STRIDE,
                fs::symlink_metadata(&open_child)
            );
            let Some(meta) = observed_walk_metadata(result, &mut stats) else {
                continue;
            };
            if is_cloud_placeholder_meta(&meta) {
                if let Some(st) = stats.as_deref_mut() {
                    st.cloud_placeholders_skipped = st.cloud_placeholders_skipped.saturating_add(1);
                    st.cloud_placeholder_logical_bytes = st
                        .cloud_placeholder_logical_bytes
                        .saturating_add(meta.len());
                }
                continue;
            }
            if meta.file_type().is_symlink() {
                if let Some(st) = stats.as_deref_mut() {
                    st.reparse_junctions_skipped = st.reparse_junctions_skipped.saturating_add(1);
                }
                continue;
            }
            Some(meta)
        };
        if meta.as_ref().is_some_and(fs::Metadata::is_dir) {
            subdirs.push((
                canonical_child.clone(),
                ci_measure_walk!(
                    stats.as_deref_mut(),
                    directory_identity,
                    1,
                    path_to_frn(&open_child)
                ),
            ));
        } else if single.is_some() || meta.as_ref().is_some_and(fs::Metadata::is_file) {
            // Hardlink deduplication: count multi-link files ONCE across the volume.
            if let Some(seen) = seen_hardlinks.as_deref_mut() {
                let hardlink = if let Some(snapshot) = single {
                    snapshot.hardlink_key
                } else {
                    let meta = meta.as_ref().expect("legacy file metadata");
                    ci_measure_walk!(
                        stats.as_deref_mut(),
                        file_hardlink_identity,
                        ci_walk_profile::FILE_SAMPLE_STRIDE,
                        hardlink_dedup_key(&open_child, meta)
                    )
                };
                if let Some(hl_key) = hardlink {
                    if !seen.insert(hl_key) {
                        if let Some(st) = stats.as_deref_mut() {
                            st.hardlink_extra_names_deduped =
                                st.hardlink_extra_names_deduped.saturating_add(1);
                        }
                        continue;
                    }
                }
            }

            let sz = single.map_or_else(
                || meta.as_ref().expect("legacy file metadata").len(),
                |snapshot| snapshot.len,
            );
            agg.own_bytes = agg.own_bytes.saturating_add(sz);
            agg.own_files = agg.own_files.saturating_add(1);
            if let Some(st) = stats.as_deref_mut() {
                st.indexed_files = st.indexed_files.saturating_add(1);
                st.indexed_logical_bytes = st.indexed_logical_bytes.saturating_add(sz);
                #[cfg(test)]
                st.witnessed_accepted_file(&canonical_child, sz);
                if is_root {
                    let fstr = fname.to_string_lossy();
                    if fstr.eq_ignore_ascii_case("pagefile.sys") {
                        st.pagefile_bytes = st.pagefile_bytes.saturating_add(sz);
                    } else if fstr.eq_ignore_ascii_case("hiberfil.sys") {
                        st.hiberfil_bytes = st.hiberfil_bytes.saturating_add(sz);
                    } else if fstr.eq_ignore_ascii_case("swapfile.sys") {
                        st.swapfile_bytes = st.swapfile_bytes.saturating_add(sz);
                    }
                }
            }
            let mut file_mtime_secs = 0u64;
            let mtime = if let Some(snapshot) = single {
                snapshot.mtime_secs
            } else {
                meta.as_ref()
                    .expect("legacy file metadata")
                    .modified()
                    .ok()
                    .and_then(|mt| mt.duration_since(UNIX_EPOCH).ok())
                    .map(|duration| duration.as_secs())
            };
            if let Some(seconds) = mtime {
                file_mtime_secs = seconds;
                agg.newest_mtime_secs = agg.newest_mtime_secs.max(seconds);
                agg.oldest_mtime_secs = agg.oldest_mtime_secs.min(seconds);
            }
            let fstr = fname.to_string_lossy();
            if let Some(st) = stats.as_deref_mut() {
                if smart::should_track_mft_file(&fstr, sz) {
                    if let Some(cat) = smart::classify_file_candidate(&fstr, &canonical_child, sz) {
                        st.tracked_files.push(IndexedFileEntry {
                            path: canonical_child.clone(),
                            name: fstr.to_string(),
                            size_bytes: sz,
                            mtime_secs: file_mtime_secs,
                            parent_frn: frn,
                            category: cat,
                        });
                        if st.tracked_files.len() >= smart::MAX_TRACKED_FILES * 2 {
                            smart::compact_tracked_files(&mut st.tracked_files);
                        }
                    }
                }
            }
            if fstr == "CACHEDIR.TAG" {
                agg.has_cache_tag = true;
            }
            let b = ext_bucket(&fstr);
            agg.ext_hist[b] = agg.ext_hist[b].saturating_add(1);
            if b == 3 {
                agg.has_executables = true;
            }
        }
    }
    #[cfg(all(windows, feature = "ci-walk-profile"))]
    if capture_next {
        if let Some(probe) = stats.and_then(|stats| stats.ci_profile.as_mut()) {
            probe.read_dir_next.merge(next_timing);
        }
    }
    if agg.oldest_mtime_secs == u64::MAX {
        agg.oldest_mtime_secs = 0;
    }
    Ok((agg, subdirs))
}

/// Non-recursive single-directory stat used by BOTH cold walk and P3 USN incremental updater.
pub fn stat_single_dir(
    dir: &Path,
    frn: u64,
    parent_frn: u64,
) -> io::Result<(DirAggregate, Vec<(PathBuf, u64)>)> {
    stat_single_dir_tracked(dir, frn, parent_frn, false, None, None)
}

#[allow(clippy::too_many_arguments)]
fn walk_dir_rec_tracked(
    dir: &Path,
    frn: u64,
    parent_frn: u64,
    is_root: bool,
    out: &mut FxHashMap<u64, DirAggregate>,
    visited_dirs: &mut FxHashSet<u64>,
    seen_hardlinks: &mut FxHashSet<u64>,
    stats: &mut WalkStats,
) -> io::Result<()> {
    if !visited_dirs.insert(frn) {
        stats.reparse_junctions_skipped = stats.reparse_junctions_skipped.saturating_add(1);
        return Ok(());
    }
    let (agg, subdirs) = stat_single_dir_tracked(
        dir,
        frn,
        parent_frn,
        is_root,
        Some(seen_hardlinks),
        Some(stats),
    )?;
    out.insert(frn, agg);
    for (sub_path, sub_frn) in subdirs {
        walk_dir_rec_tracked(
            &sub_path,
            sub_frn,
            frn,
            false,
            out,
            visited_dirs,
            seen_hardlinks,
            stats,
        )?;
    }
    Ok(())
}

/// Returns the true 64-bit NTFS FRN on Windows (GetFileInformationByHandle) or inode on Unix.
pub fn path_to_frn(path: &Path) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let Ok(m) = fs::symlink_metadata(path) {
            return m.ino();
        }
    }
    #[cfg(windows)]
    {
        if let Some((frn, _)) = win_get_frn_and_nlinks(path) {
            return frn;
        }
    }
    // Deterministic fallback hash if handle cannot be opened
    let digest = fadda_core::sha256(path.to_string_lossy().as_bytes());
    u64::from_le_bytes(digest[0..8].try_into().unwrap())
}

#[cfg(windows)]
const WIN_BACKUP_SEMANTICS: u32 = 0x0200_0000;
#[cfg(all(windows, feature = "ci-walk-profile"))]
const WIN_NOFOLLOW: u32 = 0x0020_0000 | 0x0010_0000; // OPEN_REPARSE_POINT | OPEN_NO_RECALL
#[cfg(all(windows, feature = "ci-walk-profile"))]
const WIN_DIRECTORY: u32 = 0x10;
#[cfg(all(windows, feature = "ci-walk-profile"))]
const WIN_SPECIAL: u32 = 0x40 | 0x400 | 0x1000 | 0x40000 | 0x0040_0000;
// DEVICE | REPARSE_POINT | OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct ByHandleFileInfo {
    dw_file_attributes: u32,
    ft_creation_time: [u32; 2],
    ft_last_access_time: [u32; 2],
    ft_last_write_time: [u32; 2],
    dw_volume_serial_number: u32,
    n_file_size_high: u32,
    n_file_size_low: u32,
    n_number_of_links: u32,
    n_file_index_high: u32,
    n_file_index_low: u32,
}

#[cfg(windows)]
fn win_query_file_info(path: &Path, flags: u32) -> Option<ByHandleFileInfo> {
    use std::os::windows::ffi::OsStrExt;
    extern "system" {
        fn CreateFileW(
            lpFileName: *const u16,
            dwDesiredAccess: u32,
            dwShareMode: u32,
            lpSecurityAttributes: *mut core::ffi::c_void,
            dwCreationDisposition: u32,
            dwFlagsAndAttributes: u32,
            hTemplateFile: *mut core::ffi::c_void,
        ) -> isize;
        fn GetFileInformationByHandle(hFile: isize, lpInfo: *mut ByHandleFileInfo) -> i32;
        fn CloseHandle(hObject: isize) -> i32;
    }
    const FILE_SHARE_ALL: u32 = 1 | 2 | 4;
    const OPEN_EXISTING: u32 = 3;
    const INVALID_HANDLE_VALUE: isize = -1;
    let open_p = to_os_open_path(path);
    let wide: Vec<u16> = open_p.as_os_str().encode_wide().chain(Some(0)).collect();
    let h = unsafe {
        CreateFileW(
            wide.as_ptr(),
            0,
            FILE_SHARE_ALL,
            core::ptr::null_mut(),
            OPEN_EXISTING,
            flags,
            core::ptr::null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut info = ByHandleFileInfo::default();
    let ok = unsafe { GetFileInformationByHandle(h, &mut info) };
    unsafe {
        CloseHandle(h);
    }
    (ok != 0).then_some(info)
}

#[cfg(windows)]
fn win_get_frn_and_nlinks(path: &Path) -> Option<(u64, u32)> {
    let info = win_query_file_info(path, WIN_BACKUP_SEMANTICS)?;
    let frn = ((info.n_file_index_high as u64) << 32) | (info.n_file_index_low as u64);
    Some((frn, info.n_number_of_links))
}

#[cfg(all(windows, feature = "ci-walk-profile"))]
fn ordinary_enumeration_hint(entry: &fs::DirEntry) -> bool {
    use std::os::windows::fs::MetadataExt;
    // Cached enumeration metadata is only a reason to skip the experimental open.
    entry.metadata().is_ok_and(|meta| {
        meta.is_file() && meta.file_attributes() & (WIN_DIRECTORY | WIN_SPECIAL) == 0
    })
}

#[cfg(all(windows, feature = "ci-walk-profile"))]
fn projected_regular(info: ByHandleFileInfo, expected_volume: u32) -> Option<RegularSnapshot> {
    const WIN_UNIX_EPOCH_100NS: u64 = 116_444_736_000_000_000;
    let frn = ((info.n_file_index_high as u64) << 32) | (info.n_file_index_low as u64);
    if info.dw_file_attributes == 0
        || info.dw_file_attributes & (WIN_DIRECTORY | WIN_SPECIAL) != 0
        || info.dw_volume_serial_number != expected_volume
        || info.n_number_of_links == 0
        || frn == 0
    {
        return None;
    }
    let ticks = ((info.ft_last_write_time[1] as u64) << 32) | (info.ft_last_write_time[0] as u64);
    if ticks > i64::MAX as u64 {
        return None;
    }
    Some(RegularSnapshot {
        len: ((info.n_file_size_high as u64) << 32) | (info.n_file_size_low as u64),
        mtime_secs: ticks
            .checked_sub(WIN_UNIX_EPOCH_100NS)
            .map(|ticks| ticks / 10_000_000),
        hardlink_key: (info.n_number_of_links > 1).then_some(frn),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_v6_bytes_do_not_prove_zero_tracked_file_candidates() {
        let mut legacy = Vec::new();
        legacy.extend_from_slice(INDEX_MAGIC);
        legacy.extend_from_slice(&6u32.to_le_bytes());
        legacy.extend_from_slice(&123u64.to_le_bytes());
        legacy.extend_from_slice(&456u64.to_le_bytes());
        legacy.extend_from_slice(&789i64.to_le_bytes());
        legacy.extend_from_slice(&[0u8; 8]);
        legacy.push(ScanMode::MftDirect as u8);
        legacy.extend_from_slice(&99u64.to_le_bytes());
        legacy.extend_from_slice(&0u32.to_le_bytes());
        let sum = crc32c(&legacy);
        legacy.extend_from_slice(&sum.to_le_bytes());
        assert_eq!(legacy.len(), 61);
        let mut loaded = PersistentIndex::parse_verified_slice(&legacy).unwrap();
        assert_eq!(loaded.schema_version, 6);
        assert_eq!(
            (loaded.volume_serial, loaded.usn_journal_id, loaded.last_usn),
            (123, 456, 789)
        );
        assert_eq!(loaded.mft_total_records, 99);
        assert_eq!(loaded.base_scan_mode, ScanMode::MftDirect);
        assert_eq!(
            loaded.file_candidate_coverage(),
            FileCandidateCoverage::RequiresFullAnalysis
        );
        assert!(loaded.recorded_file_candidates().is_empty());
        // A completed empty candidate collection is distinct, not inferred from V6 bytes.
        loaded.record_file_candidates(Vec::new());
        assert_eq!(
            loaded.file_candidate_coverage(),
            FileCandidateCoverage::RecordedBounded { retained: 0 }
        );
        assert_eq!(
            PersistentIndex::parse_verified_slice(&legacy)
                .unwrap()
                .file_candidate_coverage(),
            FileCandidateCoverage::RequiresFullAnalysis
        );
    }

    use fadda_core::{AiSuggestion, FolderClass};

    #[test]
    fn frozen_walk_metadata_failure_is_not_successful_empty_root() {
        let empty = WalkStats::default();
        let mut unavailable = WalkStats::default();
        let mut success_control = WalkStats::default();
        assert_eq!(
            observed_walk_metadata(Ok(42u64), &mut Some(&mut success_control)),
            Some(42)
        );
        assert_eq!(
            observed_walk_metadata::<u64>(
                Err(io::ErrorKind::PermissionDenied.into()),
                &mut Some(&mut unavailable)
            ),
            None
        );

        let make = |stats: &WalkStats| {
            let mut rep = walk_observed_report(
                stats,
                "exFAT".into(),
                "synthetic-root".into(),
                None,
                INDEX_SCHEMA_VERSION,
                1,
            );
            rep.record_volume_baselines(8192, 4096, 4096, 4096, 4096);
            rep
        };
        let clean = make(&empty);
        let failure = make(&unavailable);
        assert_eq!(clean.indexed_dirs, 1);
        assert_eq!(failure.indexed_dirs, 1);
        assert_eq!(clean.indexed_files, 0);
        assert_eq!(failure.indexed_files, 0);
        assert_eq!(clean.indexed_logical_bytes, 0);
        assert_eq!(failure.indexed_logical_bytes, 0);
        assert_eq!(failure.permission_denied_dirs, 0);
        assert_eq!(failure.walk_directory_iteration_errors, Some(0));
        let clean_status = clean.arabic_status_line();
        let failure = ScanCompletenessReport::from_json(&failure.to_json()).unwrap();
        let fault_status = failure.arabic_status_line();
        let cli = failure.format_cli_report();
        let cli_walk: Vec<_> = cli
            .lines()
            .filter(|line| {
                line.contains("Walk directory iteration errors")
                    || line.contains("Walk entry metadata errors")
                    || line.contains("Allocation basis")
            })
            .collect();
        println!(
            "WALK_METADATA_FROZEN clean={clean_status:?} fault={fault_status:?} cli={cli_walk:?}"
        );
        println!("WALK_METADATA_ACCEPTANCE empty_partial={} fault_partial={} cli_partial={} fault_ratio={}",
            clean_status.starts_with("فحص جزئي"), fault_status.starts_with("فحص جزئي"),
            cli.contains("walk coverage is partial"), fault_status.contains('%'));
        assert!(!clean_status.starts_with("فحص جزئي"));
        assert!(clean_status.contains("0 ملف"));
        assert!(clean_status.contains("التخصيص غير مقاس"));
        assert!(
            fault_status.starts_with("فحص جزئي"),
            "entry metadata failure not accounted"
        );
        assert!(fault_status.contains("ملفات مرصودة: 0"));
        assert!(fault_status.contains("التخصيص غير مقاس"));
        assert!(!fault_status.contains('%'));
        assert!(cli.contains("walk coverage is partial"));
        assert!(cli.contains("Allocation basis: unavailable"));
    }

    #[test]
    fn walk_metadata_error_counter_is_separate_and_preserves_observed_exclusions() {
        let mut stats = WalkStats::default();
        let observed = [
            Ok(5u64),
            Err(io::ErrorKind::PermissionDenied.into()),
            Ok(7),
            Err(io::ErrorKind::NotFound.into()),
        ]
        .into_iter()
        .filter_map(|result| observed_walk_metadata(result, &mut Some(&mut stats)))
        .collect::<Vec<_>>();
        assert_eq!(observed, [5, 7]);
        assert_eq!(stats.entry_metadata_errors, 2);
        assert_eq!(stats.directory_iteration_errors, 0);
        assert_eq!(stats.permission_denied_dirs, 0);
        assert_eq!(
            observed_walk_entry::<u64>(
                Err(io::ErrorKind::PermissionDenied.into()),
                &mut Some(&mut stats)
            ),
            None
        );
        assert_eq!(stats.directory_iteration_errors, 1);
        assert_eq!(stats.entry_metadata_errors, 2);
        // Synthetic already-observed non-metadata counters; no traversal or actual paths.
        stats.permission_denied_dirs = 1;
        stats.indexed_files = 2;
        stats.indexed_logical_bytes = 12;
        stats.reparse_junctions_skipped = 1;
        stats.cloud_placeholders_skipped = 2;
        stats.cloud_placeholder_logical_bytes = 128;
        stats.hardlink_extra_names_deduped = 3;
        let report = walk_observed_report(
            &stats,
            "exFAT".into(),
            "synthetic-root".into(),
            None,
            INDEX_SCHEMA_VERSION,
            1,
        );
        let report = ScanCompletenessReport::from_json(&report.to_json()).unwrap();
        assert_eq!(report.walk_entry_metadata_errors, Some(2));
        assert_eq!(report.walk_directory_iteration_errors, Some(1));
        assert_eq!(report.permission_denied_dirs, 1);
        assert_eq!(report.indexed_files, 2);
        assert_eq!(report.indexed_logical_bytes, 12);
        assert_eq!(report.reparse_junctions_skipped, 1);
        assert_eq!(report.cloud_placeholders_skipped, 2);
        assert_eq!(report.cloud_placeholder_logical_bytes, 128);
        assert_eq!(report.hardlink_extra_names_deduped, 3);
        let status = report.arabic_status_line();
        assert!(status.starts_with("فحص جزئي"));
        assert!(status.contains("مجلدات لم تُفحص: 1"));
        assert!(status.contains("أخطاء قراءة مدخلات المجلدات: 1"));
        assert!(status.contains("أخطاء قراءة خصائص المدخلات: 2"));
        assert!(status.contains("ملفات مرصودة: 2"));
        assert!(!status.contains('%'));
        assert!(report
            .format_cli_report()
            .contains("Walk entry metadata errors: 2"));

        let exclusions_only = WalkStats {
            reparse_junctions_skipped: 1,
            cloud_placeholders_skipped: 2,
            cloud_placeholder_logical_bytes: 128,
            hardlink_extra_names_deduped: 3,
            ..Default::default()
        };
        let report = walk_observed_report(
            &exclusions_only,
            "exFAT".into(),
            "synthetic-root".into(),
            None,
            INDEX_SCHEMA_VERSION,
            1,
        );
        assert_eq!(report.walk_entry_metadata_errors, Some(0));
        assert_eq!(report.walk_directory_iteration_errors, Some(0));
        assert_eq!(report.permission_denied_dirs, 0);
        assert_eq!(report.reparse_junctions_skipped, 1);
        assert_eq!(report.cloud_placeholders_skipped, 2);
        assert_eq!(report.hardlink_extra_names_deduped, 3);
        // Existing intentional skip/alias classification is not changed by this counter.
        assert!(!report.arabic_status_line().starts_with("فحص جزئي"));

        stats.entry_metadata_errors = u64::MAX;
        assert_eq!(
            observed_walk_metadata::<u64>(
                Err(io::ErrorKind::NotFound.into()),
                &mut Some(&mut stats)
            ),
            None
        );
        assert_eq!(stats.entry_metadata_errors, u64::MAX);
        assert_eq!(
            observed_walk_metadata::<u64>(Err(io::ErrorKind::NotFound.into()), &mut None),
            None
        );
        println!("WALK_METADATA_COUNTER metadata_failures=2 iterator_failures=1 open_failures=1 accepted_observations=2 logical_bytes=12 exclusion_alias_counts_preserved=true saturation=true no_stats_path=true");
    }

    #[test]
    fn walk_iteration_error_preserves_observed_entries_and_not_open_failure_count() {
        let mut clean_stats = WalkStats::default();
        let mut interrupted_stats = WalkStats::default();
        let a = ("A", 5u64);
        let b = ("B", 7u64);

        let clean: Vec<_> = [Ok(a), Ok(b)]
            .into_iter()
            .filter_map(|item| observed_walk_entry(item, &mut Some(&mut clean_stats)))
            .collect();
        let interrupted: Vec<_> = [Ok(a), Err(io::ErrorKind::PermissionDenied.into()), Ok(b)]
            .into_iter()
            .filter_map(|item| observed_walk_entry(item, &mut Some(&mut interrupted_stats)))
            .collect();

        assert_eq!(clean, vec![a, b]);
        assert_eq!(interrupted, clean);
        assert_eq!(clean_stats.directory_iteration_errors, 0);
        assert_eq!(interrupted_stats.directory_iteration_errors, 1);
        assert_eq!(clean_stats.permission_denied_dirs, 0);
        assert_eq!(interrupted_stats.permission_denied_dirs, 0);
    }

    #[test]
    fn schema_v6_persists_scan_mode_topological_paths_sparse_hist_cached_ai_and_detects_corruption()
    {
        let tmp = std::env::temp_dir().join("fadda_idx_v6_test.db");
        let _ = fs::remove_file(&tmp);

        let mut idx = PersistentIndex::new(0x1122, 99, 500);
        idx.base_scan_mode = ScanMode::MftDirect;
        idx.mft_total_records = 750_000;
        idx.sync_model_sha("0123456789abcdef000000000000000000000000000000000000000000000000");

        let root = DirAggregate {
            frn: 5,
            parent_frn: 5,
            name: String::new(),
            full_path: PathBuf::from("C:\\Users\\Test\\AppData\\Local\\App"),
            own_bytes: 0,
            own_files: 0,
            subtree_bytes: 2_000_000,
            subtree_files: 50,
            newest_mtime_secs: 1_700_000_000,
            oldest_mtime_secs: 1_699_000_000,
            ext_hist: [0; 16],
            has_cache_tag: false,
            has_executables: false,
            dirty: false,
            cached_ai: None,
        };
        let mut child = DirAggregate {
            frn: 42,
            parent_frn: 5,
            name: "Cache".into(),
            full_path: PathBuf::from("C:\\Users\\Test\\AppData\\Local\\App\\Cache"),
            own_bytes: 2_000_000,
            own_files: 50,
            subtree_bytes: 2_000_000,
            subtree_files: 50,
            newest_mtime_secs: 1_700_000_000,
            oldest_mtime_secs: 1_699_000_000,
            ext_hist: [40, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            has_cache_tag: true,
            has_executables: false,
            dirty: false,
            cached_ai: None,
        };
        let sug = AiSuggestion {
            probs: [0.99, 0.01, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            top_class: FolderClass::Cache,
            top_confidence: 0.99,
            junk_confidence: 0.995,
            veto_confidence: 0.001,
            abstained: false,
            explanation_ar: String::new(),
            explanation_en: String::new(),
        };
        child.cached_ai = Some(CachedAiVerdict::from_suggestion(&child, &sug));
        idx.nodes.insert(5, root);
        idx.nodes.insert(42, child);

        idx.save_atomic(&tmp).unwrap();
        let mut loaded = PersistentIndex::load_verified(&tmp).unwrap();
        assert_eq!(loaded.base_scan_mode, ScanMode::MftDirect);
        assert_eq!(loaded.mft_total_records, 750_000);
        let n = &loaded.nodes[&42];
        assert_eq!(
            n.full_path,
            PathBuf::from("C:\\Users\\Test\\AppData\\Local\\App").join("Cache")
        );
        assert_eq!(n.ext_hist[0], 40);
        assert_eq!(n.ext_hist[1], 10);
        let cai = n.cached_ai.expect("cached_ai must survive round-trip");
        assert!(cai.is_valid_for(n));
        assert_eq!(cai.top_class, FolderClass::Cache as u8);
        assert_eq!(cai.junk_conf_bp, 9950);

        // Changing model hash invalidates cached AI verdicts
        assert!(loaded
            .sync_model_sha("fedcba9876543210000000000000000000000000000000000000000000000000"));
        assert!(loaded.nodes[&42].cached_ai.is_none());

        // Flip a byte -> CRC32C must fail closed
        let mut raw = fs::read(&tmp).unwrap();
        raw[10] ^= 0xFF;
        fs::write(&tmp, &raw).unwrap();
        assert!(PersistentIndex::load_verified(&tmp).is_err());

        let _ = fs::remove_file(&tmp);
    }

    #[cfg(all(windows, feature = "ci-walk-profile"))]
    fn fixture_info(attributes: u32, volume: u32, links: u32, filetime: u64) -> ByHandleFileInfo {
        ByHandleFileInfo {
            dw_file_attributes: attributes,
            dw_volume_serial_number: volume,
            n_file_index_high: 1,
            n_file_index_low: 20,
            n_number_of_links: links,
            n_file_size_high: 1,
            n_file_size_low: 7,
            ft_last_write_time: [filetime as u32, (filetime >> 32) as u32],
            ..ByHandleFileInfo::default()
        }
    }

    #[cfg(all(windows, feature = "ci-walk-profile"))]
    #[test]
    fn walk_single_handle_projects_ordinary_file_size_time_and_dedup_key() {
        let time = 116_444_736_023_456_789; // 2.3456789 s after UNIX_EPOCH.
        let row = projected_regular(fixture_info(0x80, 23, 2, time), 23).unwrap();
        assert_eq!(row.len, (1 << 32) + 7);
        assert_eq!(row.mtime_secs, Some(2));
        assert_eq!(row.hardlink_key, Some((1 << 32) + 20));
        let ordinary = projected_regular(fixture_info(0x20, 23, 1, 0), 23).unwrap();
        assert_eq!(ordinary.mtime_secs, None);
        assert_eq!(ordinary.hardlink_key, None);
    }

    #[cfg(all(windows, feature = "ci-walk-profile"))]
    #[test]
    fn walk_single_handle_rejects_nonordinary_or_unverified_metadata() {
        for flags in [0x10, 0x40, 0x400, 0x1000, 0x40000, 0x0040_0000] {
            assert!(projected_regular(fixture_info(0x80 | flags, 23, 1, 0), 23).is_none());
        }
        assert!(projected_regular(fixture_info(0x80, 24, 1, 0), 23).is_none());
        assert!(projected_regular(fixture_info(0x80, 23, 0, 0), 23).is_none());
    }

    #[test]
    fn fallback_walk_deduplicates_hardlinks_and_skips_symlinks_without_loops() {
        let base = std::env::temp_dir().join("fadda_walk_completeness_test");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("dir_a")).unwrap();
        fs::create_dir_all(base.join("dir_b")).unwrap();

        let f1 = base.join("dir_a/shared.bin");
        fs::write(&f1, vec![0xABu8; 8192]).unwrap();
        let f2 = base.join("dir_b/shared_hardlink.bin");
        fs::hard_link(&f1, &f2).unwrap();

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&base, base.join("dir_a/loop_link")).unwrap();
        }

        let (idx, rep) = PersistentIndex::build_from_walk_with_report(
            &base,
            1,
            0,
            0,
            Some("test fallback".into()),
        )
        .unwrap();

        let root_frn = path_to_frn(&base);
        assert_eq!(rep.scan_mode, ScanMode::WalkFallback);
        assert_eq!(rep.indexed_files, 1, "Hardlinked file must be counted ONCE");
        assert_eq!(rep.indexed_logical_bytes, 8192);
        assert_eq!(rep.hardlink_extra_names_deduped, 1);
        assert_eq!(idx.nodes[&root_frn].subtree_bytes, 8192);
        #[cfg(unix)]
        assert!(
            rep.reparse_junctions_skipped >= 1,
            "Symlink loop must be skipped and counted"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn volume_sampler_returns_one_consistent_reading_across_wrappers() {
        let p = Path::new(".");
        let detailed = get_volume_space_stats_detailed(p);
        let tuple = get_volume_space_stats(p);
        assert_eq!(
            tuple,
            (
                detailed.total_bytes,
                detailed.used_bytes,
                detailed.free_bytes
            )
        );
        assert!(!detailed.sampling_method.is_empty());
        assert_eq!(
            detailed.used_bytes.saturating_add(detailed.free_bytes),
            detailed.total_bytes
        );
    }

    #[test]
    fn probe_locked_file_size_distinguishes_present_and_absent_files() {
        let dir = std::env::temp_dir().join("fadda_probe_os_file_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let hiber = dir.join("hiberfil.sys");
        assert_eq!(
            probe_locked_file_size(&hiber),
            Some(0),
            "Absent hiberfil.sys must report Some(0)"
        );
        fs::write(&hiber, vec![0xAAu8; 4096]).unwrap();
        assert_eq!(
            probe_locked_file_size(&hiber),
            Some(4096),
            "Existing hiberfil.sys must report its exact byte size"
        );
        fs::remove_file(&hiber).unwrap();
        assert_eq!(
            probe_locked_file_size(&hiber),
            Some(0),
            "Removed hiberfil.sys must return to Some(0)"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
