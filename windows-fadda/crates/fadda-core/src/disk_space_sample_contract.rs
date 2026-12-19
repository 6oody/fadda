//! Synthetic contract for a future optional disk-space sampler. This module is
//! compiled only for tests; it has no OS imports, resolver or production users.

#[repr(C)]
#[derive(Default)]
struct DiskSpaceInformation {
    actual_total: u64,
    actual_available: u64,
    _actual_pool_unavailable: u64,
    caller_total: u64,
    caller_available: u64,
    _caller_pool_unavailable: u64,
    used: u64,
    _total_reserved: u64,
    _volume_storage_reserve: u64,
    _available_committed: u64,
    _pool_available: u64,
    sectors_per_unit: u32,
    bytes_per_sector: u32,
}

#[derive(Debug, PartialEq, Eq)]
struct VolumeBytes {
    total: u64,
    used: u64,
    free: u64,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Evidence {
    volume: Option<VolumeBytes>,
    caller_headroom: Option<u64>,
}

type Sampler = unsafe extern "system" fn(*const u16, *mut DiskSpaceInformation) -> i32;

fn sample_with_fake_resolver(resolve: impl FnOnce(&[u8]) -> Option<Sampler>) -> Evidence {
    let Some(sample) = resolve(b"GetDiskSpaceInformationW\0") else {
        return Evidence::default();
    };
    let mut raw = DiskSpaceInformation::default();
    let root = [u16::from(b'X'), u16::from(b':'), u16::from(b'\\'), 0];
    // Contract only: callers supply an inert test callback; both buffers live
    // through that callback. Do not read even plausible output on non-S_OK.
    if unsafe { sample(root.as_ptr(), &mut raw) } != 0 {
        return Evidence::default();
    }
    convert(raw)
}

fn convert(raw: DiskSpaceInformation) -> Evidence {
    let bytes_per_unit = u64::from(raw.sectors_per_unit) * u64::from(raw.bytes_per_sector);
    if bytes_per_unit == 0 || raw.actual_total == 0 {
        return Evidence::default();
    }
    let bytes = |units: u64| units.checked_mul(bytes_per_unit);
    let volume = (|| {
        if raw.used > raw.actual_total || raw.actual_available > raw.actual_total {
            return None;
        }
        Some(VolumeBytes {
            total: bytes(raw.actual_total)?,
            used: bytes(raw.used)?,
            free: bytes(raw.actual_available)?,
        })
    })();
    let caller_headroom = (|| {
        if raw.caller_available > raw.caller_total || raw.caller_total > raw.actual_total {
            return None;
        }
        bytes(raw.caller_total)?;
        bytes(raw.caller_available)
    })();
    Evidence {
        volume,
        caller_headroom,
    }
}

fn fixture() -> DiskSpaceInformation {
    DiskSpaceInformation {
        actual_total: 1_000,
        actual_available: 150,
        used: 700,
        caller_total: 500,
        caller_available: 40,
        _actual_pool_unavailable: 100,
        _total_reserved: 50,
        _volume_storage_reserve: 20,
        sectors_per_unit: 8,
        bytes_per_sector: 512,
        ..Default::default()
    }
}

unsafe extern "system" fn fake<const HR: i32>(
    _: *const u16,
    out: *mut DiskSpaceInformation,
) -> i32 {
    // The only caller provides a writable stack allocation for the full record.
    unsafe { out.write(fixture()) };
    HR
}

#[cfg(target_pointer_width = "64")]
#[test]
fn matches_documented_x64_abi_shape() {
    use std::mem::{align_of, size_of};

    let sample = DiskSpaceInformation::default();
    let base = std::ptr::addr_of!(sample) as usize;
    assert_eq!(size_of::<DiskSpaceInformation>(), 96);
    assert_eq!(align_of::<DiskSpaceInformation>(), 8);
    assert_eq!(std::ptr::addr_of!(sample.used) as usize - base, 48);
    assert_eq!(
        std::ptr::addr_of!(sample.sectors_per_unit) as usize - base,
        88
    );
    assert_eq!(
        std::ptr::addr_of!(sample.bytes_per_sector) as usize - base,
        92
    );
}

#[test]
fn direct_units_keep_volume_used_and_caller_headroom_separate() {
    let evidence = sample_with_fake_resolver(|symbol| {
        assert_eq!(symbol, b"GetDiskSpaceInformationW\0");
        Some(fake::<0>)
    });
    assert_eq!(
        evidence,
        Evidence {
            volume: Some(VolumeBytes {
                total: 4_096_000,
                used: 2_867_200,
                free: 614_400,
            }),
            caller_headroom: Some(163_840),
        }
    );
}

#[test]
fn missing_symbol_and_non_success_hresult_produce_no_evidence() {
    assert_eq!(sample_with_fake_resolver(|_| None), Evidence::default());
    assert_eq!(
        sample_with_fake_resolver(|_| Some(fake::<{ -1 }>)),
        Evidence::default()
    );
    assert_eq!(
        sample_with_fake_resolver(|_| Some(fake::<1>)),
        Evidence::default()
    );
}

#[test]
fn known_zero_and_invalid_domains_are_distinct() {
    let mut raw = fixture();
    raw.caller_available = 0;
    raw.actual_available = 0;
    let evidence = convert(raw);
    assert_eq!(evidence.caller_headroom, Some(0));
    assert_eq!(evidence.volume.unwrap().free, 0);

    let mut raw = fixture();
    raw.used = raw.actual_total + 1;
    let evidence = convert(raw);
    assert!(evidence.volume.is_none());
    assert_eq!(evidence.caller_headroom, Some(163_840));

    let mut raw = fixture();
    raw.caller_available = raw.caller_total + 1;
    let evidence = convert(raw);
    assert!(evidence.volume.is_some());
    assert!(evidence.caller_headroom.is_none());

    let mut raw = fixture();
    raw.bytes_per_sector = 0;
    assert_eq!(convert(raw), Evidence::default());

    let mut raw = fixture();
    raw.actual_total = u64::MAX;
    assert!(convert(raw).volume.is_none());
}
