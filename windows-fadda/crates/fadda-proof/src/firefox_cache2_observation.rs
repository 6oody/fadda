//! Private synthetic-only cache2 format observation; NOT a rebuild proof.
//!
//! Independently written from documented format facts (no Mozilla
//! implementation copied). Mozilla's source is governed by MPL-2.0:
//! https://www.mozilla.org/MPL/2.0/
//! https://source.firefox.dev/docs/networking/cache2/doc.html#on-disk-entry-format
//! Pinned Mozilla Firefox main 76881a5ec75f46263b00a2feb9d2d513c922b342:
//! https://searchfox.org/firefox-main/rev/76881a5ec75f46263b00a2feb9d2d513c922b342/netwerk/cache2/CacheFileMetadata.h
//! https://searchfox.org/firefox-main/rev/76881a5ec75f46263b00a2feb9d2d513c922b342/netwerk/cache2/CacheFileMetadata.cpp
//! https://searchfox.org/firefox-main/rev/76881a5ec75f46263b00a2feb9d2d513c922b342/netwerk/cache2/CacheFileIOManager.cpp
//! SHA-1 is implemented here solely to compare the format's legacy filename
//! digest, from FIPS 180-4 section 6.1, not for security/authentication:
//! https://doi.org/10.6028/NIST.FIPS.180-4
//! No cache key, URL, digest, metadata values, payload or path is returned.
//! Metadata checksum, payload and current ownership/rebuild/retention are
//! NOT verified. Encrypted entries are never inspected beyond trailer facts.
//! No data source, filesystem reader, provider, runtime issuer or action.

const CHUNK_BYTES: u64 = 256 * 1024;
const HEADER_WORDS: usize = 8;
const MAX_TAIL_BYTES: usize = 96 * 1024; // local pilot, not a Mozilla limit
const MAX_KEY_BYTES: usize = 4096; // local pilot, not a Mozilla limit
const MAX_ELEMENTS_BYTES: usize = 64 * 1024;
const ENCRYPTED_TRAILER_BIT: u32 = 1 << 31;
const PINNED_HEADER_BIT: u32 = 1;
const ENCRYPTED_HEADER_BIT: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlainVersion {
    V3,
    V4,
}

