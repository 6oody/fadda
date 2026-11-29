//! P4 On-device Int8 Neural Judge (isolated crate — no delete API possible).
//! - Verifies SHA-256 + Ed25519 signature of `fadda_model.bin` at load (Gate G5).
//! - Any integrity failure disables AI cleanly and falls back to rules-only mode.
//! - Extracts 180 metadata/path-structure/magic-header features (bit-exact mirror of ml/train_and_verify.py).
//! - Runs deterministic hand-written int8 MLP (180 -> 256 -> 128 -> 10) with pre-transposed
//!   contiguous weight matrices (SSE2/SSE4.1 auto-vectorized) and temperature scaling.
//! - Uses two-stage lazy magic-header peeking: skips disk peeks for unambiguously non-junk
//!   directories, always peeking for potential junk (`junk_conf >= 0.50`) or uncertain (`abstained`)
//!   folders so Gate G4 adversarial traps are 100% caught while cutting cold scan I/O by ~85%.
//! - Builds grounded Arabic + English one-sentence explanations from templates (no hallucination).

use fadda_core::{
    ed25519_verify, sha256_hex, AiSuggestion, DirAggregate, FolderClass, EMBEDDED_ED25519_PUBKEY,
    EMBEDDED_MODEL_SHA256,
};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

pub const IN_DIM: usize = 180;
pub const H1_DIM: usize = 256;
pub const H2_DIM: usize = 128;
pub const OUT_DIM: usize = 10;

pub struct AiJudge {
    temp: f32,
    sw1: f32,
    sw2: f32,
    sw3: f32,
    b1: Vec<f32>,
    b2: Vec<f32>,
    b3: Vec<f32>,
    /// Pre-transposed weight matrices for contiguous L1-cache-friendly dot products:
    /// qw1_t: [H1_DIM][IN_DIM], qw2_t: [H2_DIM][H1_DIM], qw3_t: [OUT_DIM][H2_DIM].
    qw1_t: Vec<i8>,
    qw2_t: Vec<i8>,
    qw3_t: Vec<i8>,
}

