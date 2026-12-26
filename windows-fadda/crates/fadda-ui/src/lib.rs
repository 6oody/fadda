//! Native Windows Desktop UI for Fadda (فضّي — نضّف جهازك بأمان).
//! Primary GUI: pure-Rust Win32 + Direct2D + DirectWrite + WIC native desktop app
//! covering Cleaner, AppMove, Undelete, and Settings with real Windows Arabic shaping & RTL.
//! Legacy fallback: zero-dependency Win32 RTL window (`run_native_rtl_window`).

mod archive_path_reader;
mod archive_source_review;
pub mod batch_scan;
pub mod duplicate_review;
pub mod fast_overview;
mod inventory_progress;
pub mod layout;
pub mod profile_advisory;
mod recovery_recorded_text;
mod smart_review_display;
#[cfg(any(windows, test))]
mod startup_placement;
pub mod state;
#[cfg(windows)]
mod win_d2d;

pub use state::{ActionResult, ActiveTab, AppState, DesktopGuiBackend, ThemeMode};

use fadda_core::{AnalyzedItem, FaddaSettings, VerdictTier};
use std::path::{Path, PathBuf};

/// Launches the pure-Rust native Win32 + Direct2D + DirectWrite desktop GUI.
pub fn run_desktop_gui(backend: Box<dyn DesktopGuiBackend>) -> Result<(), String> {
    #[cfg(windows)]
    {
        win_d2d::run_native_d2d_window(backend)
    }
    #[cfg(not(windows))]
    {
        let _ = backend;
        Err("Native Windows Direct2D GUI is only available on Windows".into())
    }
}

/// Renders crisp offscreen Direct2D + DirectWrite PNG previews of all 4 tabs (for CI & QA).
pub fn render_preview_pngs(
    backend: Box<dyn DesktopGuiBackend>,
    out_dir: &Path,
    include_demo: bool,
) -> Result<Vec<PathBuf>, String> {
    #[cfg(windows)]
    {
        win_d2d::render_preview_pngs(backend, out_dir, include_demo)
    }
    #[cfg(not(windows))]
    {
        let _ = (backend, out_dir, include_demo);
        Err("Direct2D WIC preview rendering is only available on Windows".into())
    }
}

#[derive(Debug, Clone)]
pub struct UiSummary {
    pub safe_bytes: u64,
    pub safe_count: usize,
    pub review_bytes: u64,
    pub review_count: usize,
    pub ai_bytes: u64,
    pub ai_count: usize,
    pub elapsed_ms: u128,
    pub warm_path: bool,
    pub fallback_notice_ar: Option<String>,
    pub low_disk_notice_ar: Option<String>,
    pub completeness_notice_ar: Option<String>,
}

impl UiSummary {
    pub fn from_items(
        items: &[AnalyzedItem],
        elapsed_ms: u128,
        warm_path: bool,
        fallback_notice_ar: Option<String>,
        low_disk_notice_ar: Option<String>,
        completeness_notice_ar: Option<String>,
    ) -> Self {
        let mut s = Self {
            safe_bytes: 0,
            safe_count: 0,
            review_bytes: 0,
            review_count: 0,
            ai_bytes: 0,
            ai_count: 0,
            elapsed_ms,
            warm_path,
            fallback_notice_ar,
            low_disk_notice_ar,
            completeness_notice_ar,
        };
        for it in items {
            match it.tier {
                VerdictTier::Safe => {
                    s.safe_bytes += it.size_bytes;
                    s.safe_count += 1;
                }
                VerdictTier::Review => {
                    s.review_bytes += it.size_bytes;
                    s.review_count += 1;
                }
                VerdictTier::FoundByAi => {
                    s.ai_bytes += it.size_bytes;
                    s.ai_count += 1;
                }
                VerdictTier::ProtectedOrUnknown => {}
            }
        }
        s
    }

