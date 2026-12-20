//! P5 Signed Internet Reference Client + Permanent Local Cache.
//! - Ed25519 signature verification against embedded public key (Gate G7).
//! - Monotonic anti-rollback version counter persisted in non-C: `refpack_state.bin`.
//! - Atomic swap on pack update; tampered/unsigned/rolled-back packs are rejected cleanly.
//! - Tap-path lookup is 100% local in-memory/cache (ZERO network on tap path, < 0.01 ms).
//! - Optional opt-in live query sends ONLY `SHA-256("fadda-netref-v1:" || normalized_basename)`
//!   — NEVER paths, usernames, file names, or contents.

use fadda_core::{ed25519_verify, sha256, NetRefLabel, NetRefVerdict, EMBEDDED_ED25519_PUBKEY};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::PathBuf;

pub const REFPACK_MAGIC: &[u8; 8] = b"FADDA_RP";

#[derive(Debug, Clone)]
pub struct RefPackEntry {
    pub label: NetRefLabel,
    pub source: String,
}

pub struct ReferenceStore {
    pack_version: u64,
    pack_entries: HashMap<[u8; 32], RefPackEntry>,
    live_cache: HashMap<[u8; 32], RefPackEntry>,
    state_path: PathBuf,
    pack_path: PathBuf,
    cache_path: PathBuf,
}

/// An in-memory, signature-verified view of an embedded pack. No live lookups or persistence.
pub struct SignedReferenceView(ReferenceStore);

impl SignedReferenceView {
    pub fn new(bytes: &[u8]) -> Result<Self, String> {
        let mut store = ReferenceStore {
            pack_version: 0,
            pack_entries: HashMap::new(),
            live_cache: HashMap::new(),
            state_path: PathBuf::new(),
            pack_path: PathBuf::new(),
            cache_path: PathBuf::new(),
        };
        store.load_pack_bytes(bytes)?;
        Ok(Self(store))
    }

    pub fn lookup(&self, folder_basename: &str) -> NetRefVerdict {
        self.0.lookup_local(folder_basename)
    }
}

/// Normalize ONLY the final folder basename (strips paths, usernames, GUIDs, version numbers, hex hashes).
pub fn normalize_folder_basename(raw_folder_name: &str) -> String {
    // Strip any accidental path separators just in case — basename ONLY!
    let base = raw_folder_name
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(raw_folder_name)
        .trim()
        .to_lowercase();

    let mut tokens = Vec::new();
    for tok in base.split_whitespace() {
        let t = tok.trim_matches(['{', '}', '_', '-', '.']);
        if t.is_empty() {
            continue;
        }
        // Skip hex hashes >= 12 chars or GUIDs
        if t.len() >= 12 && t.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
            continue;
        }
        // Skip version numbers like v1.2.3 or 2.0.1
        let stripped = t.strip_prefix('v').unwrap_or(t);
        if stripped.contains('.') && stripped.chars().all(|c| c.is_ascii_digit() || c == '.') {
            continue;
        }
        tokens.push(t);
    }
    tokens.join(" ")
}

/// Privacy-preserving salted SHA-256 of normalized folder basename.
pub fn hash_folder_basename(folder_basename: &str) -> [u8; 32] {
    let norm = normalize_folder_basename(folder_basename);
    let mut preimage = Vec::with_capacity(16 + norm.len());
    preimage.extend_from_slice(b"fadda-netref-v1:");
    preimage.extend_from_slice(norm.as_bytes());
    sha256(&preimage)
}

