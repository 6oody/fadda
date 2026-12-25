//! Narrow pre-Engine route for an ordinary Windows launch with no assigned G:.
//! The information view is a static native dialog, not the operational desktop.

const G_BIT: u32 = 1 << 6;
const CAPTION: &str = "فضّي — الصفحة الرئيسية (عرض فقط)";
const INFORMATION: &str = concat!(
    "قرص G: مش ظاهر حاليًا.\n",
    "فضّي محتاج مساحة العمل المسموح بها على القرص ده عشان يشغّل المهام.\n\n",
    "المهام غير متاحة في وضع العرض فقط:\n",
    "• فضّي مساحة: ترشيحات للتنظيف.\n",
    "• استعرض الأقراص: حصر الملفات.\n",
    "• دوّر على ملفات اتحذفت.\n",
    "• اعمل نسخة أو استعد منها.\n",
    "• انقل برنامج لقرص تاني.\n\n",
    "الفحص والحذف والاستعادة والنقل وتغيير الإعدادات مش متاحين هنا.\n",
    "اقفل وافتح فضّي بعد توفر مساحة العمل الصحيحة."
);

#[derive(Clone, Copy)]
struct StartupIntent {
    windows: bool,
    argc: usize,
    explicit_data_dir: bool,
    explicit_capture_dir: bool,
    explicit_capture_demo: bool,
}

fn route<T>(
    intent: StartupIntent,
    logical_drive_mask: impl FnOnce() -> u32,
    information_only: impl FnOnce() -> T,
    existing: impl FnOnce() -> T,
) -> T {
    // No probing for explicit CLI/environment intent or another platform.
    if intent.windows
        && intent.argc == 1
        && !intent.explicit_data_dir
        && !intent.explicit_capture_dir
        && !intent.explicit_capture_demo
    {
        let mask = logical_drive_mask();
        // Zero is API failure, not evidence of an absent drive.
        // A set G: bit only means the letter is assigned, not write authority.
        if mask != 0 && mask & G_BIT == 0 {
            // Once selected, never fall through to Engine or re-probe.
            return information_only();
        }
    }
    existing()
}

#[cfg(windows)]
pub(crate) fn route_native_home(argc: usize, existing: impl FnOnce()) {
    // Presence, not decoded/nonempty value: never treat an explicit invalid
    // or empty environment override as a request to downgrade the launch.
    let intent = StartupIntent {
        windows: true,
        argc,
        explicit_data_dir: std::env::var_os("FADDA_DATA_DIR").is_some(),
        explicit_capture_dir: std::env::var_os("FADDA_CAPTURE_DIR").is_some(),
        explicit_capture_demo: std::env::var_os("FADDA_CAPTURE_DEMO").is_some(),
    };
    route(intent, query_drive_letters, show_information_only, existing);
}

#[cfg(windows)]
fn query_drive_letters() -> u32 {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLogicalDrives() -> u32;
    }
    // Read the assigned-letter bitmask only: no volume metadata or capacity probe.
    unsafe { GetLogicalDrives() }
}

#[cfg(windows)]
fn show_information_only() {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }
    const MB_OK: u32 = 0x0000_0000;
    const MB_ICONINFORMATION: u32 = 0x0000_0040;
    const MB_RIGHT: u32 = 0x0008_0000;
    const MB_RTLREADING: u32 = 0x0010_0000;
    let text: Vec<u16> = INFORMATION.encode_utf16().chain(Some(0)).collect();
    let caption: Vec<u16> = CAPTION.encode_utf16().chain(Some(0)).collect();
    // One information dialog, no operational action/capture, no Worker/Engine.
    // Even dialog failure returns from this route; never attempt writable startup.
    unsafe {
        let _ = MessageBoxW(
            0,
            text.as_ptr(),
            caption.as_ptr(),
            MB_OK | MB_ICONINFORMATION | MB_RIGHT | MB_RTLREADING,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn ordinary_missing_g_is_only_information_route() {
        for windows in [false, true] {
            for argc in [0, 1, 2] {
                for env_bits in 0..8 {
                    for mask in [0, 1 << 2, (1 << 2) | (1 << 3), G_BIT, (1 << 2) | G_BIT] {
                        let intent = StartupIntent {
                            windows,
                            argc,
                            explicit_data_dir: env_bits & 1 != 0,
                            explicit_capture_dir: env_bits & 2 != 0,
                            explicit_capture_demo: env_bits & 4 != 0,
                        };
                        let probe_count = Cell::new(0);
                        let info_count = Cell::new(0);
                        let existing_count = Cell::new(0);
                        let result = route(
                            intent,
                            || {
                                probe_count.set(probe_count.get() + 1);
                                mask
                            },
                            || {
                                info_count.set(info_count.get() + 1);
                                "information"
                            },
                            || {
                                existing_count.set(existing_count.get() + 1);
                                "existing"
                            },
                        );
                        let ordinary = windows && argc == 1 && env_bits == 0;
                        let missing = ordinary && mask != 0 && mask & G_BIT == 0;
                        assert_eq!(probe_count.get(), u32::from(ordinary));
                        assert_eq!(info_count.get(), u32::from(missing));
                        assert_eq!(existing_count.get(), u32::from(!missing));
                        assert_eq!(result, if missing { "information" } else { "existing" });
                    }
                }
            }
        }
    }

    #[test]
    fn info_route_never_falls_through_or_rechecks() {
        let probes = Cell::new(0);
        let mask = Cell::new(1 << 2);
        let result = route(
            StartupIntent {
                windows: true,
                argc: 1,
                explicit_data_dir: false,
                explicit_capture_dir: false,
                explicit_capture_demo: false,
            },
            || {
                probes.set(probes.get() + 1);
                mask.get()
            },
            || {
                // Synthetic G: appearance after selection and synthetic dialog failure.
                mask.set((1 << 2) | G_BIT);
                Err::<(), _>("dialog unavailable")
            },
            || panic!("no Engine or resolver after information-only selection"),
        );
        assert_eq!(result, Err("dialog unavailable"));
        assert_eq!(probes.get(), 1);
    }

    #[test]
    fn information_only_copy_discloses_disabled_tasks() {
        assert!(CAPTION.contains("عرض فقط"));
        assert!(INFORMATION.contains("قرص G: مش ظاهر حاليًا"));
        for label in [
            "فضّي مساحة",
            "استعرض الأقراص",
            "دوّر على ملفات اتحذفت",
            "اعمل نسخة أو استعد منها",
            "انقل برنامج لقرص تاني",
        ] {
            assert!(INFORMATION.contains(label));
        }
        assert!(INFORMATION.contains("مش متاحين هنا"));
        assert!(INFORMATION.contains("اقفل وافتح فضّي"));
    }
}