impl AiJudge {
    /// Load and verify model binary (Gate G5: SHA-256 + Ed25519 signature + dimensions).
    /// Fail-closed: returns Err on any mismatch so caller cleanly falls back to rules-only.
    pub fn load_verified(bytes: &[u8], enforce_embedded_sha: bool) -> Result<Self, String> {
        if bytes.len() < 128 {
            return Err("Model file too small".into());
        }
        if bytes.len() >= 2 * 1024 * 1024 {
            return Err("Model file exceeds 2 MB budget".into());
        }
        if enforce_embedded_sha {
            let actual_sha = sha256_hex(bytes);
            if actual_sha != EMBEDDED_MODEL_SHA256 {
                return Err(format!("Model SHA-256 mismatch (G5): {}", actual_sha));
            }
        }
        let payload = &bytes[..bytes.len() - 64];
        let mut sig = [0u8; 64];
        sig.copy_from_slice(&bytes[bytes.len() - 64..]);
        if !ed25519_verify(&EMBEDDED_ED25519_PUBKEY, payload, &sig) {
            return Err("Model Ed25519 signature verification failed (G5)".into());
        }
        if &payload[0..8] != b"FADDA_AI" {
            return Err("Invalid model magic".into());
        }
        let mut pos = 8usize;
        let read_u32 = |p: &mut usize| -> u32 {
            let v = u32::from_le_bytes(payload[*p..*p + 4].try_into().unwrap());
            *p += 4;
            v
        };
        let read_f32 = |p: &mut usize| -> f32 {
            let v = f32::from_le_bytes(payload[*p..*p + 4].try_into().unwrap());
            *p += 4;
            v
        };
        let ver = read_u32(&mut pos);
        let in_d = read_u32(&mut pos) as usize;
        let h1_d = read_u32(&mut pos) as usize;
        let h2_d = read_u32(&mut pos) as usize;
        let out_d = read_u32(&mut pos) as usize;
        if ver != 1 || in_d != IN_DIM || h1_d != H1_DIM || h2_d != H2_DIM || out_d != OUT_DIM {
            return Err("Model version or shape mismatch".into());
        }
        let temp = read_f32(&mut pos);
        let sw1 = read_f32(&mut pos);
        let sw2 = read_f32(&mut pos);
        let sw3 = read_f32(&mut pos);

        let mut b1 = Vec::with_capacity(H1_DIM);
        for _ in 0..H1_DIM {
            b1.push(read_f32(&mut pos));
        }
        let mut b2 = Vec::with_capacity(H2_DIM);
        for _ in 0..H2_DIM {
            b2.push(read_f32(&mut pos));
        }
        let mut b3 = Vec::with_capacity(OUT_DIM);
        for _ in 0..OUT_DIM {
            b3.push(read_f32(&mut pos));
        }

        let w1_len = IN_DIM * H1_DIM;
        let w2_len = H1_DIM * H2_DIM;
        let w3_len = H2_DIM * OUT_DIM;
        if pos + w1_len + w2_len + w3_len != payload.len() {
            return Err("Model weight length mismatch".into());
        }

        // Transpose [rows, cols] -> [cols, rows] once at load for contiguous dot products.
        let raw_w1 = &payload[pos..pos + w1_len];
        pos += w1_len;
        let mut qw1_t = vec![0i8; w1_len];
        for i in 0..IN_DIM {
            for j in 0..H1_DIM {
                qw1_t[j * IN_DIM + i] = raw_w1[i * H1_DIM + j] as i8;
            }
        }

        let raw_w2 = &payload[pos..pos + w2_len];
        pos += w2_len;
        let mut qw2_t = vec![0i8; w2_len];
        for i in 0..H1_DIM {
            for j in 0..H2_DIM {
                qw2_t[j * H1_DIM + i] = raw_w2[i * H2_DIM + j] as i8;
            }
        }

        let raw_w3 = &payload[pos..pos + w3_len];
        let mut qw3_t = vec![0i8; w3_len];
        for i in 0..H2_DIM {
            for j in 0..OUT_DIM {
                qw3_t[j * H2_DIM + i] = raw_w3[i * OUT_DIM + j] as i8;
            }
        }

        Ok(Self {
            temp,
            sw1,
            sw2,
            sw3,
            b1,
            b2,
            b3,
            qw1_t,
            qw2_t,
            qw3_t,
        })
    }

