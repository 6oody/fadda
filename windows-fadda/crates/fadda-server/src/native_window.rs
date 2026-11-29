//! Native Win32 window: the desktop app runs without a browser, WebView2 or any HTML.
//!
//! The window calls `route_api` directly in this process, so the native front-end and the HTTP
//! API share one engine and one set of safety checks.

#![cfg(windows)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;

use super::report_text::{
    array_body, field_raw, field_u64, human, json_quote, parse_item_lines, split_objects,
};
use super::{route_api, AppState};

type Hwnd = *mut c_void;

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(class: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Hwnd,
        menu: *mut c_void,
        instance: *mut c_void,
        param: *mut c_void,
    ) -> Hwnd;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize;
    fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    fn UpdateWindow(hwnd: Hwnd) -> i32;
    fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn PostQuitMessage(code: i32);
    fn PostMessageW(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> i32;
    fn SendMessageW(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize;
    fn SetWindowTextW(hwnd: Hwnd, text: *const u16) -> i32;
    fn MoveWindow(hwnd: Hwnd, x: i32, y: i32, w: i32, h: i32, repaint: i32) -> i32;
    fn EnableWindow(hwnd: Hwnd, enable: i32) -> i32;
    fn GetClientRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
    fn SetProcessDPIAware() -> i32;
    fn LoadCursorW(instance: *mut c_void, name: *const u16) -> *mut c_void;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike_out: u32,
        char_set: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_and_family: u32,
        face: *const u16,
    ) -> *mut c_void;
    fn DeleteObject(obj: *mut c_void) -> i32;
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    w_param: usize,
    l_param: isize,
    time: u32,
    pt_x: i32,
    pt_y: i32,
    private: u32,
}