    pub fn headline_ar(&self) -> String {
        let gb = (self.safe_bytes as f64) / (1024.0 * 1024.0 * 1024.0);
        let secs = (self.elapsed_ms as f64) / 1000.0;
        if gb >= 0.1 {
            format!(
                "الحجم المنطقي المسجّل للعناصر المصنّفة آمنة: {gb:.2} جيجا • التحليل: {secs:.2} ثانية"
            )
        } else {
            let mb = (self.safe_bytes as f64) / (1024.0 * 1024.0);
            format!(
                "الحجم المنطقي المسجّل للعناصر المصنّفة آمنة: {mb:.1} ميجا • التحليل: {secs:.2} ثانية"
            )
        }
    }
}

pub trait UiCallbacks {
    fn on_analyze(&mut self) -> (UiSummary, Vec<AnalyzedItem>);
    fn on_delete(&mut self) -> String;
    fn on_undo(&mut self) -> String;
    fn settings(&mut self) -> &mut FaddaSettings;
}

#[cfg(any(windows, test))]
fn legacy_cleanup_confirmation_ar(count: usize, logical_bytes: u64) -> String {
    format!(
        "تأكيد التنظيف:\nالتحليل سجّل {count} مرشح وفق القواعد (حجم منطقي تقريبي {:.1} ميجا).\nالقائمة بتعرض لحد 250 نتيجة؛ طلب التنظيف مش محدود بالمعروض.\nالترشيح مش ضمان. نكمل؟",
        logical_bytes as f64 / 1_048_576.0
    )
}

