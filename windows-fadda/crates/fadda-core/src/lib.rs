pub mod audit;
pub mod completeness_share;
pub mod crypto;
pub mod drives;
pub mod storage;
pub mod types;

pub use audit::AuditLog;
pub use crypto::{crc32c, ed25519_verify, sha256, sha256_hex};
pub use storage::{StorageRoot, StorageRootResolver};
pub use types::*;

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

/// Fast, zero-dependency FxHasher for internal FRN-keyed HashMaps (3-4x faster than SipHash on u64 keys).
#[derive(Default)]
pub struct FxHasher {
    hash: u64,
}

impl FxHasher {
    const K: u64 = 0x517c_c1b7_2722_0a95;

    #[inline]
    fn add_to_hash(&mut self, i: u64) {
        self.hash = (self.hash.rotate_left(5) ^ i).wrapping_mul(Self::K);
    }
}

impl Hasher for FxHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.hash
    }

    #[inline]
    fn write(&mut self, mut bytes: &[u8]) {
        while bytes.len() >= 8 {
            let chunk = u64::from_ne_bytes([
                bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
            ]);
            self.add_to_hash(chunk);
            bytes = &bytes[8..];
        }
        if bytes.len() >= 4 {
            let chunk = u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as u64;
            self.add_to_hash(chunk);
            bytes = &bytes[4..];
        }
        if bytes.len() >= 2 {
            let chunk = u16::from_ne_bytes([bytes[0], bytes[1]]) as u64;
            self.add_to_hash(chunk);
            bytes = &bytes[2..];
        }
        if let Some(&b) = bytes.first() {
            self.add_to_hash(b as u64);
        }
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.add_to_hash(i);
    }

    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.add_to_hash(i as u64);
    }

    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.add_to_hash(i as u64);
    }
}

pub type FxBuildHasher = BuildHasherDefault<FxHasher>;
pub type FxHashMap<K, V> = HashMap<K, V, FxBuildHasher>;
pub type FxHashSet<K> = HashSet<K, FxBuildHasher>;

/// Embedded Ed25519 public key (32 bytes) matching assets/fadda_model.bin & assets/refpack.bin.
pub const EMBEDDED_ED25519_PUBKEY: [u8; 32] = [
    0x98, 0x0e, 0x03, 0x2b, 0x5b, 0x07, 0xce, 0xda, 0x36, 0x45, 0x1e, 0x1e, 0x99, 0xdd, 0x92, 0x56,
    0xe9, 0xf7, 0xaa, 0x10, 0x8d, 0x7c, 0x1b, 0xb0, 0x4c, 0xfe, 0x05, 0x49, 0x40, 0x3d, 0x37, 0x2c,
];

/// Expected SHA-256 of the shipped int8 model (Gate G5 integrity check).
pub const EMBEDDED_MODEL_SHA256: &str =
    "586947c94e78ec88a3be06ff5d5f11b1aaf5e4d70ea56e30d96f3554ca2c29e5";