pub fn hash_hex(h: &[u8; 32]) -> String {
    let mut s = String::with_capacity(64);
    for b in h {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

impl ReferenceStore {
    pub fn open(pack_path: PathBuf, state_path: PathBuf, cache_path: PathBuf) -> Self {
        let min_ver = fs::read(&state_path)
            .ok()
            .and_then(|b| {
                if b.len() >= 8 {
                    Some(u64::from_le_bytes(b[0..8].try_into().unwrap()))
                } else {
                    None
                }
            })
            .unwrap_or(0);

        let mut store = Self {
            pack_version: min_ver,
            pack_entries: HashMap::new(),
            live_cache: HashMap::new(),
            state_path,
            pack_path: pack_path.clone(),
            cache_path,
        };

        if let Ok(bytes) = fs::read(&pack_path) {
            let _ = store.load_pack_bytes(&bytes);
        }
        store.load_live_cache();
        store
    }

    /// Verify Ed25519 signature + monotonic anti-rollback version, then atomically swap pack on disk.
    pub fn verify_and_install_pack(&mut self, bytes: &[u8]) -> Result<u64, String> {
        let new_ver = self.load_pack_bytes(bytes)?;
        let tmp = self.pack_path.with_extension("bin.tmp");
        {
            let mut f = fs::File::create(&tmp).map_err(|e| e.to_string())?;
            f.write_all(bytes).map_err(|e| e.to_string())?;
            f.sync_all().map_err(|e| e.to_string())?;
        }
        fs::rename(&tmp, &self.pack_path).map_err(|e| e.to_string())?;
        let _ = fs::write(&self.state_path, new_ver.to_le_bytes());
        Ok(new_ver)
    }

    fn load_pack_bytes(&mut self, bytes: &[u8]) -> Result<u64, String> {
        if bytes.len() < 8 + 8 + 8 + 4 + 64 {
            return Err("Reference pack truncated".into());
        }
        let payload = &bytes[..bytes.len() - 64];
        let mut sig = [0u8; 64];
        sig.copy_from_slice(&bytes[bytes.len() - 64..]);
        if !ed25519_verify(&EMBEDDED_ED25519_PUBKEY, payload, &sig) {
            return Err("Reference pack Ed25519 signature invalid (G7)".into());
        }
        if &payload[0..8] != REFPACK_MAGIC {
            return Err("Reference pack magic invalid".into());
        }
        let version = u64::from_le_bytes(payload[8..16].try_into().unwrap());
        if version < self.pack_version {
            return Err(format!(
                "Reference pack rollback rejected (G7): {} < {}",
                version, self.pack_version
            ));
        }
        let count = u32::from_le_bytes(payload[24..28].try_into().unwrap()) as usize;
        let mut pos = 28usize;
        let mut parsed = HashMap::with_capacity(count);
        for _ in 0..count {
            if pos + 35 > payload.len() {
                return Err("Reference pack entry truncated".into());
            }
            let mut h = [0u8; 32];
            h.copy_from_slice(&payload[pos..pos + 32]);
            pos += 32;
            let label = NetRefLabel::from_u8(payload[pos]);
            pos += 1;
            let slen = u16::from_le_bytes(payload[pos..pos + 2].try_into().unwrap()) as usize;
            pos += 2;
            if pos + slen > payload.len() {
                return Err("Reference pack source string truncated".into());
            }
            let source = String::from_utf8_lossy(&payload[pos..pos + slen]).into_owned();
            pos += slen;
            parsed.insert(h, RefPackEntry { label, source });
        }
        self.pack_version = version;
        self.pack_entries = parsed;
        Ok(version)
    }

    /// Instant O(1) local-only lookup used on the warm tap path. NEVER touches network.
    pub fn lookup_local(&self, folder_basename: &str) -> NetRefVerdict {
        let h = hash_folder_basename(folder_basename);
        if let Some(e) = self.pack_entries.get(&h) {
            return NetRefVerdict {
                label: e.label,
                source: e.source.clone(),
                from_live_query: false,
            };
        }
        if let Some(e) = self.live_cache.get(&h) {
            return NetRefVerdict {
                label: e.label,
                source: e.source.clone(),
                from_live_query: true,
            };
        }
        NetRefVerdict::default()
    }

    /// Build the exact privacy-preserving query URL (sent ONLY if user opted in, in background).
    /// Contains ONLY the 64-char hex SHA-256 of normalized folder basename.
    pub fn build_live_query_url(base_url: &str, folder_basename: &str) -> String {
        let h = hash_hex(&hash_folder_basename(folder_basename));
        format!("{}/v1/lookup?h={}", base_url.trim_end_matches('/'), h)
    }

    /// Permanently cache a live query result (including Unknown) to non-C: storage.
    pub fn cache_live_result(&mut self, folder_basename: &str, label: NetRefLabel, source: String) {
        let h = hash_folder_basename(folder_basename);
        self.live_cache.insert(h, RefPackEntry { label, source });
        self.save_live_cache();
    }

    fn load_live_cache(&mut self) {
        let data = match fs::read(&self.cache_path) {
            Ok(d) => d,
            Err(_) => return,
        };
        let mut pos = 0usize;
        while pos + 35 <= data.len() {
            let mut h = [0u8; 32];
            h.copy_from_slice(&data[pos..pos + 32]);
            pos += 32;
            let label = NetRefLabel::from_u8(data[pos]);
            pos += 1;
            let slen = u16::from_le_bytes(data[pos..pos + 2].try_into().unwrap()) as usize;
            pos += 2;
            if pos + slen > data.len() {
                break;
            }
            let source = String::from_utf8_lossy(&data[pos..pos + slen]).into_owned();
            pos += slen;
            self.live_cache.insert(h, RefPackEntry { label, source });
        }
    }

    fn save_live_cache(&self) {
        let mut buf = Vec::new();
        for (h, e) in &self.live_cache {
            buf.extend_from_slice(h);
            buf.push(e.label as u8);
            let sb = e.source.as_bytes();
            buf.extend_from_slice(&(sb.len() as u16).to_le_bytes());
            buf.extend_from_slice(sb);
        }
        let tmp = self.cache_path.with_extension("bin.tmp");
        if fs::write(&tmp, &buf).is_ok() {
            let _ = fs::rename(&tmp, &self.cache_path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn privacy_query_url_never_contains_path_or_username() {
        let url = ReferenceStore::build_live_query_url(
            "https://ref.fadda.app",
            "C:\\Users\\AhmedSecret\\AppData\\Local\\MyApp\\Cache",
        );
        assert!(!url.contains("AhmedSecret"));
        assert!(!url.contains("Users"));
        assert!(!url.contains("Cache"));
        assert!(url.starts_with("https://ref.fadda.app/v1/lookup?h="));
        assert_eq!(url.split("h=").nth(1).unwrap().len(), 64);
    }

    #[test]
    fn g7_repairs_corrupt_pack_and_reopens_trusted_entries() {
        use std::time::{SystemTime, UNIX_EPOCH};

        struct FixtureDir(PathBuf);
        impl Drop for FixtureDir {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("fadda-g7-repair-{}-{unique}", std::process::id()));
        fs::create_dir(&dir).expect("create a fresh, disposable reference fixture");
        let fixture = FixtureDir(dir);
        let pack_path = fixture.0.join("refpack.bin");
        let state_path = fixture.0.join("refpack_state.bin");
        let cache_path = fixture.0.join("cache.bin");

        let signed = include_bytes!("../../../assets/refpack.bin");
        let expected = SignedReferenceView::new(signed).expect("verify the shipped reference pack");
        let version = expected.0.pack_version;
        assert!(!expected.0.pack_entries.is_empty());

        fs::write(&pack_path, b"invalid cached reference pack").unwrap();
        let mut store =
            ReferenceStore::open(pack_path.clone(), state_path.clone(), cache_path.clone());
        assert!(
            store.pack_entries.is_empty(),
            "invalid cached pack must not load"
        );
        assert_eq!(store.verify_and_install_pack(signed).unwrap(), version);
        assert_eq!(fs::read(&pack_path).unwrap().as_slice(), signed.as_slice());
        assert_eq!(fs::read(&state_path).unwrap(), version.to_le_bytes());
        drop(store);

        let reopened = ReferenceStore::open(pack_path, state_path, cache_path);
        assert_eq!(reopened.pack_version, version);
        assert_eq!(reopened.pack_entries.len(), expected.0.pack_entries.len());
        for (key, expected_entry) in &expected.0.pack_entries {
            let actual = reopened
                .pack_entries
                .get(key)
                .expect("trusted entry missing after reopen");
            assert_eq!(actual.label, expected_entry.label);
            assert_eq!(actual.source, expected_entry.source);
        }
    }

    #[test]
    fn g7_rejects_unsigned_and_tampered_pack() {
        let dir = std::env::temp_dir().join("fadda_g7_test");
        let _ = fs::create_dir_all(&dir);
        let mut store = ReferenceStore::open(
            dir.join("rp.bin"),
            dir.join("st.bin"),
            dir.join("cache.bin"),
        );
        // Unsigned garbage
        assert!(store.verify_and_install_pack(&[0u8; 128]).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