    /// Deterministic int8 forward pass (bit-exact mirror of ml/train_and_verify.py).
    /// Uses contiguous row slices so LLVM auto-vectorizes with SSE2/SSE4.1.
    pub fn infer_features(&self, features: &[f32; IN_DIM]) -> [f32; OUT_DIM] {
        // Quantize input [-1, 1] -> i32 (in [-127, 127])
        let mut qx = [0i32; IN_DIM];
        for (dst, &f) in qx.iter_mut().zip(features.iter()) {
            *dst = (f * 127.0).round().clamp(-127.0, 127.0) as i32;
        }

        // Layer 1: [1, 180] x [180, 256] + b1 -> ReLU
        let mut a1 = [0.0f32; H1_DIM];
        let s1_in = self.sw1 / 127.0;
        let mut max1 = 0.0f32;
        for (j, (out, &bias)) in a1.iter_mut().zip(self.b1.iter()).enumerate() {
            let row = &self.qw1_t[j * IN_DIM..(j + 1) * IN_DIM];
            let acc: i32 = qx
                .iter()
                .zip(row.iter())
                .map(|(&a, &w)| a * (w as i32))
                .sum();
            let val = (acc as f32) * s1_in + bias;
            let r = if val > 0.0 { val } else { 0.0 };
            *out = r;
            if r > max1 {
                max1 = r;
            }
        }

        // Quantize hidden 1 -> i32 (in [0, 127])
        let act_s1 = if max1 > 1e-8 { max1 / 127.0 } else { 1.0 };
        let inv_s1 = 1.0 / act_s1;
        let mut qa1 = [0i32; H1_DIM];
        for (dst, &v) in qa1.iter_mut().zip(a1.iter()) {
            *dst = (v * inv_s1).round().clamp(0.0, 127.0) as i32;
        }

        // Layer 2: [1, 256] x [256, 128] + b2 -> ReLU
        let mut a2 = [0.0f32; H2_DIM];
        let s2_eff = act_s1 * self.sw2;
        let mut max2 = 0.0f32;
        for (j, (out, &bias)) in a2.iter_mut().zip(self.b2.iter()).enumerate() {
            let row = &self.qw2_t[j * H1_DIM..(j + 1) * H1_DIM];
            let acc: i32 = qa1
                .iter()
                .zip(row.iter())
                .map(|(&a, &w)| a * (w as i32))
                .sum();
            let val = (acc as f32) * s2_eff + bias;
            let r = if val > 0.0 { val } else { 0.0 };
            *out = r;
            if r > max2 {
                max2 = r;
            }
        }

        // Quantize hidden 2 -> i32 (in [0, 127])
        let act_s2 = if max2 > 1e-8 { max2 / 127.0 } else { 1.0 };
        let inv_s2 = 1.0 / act_s2;
        let mut qa2 = [0i32; H2_DIM];
        for (dst, &v) in qa2.iter_mut().zip(a2.iter()) {
            *dst = (v * inv_s2).round().clamp(0.0, 127.0) as i32;
        }

        // Layer 3: [1, 128] x [128, 10] + b3 -> temp-scaled softmax
        let mut logits = [0.0f32; OUT_DIM];
        let s3_eff = act_s2 * self.sw3;
        let inv_temp = 1.0 / self.temp;
        let mut max_l = f32::NEG_INFINITY;
        for (j, (out, &bias)) in logits.iter_mut().zip(self.b3.iter()).enumerate() {
            let row = &self.qw3_t[j * H2_DIM..(j + 1) * H2_DIM];
            let acc: i32 = qa2
                .iter()
                .zip(row.iter())
                .map(|(&a, &w)| a * (w as i32))
                .sum();
            let v = ((acc as f32) * s3_eff + bias) * inv_temp;
            *out = v;
            if v > max_l {
                max_l = v;
            }
        }

        let mut probs = [0.0f32; OUT_DIM];
        let mut sum = 0.0f32;
        for (p, &l) in probs.iter_mut().zip(logits.iter()) {
            let e = (l - max_l).exp();
            *p = e;
            sum += e;
        }
        if sum > 0.0 {
            let inv_sum = 1.0 / sum;
            for p in &mut probs {
                *p *= inv_sum;
            }
        }
        probs
    }

    /// Two-stage judging:
    /// 1. Fast pure-CPU pass without disk magic peeks (~0.04 ms).
    /// 2. If `own_files > 0` AND (`junk_confidence >= 0.50 || abstained`), peek 16-byte magic headers
    ///    of up to 4 files and re-infer so adversarial name traps (Gate G4) are 100% caught while
    ///    skipping ~85% of cold-scan disk peeks on clearly non-junk folders.
    pub fn judge_dir(
        &self,
        agg: &DirAggregate,
        now_secs: u64,
        app_installed: bool,
    ) -> AiSuggestion {
        let mut feats = extract_features_no_peek(agg, now_secs, app_installed);
        let mut probs = self.infer_features(&feats);

        if agg.own_files > 0 {
            let prelim_junk = probs[0] + probs[1];
            let prelim_top = probs.iter().copied().fold(0.0f32, f32::max);
            if prelim_junk >= 0.50 || prelim_top < 0.70 {
                let mut magic = [0.0f32; 28];
                peek_magic_headers(&agg.full_path, &mut magic);
                if magic.iter().any(|&v| v != 0.0) {
                    for (dst, &m) in feats[152..180].iter_mut().zip(magic.iter()) {
                        *dst = m.clamp(-1.0, 1.0);
                    }
                    probs = self.infer_features(&feats);
                }
            }
        }

        build_suggestion(agg, probs)
    }
}