#[cfg(windows)]
#[allow(clippy::upper_case_acronyms)]
pub fn run_native_rtl_window(cb: Box<dyn UiCallbacks>) -> Result<(), String> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    type HWND = isize;
    type HINSTANCE = isize;
    type HMENU = isize;
    type HFONT = isize;
    type WPARAM = usize;
    type LPARAM = isize;
    type LRESULT = isize;

    const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const WS_CHILD: u32 = 0x4000_0000;
    const WS_VSCROLL: u32 = 0x0020_0000;
    const WS_BORDER: u32 = 0x0080_0000;
    const WS_EX_LAYOUTRTL: u32 = 0x0040_0000;
    const BS_DEFPUSHBUTTON: u32 = 0x0001;
    const BS_PUSHBUTTON: u32 = 0x0000;
    const LBS_NOINTEGRALHEIGHT: u32 = 0x0100;
    const WM_CREATE: u32 = 0x0001;
    const WM_DESTROY: u32 = 0x0002;
    const WM_COMMAND: u32 = 0x0111;
    const WM_SETFONT: u32 = 0x0030;
    const LB_ADDSTRING: u32 = 0x0180;
    const LB_RESETCONTENT: u32 = 0x0184;
    const MB_YESNO: u32 = 0x0004;
    const MB_ICONQUESTION: u32 = 0x0020;
    const MB_ICONINFORMATION: u32 = 0x0040;
    const IDYES: i32 = 6;
    const ID_BTN_ANALYZE: usize = 101;
    const ID_BTN_DELETE: usize = 102;
    const ID_BTN_UNDO: usize = 103;
    const ID_BTN_SETTINGS: usize = 104;

    #[repr(C)]
    struct WndClassExW {
        cb_size: u32,
        style: u32,
        lpfn_wnd_proc: extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: HINSTANCE,
        h_icon: isize,
        h_cursor: isize,
        hbr_background: isize,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
        h_icon_sm: isize,
    }

    #[repr(C)]
    struct Msg {
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        time: u32,
        pt: [i32; 2],
    }

    extern "system" {
        fn GetModuleHandleW(lpModuleName: *const u16) -> HINSTANCE;
        fn RegisterClassExW(lpwcx: *const WndClassExW) -> u16;
        fn CreateWindowExW(
            dwExStyle: u32,
            lpClassName: *const u16,
            lpWindowName: *const u16,
            dwStyle: u32,
            x: i32,
            y: i32,
            nWidth: i32,
            nHeight: i32,
            hWndParent: HWND,
            hMenu: HMENU,
            hInstance: HINSTANCE,
            lpParam: *mut c_void,
        ) -> HWND;
        fn DefWindowProcW(hWnd: HWND, msg: u32, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
        fn GetMessageW(lpMsg: *mut Msg, hWnd: HWND, wMsgFilterMin: u32, wMsgFilterMax: u32) -> i32;
        fn TranslateMessage(lpMsg: *const Msg) -> i32;
        fn DispatchMessageW(lpMsg: *const Msg) -> LRESULT;
        fn PostQuitMessage(nExitCode: i32);
        fn SetWindowTextW(hWnd: HWND, lpString: *const u16) -> i32;
        fn SendMessageW(hWnd: HWND, msg: u32, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
        fn SetWindowLongPtrW(hWnd: HWND, nIndex: i32, dwNewLong: isize) -> isize;
        fn GetWindowLongPtrW(hWnd: HWND, nIndex: i32) -> isize;
        fn MessageBoxW(hWnd: HWND, lpText: *const u16, lpCaption: *const u16, uType: u32) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateFontW(
            cHeight: i32,
            cWidth: i32,
            cEscapement: i32,
            cOrientation: i32,
            cWeight: i32,
            bItalic: u32,
            bUnderline: u32,
            bStrikeOut: u32,
            iCharSet: u32,
            iOutPrecision: u32,
            iClipPrecision: u32,
            iQuality: u32,
            iPitchAndFamily: u32,
            pszFaceName: *const u16,
        ) -> HFONT;
    }

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(Some(0))
            .collect()
    }

    struct State {
        cb: Box<dyn UiCallbacks>,
        lbl_headline: HWND,
        lbl_cards: HWND,
        lbl_notice: HWND,
        list_items: HWND,
        last_safe_count: usize,
        last_safe_bytes: u64,
    }

    extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        unsafe {
            match msg {
                WM_CREATE => 0,
                WM_COMMAND => {
                    let ptr = GetWindowLongPtrW(hwnd, -21) as *mut State;
                    if !ptr.is_null() {
                        let st = &mut *ptr;
                        let id = wp & 0xFFFF;
                        if id == ID_BTN_ANALYZE {
                            let (sum, items) = st.cb.on_analyze();
                            st.last_safe_count = sum.safe_count;
                            st.last_safe_bytes = sum.safe_bytes;
                            let hl = wide(&sum.headline_ar());
                            SetWindowTextW(st.lbl_headline, hl.as_ptr());
                            let cards = format!(
                                "آمن ({} عنصر: {:.1} ميجا)  |  للمراجعة ({} عنصر: {:.1} ميجا)  |  لقاها الذكاء ({} عنصر: {:.1} ميجا)",
                                sum.safe_count,
                                sum.safe_bytes as f64 / 1_048_576.0,
                                sum.review_count,
                                sum.review_bytes as f64 / 1_048_576.0,
                                sum.ai_count,
                                sum.ai_bytes as f64 / 1_048_576.0,
                            );
                            let cw = wide(&cards);
                            SetWindowTextW(st.lbl_cards, cw.as_ptr());

                            let mut parts: Vec<String> = Vec::new();
                            if let Some(ref c) = sum.completeness_notice_ar {
                                parts.push(c.clone());
                            }
                            if let Some(ref a) = sum.low_disk_notice_ar {
                                parts.push(a.clone());
                            }
                            if let Some(ref b) = sum.fallback_notice_ar {
                                parts.push(b.clone());
                            }
                            let notice_txt = if !parts.is_empty() {
                                parts.join(" — ")
                            } else if sum.warm_path {
                                "فحص سريع جاهز — العناصر الآمنة فقط محددة للمسح.".into()
                            } else {
                                "تم بناء الفهرس — الفحوصات القادمة هتكون في أقل من ثانية.".into()
                            };
                            let nw = wide(&notice_txt);
                            SetWindowTextW(st.lbl_notice, nw.as_ptr());

                            SendMessageW(st.list_items, LB_RESETCONTENT, 0, 0);
                            for it in items.iter().take(250) {
                                let badge = match it.tier {
                                    VerdictTier::Safe => "[آمن ✓]",
                                    VerdictTier::Review => "[مراجعة]",
                                    VerdictTier::FoundByAi => "[ذكاء]",
                                    VerdictTier::ProtectedOrUnknown => continue,
                                };
                                let row = format!(
                                    "{} {:.1} ميجا — {} ({})",
                                    badge,
                                    it.size_bytes as f64 / 1_048_576.0,
                                    it.reason_ar,
                                    it.path.display()
                                );
                                let rw = wide(&row);
                                SendMessageW(st.list_items, LB_ADDSTRING, 0, rw.as_ptr() as isize);
                            }
                        } else if id == ID_BTN_DELETE {
                            if st.last_safe_count == 0 {
                                let mw = wide("اضغط «حلّل» الأول عشان نحدد الملفات الآمنة للمسح.");
                                let cap = wide("فضّي");
                                MessageBoxW(hwnd, mw.as_ptr(), cap.as_ptr(), MB_ICONINFORMATION);
                            } else {
                                let confirm = legacy_cleanup_confirmation_ar(
                                    st.last_safe_count,
                                    st.last_safe_bytes,
                                );
                                let cw = wide(&confirm);
                                let cap = wide("فضّي — تأكيد التنظيف");
                                if MessageBoxW(
                                    hwnd,
                                    cw.as_ptr(),
                                    cap.as_ptr(),
                                    MB_YESNO | MB_ICONQUESTION,
                                ) == IDYES
                                {
                                    let msg_txt = st.cb.on_delete();
                                    st.last_safe_count = 0;
                                    st.last_safe_bytes = 0;
                                    let mw = wide(&msg_txt);
                                    let cap_done = wide("فضّي — نتيجة التنظيف");
                                    SetWindowTextW(st.lbl_headline, mw.as_ptr());
                                    MessageBoxW(
                                        hwnd,
                                        mw.as_ptr(),
                                        cap_done.as_ptr(),
                                        MB_ICONINFORMATION,
                                    );
                                }
                            }
                        } else if id == ID_BTN_UNDO {
                            let msg_txt = st.cb.on_undo();
                            let mw = wide(&msg_txt);
                            let cap = wide("فضّي — استرجاع");
                            MessageBoxW(hwnd, mw.as_ptr(), cap.as_ptr(), MB_ICONINFORMATION);
                        } else if id == ID_BTN_SETTINGS {
                            let state_str = "الاستعلام عبر الإنترنت: غير متاح في النسخة الحالية";
                            let mw = wide(state_str);
                            let cap = wide("إعدادات فضّي");
                            MessageBoxW(hwnd, mw.as_ptr(), cap.as_ptr(), MB_ICONINFORMATION);
                        }
                    }
                    0
                }
                WM_DESTROY => {
                    PostQuitMessage(0);
                    0
                }
                _ => DefWindowProcW(hwnd, msg, wp, lp),
            }
        }
    }

    unsafe {
        let hinst = GetModuleHandleW(core::ptr::null());
        let cls = wide("FaddaMainWnd");
        let wc = WndClassExW {
            cb_size: core::mem::size_of::<WndClassExW>() as u32,
            style: 3,
            lpfn_wnd_proc: wnd_proc,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: hinst,
            h_icon: 0,
            h_cursor: 0,
            hbr_background: 6,
            lpsz_menu_name: core::ptr::null(),
            lpsz_class_name: cls.as_ptr(),
            h_icon_sm: 0,
        };
        RegisterClassExW(&wc);

        let title = wide("فضّي — نضّف جهازك بأمان");
        let hwnd = CreateWindowExW(
            WS_EX_LAYOUTRTL,
            cls.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            120,
            90,
            860,
            620,
            0,
            0,
            hinst,
            core::ptr::null_mut(),
        );
        if hwnd == 0 {
            return Err("CreateWindowExW failed".into());
        }

        let font_name = wide("Segoe UI");
        let font_big = CreateFontW(
            -24,
            0,
            0,
            0,
            700,
            0,
            0,
            0,
            1,
            0,
            0,
            0,
            0,
            font_name.as_ptr(),
        );
        let font_ui = CreateFontW(
            -16,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            0,
            0,
            font_name.as_ptr(),
        );

        let static_cls = wide("STATIC");
        let btn_cls = wide("BUTTON");
        let lb_cls = wide("LISTBOX");

        let hl_txt = wide("اضغط «حلّل»، اضغط «امسح» — المساحة ترجع، وولا برنامج بيتأثر.");
        let lbl_headline = CreateWindowExW(
            0,
            static_cls.as_ptr(),
            hl_txt.as_ptr(),
            WS_CHILD | WS_VISIBLE,
            24,
            20,
            790,
            38,
            hwnd,
            0,
            hinst,
            core::ptr::null_mut(),
        );
        SendMessageW(lbl_headline, WM_SETFONT, font_big as usize, 1);

        let btn_a_txt = wide("حلّل");
        let btn_a = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            btn_a_txt.as_ptr(),
            WS_CHILD | WS_VISIBLE | BS_DEFPUSHBUTTON,
            24,
            72,
            240,
            56,
            hwnd,
            ID_BTN_ANALYZE as isize,
            hinst,
            core::ptr::null_mut(),
        );
        SendMessageW(btn_a, WM_SETFONT, font_big as usize, 1);

        let btn_d_txt = wide("امسح");
        let btn_d = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            btn_d_txt.as_ptr(),
            WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON,
            284,
            72,
            240,
            56,
            hwnd,
            ID_BTN_DELETE as isize,
            hinst,
            core::ptr::null_mut(),
        );
        SendMessageW(btn_d, WM_SETFONT, font_big as usize, 1);

        let btn_u_txt = wide("تراجع (Undo)");
        let btn_u = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            btn_u_txt.as_ptr(),
            WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON,
            544,
            72,
            140,
            56,
            hwnd,
            ID_BTN_UNDO as isize,
            hinst,
            core::ptr::null_mut(),
        );
        SendMessageW(btn_u, WM_SETFONT, font_ui as usize, 1);

        let btn_s_txt = wide("⚙ الإعدادات");
        let btn_s = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            btn_s_txt.as_ptr(),
            WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON,
            700,
            72,
            114,
            56,
            hwnd,
            ID_BTN_SETTINGS as isize,
            hinst,
            core::ptr::null_mut(),
        );
        SendMessageW(btn_s, WM_SETFONT, font_ui as usize, 1);

        let cards_init = wide("آمن: —  |  للمراجعة: —  |  لقاها الذكاء: —");
        let lbl_cards = CreateWindowExW(
            0,
            static_cls.as_ptr(),
            cards_init.as_ptr(),
            WS_CHILD | WS_VISIBLE,
            24,
            142,
            790,
            26,
            hwnd,
            0,
            hinst,
            core::ptr::null_mut(),
        );
        SendMessageW(lbl_cards, WM_SETFONT, font_ui as usize, 1);

        let notice_init = wide("جاهز للفحص — لا يتم مسح أي ملف إلا بعد ضغط «امسح».");
        let lbl_notice = CreateWindowExW(
            0,
            static_cls.as_ptr(),
            notice_init.as_ptr(),
            WS_CHILD | WS_VISIBLE,
            24,
            172,
            790,
            24,
            hwnd,
            0,
            hinst,
            core::ptr::null_mut(),
        );
        SendMessageW(lbl_notice, WM_SETFONT, font_ui as usize, 1);

        let list_items = CreateWindowExW(
            0,
            lb_cls.as_ptr(),
            wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_BORDER | WS_VSCROLL | LBS_NOINTEGRALHEIGHT,
            24,
            204,
            790,
            356,
            hwnd,
            0,
            hinst,
            core::ptr::null_mut(),
        );
        SendMessageW(list_items, WM_SETFONT, font_ui as usize, 1);

        let state = Box::new(State {
            cb,
            lbl_headline,
            lbl_cards,
            lbl_notice,
            list_items,
            last_safe_count: 0,
            last_safe_bytes: 0,
        });
        SetWindowLongPtrW(hwnd, -21, Box::into_raw(state) as isize);

        let mut msg = core::mem::zeroed::<Msg>();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn run_native_rtl_window(_cb: Box<dyn UiCallbacks>) -> Result<(), String> {
    Err("Win32 RTL GUI runs on Windows; use --analyze, --bench, or --selftest on Linux".into())
}