#[repr(C)]
struct WndClassW {
    style: u32,
    wnd_proc: Option<unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize>,
    cls_extra: i32,
    wnd_extra: i32,
    instance: *mut c_void,
    icon: *mut c_void,
    cursor: *mut c_void,
    background: *mut c_void,
    menu_name: *const u16,
    class_name: *const u16,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_TABSTOP: u32 = 0x0001_0000;
const WS_BORDER: u32 = 0x0080_0000;
const WS_VSCROLL: u32 = 0x0020_0000;
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
const LBS_NOTIFY: u32 = 0x0000_0001;
const LBS_NOINTEGRALHEIGHT: u32 = 0x0000_0100;
const SS_NOPREFIX: u32 = 0x0000_0080;
const SW_SHOW: i32 = 5;
const WM_CREATE: u32 = 0x0001;
const WM_COMMAND: u32 = 0x0111;
const WM_SIZE: u32 = 0x0005;
const WM_DESTROY: u32 = 0x0002;
const WM_SETFONT: u32 = 0x0030;
const LB_ADDSTRING: u32 = 0x0180;
const LB_RESETCONTENT: u32 = 0x0184;
const LB_SETCURSEL: u32 = 0x0186;
const LB_GETCURSEL: u32 = 0x0188;
const LB_GETTEXT: u32 = 0x0189;
const LB_GETTEXTLEN: u32 = 0x018A;
const COLOR_WINDOW_BRUSH: usize = 6;
const ID_ARROW: usize = 32512;
const WM_APP_SCAN_DONE: u32 = 0x8000 + 1;

const ID_DRIVES: i32 = 101;
const ID_SCAN: i32 = 102;
const ID_CLEAN: i32 = 103;
const ID_RESULTS: i32 = 104;
const ID_STATUS: i32 = 105;
const ID_TITLE: i32 = 106;

const HANDLE_COUNT: usize = 6;

static STATE: OnceLock<Arc<Mutex<AppState>>> = OnceLock::new();
static RESULT_LINES: Mutex<Option<Vec<String>>> = Mutex::new(None);
static RESULT_STATUS: Mutex<String> = Mutex::new(String::new());
static FONTS: OnceLock<(isize, isize)> = OnceLock::new();
static HANDLES: Mutex<[isize; HANDLE_COUNT]> = Mutex::new([0; HANDLE_COUNT]);
static BUSY: AtomicBool = AtomicBool::new(false);

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn handle(index: usize) -> Hwnd {
    HANDLES.lock().unwrap()[index] as Hwnd
}

unsafe fn add_line(listbox: Hwnd, text: &str) {
    let text = wide(text);
    SendMessageW(listbox, LB_ADDSTRING, 0, text.as_ptr() as isize);
}

unsafe fn set_status(text: &str) {
    let text = wide(text);
    SetWindowTextW(handle(4), text.as_ptr());
}

/// Drive summary lines, one per volume, for the top list.
fn drive_lines() -> Vec<String> {
    let Some(state) = STATE.get() else {
        return vec!["الخادم غير جاهز".to_string()];
    };
    let (code, body) = route_api("GET", "/api/drives", "", "", state);
    if code != 200 {
        return vec![format!("تعذّر قراءة الأقراص ({})", code)];
    }
    let Some(drives) = array_body(&body, "drives") else {
        return vec!["لا توجد أقراص".to_string()];
    };
    let mut lines = Vec::new();
    for obj in split_objects(drives) {
        let letter = field_raw(&obj, "letter").unwrap_or_default();
        if letter.is_empty() {
            continue;
        }
        let free = field_u64(&obj, "freeBytes");
        let total = field_u64(&obj, "totalBytes");
        lines.push(format!(
            "{}  —  متاح {} من {}",
            letter,
            human(free),
            human(total)
        ));
    }
    if lines.is_empty() {
        lines.push("لا توجد أقراص".to_string());
    }
    lines
}

unsafe fn selected_drive() -> String {
    let sel = SendMessageW(handle(0), LB_GETCURSEL, 0, 0);
    if sel < 0 {
        return "ALL".to_string();
    }
    let len = SendMessageW(handle(0), LB_GETTEXTLEN, sel as usize, 0);
    if len <= 0 {
        return "ALL".to_string();
    }
    let mut buf = vec![0u16; len as usize + 1];
    SendMessageW(handle(0), LB_GETTEXT, sel as usize, buf.as_mut_ptr() as isize);
    let text = String::from_utf16_lossy(&buf[..len as usize]);
    match text.split_whitespace().next() {
        Some(head) if head.len() >= 2 && head.ends_with(':') => head.to_string(),
        _ => "ALL".to_string(),
    }
}

unsafe fn set_controls_enabled(enabled: bool) {
    let flag = if enabled { 1 } else { 0 };
    EnableWindow(handle(1), flag);
    EnableWindow(handle(2), flag);
    EnableWindow(handle(0), flag);
}

/// Runs the engine off the UI thread, then asks the window to redraw the results.
unsafe fn start_job(hwnd: Hwnd, clean_first: bool) {
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let drive = selected_drive();
    set_controls_enabled(false);
    set_status(if clean_first {
        "جاري التنظيف الآمن ثم إعادة الفحص…"
    } else {
        "جاري الفحص… قد يستغرق ثوانٍ"
    });
    UpdateWindow(hwnd);

    let raw = hwnd as isize;
    thread::spawn(move || {
        let state = match STATE.get() {
            Some(s) => Arc::clone(s),
            None => return,
        };
        let body = format!("{{\"driveLetter\":{}}}", json_quote(&drive));
        let mut status = String::new();

        if clean_first {
            let (code, resp) = route_api("POST", "/api/clean/batch", "", &body, &state);
            if code != 200 {
                status = format!("فشل التنظيف ({}) ", code);
            } else {
                let freed = field_u64(&resp, "freedBytes");
                let count = field_u64(&resp, "deletedCount");
                status = format!("تم تحرير {} ({} عنصر). ", human(freed), count);
            }
        }

        let (code, report) = route_api("POST", "/api/analyze", "", &body, &state);
        let lines = if code == 200 {
            let items = parse_item_lines(&report);
            if status.is_empty() {
                status = if items.is_empty() {
                    "لا توجد عناصر قابلة للتنظيف على هذا القرص.".to_string()
                } else {
                    format!("تم الفحص: {} عنصر.", items.len())
                };
            } else {
                status.push_str(&format!("متبقٍ: {} عنصر.", items.len()));
            }
            items
        } else {
            status.push_str(&format!("فشل الفحص ({})", code));
            Vec::new()
        };

        *RESULT_LINES.lock().unwrap() = Some(lines);
        *RESULT_STATUS.lock().unwrap() = status;
        PostMessageW(raw as Hwnd, WM_APP_SCAN_DONE, 0, 0);
    });
}

unsafe fn refresh_results(hwnd: Hwnd) {
    let results = handle(3);
    SendMessageW(results, LB_RESETCONTENT, 0, 0);
    let lines = RESULT_LINES.lock().unwrap().clone().unwrap_or_default();
    if lines.is_empty() {
        add_line(results, "لا توجد عناصر — اختر قرصًا ثم «فحص»");
    } else {
        for line in &lines {
            add_line(results, line);
        }
    }
    let status = RESULT_STATUS.lock().unwrap().clone();
    if !status.is_empty() {
        set_status(&status);
    }
    BUSY.store(false, Ordering::SeqCst);
    set_controls_enabled(true);
    UpdateWindow(hwnd);
}

unsafe fn layout(hwnd: Hwnd) {
    let mut rect = Rect::default();
    GetClientRect(hwnd, &mut rect);
    let width = (rect.right - rect.left).max(760);
    let height = (rect.bottom - rect.top).max(500);

    let pad = 14;
    let title_h = 28;
    let drives_h = 84;
    let buttons_w = 200;
    let results_y = pad + title_h + 10 + drives_h + 12;
    let footer_h = 28;
    let results_h = (height - results_y - footer_h - pad * 2).max(160);
    let list_w = width - buttons_w - pad * 3;

    MoveWindow(handle(5), pad, pad, width - pad * 2, title_h, 1);
    MoveWindow(handle(0), pad, pad + title_h + 10, list_w, drives_h, 1);
    MoveWindow(handle(1), pad * 2 + list_w, pad + title_h + 10, buttons_w, 32, 1);
    MoveWindow(handle(2), pad * 2 + list_w, pad + title_h + 50, buttons_w, 32, 1);
    MoveWindow(handle(3), pad, results_y, width - pad * 2, results_h, 1);
    MoveWindow(
        handle(4),
        pad,
        height - footer_h - pad,
        width - pad * 2,
        footer_h,
        1,
    );
}

unsafe fn build_controls(hwnd: Hwnd) {
    let instance = GetModuleHandleW(std::ptr::null());
    let class_button = wide("BUTTON");
    let class_listbox = wide("LISTBOX");
    let class_static = wide("STATIC");

    let create = |class: &[u16], text: &[u16], style: u32, id: i32| -> Hwnd {
        CreateWindowExW(
            0,
            class.as_ptr(),
            text.as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            10,
            10,
            hwnd,
            id as *mut c_void,
            instance,
            std::ptr::null_mut(),
        )
    };

    let drives = CreateWindowExW(
        WS_EX_CLIENTEDGE,
        class_listbox.as_ptr(),
        std::ptr::null(),
        WS_CHILD | WS_VISIBLE | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT | WS_VSCROLL | WS_TABSTOP,
        0,
        0,
        10,
        10,
        hwnd,
        ID_DRIVES as *mut c_void,
        instance,
        std::ptr::null_mut(),
    );
    let scan = create(&class_button, &wide("فحص"), WS_TABSTOP, ID_SCAN);
    let clean = create(&class_button, &wide("تنظيف الآمن"), WS_TABSTOP, ID_CLEAN);
    let results = CreateWindowExW(
        WS_EX_CLIENTEDGE,
        class_listbox.as_ptr(),
        std::ptr::null(),
        WS_CHILD | WS_VISIBLE | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT | WS_VSCROLL,
        0,
        0,
        10,
        10,
        hwnd,
        ID_RESULTS as *mut c_void,
        instance,
        std::ptr::null_mut(),
    );
    let status = create(
        &class_static,
        &wide("مستعد"),
        WS_BORDER | SS_NOPREFIX,
        ID_STATUS,
    );
    let heading = create(
        &class_static,
        &wide("فضّي — تنظيف آمن للقرص بدون حذف أي ملف نظام"),
        SS_NOPREFIX,
        ID_TITLE,
    );

    {
        let mut handles = HANDLES.lock().unwrap();
        for (slot, value) in handles.iter_mut().zip([
            drives, scan, clean, results, status, heading,
        ]) {
            *slot = value as isize;
        }
    }

    let (normal, bold) = *FONTS.get().unwrap_or(&(0, 0));
    for window in [drives, scan, clean, results, status] {
        SendMessageW(window, WM_SETFONT, normal as usize, 1);
    }
    SendMessageW(heading, WM_SETFONT, bold as usize, 1);

    for line in drive_lines() {
        add_line(drives, &line);
    }
    SendMessageW(drives, LB_SETCURSEL, 0, 0);
    set_status("اختر قرصًا ثم اضغط «فحص».");

    layout(hwnd);
}

unsafe extern "system" fn wndproc(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        WM_CREATE => {
            build_controls(hwnd);
            0
        }
        WM_SIZE => {
            layout(hwnd);
            0
        }
        WM_COMMAND => {
            match (w & 0xffff) as i32 {
                ID_SCAN => start_job(hwnd, false),
                ID_CLEAN => start_job(hwnd, true),
                _ => {}
            }
            0
        }
        WM_APP_SCAN_DONE => {
            refresh_results(hwnd);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

/// Opens the native window and blocks until the user closes it.
pub fn run(state: Arc<Mutex<AppState>>) -> std::io::Result<()> {
    let _ = STATE.set(state);

    unsafe {
        SetProcessDPIAware();
        let face = wide("Segoe UI");
        let normal = CreateFontW(-15, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
        let bold = CreateFontW(-20, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
        let _ = FONTS.set((normal as isize, bold as isize));

        let class_name = wide("FaddaNativeWindow");
        let instance = GetModuleHandleW(std::ptr::null());
        let class = WndClassW {
            style: 0,
            wnd_proc: Some(wndproc),
            cls_extra: 0,
            wnd_extra: 0,
            instance,
            icon: std::ptr::null_mut(),
            cursor: LoadCursorW(std::ptr::null_mut(), ID_ARROW as *const u16),
            background: COLOR_WINDOW_BRUSH as *mut c_void,
            menu_name: std::ptr::null(),
            class_name: class_name.as_ptr(),
        };
        if RegisterClassW(&class) == 0 {
            return Err(std::io::Error::last_os_error());
        }

        let title = wide("فضّي — منظّف القرص");
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            120,
            90,
            1000,
            680,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error());
        }

        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);

        let mut msg = Msg::default();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if normal as isize != 0 {
            DeleteObject(normal);
        }
        if bold as isize != 0 {
            DeleteObject(bold);
        }
    }

    Ok(())
}