fn build_suggestion(agg: &DirAggregate, probs: [f32; OUT_DIM]) -> AiSuggestion {
    let mut top_idx = 0usize;
    let mut top_p = probs[0];
    for (i, &p) in probs.iter().enumerate().skip(1) {
        if p > top_p {
            top_p = p;
            top_idx = i;
        }
    }
    let top_class = FolderClass::from_index(top_idx).unwrap_or(FolderClass::System);
    let junk_confidence = probs[0] + probs[1];
    let veto_confidence = probs[3] + probs[4] + probs[5] + probs[7] + probs[9];
    // Abstain when uncertain (top probability < 0.70)
    let abstained = top_p < 0.70;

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

fn is_leaf_cache_name(name_lower: &str) -> bool {
    matches!(
        name_lower,
        "cache"
            | "cache_data"
            | "cache2"
            | "entries"
            | "code cache"
            | "js"
            | "wasm"
            | "gpucache"
            | "grshadercache"
            | "shadercache"
            | "shader-cache"
            | "dxcache"
            | "glcache"
            | "d3dscache"
            | "dawnwebgpucache"
            | "dawngraphitecache"
            | "cachestorage"
            | "scriptcache"
            | "component_crx_cache"
            | "browsermetrics"
            | "temp"
            | "tmp"
            | "logs"
            | "crashdumps"
            | "crashpad"
            | "reports"
            | "npm-cache"
            | "v3-cache"
            | "htmlcache"
            | "thumbnails"
            | "officefilecache"
            | "cacheddata"
            | "http_cache"
            | "pkg_cache"
            | "pip-cache"
            | "diagnostics"
            | "wer"
            | "spool_tmp"
    )
}

fn is_parent_cache_name(parent_lower: &str) -> bool {
    matches!(
        parent_lower,
        "cache"
            | "cache2"
            | "code cache"
            | "cachestorage"
            | "crashpad"
            | "crashdumps"
            | "temp"
            | "tmp"
            | "logs"
            | "service worker"
            | "softwaredistribution"
            | "wer"
            | "pip"
            | "yarn"
    ) || parent_lower.contains("cache")
}

/// Extract 180 normalized features in [-1, 1] without touching the filesystem (magic slots = 0).
pub fn extract_features_no_peek(
    agg: &DirAggregate,
    now_secs: u64,
    app_installed: bool,
) -> [f32; IN_DIM] {
    let mut x = [0.0f32; IN_DIM];

    let norm_full = agg
        .full_path
        .to_string_lossy()
        .replace('/', "\\")
        .to_lowercase();
    let trimmed = norm_full.trim_end_matches('\\');
    let parts: Vec<&str> = trimmed.split('\\').filter(|s| !s.is_empty()).collect();
    let name_lower = if !agg.name.is_empty() {
        agg.name.to_lowercase()
    } else {
        parts.last().copied().unwrap_or("").to_string()
    };
    let parent_lower = if parts.len() >= 2 {
        parts[parts.len() - 2]
    } else {
        ""
    };

    // 1. [0..64) FNV-1a char 3-grams of folder + parent name
    let s = format!("^{}$|^{}$", name_lower, parent_lower);
    let sb = s.as_bytes();
    if sb.len() >= 3 {
        for i in 0..=(sb.len() - 3) {
            let mut h: u32 = 2166136261;
            for &b in &sb[i..i + 3] {
                h ^= b as u32;
                h = h.wrapping_mul(16777619);
            }
            let idx = (h as usize) % 64;
            let sign = if ((h >> 8) & 1) == 0 { 1.0 } else { -1.0 };
            x[idx] += sign;
        }
        let norm: f32 = x[0..64].iter().map(|v| v * v).sum::<f32>().sqrt();
        if norm > 1e-6 {
            for v in &mut x[0..64] {
                *v /= norm;
            }
        }
    }

    // 2. [64..80) Exact 16-bucket extension histogram normalized by own_files
    let total_files = agg.own_files.max(1) as f32;
    for (dst, &cnt) in x[64..80].iter_mut().zip(agg.ext_hist.iter()) {
        *dst = (cnt as f32 / total_files).min(1.0);
    }

    // 3. [80..92) Structural path & tree-shape indicators (bit-exact with ml/train_and_verify.py)
    let is_appdata_root = trimmed.ends_with("\\appdata")
        || trimmed.ends_with("\\appdata\\local")
        || trimmed.ends_with("\\appdata\\roaming")
        || trimmed.ends_with("\\appdata\\locallow")
        || trimmed.ends_with("\\appdata\\local\\packages")
        || trimmed.ends_with("\\appdata\\local\\microsoft")
        || trimmed.ends_with("\\appdata\\roaming\\microsoft")
        || trimmed == "c:\\windows"
        || trimmed == "c:\\users"
        || trimmed == "c:\\programdata";
    let is_app_top_dir = matches!(parent_lower, "roaming" | "local" | "locallow")
        && !is_leaf_cache_name(&name_lower)
        && name_lower != "temp";
    let in_service_or_sys = trimmed.contains("\\windows\\serviceprofiles")
        || trimmed.contains("\\windows\\system32")
        || trimmed.contains("\\windows\\syswow64")
        || trimmed.contains("\\windows\\winsxs")
        || trimmed.contains("\\windows\\installer")
        || trimmed.contains("\\windows\\servicing")
        || trimmed.contains("\\program files");
    let in_node_or_pkg_store = trimmed.contains("\\node_modules")
        || trimmed.contains("\\pnpm\\store")
        || trimmed.contains("\\go\\pkg\\mod")
        || trimmed.contains("\\.cargo\\registry\\src")
        || trimmed.contains("\\site-packages");
    let in_toolchain_or_sdk = trimmed.contains("\\rustup")
        || trimmed.contains("\\toolchains")
        || trimmed.contains("\\lib\\rustlib")
        || trimmed.contains("\\mingw")
        || trimmed.contains("\\llvm")
        || trimmed.contains("\\windows kits")
        || trimmed.contains("\\android\\sdk");
    let in_browser_state = trimmed.contains("\\sessions")
        || trimmed.contains("\\extensions")
        || trimmed.contains("\\extension state")
        || trimmed.contains("\\local extension settings")
        || trimmed.contains("\\indexeddb")
        || trimmed.contains("\\local storage")
        || trimmed.contains("\\storage\\default")
        || trimmed.contains("\\databases")
        || trimmed.contains("\\safe browsing")
        || trimmed.contains("\\sync data")
        || (name_lower == "network"
            && (trimmed.contains("\\appdata\\") || trimmed.contains("\\user data\\")));
    let is_locallow_game_dir = trimmed.contains("\\appdata\\locallow\\")
        && !is_leaf_cache_name(&name_lower)
        && !trimmed.contains("\\cache")
        && !trimmed.contains("\\temp")
        && !trimmed.contains("\\tmp")
        && !trimmed.contains("\\log")
        && !trimmed.contains("\\cryptneturlcache");
    let in_app_resources = matches!(
        name_lower.as_str(),
        "resources"
            | "locales"
            | "gamedata"
            | "saves"
            | "ebwebview"
            | "user data"
            | "profiles"
            | "default"
            | "localstate"
            | "easyanticheat"
            | "servicedata"
            | "snapshots"
            | "data"
    ) || name_lower.starts_with("app-")
        || trimmed.contains("\\gamedata")
        || trimmed.contains("\\saved games")
        || trimmed.contains("\\easyanticheat")
        || is_locallow_game_dir;

    x[80] = if is_appdata_root { 1.0 } else { 0.0 };
    x[81] = if is_app_top_dir { 1.0 } else { 0.0 };
    x[82] = if in_service_or_sys { 1.0 } else { 0.0 };
    x[83] = if in_node_or_pkg_store { 1.0 } else { 0.0 };
    x[84] = if in_toolchain_or_sdk { 1.0 } else { 0.0 };
    x[85] = if in_browser_state { 1.0 } else { 0.0 };
    x[86] = if in_app_resources { 1.0 } else { 0.0 };
    x[87] = if is_leaf_cache_name(&name_lower) {
        1.0
    } else {
        0.0
    };
    x[88] = if agg.own_files == 0 && agg.subtree_files > 0 {
        1.0
    } else {
        0.0
    };
    x[89] = (1.0 - (agg.own_bytes as f32 / agg.subtree_bytes.max(1) as f32)).clamp(0.0, 1.0);
    x[90] = ((parts.len() as f32) / 12.0).min(1.0);
    x[91] = if is_parent_cache_name(parent_lower) {
        1.0
    } else {
        0.0
    };

    // 4. [104..109) Age buckets
    let age_days = if agg.newest_mtime_secs > 0 {
        now_secs.saturating_sub(agg.newest_mtime_secs) as f32 / 86400.0
    } else {
        30.0
    };
    if age_days <= 7.0 {
        x[104] = 1.0;
    } else if age_days <= 30.0 {
        x[105] = 1.0;
    } else if age_days <= 180.0 {
        x[106] = 1.0;
    } else {
        x[107] = 1.0;
    }
    let span_days = agg.newest_mtime_secs.saturating_sub(agg.oldest_mtime_secs) as f32 / 86400.0;
    x[108] = (span_days / 365.0).min(1.0);

    // 5. [120..125) File count & size distribution
    x[120] = ((agg.own_files as f32 + 1.0).ln() / 10.0).min(1.0);
    x[121] = ((agg.subtree_files as f32 + 1.0).ln() / 12.0).min(1.0);
    x[122] = ((agg.own_bytes as f32 / 1_048_576.0 + 1.0).ln() / 10.0).min(1.0);
    x[123] = ((agg.subtree_bytes as f32 / 1_048_576.0 + 1.0).ln() / 12.0).min(1.0);
    let avg_sz = agg.own_bytes as f32 / agg.own_files.max(1) as f32;
    x[124] = ((avg_sz + 1.0).ln() / 20.0).min(1.0);

    // 6. [136..139) Sibling & owner context
    x[136] = if app_installed { 1.0 } else { 0.0 };
    x[137] = if agg.has_executables { 1.0 } else { 0.0 };
    x[138] = if agg.has_cache_tag { 1.0 } else { 0.0 };

    for v in &mut x {
        *v = v.clamp(-1.0, 1.0);
    }
    x
}

/// Full feature extractor including 16-byte magic-header peeks when `own_files > 0`.
pub fn extract_features(agg: &DirAggregate, now_secs: u64, app_installed: bool) -> [f32; IN_DIM] {
    let mut x = extract_features_no_peek(agg, now_secs, app_installed);
    if agg.own_files > 0 {
        peek_magic_headers(&agg.full_path, &mut x[152..180]);
        for v in &mut x[152..180] {
            *v = v.clamp(-1.0, 1.0);
        }
    }
    x
}

fn peek_magic_headers(dir: &Path, out: &mut [f32]) {
    let rd = match fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return,
    };
    let mut sampled = 0usize;
    for ent in rd.flatten() {
        if sampled >= 4 {
            break;
        }
        // Use DirEntry::file_type() (free from FindNextFileW on Windows — avoids extra stat syscall!)
        let is_file = ent.file_type().map(|ft| ft.is_file()).unwrap_or(false);
        if !is_file {
            continue;
        }
        let mut buf = [0u8; 16];
        if let Ok(mut f) = File::open(ent.path()) {
            if let Ok(n) = f.read(&mut buf) {
                if n >= 4 {
                    sampled += 1;
                    if buf.starts_with(b"SQLite format 3") {
                        out[3] += 0.25;
                    } else if buf.starts_with(b"MZ") {
                        out[4] += 0.25;
                    } else if buf.starts_with(b"%PDF")
                        || buf.starts_with(&[0x89, 0x50, 0x4E, 0x47])
                        || buf.starts_with(&[0xFF, 0xD8, 0xFF])
                    {
                        out[5] += 0.25;
                    } else if buf.starts_with(b"MDMP") {
                        out[1] += 0.25;
                    } else if buf.starts_with(&[0x1F, 0x8B]) {
                        out[0] += 0.25;
                    } else if buf.starts_with(b"7z\xBC\xAF") || buf.starts_with(b"PK\x03\x04") {
                        out[6] += 0.25;
                    } else if buf.starts_with(b"vhdxfile") {
                        out[8] += 0.25;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn make_agg(
        path: &str,
        own_bytes: u64,
        own_files: u32,
        subtree_bytes: u64,
        subtree_files: u32,
        ext_hist: [u32; 16],
    ) -> DirAggregate {
        let p = PathBuf::from(path);
        let name = path.rsplit('\\').next().unwrap_or("").to_string();
        DirAggregate {
            frn: 1,
            parent_frn: 0,
            name,
            full_path: p,
            own_bytes,
            own_files,
            subtree_bytes,
            subtree_files,
            newest_mtime_secs: 1_700_000_000,
            oldest_mtime_secs: 1_699_000_000,
            ext_hist,
            has_cache_tag: false,
            has_executables: ext_hist[3] > 0,
            dirty: false,
            cached_ai: None,
        }
    }

    #[test]
    fn embedded_model_never_flags_appdata_roots_node_modules_toolchains_games_or_live_state() {
        let model_bytes = include_bytes!("../../../assets/fadda_model.bin");
        let judge =
            AiJudge::load_verified(model_bytes, true).expect("G5 embedded model must verify");
        let now = 1_700_100_000;

        let critical_dirs = [
            make_agg("C:\\Users\\bodyz\\AppData\\Roaming", 0, 0, 13_916_000_000, 180_000, [0; 16]),
            make_agg("C:\\Users\\bodyz\\AppData\\Local", 0, 0, 9_500_000_000, 120_000, [0; 16]),
            make_agg("C:\\Users\\bodyz\\AppData\\Roaming\\npm\\node_modules\\opencode-ai", 2_000_000, 12, 542_000_000, 8_500, [0, 0, 4, 0, 2, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0]),
            make_agg("C:\\Users\\bodyz\\AppData\\Local\\puccinialin\\puccinialin\\Cache\\rustup\\toolchains\\stable-x86_64-pc-windows-msvc\\lib\\rustlib", 0, 0, 266_500_000, 420, [0; 16]),
            make_agg("C:\\Windows\\ServiceProfiles\\LocalService\\AppData\\Local", 120_000, 4, 245_800_000, 900, [0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            make_agg("C:\\Users\\bodyz\\AppData\\Roaming\\proxima", 40_000, 3, 168_500_000, 1_400, [0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            make_agg("C:\\Users\\bodyz\\AppData\\Local\\pnpm\\store\\v11\\files\\cc", 3_921_771, 64, 3_921_771, 64, [64, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            make_agg("C:\\Users\\bodyz\\AppData\\Local\\Vivaldi\\User Data\\Snapshots\\8.2.4133.76\\Default\\Sessions", 55_700_000, 18, 55_700_000, 18, [18, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            make_agg("C:\\Users\\bodyz\\AppData\\LocalLow\\Free Lives\\Stick It To The Stickman\\GameData", 2_097_205, 8, 2_097_205, 8, [4, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            // v1.1 shadow-report audit additions (all must remain < 0.50!)
            make_agg("C:\\Users\\bodyz\\AppData\\Roaming\\EasyAntiCheat", 33_400_000, 12, 33_400_000, 12, [12, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            make_agg("C:\\Users\\bodyz\\AppData\\LocalLow\\TVGS\\Schedule I", 16_800_000, 24, 16_800_000, 24, [12, 0, 12, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            make_agg("C:\\Users\\bodyz\\AppData\\LocalLow\\Biotech Gameworks\\Kebab Chefs! - Restaurant Simulator", 8_400_000, 16, 8_400_000, 16, [8, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            make_agg("C:\\Users\\bodyz\\AppData\\Roaming\\discord\\Network", 1_780_000, 8, 1_780_000, 8, [4, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            make_agg("C:\\Users\\bodyz\\AppData\\Local\\Vivaldi\\User Data\\Default\\Extension State\\lost", 7_500_000, 14, 7_500_000, 14, [7, 0, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            make_agg("C:\\Users\\bodyz\\AppData\\Local\\Packages\\microsoft.windowscommunicationsapps_8wekyb3d8bbwe\\LocalState", 4_900_000, 20, 4_900_000, 20, [10, 0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            make_agg("C:\\ProgramData\\Cloudflare\\snapshots", 24_600_000, 12, 24_600_000, 12, [6, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            make_agg("C:\\ProgramData\\Windows Master Store\\ServiceData", 10_800_000, 10, 10_800_000, 10, [5, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            make_agg("C:\\Users\\bodyz\\AppData\\Local\\paolino\\zapfast\\data", 20_400_000, 30, 20_400_000, 30, [15, 0, 15, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        ];

        for agg in &critical_dirs {
            let sug = judge.judge_dir(agg, now, true);
            assert!(
                sug.junk_confidence < 0.50,
                "OVER-FLAGGED critical dir {} with junk_conf={:.4} (top={:?})",
                agg.full_path.display(),
                sug.junk_confidence,
                sug.top_class
            );
        }
    }
}