#[cfg(test)]
mod ui_summary_headline_tests {
    use super::*;
    use std::path::PathBuf;

    fn item(tier: VerdictTier, size_bytes: u64, selected: bool) -> AnalyzedItem {
        AnalyzedItem {
            path: PathBuf::from("synthetic"),
            size_bytes,
            file_count: 1,
            tier,
            rule_id: None,
            owner_app: None,
            reason_ar: "اختبار".into(),
            reason_en: "synthetic".into(),
            ai: None,
            netref: Default::default(),
            selected,
        }
    }

    #[test]
    fn legacy_cleanup_confirmation_describes_unshown_candidates_without_guaranteeing_safety() {
        let actual = legacy_cleanup_confirmation_ar(251, 8_388_608);
        assert_eq!(
            actual,
            "تأكيد التنظيف:\nالتحليل سجّل 251 مرشح وفق القواعد (حجم منطقي تقريبي 8.0 ميجا).\nالقائمة بتعرض لحد 250 نتيجة؛ طلب التنظيف مش محدود بالمعروض.\nالترشيح مش ضمان. نكمل؟"
        );
        assert!(!actual.contains("ولا برنامج أو ملف شخصي بيتأثر"));
        assert!(!actual.contains("مساحة مضمونة"));
    }

    #[test]
    fn legacy_headline_reports_recorded_logical_candidate_size_without_reclaim_claim() {
        const GIB: u64 = 1024 * 1024 * 1024;
        let check = |summary: &UiSummary, expected: &str| {
            let text = summary.headline_ar();
            assert_eq!(
                text,
                format!(
                    "الحجم المنطقي المسجّل للعناصر المصنّفة آمنة: {expected} • التحليل: 1.25 ثانية"
                )
            );
            for claim in ["تقدر ترجّع", "بأمان", "مساحة مستردّة", "مساحة مضمونة"]
            {
                assert!(!text.contains(claim));
            }
        };
        let empty = UiSummary::from_items(&[], 1250, false, None, None, None);
        assert_eq!((empty.safe_count, empty.safe_bytes), (0, 0));
        check(&empty, "0.0 ميجا");
        let zero_item = [item(VerdictTier::Safe, 0, true)];
        let known_zero = UiSummary::from_items(&zero_item, 1250, false, None, None, None);
        assert_eq!((known_zero.safe_count, known_zero.safe_bytes), (1, 0));
        assert!(zero_item[0].selected);
        check(&known_zero, "0.0 ميجا");

        // Preserve the existing units, threshold and rounding. The other
        // tiers remain excluded from the SAFE logical-size sum.
        for (bytes, expected) in [
            (1_572_864, "1.5 ميجا"),
            (107_374_182, "102.4 ميجا"),
            (107_374_183, "0.10 جيجا"),
            (GIB, "1.00 جيجا"),
        ] {
            let items = [
                item(VerdictTier::Safe, bytes, true),
                item(VerdictTier::Review, 2 * GIB, false),
                item(VerdictTier::FoundByAi, 3 * GIB, false),
                item(VerdictTier::ProtectedOrUnknown, 4 * GIB, false),
            ];
            let summary = UiSummary::from_items(&items, 1250, true, None, None, None);
            assert_eq!((summary.safe_count, summary.safe_bytes), (1, bytes));
            assert_eq!((summary.review_count, summary.review_bytes), (1, 2 * GIB));
            assert_eq!((summary.ai_count, summary.ai_bytes), (1, 3 * GIB));
            assert_eq!(summary.elapsed_ms, 1250);
            assert!(summary.warm_path);
            assert!(items[0].selected && items[1..].iter().all(|item| !item.selected));
            check(&summary, expected);
        }
        println!(
            "LEGACY_HEADLINE_LOGICAL empty_and_known_zero=true four_size_boundaries=true numeric_elapsed_unchanged=true tiers_selection_unchanged=true no_reclaim_claim=true no_worker=true"
        );
    }
}