impl PlainVersion {
    fn word(self) -> u32 {
        match self { Self::V3 => 3, Self::V4 => 4 }
    }
    fn trailer_bytes(self) -> usize {
        match self { Self::V3 => 4, Self::V4 => 8 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unsupported {
    MissingTrailer,
    UnrecognizedTrailer,
    EncryptedNotInspected,
    Extent,
    OversizedTail,
    ShortMetadata,
    UnsupportedHeaderVersion,
    UnsupportedFlags,
    KeyLimit,
    MetadataFraming,
    ElementsLimit,
    NonCanonicalLeaf,
    NameKeyMismatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TailPlan {
    version: PlainVersion,
    start: u64,
    length: usize,
    // Merely a bounded region specification; does not read or authorize.
}

fn read_be(bytes: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    Some(u32::from_be_bytes(bytes.get(offset..end)?.try_into().ok()?))
}

/// Pure preflight: caller would need exact last eight bytes of an independently
/// scoped unchanged source. This pilot never acquires those bytes.
fn plan_tail(file_length: u64, last_eight: &[u8]) -> Result<TailPlan, Unsupported> {
    if file_length < 8 || last_eight.len() != 8 {
        return Err(Unsupported::MissingTrailer);
    }
    let prefix = read_be(last_eight, 0).ok_or(Unsupported::MissingTrailer)?;
    let offset_word = read_be(last_eight, 4).ok_or(Unsupported::MissingTrailer)?;
    let (version, start) = if prefix == 4 {
        if offset_word & ENCRYPTED_TRAILER_BIT != 0 {
            return Err(Unsupported::EncryptedNotInspected);
        }
        (PlainVersion::V4, u64::from(offset_word))
    } else {
        // Restrict legacy recognition to exactly v3 with a NUL-terminated
        // plaintext key/element immediately preceding the old offset word.
        // The actual header version is checked separately below.
        if last_eight[3] != 0 {
            return Err(Unsupported::UnrecognizedTrailer);
        }
        (PlainVersion::V3, u64::from(offset_word))
    };
    let length = file_length.checked_sub(start).ok_or(Unsupported::Extent)?;
    if length > MAX_TAIL_BYTES as u64 {
        return Err(Unsupported::OversizedTail);
    }
    let length = usize::try_from(length).map_err(|_| Unsupported::Extent)?;
    // The complete tail includes leading hash, chunk hash array, fixed header,
    // nonempty key + NUL, and the version-appropriate trailer.
    let minimum = 4 + HEADER_WORDS * 4 + 2 + version.trailer_bytes();
    if length < minimum {
        return Err(Unsupported::ShortMetadata);
    }
    Ok(TailPlan { version, start, length })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StoredPinBit { Clear, Set }

/// Deliberately no verified alternative for any of these claims.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unverified { NotVerified }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ReviewLayoutAndNameOnly {
    version: PlainVersion,
    stored_pin_bit: StoredPinBit,
    metadata_checksum: Unverified,
    payload: Unverified,
    ownership: Unverified,
    rebuild_or_network_availability: Unverified,
    user_retention: Unverified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Observation {
    ReviewOnly(ReviewLayoutAndNameOnly),
    Withheld(Unsupported),
}

impl ReviewLayoutAndNameOnly {
    const LABEL_AR: &'static str =
        "شكل بيانات كاش فايرفوكس وبصمة اسم المفتاح متوافقين؛ للمراجعة فقط. سلامة المحتوى والملكية وإمكانية إعادة التنزيل والاحتفاظ غير متحقّقة.";
}

fn decode_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn digest_from_leaf(leaf: &str) -> Option<[u8; 20]> {
    // Mozilla emits an uppercase 40-hex leaf. This is a conservative
    // observation subset, not a filesystem identity check or filename policy.
    if leaf.len() != 40 { return None; }
    let mut digest = [0u8; 20];
    for (out, pair) in digest.iter_mut().zip(leaf.as_bytes().chunks_exact(2)) {
        *out = (decode_nibble(pair[0])? << 4) | decode_nibble(pair[1])?;
    }
    Some(digest)
}

/// Independently expressed byte-aligned FIPS 180-4 SHA-1 compression. Only
/// bounded cache key bytes are passed by the caller. No external dependency.
fn legacy_name_digest(message: &[u8]) -> [u8; 20] {
    fn fold(state: &mut [u32; 5], block: &[u8]) {
        assert_eq!(block.len(), 64);
        let mut words = [0u32; 80];
        for (i, chunk) in block.chunks_exact(4).enumerate() {
            words[i] = u32::from_be_bytes(chunk.try_into().expect("four-byte word"));
        }
        for i in 16..80 {
            words[i] = (words[i-3] ^ words[i-8] ^ words[i-14] ^ words[i-16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = *state;
        for (i, word) in words.into_iter().enumerate() {
            let (f, constant) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5a827999),
                20..=39 => (b ^ c ^ d, 0x6ed9eba1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdc),
                _ => (b ^ c ^ d, 0xca62c1d6),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e)
                .wrapping_add(constant).wrapping_add(word);
            [a, b, c, d, e] = [t, a, b.rotate_left(30), c, d];
        }
        for (out, value) in state.iter_mut().zip([a, b, c, d, e]) {
            *out = out.wrapping_add(value);
        }
    }

    let mut h: [u32; 5] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
    let mut blocks = message.chunks_exact(64);
    for block in &mut blocks { fold(&mut h, block); }
    let remaining = blocks.remainder();
    let mut last = [0u8; 128];
    last[..remaining.len()].copy_from_slice(remaining);
    last[remaining.len()] = 0x80;
    let padded = if remaining.len() <= 55 { 64 } else { 128 };
    let bits = (message.len() as u64).wrapping_mul(8);
    last[padded - 8..padded].copy_from_slice(&bits.to_be_bytes());
    for block in last[..padded].chunks_exact(64) { fold(&mut h, block); }
    let mut digest = [0u8; 20];
    for (chunk, word) in digest.chunks_exact_mut(4).zip(h) {
        chunk.copy_from_slice(&word.to_be_bytes());
    }
    digest
}

fn complete_element_pairs(elements: &[u8]) -> bool {
    if elements.is_empty() { return true; }
    if elements.last() != Some(&0) { return false; }
    let mut parts = elements[..elements.len() - 1].split(|byte| *byte == 0);
    loop {
        match parts.next() {
            None => return true,
            Some(name) if !name.is_empty() && parts.next().is_some() => {}
            _ => return false,
        }
    }
}

fn inspect(
    leaf: &str,
    file_length: u64,
    supplied_start: u64,
    exact_tail: &[u8],
) -> Result<ReviewLayoutAndNameOnly, Unsupported> {
    let filename_digest = digest_from_leaf(leaf).ok_or(Unsupported::NonCanonicalLeaf)?;
    if exact_tail.len() > MAX_TAIL_BYTES {
        return Err(Unsupported::OversizedTail);
    }
    let len = exact_tail.len();
    let eof_start = len.checked_sub(8).ok_or(Unsupported::MissingTrailer)?;
    let plan = plan_tail(file_length, &exact_tail[eof_start..])?;
    if supplied_start != plan.start || len != plan.length
        || supplied_start.checked_add(len as u64) != Some(file_length)
    {
        return Err(Unsupported::Extent);
    }
    let content_end = len.checked_sub(plan.version.trailer_bytes()).ok_or(Unsupported::ShortMetadata)?;
    let chunks = plan.start.div_ceil(CHUNK_BYTES);
    let chunk_hash_bytes = chunks.checked_mul(2).ok_or(Unsupported::Extent)?;
    let header_start = usize::try_from(chunk_hash_bytes.checked_add(4).ok_or(Unsupported::Extent)?)
        .map_err(|_| Unsupported::Extent)?;
    let header_end = header_start.checked_add(HEADER_WORDS * 4).ok_or(Unsupported::Extent)?;
    if header_end > content_end { return Err(Unsupported::ShortMetadata); }
    let header = &exact_tail[header_start..header_end];
    if read_be(header, 0) != Some(plan.version.word()) {
        return Err(Unsupported::UnsupportedHeaderVersion);
    }
    let flags = read_be(header, 28).ok_or(Unsupported::ShortMetadata)?;
    if flags & ENCRYPTED_HEADER_BIT != 0 {
        return Err(Unsupported::EncryptedNotInspected);
    }
    if flags & !PINNED_HEADER_BIT != 0 {
        return Err(Unsupported::UnsupportedFlags);
    }
    let key_size = read_be(header, 24).ok_or(Unsupported::ShortMetadata)? as usize;
    if key_size == 0 || key_size > MAX_KEY_BYTES { return Err(Unsupported::KeyLimit); }
    let key_end = header_end.checked_add(key_size).ok_or(Unsupported::Extent)?;
    let element_start = key_end.checked_add(1).ok_or(Unsupported::Extent)?;
    if element_start > content_end { return Err(Unsupported::ShortMetadata); }
    let key = &exact_tail[header_end..key_end];
    if key.contains(&0) || exact_tail[key_end] != 0 {
        return Err(Unsupported::MetadataFraming);
    }
    let elements = &exact_tail[element_start..content_end];
    if elements.len() > MAX_ELEMENTS_BYTES { return Err(Unsupported::ElementsLimit); }
    if !complete_element_pairs(elements) { return Err(Unsupported::MetadataFraming); }
    if legacy_name_digest(key) != filename_digest { return Err(Unsupported::NameKeyMismatch); }
    // Leading metadata checksum and stored chunk hashes are NOT verified.
    // Neither key/element contents nor computed digest escape this function.
    Ok(ReviewLayoutAndNameOnly {
        version: plan.version,
        stored_pin_bit: if flags & PINNED_HEADER_BIT != 0 { StoredPinBit::Set } else { StoredPinBit::Clear },
        metadata_checksum: Unverified::NotVerified,
        payload: Unverified::NotVerified,
        ownership: Unverified::NotVerified,
        rebuild_or_network_availability: Unverified::NotVerified,
        user_retention: Unverified::NotVerified,
    })
}

fn observe(leaf: &str, file_length: u64, supplied_start: u64, exact_tail: &[u8]) -> Observation {
    match inspect(leaf, file_length, supplied_start, exact_tail) {
        Ok(evidence) => Observation::ReviewOnly(evidence),
        Err(reason) => Observation::Withheld(reason),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Own inert example.invalid strings only; never requested or resolved.
    // Their fixed expected digest was calculated by a separate 16-word-ring
    // mathematical reference and cross-checked against RFC 3174 known answers.
    const FIX_KEY: &[u8] = b":https://example.invalid/fadda-cache-fixture";
    const FIX_LEAF: &str = "ABBE20EDA9C60DD1CFDF179E2A4072C0A49C17BC";
    const OTHER_KEY: &[u8] = b":https://example.invalid/fadda-cache-fixture-2";
    const OTHER_LEAF: &str = "1AF506F3067BFA232ED4A4C376571BAB1764D647";

    /// Test metadata-tail shape only, never actual browser files or payload.
    /// The leading checksum and chunk hashes are intentionally inert markers.
    fn fixture(version: PlainVersion, data_size: u32, flags: u32, key: &[u8], elements: &[u8]) -> Vec<u8> {
        let chunks = u64::from(data_size).div_ceil(CHUNK_BYTES) as usize;
        let mut tail = vec![0xa5; 4 + 2 * chunks];
        for word in [version.word(), 1, 100, 90, 0, 0, key.len() as u32, flags] {
            tail.extend_from_slice(&word.to_be_bytes());
        }
        tail.extend_from_slice(key);
        tail.push(0);
        tail.extend_from_slice(elements);
        if version == PlainVersion::V4 { tail.extend_from_slice(&4u32.to_be_bytes()); }
        tail.extend_from_slice(&data_size.to_be_bytes());
        tail
    }

    fn receipt(leaf: &str, start: u32, tail: &[u8]) -> Observation {
        observe(leaf, u64::from(start) + tail.len() as u64, u64::from(start), tail)
    }

    fn review(o: Observation, version: PlainVersion, pin: StoredPinBit) {
        let Observation::ReviewOnly(e) = o else { panic!("expected bounded layout/name evidence: {o:?}"); };
        assert_eq!((e.version,e.stored_pin_bit),(version,pin));
        assert_eq!(e.metadata_checksum, Unverified::NotVerified);
        assert_eq!(e.payload, Unverified::NotVerified);
        assert_eq!(e.ownership, Unverified::NotVerified);
        assert_eq!(e.rebuild_or_network_availability, Unverified::NotVerified);
        assert_eq!(e.user_retention, Unverified::NotVerified);
        assert!(ReviewLayoutAndNameOnly::LABEL_AR.contains("للمراجعة فقط"));
        assert!(ReviewLayoutAndNameOnly::LABEL_AR.contains("غير متحقّقة"));
    }

    #[test]
    fn legacy_digest_matches_independent_standard_and_own_fixture_vectors() {
        // RFC 3174 section 7.3 / FIPS 180 test examples (single and multi-block).
        for (message, hex) in [
            (b"abc".as_slice(), "A9993E364706816ABA3E25717850C26C9CD0D89D"),
            (b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq".as_slice(),
                "84983E441C3BD26EBAAE4AA1F95129E5E54670F1"),
            (FIX_KEY, FIX_LEAF),
            (OTHER_KEY, OTHER_LEAF),
        ] {
            assert_eq!(legacy_name_digest(message), digest_from_leaf(hex).unwrap());
        }
        let long_key = [b"synthetic:".as_slice(), &[b'X';100]].concat();
        assert_eq!(legacy_name_digest(&long_key),
            digest_from_leaf("D48676EB837F3C244B69084EFD3F181004901365").unwrap());
        println!("FIREFOX_NAME_DIGEST standard_known_answers=2 independent_synthetic_digests=3 legacy_name_only_no_auth=true");
    }

    #[test]
    fn bounded_plain_metadata_shape_and_filename_match_never_supply_rebuild_or_payload_proof() {
        let elements = b"response-head\0synthetic\0alt-data\0\0";
        for version in [PlainVersion::V3, PlainVersion::V4] {
            for data_size in [0, 1, 262_144, 262_145, 1_048_576] {
                let tail = fixture(version, data_size, 0, FIX_KEY, elements);
                let file_length = u64::from(data_size) + tail.len() as u64;
                let planned = plan_tail(file_length, &tail[tail.len()-8..]).unwrap();
                assert_eq!(planned, TailPlan { version, start: u64::from(data_size), length: tail.len() });
                review(receipt(FIX_LEAF, data_size, &tail), version, StoredPinBit::Clear);
                if data_size > 0 { assert!(u64::from(data_size) < file_length && tail.len() < file_length as usize); }
                let pinned = fixture(version, data_size, PINNED_HEADER_BIT, FIX_KEY, elements);
                review(receipt(FIX_LEAF, data_size, &pinned), version, StoredPinBit::Set);
            }
        }
        let one = fixture(PlainVersion::V4, 7, 0, FIX_KEY, b"");
        let mut altered = one.clone();
        altered[0] ^= 1; // unverified metadata-checksum word
        altered[4] ^= 1; // unverified stored chunk hash
        assert_eq!(receipt(FIX_LEAF, 7, &one), receipt(FIX_LEAF, 7, &altered));
        review(receipt(FIX_LEAF, 7, &altered), PlainVersion::V4, StoredPinBit::Clear);
        println!("FIREFOX_FORMAT_ONLY positives=20 versions=v3,v4_plain offset_bound_chunks=true pinned_bit_only=true checksum_and_chunk_marker_changes_do_not_verify=true payload_owner_rebuild_retention_unverified=true no_key_output=true no_io=true");
    }

    #[test]
    fn malformed_unknown_encrypted_or_out_of_budget_tail_is_withheld() {
        use Unsupported::*;
        let good = fixture(PlainVersion::V4, 7, 0, FIX_KEY, b"name\0value\0");
        let total = 7 + good.len() as u64;
        let mut cases = 0;
        let mut check = |leaf, size, start, tail: &[u8], why| {
            assert_eq!(observe(leaf, size, start, tail), Observation::Withheld(why));
            cases += 1;
        };
        check(FIX_LEAF, 0, 0, &[], MissingTrailer);
        check(FIX_LEAF, total, 7, &good[1..], Extent);
        check(FIX_LEAF, total, 6, &good, Extent);
        check(FIX_LEAF, u64::MAX, 7, &good, OversizedTail);
        check(FIX_LEAF, total, u64::MAX, &good, Extent);
        check(OTHER_LEAF, total, 7, &good, NameKeyMismatch);
        check("not-a-cache-leaf", total, 7, &good, NonCanonicalLeaf);
        check("abbe20eda9c60dd1cfdf179e2a4072c0a49c17bc", total, 7, &good, NonCanonicalLeaf);
        let mut encrypted = good.clone();
        let last4 = encrypted.len() - 4;
        encrypted[last4..].copy_from_slice(&(ENCRYPTED_TRAILER_BIT | 7).to_be_bytes());
        check(FIX_LEAF,total,7,&encrypted,EncryptedNotInspected);
        let mut future = good.clone();
        let last8 = future.len() - 8;
        future[last8..last8+4].copy_from_slice(&5u32.to_be_bytes());
        check(FIX_LEAF,total,7,&future,UnrecognizedTrailer);
        let mut wrongoff = good.clone();
        wrongoff[last4..].copy_from_slice(&u32::MAX.wrapping_sub(ENCRYPTED_TRAILER_BIT).to_be_bytes());
        check(FIX_LEAF,total,7,&wrongoff,Extent);
        let mut header = good.clone();
        header[6..10].copy_from_slice(&3u32.to_be_bytes());
        check(FIX_LEAF,total,7,&header,UnsupportedHeaderVersion);
        let encrypted_header = fixture(PlainVersion::V4,7,ENCRYPTED_HEADER_BIT,FIX_KEY,b"");
        check(FIX_LEAF,7+encrypted_header.len() as u64,7,&encrypted_header,EncryptedNotInspected);
        let flags = fixture(PlainVersion::V3,7,4,FIX_KEY,b"");
        check(FIX_LEAF,7+flags.len() as u64,7,&flags,UnsupportedFlags);
        let key_zero = fixture(PlainVersion::V4,7,0,b"",b"");
        // Use a small valid element pair so zero-key shape is otherwise large enough.
        let key_zero_padded = fixture(PlainVersion::V4,7,0,b"",b"name\0val\0");
        assert!(key_zero.len() < key_zero_padded.len());
        check(FIX_LEAF,7+key_zero_padded.len() as u64,7,&key_zero_padded,KeyLimit);
        let key_large = fixture(PlainVersion::V4,7,0,&vec![b'K'; MAX_KEY_BYTES+1],b"");
        check(FIX_LEAF,7+key_large.len() as u64,7,&key_large,KeyLimit);
        let mut key_declared = good.clone();
        key_declared[6+24..6+28].copy_from_slice(&4096u32.to_be_bytes());
        check(FIX_LEAF,total,7,&key_declared,ShortMetadata);
        let mut missing_nul = good.clone();
        missing_nul[6+32+FIX_KEY.len()] = b'X';
        check(FIX_LEAF,total,7,&missing_nul,MetadataFraming);
        for elements in [b"name\0value".as_slice(), b"orphan\0".as_slice(), b"\0value\0".as_slice()] {
            let tail = fixture(PlainVersion::V4,7,0,FIX_KEY,elements);
            check(FIX_LEAF,7+tail.len() as u64,7,&tail,MetadataFraming);
        }
        let longer_elements = fixture(PlainVersion::V4,7,0,FIX_KEY,&vec![b'X';MAX_ELEMENTS_BYTES+1]);
        check(FIX_LEAF,7+longer_elements.len() as u64,7,&longer_elements,ElementsLimit);
        let oversized = vec![0u8;MAX_TAIL_BYTES+1];
        check(FIX_LEAF,oversized.len() as u64,0,&oversized,OversizedTail);
        assert_eq!(cases,23);
        println!("FIREFOX_FORMAT_WITHHELD negative_cases={cases} encrypted_unknown_size_bounds_and_framing_refused=true no_actual_files=true");
    }

    #[test]
    fn same_lexical_rule_path_has_distinct_independent_layout_observations() {
        use crate::RebuildProof;
        use fadda_core::{NetRefVerdict, VerdictTier};
        use std::path::Path;
        let root = Path::new(r"G:\Users\Fixture\AppData\Local\Mozilla\Firefox\Profiles\fixture.default\cache2");
        let before = RebuildProof::classify_path_rules(root,None,&NetRefVerdict::default());
        // This is existing pure lexical behavior, NOT a mint or approval.
        assert_eq!(before.0, VerdictTier::Safe);
        assert_eq!(before.1.map(|r| r.id), Some("firefox_cache2"));
        let candidate = fixture(PlainVersion::V4, 777, 0, FIX_KEY, b"name\0fixture\0");
        let other_key = fixture(PlainVersion::V4, 777, 0, OTHER_KEY, b"name\0fixture\0");
        review(receipt(FIX_LEAF,777,&candidate), PlainVersion::V4, StoredPinBit::Clear);
        assert_eq!(receipt(FIX_LEAF,777,&other_key), Observation::Withheld(Unsupported::NameKeyMismatch));
        review(receipt(OTHER_LEAF,777,&other_key), PlainVersion::V4, StoredPinBit::Clear);
        let arbitrary_same_name_tail = vec![0u8;candidate.len()];
        assert!(!matches!(receipt(FIX_LEAF,777,&arbitrary_same_name_tail), Observation::ReviewOnly(_)));
        // Even an exactly copied shape/key digest at this same lexical name
        // cannot tell whether a user retained it, or whether it belongs to a
        // current browser/profile. No owner/rebuild/retention field says yes.
        review(receipt(FIX_LEAF,777,&candidate.clone()), PlainVersion::V4, StoredPinBit::Clear);
        let after = RebuildProof::classify_path_rules(root,None,&NetRefVerdict::default());
        assert_eq!(after.0,before.0);
        assert_eq!(after.1.map(|r|r.id),before.1.map(|r|r.id));
        println!("FIREFOX_LEXICAL_EVIDENCE same_root_rule_unchanged=true shape_same_name_random_refused=true different_key_same_name_refused=true correct_name_match_review_only=true copied_metadata_still_no_owner_rebuild_retention_proof=true no_token_mint_or_io=true");
    }
}
