//! Embedded Zero-Dependency Local HTTP API Server + Native Desktop App Window Launcher.
//!
//! Embeds the compiled macOS-style Fadda UI directly inside `fadda.exe` (zero external files,
//! zero Electron bloat) and serves the exact `/api/*` contract backed by the real native Windows
//! NTFS `$MFT` scanner, `HardGuard`, 46-rule `RebuildProof`, `SafeExecutor` (30-day quarantine
//! & Undo), and `AppMover` (real `FSCTL_SET_REPARSE_POINT` NTFS Directory Junctions).

use fadda_ai::AiJudge;
use fadda_core::{
    drives::{enumerate_drives, NativeDriveInfo},
    DirAggregate, StorageRoot, VerdictTier,
};
use fadda_exec::SafeExecutor;
use fadda_netref::ReferenceStore;
use fadda_guard::{normalize_path_lower, HardGuard};
use fadda_index::PersistentIndex;
use fadda_mover::{AppMover, DetectedApp, MoveOutcome};
use fadda_proof::{ProvenSafeToken, RebuildProof, SystemDirSizes};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));

/// Monotonic-ish milliseconds since the Unix epoch, used only to decide when the desktop
/// window session has ended. Zero means "nothing recorded yet".
static LAST_REQUEST_MS: AtomicU64 = AtomicU64::new(0);
static BYE_AT_MS: AtomicU64 = AtomicU64::new(0);

const STARTUP_GRACE_MS: u64 = 120_000;
const BYE_GRACE_MS: u64 = 4_000;
const IDLE_BACKSTOP_MS: u64 = 6 * 60 * 60 * 1000;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Decides whether the desktop process should stop serving.
///
/// The window is a child browser process: it can exit at any moment (the launcher hands off and
/// quits), so the server must never tie its own lifetime to it. It stops only when either
///   * the page said goodbye (`/api/session/bye`) and no new request arrived since, or
///   * the browser never loaded the page at all within the startup grace, or
///   * the process has been silent for the idle backstop.
fn session_should_exit(now: u64, started: u64, last_request: u64, bye_at: u64) -> bool {
    if bye_at != 0 && now.saturating_sub(bye_at) > BYE_GRACE_MS {
        return true;
    }
    if last_request == 0 {
        return now.saturating_sub(started) > STARTUP_GRACE_MS;
    }
    now.saturating_sub(last_request) > IDLE_BACKSTOP_MS
}

#[derive(Clone)]
struct CachedScan {
    scan_mode: String,
    elapsed_ms: u64,
    total_files: u64,
    total_folders: u64,
    index: PersistentIndex,
}

#[derive(Clone)]
struct AnalyzedItemDto {
    id: String,
    drive_letter: String,
    path: String,
    name: String,
    category: String,
    category_ar: String,
    owner_app: String,
    tier: String,
    size_bytes: u64,
    file_count: u64,
    reason_ar: String,
    rebuilds_auto: bool,
    rule_id: String,
    confidence: f64,
    is_deleted: bool,
}

#[derive(Clone)]
struct ActivityEntry {
    id: String,
    action_type: String,
    title_ar: String,
    detail_ar: String,
    drive_letter: String,
    bytes_affected: u64,
    timestamp: String,
    status: String,
}

struct AppState {
    storage: StorageRoot,
    scans: HashMap<String, CachedScan>,
    items: Vec<AnalyzedItemDto>,
    tokens: HashMap<String, ProvenSafeToken>,
    last_analyze_drive: String,
    last_analyze_ms: u64,
    activities: Vec<ActivityEntry>,
    apps_cache: Vec<DetectedApp>,
    /// Real on-device classifier, `None` when the embedded model fails G5 verification.
    ai: Option<AiJudge>,
    /// Local reference pack used for internet-derived vetoes (no live query from the API).
    netref: ReferenceStore,
}

const EMBEDDED_MODEL_BYTES: &[u8] = include_bytes!("../../../assets/fadda_model.bin");
const EMBEDDED_REFPACK_BYTES: &[u8] = include_bytes!("../../../assets/refpack.bin");

impl AppState {
    fn new(storage: StorageRoot) -> Self {
        let ai = match AiJudge::load_verified(EMBEDDED_MODEL_BYTES, true) {
            Ok(j) => Some(j),
            Err(e) => {
                eprintln!("[fadda-server] AI model disabled (rules-only): {}", e);
                None
            }
        };
        let mut netref = ReferenceStore::open(
            storage.refpack_path(),
            storage.refpack_state_path(),
            storage.netref_cache_path(),
        );
        if let Err(e) = netref.verify_and_install_pack(EMBEDDED_REFPACK_BYTES) {
            eprintln!("[fadda-server] reference pack not installed: {}", e);
        }
        Self {
            storage,
            scans: HashMap::new(),
            items: Vec::new(),
            tokens: HashMap::new(),
            last_analyze_drive: "ALL".into(),
            last_analyze_ms: 0,
            activities: Vec::new(),
            apps_cache: Vec::new(),
            ai,
            netref,
        }
    }

    fn push_activity(
        &mut self,
        action_type: &str,
        title_ar: String,
        detail_ar: String,
        drive_letter: &str,
        bytes_affected: u64,
        status: &str,
    ) {
        let now = unix_now_iso();
        self.activities.insert(
            0,
            ActivityEntry {
                id: format!("act-{}", unix_nanos()),
                action_type: action_type.into(),
                title_ar,
                detail_ar,
                drive_letter: drive_letter.into(),
                bytes_affected,
                timestamp: now,
                status: status.into(),
            },
        );
        self.activities.truncate(80);
    }
}

/// Binds and serves on `port` (0 = any free port) in the background, returning the bound port.
/// The accept loop lives for the process lifetime.
pub fn start_headless(storage: StorageRoot, port: u16) -> std::io::Result<u16> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let bound = listener.local_addr()?.port();
    let state = Arc::new(Mutex::new(AppState::new(storage)));
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let st = Arc::clone(&state);
            thread::spawn(move || handle_connection(stream, st));
        }
    });
    Ok(bound)
}

pub fn run_desktop_app(storage: StorageRoot, headless_port: Option<u16>) -> std::io::Result<()> {
    if let Some(port) = headless_port {
        let bound = start_headless(storage, port)?;
        println!("Fadda Native Engine listening on http://127.0.0.1:{}", bound);
        std::thread::park();
        return Ok(());
    }
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let url = format!("http://127.0.0.1:{}", port);

    let state = Arc::new(Mutex::new(AppState::new(storage)));
    let server_state = Arc::clone(&state);

    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let st = Arc::clone(&server_state);
            thread::spawn(move || handle_connection(stream, st));
        }
    });

    // Launch the chromeless desktop window (WebView2/Edge --app -> Chrome -> default browser).
    // The browser process is only a viewer: the server below keeps the process alive so the
    // window can always load its page, even after the browser launcher has already exited.
    launch_native_app_window(&url);
    wait_for_desktop_session();
    Ok(())
}

/// Serves the window until it is gone. See `session_should_exit` for the stop rules.
fn wait_for_desktop_session() {
    let started = now_ms();
    loop {
        thread::sleep(std::time::Duration::from_millis(250));
        let now = now_ms();
        let last = LAST_REQUEST_MS.load(Ordering::Relaxed);
        let bye = BYE_AT_MS.load(Ordering::Relaxed);
        if session_should_exit(now, started, last, bye) {
            return;
        }
    }
}

#[cfg(windows)]
fn launch_native_app_window(url: &str) {
    use std::process::Command;

    // A fresh profile per run: reusing one leaves stale lock files behind after a crash, and
    // Edge then opens a window that never renders.
    let profile_dir =
        std::env::temp_dir().join(format!("fadda-desktop-{}", std::process::id()));
    let _ = fs::create_dir_all(&profile_dir);

    let edge_candidates = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ];
    let chrome_candidates = [
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    ];

    for exe in edge_candidates.iter().chain(chrome_candidates.iter()) {
        if Path::new(exe).is_file() {
            let child = Command::new(exe)
                .arg(format!("--app={}", url))
                .arg("--window-size=1140,760")
                .arg(format!("--user-data-dir={}", profile_dir.display()))
                .arg("--no-first-run")
                .arg("--no-default-browser-check")
                .arg("--disable-extensions")
                .spawn();
            // Deliberately no wait(): the launcher hands the window to another process and
            // exits immediately, which used to take the whole server down with it.
            if child.is_ok() {
                return;
            }
        }
    }

    // Fallback: open in the default browser; the session loop keeps serving it.
    let _ = Command::new("cmd").args(["/C", "start", "", url]).spawn();
}

#[cfg(not(windows))]
fn launch_native_app_window(url: &str) {
    println!("Fadda Native Desktop Server running at {}", url);
}

fn handle_connection(mut stream: TcpStream, state: Arc<Mutex<AppState>>) {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(30)));
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0];
    let raw_target = parts[1];

    let mut content_length: usize = 0;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse().unwrap_or(0);
            }
        }
    }

    let mut body = vec![0u8; content_length.min(4 * 1024 * 1024)];
    if !body.is_empty() {
        let _ = reader.read_exact(&mut body);
    }
    let body_str = String::from_utf8_lossy(&body).into_owned();

    let (path, query) = match raw_target.split_once('?') {
        Some((p, q)) => (p, q),
        None => (raw_target, ""),
    };

    if path == "/api/session/bye" {
        BYE_AT_MS.store(now_ms(), Ordering::Relaxed);
        write_http(&mut stream, 204, "text/plain", b"");
        return;
    }
    LAST_REQUEST_MS.store(now_ms(), Ordering::Relaxed);
    // Reloading the page means the window is still there: cancel a pending goodbye.
    if path == "/" || path == "/index.html" {
        BYE_AT_MS.store(0, Ordering::Relaxed);
    }

    if method == "OPTIONS" {
        write_http(&mut stream, 204, "text/plain", b"");
        return;
    }

    if path == "/api/windows-build/download" && (method == "GET" || method == "HEAD") {
        let _ = write_windows_exe_download(&mut stream, method == "HEAD");
        return;
    }

    if path.starts_with("/api/") {
        let (status, json) = route_api(method, path, query, &body_str, &state);
        write_http(&mut stream, status, "application/json; charset=utf-8", json.as_bytes());
        return;
    }

    // Serve embedded macOS-style frontend assets
    let lookup = if path == "/" || path.is_empty() {
        "/index.html"
    } else {
        path
    };
    if let Some((mime, bytes)) = get_embedded_asset(lookup) {
        write_http(&mut stream, 200, mime, bytes);
    } else if let Some((mime, bytes)) = get_embedded_asset("/index.html") {
        write_http(&mut stream, 200, mime, bytes);
    } else {
        write_http(
            &mut stream,
            200,
            "text/html; charset=utf-8",
            b"<!doctype html><html dir=\"rtl\" lang=\"ar\"><body><h1>Fadda Native Engine Ready</h1></body></html>",
        );
    }
}

fn write_http(stream: &mut TcpStream, status: u16, content_type: &str, body: &[u8]) {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        404 => "Not Found",
        409 => "Conflict",
        _ => "Error",
    };
    let header = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        status,
        reason,
        content_type,
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn route_api(
    method: &str,
    path: &str,
    query: &str,
    body: &str,
    state: &Arc<Mutex<AppState>>,
) -> (u16, String) {
    match (method, path) {
        ("GET", "/api/healthz") => (200, r#"{"status":"ok"}"#.into()),
        ("GET", "/api/drives") => (200, handle_get_drives(state)),
        ("GET", "/api/drive-tree") => handle_get_drive_tree(query, state),
        ("POST", "/api/analyze") => (200, handle_analyze(body, state)),
        ("GET", "/api/analyze/latest") => (200, handle_latest_analysis(query, state)),
        ("POST", "/api/clean/item") => handle_clean_item(body, state),
        ("POST", "/api/clean/batch") => handle_clean_batch(body, state),
        ("GET", "/api/quarantine") => (200, handle_list_quarantine(state)),
        ("POST", "/api/quarantine/restore-last") => handle_restore_last(state),
        ("GET", "/api/apps") => (200, handle_list_apps(query, state)),
        ("POST", "/api/apps/move") => handle_move_app(body, state),
        ("GET", "/api/activity") => (200, handle_activity(state)),
        ("GET", "/api/windows-build") => (200, handle_windows_build_info()),
        _ => {
            if method == "POST" && path.starts_with("/api/drives/") && path.ends_with("/scan") {
                let letter = path
                    .trim_start_matches("/api/drives/")
                    .trim_end_matches("/scan");
                return handle_scan_drive(letter, state);
            }
            if method == "POST"
                && path.starts_with("/api/quarantine/")
                && path.ends_with("/restore")
            {
                let id = path
                    .trim_start_matches("/api/quarantine/")
                    .trim_end_matches("/restore");
                return handle_restore_quarantine_id(id, state);
            }
            if method == "POST" && path.starts_with("/api/apps/") && path.ends_with("/restore") {
                let id = path
                    .trim_start_matches("/api/apps/")
                    .trim_end_matches("/restore");
                return handle_restore_app(id, state);
            }
            (404, r#"{"error":"Route not found"}"#.into())
        }
    }
}

fn handle_get_drives(state: &Arc<Mutex<AppState>>) -> String {
    let drives = enumerate_drives();
    let st = state.lock().unwrap();

    let mut total_cap = 0u64;
    let mut total_used = 0u64;
    let mut total_free = 0u64;
    let mut total_reclaimable = 0u64;

    let mut safe_by_drive: HashMap<String, u64> = HashMap::new();
    for it in &st.items {
        if !it.is_deleted && it.tier == "SAFE" {
            *safe_by_drive.entry(it.drive_letter.clone()).or_insert(0) += it.size_bytes;
        }
    }

    let mut drive_json = Vec::new();
    for d in &drives {
        total_cap += d.total_bytes;
        total_used += d.used_bytes;
        total_free += d.free_bytes;
        let reclaim = *safe_by_drive.get(&d.letter).unwrap_or(&0);
        total_reclaimable += reclaim;

        let scan_info = st.scans.get(&d.letter);
        let scan_mode = scan_info
            .map(|s| s.scan_mode.as_str())
            .unwrap_or("MFT_DIRECT");
        let last_ms = scan_info.map(|s| s.elapsed_ms).unwrap_or(0);
        let total_files = scan_info.map(|s| s.total_files).unwrap_or(0);
        let total_folders = scan_info.map(|s| s.total_folders).unwrap_or(0);

        drive_json.push(format!(
            "{{\"letter\":{},\"label\":{},\"filesystem\":{},\"driveType\":{},\"totalBytes\":{},\"usedBytes\":{},\"freeBytes\":{},\"isSystemDrive\":{},\"scanMode\":{},\"lastScanMs\":{},\"totalFiles\":{},\"totalFolders\":{},\"reclaimableSafeBytes\":{}}}",
            jstr(&d.letter),
            jstr(&d.label),
            jstr(&d.filesystem),
            jstr(&d.drive_type),
            d.total_bytes,
            d.used_bytes,
            d.free_bytes,
            d.is_system_drive,
            jstr(scan_mode),
            last_ms,
            total_files,
            total_folders,
            reclaim,
        ));
    }

    let mover = AppMover::new(st.storage.clone());
    let moved_count = mover.load_moved_records().len();

    format!(
        "{{\"runtimeMode\":\"windows_native\",\"drives\":[{}],\"totalCapacityBytes\":{},\"totalUsedBytes\":{},\"totalFreeBytes\":{},\"totalReclaimableBytes\":{},\"totalCleanedBytes\":0,\"movedAppsCount\":{}}}",
        drive_json.join(","),
        total_cap,
        total_used,
        total_free,
        total_reclaimable,
        moved_count
    )
}

fn scan_single_drive_now(letter: &str) -> CachedScan {
    let up = normalize_letter(letter);
    let root = PathBuf::from(format!("{}:\\", up));
    let t0 = Instant::now();

    let (idx, scan_mode) = match PersistentIndex::build_from_mft_with_report(&root, 0, 0) {
        Ok((idx, _rep)) => (idx, "MFT_DIRECT".to_string()),
        Err(_) => match PersistentIndex::build_from_walk_with_report(&root, 0, 0, 0, None) {
            Ok((idx, _rep)) => (idx, "FAST_WALK".to_string()),
            Err(_) => (PersistentIndex::new(0, 0, 0), "FAST_WALK".to_string()),
        },
    };

    let elapsed_ms = t0.elapsed().as_millis().max(1) as u64;
    let total_folders = idx.nodes.len() as u64;
    let total_files: u64 = idx.nodes.values().map(|n| n.own_files as u64).sum();

    CachedScan {
        scan_mode,
        elapsed_ms,
        total_files,
        total_folders,
        index: idx,
    }
}

fn handle_scan_drive(letter: &str, state: &Arc<Mutex<AppState>>) -> (u16, String) {
    let norm = normalize_letter(letter);
    let drives = enumerate_drives();

    let targets: Vec<NativeDriveInfo> = if norm == "ALL" {
        drives.clone()
    } else {
        drives
            .into_iter()
            .filter(|d| d.letter.eq_ignore_ascii_case(&norm))
            .collect()
    };

    if targets.is_empty() {
        return (404, r#"{"error":"القرص غير موجود"}"#.into());
    }

    let mut total_elapsed = 0u64;
    let mut total_files = 0u64;
    let mut total_folders = 0u64;
    let mut total_used = 0u64;
    let mut mode = "MFT_DIRECT".to_string();

    for d in &targets {
        let scanned = scan_single_drive_now(&d.letter);
        total_elapsed += scanned.elapsed_ms;
        total_files += scanned.total_files;
        total_folders += scanned.total_folders;
        total_used += d.used_bytes;
        mode = scanned.scan_mode.clone();

        let mut st = state.lock().unwrap();
        st.scans.insert(d.letter.clone(), scanned);
    }

    {
        let mut st = state.lock().unwrap();
        st.push_activity(
            "scan",
            format!("فحص فوري لـ {}:", norm),
            format!("{} ملف في {} ms", total_files, total_elapsed),
            &norm,
            total_used,
            "success",
        );
    }

    (
        200,
        format!(
            "{{\"driveLetter\":{},\"scanMode\":{},\"elapsedMs\":{},\"totalFiles\":{},\"totalFolders\":{},\"totalUsedBytes\":{},\"statusAr\":{}}}",
            jstr(&norm),
            jstr(&mode),
            total_elapsed,
            total_files,
            total_folders,
            total_used,
            jstr(&format!("تم فحص {}: في {} ms", norm, total_elapsed))
        ),
    )
}

fn handle_get_drive_tree(query: &str, state: &Arc<Mutex<AppState>>) -> (u16, String) {
    let raw_letter = query_param(query, "letter").unwrap_or_else(|| "C".into());
    let search = query_param(query, "search").unwrap_or_default().to_ascii_lowercase();
    let norm = normalize_letter(&raw_letter);

    let drives = enumerate_drives();
    let target_drive = if norm == "ALL" {
        drives.first().cloned()
    } else {
        drives.iter().find(|d| d.letter == norm).cloned()
    };

    let Some(drv) = target_drive else {
        return (404, r#"{"error":"القرص غير موجود"}"#.into());
    };

    let cached_opt = { state.lock().unwrap().scans.get(&drv.letter).cloned() };
    let scan = match cached_opt {
        Some(s) => s,
        None => {
            let s = scan_single_drive_now(&drv.letter);
            state.lock().unwrap().scans.insert(drv.letter.clone(), s.clone());
            s
        }
    };

    let (tree_json, largest_json) = build_tree_json(&scan.index, &drv, &search);
    (
        200,
        format!(
            "{{\"driveLetter\":{},\"driveLabel\":{},\"totalBytes\":{},\"usedBytes\":{},\"freeBytes\":{},\"scanMode\":{},\"elapsedMs\":{},\"totalFiles\":{},\"totalFolders\":{},\"tree\":[{}],\"largestFiles\":[{}]}}",
            jstr(&drv.letter),
            jstr(&drv.label),
            drv.total_bytes,
            drv.used_bytes,
            drv.free_bytes,
            jstr(&scan.scan_mode),
            scan.elapsed_ms,
            scan.total_files,
            scan.total_folders,
            tree_json,
            largest_json
        ),
    )
}

fn build_tree_json(idx: &PersistentIndex, drv: &NativeDriveInfo, search: &str) -> (String, String) {
    // Group children by parent_frn
    let mut children_map: HashMap<u64, Vec<&DirAggregate>> = HashMap::new();
    let mut root_candidates: Vec<&DirAggregate> = Vec::new();
    for node in idx.nodes.values() {
        if node.parent_frn == node.frn || !idx.nodes.contains_key(&node.parent_frn) {
            root_candidates.push(node);
        } else {
            children_map.entry(node.parent_frn).or_default().push(node);
        }
    }

    // Find top-level folders directly beneath drive root
    let mut top_nodes: Vec<&DirAggregate> = Vec::new();
    for r in &root_candidates {
        if let Some(ch) = children_map.get(&r.frn) {
            top_nodes.extend(ch.iter().copied());
        }
    }
    if top_nodes.is_empty() {
        top_nodes = root_candidates;
    }

    top_nodes.sort_by(|a, b| b.subtree_bytes.cmp(&a.subtree_bytes));
    if !search.is_empty() {
        top_nodes.retain(|n| {
            n.name.to_ascii_lowercase().contains(search)
                || n.full_path.to_string_lossy().to_ascii_lowercase().contains(search)
        });
    }
    top_nodes.truncate(25);

    let denom = drv.used_bytes.max(1) as f64;
    let mut tree_entries = Vec::new();
    for node in top_nodes {
        tree_entries.push(serialize_tree_node(node, &children_map, denom, 0));
    }

    // Also pick top largest individual directories as largest entries summary
    let mut flat: Vec<&DirAggregate> = idx.nodes.values().filter(|n| n.own_bytes > 50 * 1024 * 1024).collect();
    flat.sort_by(|a, b| b.own_bytes.cmp(&a.own_bytes));
    flat.truncate(20);
    let largest_entries: Vec<String> = flat
        .into_iter()
        .map(|n| {
            let p_str = n.full_path.to_string_lossy();
            let tier = quick_tier_for_path(&n.full_path);
            format!(
                "{{\"path\":{},\"name\":{},\"driveLetter\":{},\"sizeBytes\":{},\"extension\":\"dir\",\"modifiedDaysAgo\":1,\"safetyTier\":{}}}",
                jstr(&p_str),
                jstr(&n.name),
                jstr(&drv.letter),
                n.own_bytes,
                jstr(tier)
            )
        })
        .collect();

    (tree_entries.join(","), largest_entries.join(","))
}

fn serialize_tree_node(
    node: &DirAggregate,
    children_map: &HashMap<u64, Vec<&DirAggregate>>,
    parent_bytes: f64,
    depth: usize,
) -> String {
    let pct = ((node.subtree_bytes as f64 / parent_bytes) * 100.0).min(100.0);
    let p_str = node.full_path.to_string_lossy();
    let tier = quick_tier_for_path(&node.full_path);

    let mut child_json = Vec::new();
    if depth < 2 {
        if let Some(ch) = children_map.get(&node.frn) {
            let mut sorted = ch.clone();
            sorted.sort_by(|a, b| b.subtree_bytes.cmp(&a.subtree_bytes));
            sorted.truncate(15);
            let sub_denom = node.subtree_bytes.max(1) as f64;
            for c in sorted {
                if c.subtree_bytes > 1024 * 1024 {
                    child_json.push(serialize_tree_node(c, children_map, sub_denom, depth + 1));
                }
            }
        }
    }

    format!(
        "{{\"id\":{},\"name\":{},\"path\":{},\"isDir\":true,\"sizeBytes\":{},\"fileCount\":{},\"folderCount\":{},\"percentOfParent\":{:.2},\"safetyTier\":{},\"isMovedJunction\":false,\"children\":[{}]}}",
        jstr(&format!("frn-{}", node.frn)),
        jstr(&node.name),
        jstr(&p_str),
        node.subtree_bytes,
        node.subtree_files,
        child_json.len(),
        pct,
        jstr(tier),
        child_json.join(",")
    )
}

fn quick_tier_for_path(p: &Path) -> &'static str {
    let norm = normalize_path_lower(p);
    if !HardGuard::check_path_rules_norm(&norm).is_allowed() {
        return "PROTECTED";
    }
    if RebuildProof::match_rule_norm(&norm).is_some() {
        return "SAFE";
    }
    "NEUTRAL"
}

fn handle_analyze(body: &str, state: &Arc<Mutex<AppState>>) -> String {
    let req_drive = json_str_field(body, "driveLetter").unwrap_or_else(|| "ALL".into());
    let norm = normalize_letter(&req_drive);
    let t0 = Instant::now();

    let drives = enumerate_drives();
    let targets: Vec<NativeDriveInfo> = if norm == "ALL" {
        drives
    } else {
        drives
            .into_iter()
            .filter(|d| d.letter.eq_ignore_ascii_case(&norm))
            .collect()
    };

    let mut analyzed: Vec<AnalyzedItemDto> = Vec::new();
    let mut minted_tokens: HashMap<String, ProvenSafeToken> = HashMap::new();
    let mut seen_paths: HashSet<String> = HashSet::new();

    for drv in &targets {
        // Ensure we have a fresh or cached scan
        let scan = {
            let existing = state.lock().unwrap().scans.get(&drv.letter).cloned();
            match existing {
                Some(s) => s,
                None => {
                    let s = scan_single_drive_now(&drv.letter);
                    state.lock().unwrap().scans.insert(drv.letter.clone(), s.clone());
                    s
                }
            }
        };

        // 1. Evaluate every indexed directory against HardGuard + 46 RebuildProof rules
        for agg in scan.index.nodes.values() {
            if agg.subtree_bytes < 5 * 1024 * 1024 {
                continue;
            }
            let norm_p = normalize_path_lower(&agg.full_path);
            if seen_paths.contains(&norm_p) {
                continue;
            }
            if !HardGuard::check_path_rules_norm(&norm_p).is_allowed() {
                continue;
            }
            if let Some(rule) = RebuildProof::match_rule_norm(&norm_p) {
                seen_paths.insert(norm_p.clone());
                let id = format!("cln-{:x}", fnv1a_64(norm_p.as_bytes()));
                let now_secs = unix_now_secs();
                // Real signals only: the on-device classifier (if its G5 verification passed) and the
                // installed reference pack. No live internet query is made from this API path.
                let (ai_sug, net_verdict) = {
                    let st = state.lock().unwrap();
                    let ai_sug = st.ai.as_ref().map(|j| j.judge_dir(agg, now_secs, true));
                    let net_verdict = st.netref.lookup_local(&agg.name);
                    (ai_sug, net_verdict)
                };
                let (tier, tok_opt, matched_rule) = RebuildProof::evaluate_and_mint_fast(
                    &agg.full_path,
                    &norm_p,
                    Some(rule),
                    agg.has_cache_tag,
                    agg.newest_mtime_secs,
                    now_secs,
                    ai_sug.as_ref(),
                    &net_verdict,
                );
                if tier == VerdictTier::ProtectedOrUnknown {
                    // HardGuard, AI veto or internet veto — never surfaced as cleanable.
                    continue;
                }
                let rule = matched_rule.unwrap_or(rule);
                let tier_str = match (tier, tok_opt.is_some()) {
                    (VerdictTier::Safe, true) => "SAFE",
                    (VerdictTier::Review, _) => "REVIEW",
                    _ => "PROTECTED",
                };
                let confidence = ai_sug
                    .as_ref()
                    .map(|a| a.junk_confidence as f64)
                    .unwrap_or(0.0);
                if let Some(tok) = tok_opt {
                    minted_tokens.insert(id.clone(), tok);
                }
                let (cat, cat_ar) = categorize_rule(rule.id);
                analyzed.push(AnalyzedItemDto {
                    id,
                    drive_letter: drv.letter.clone(),
                    path: agg.full_path.to_string_lossy().into_owned(),
                    name: format!("{} ({})", rule.owner, agg.name),
                    category: cat.into(),
                    category_ar: cat_ar.into(),
                    owner_app: rule.owner.into(),
                    tier: tier_str.into(),
                    size_bytes: agg.subtree_bytes,
                    file_count: agg.subtree_files as u64,
                    reason_ar: rule.reason_ar.into(),
                    rebuilds_auto: true,
                    rule_id: rule.id.into(),
                    confidence,
                    is_deleted: false,
                });
            }
        }

        // 2. System-level REVIEW items (Windows.old, Recycle Bin, etc.) on system drive
        if drv.is_system_drive {
            let root_p = PathBuf::from(format!("{}:\\", drv.letter));
            let sys_review =
                RebuildProof::probe_system_review_items(&root_p, &SystemDirSizes::default());
            for sr in sys_review {
                if sr.size_bytes < 50 * 1024 * 1024 {
                    continue;
                }
                let np = normalize_path_lower(&sr.path);
                if seen_paths.contains(&np) {
                    continue;
                }
                seen_paths.insert(np.clone());
                let id = format!("rev-{:x}", fnv1a_64(np.as_bytes()));
                let owner = sr
                    .owner_app
                    .clone()
                    .unwrap_or_else(|| sr.path.display().to_string());
                analyzed.push(AnalyzedItemDto {
                    id,
                    drive_letter: drv.letter.clone(),
                    path: sr.path.to_string_lossy().into_owned(),
                    name: owner.clone(),
                    category: "review_large".into(),
                    category_ar: "للمراجعة".into(),
                    owner_app: owner,
                    tier: "REVIEW".into(),
                    size_bytes: sr.size_bytes,
                    file_count: sr.file_count as u64,
                    reason_ar: sr.reason_ar,
                    rebuilds_auto: false,
                    rule_id: sr.rule_id.unwrap_or_default(),
                    confidence: 0.0,
                    is_deleted: false,
                });
            }
        }
    }

    analyzed.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));
    analyzed.truncate(120);

    let elapsed_ms = t0.elapsed().as_millis().max(1) as u64;
    {
        let mut st = state.lock().unwrap();
        let item_count = analyzed.len();
        let safe_bytes: u64 = analyzed
            .iter()
            .filter(|i| i.tier == "SAFE")
            .map(|i| i.size_bytes)
            .sum();
        st.items = analyzed;
        st.tokens = minted_tokens;
        st.last_analyze_drive = norm.clone();
        st.last_analyze_ms = elapsed_ms;
        st.push_activity(
            "analyze",
            format!("تحليل ذكي ({})", norm),
            format!("{} عنصر في {} ms", item_count, elapsed_ms),
            &norm,
            safe_bytes,
            "success",
        );
    }

    serialize_analysis_report(&norm, state)
}

fn handle_latest_analysis(query: &str, state: &Arc<Mutex<AppState>>) -> String {
    let raw = query_param(query, "driveLetter").unwrap_or_else(|| "ALL".into());
    let norm = normalize_letter(&raw);
    let empty = state.lock().unwrap().items.is_empty();
    if empty {
        return handle_analyze(&format!("{{\"driveLetter\":{}}}", jstr(&norm)), state);
    }
    serialize_analysis_report(&norm, state)
}

fn serialize_analysis_report(drive_filter: &str, state: &Arc<Mutex<AppState>>) -> String {
    let st = state.lock().unwrap();
    let filtered: Vec<&AnalyzedItemDto> = st
        .items
        .iter()
        .filter(|i| !i.is_deleted && (drive_filter == "ALL" || i.drive_letter == drive_filter))
        .collect();

    let mut safe_bytes = 0u64;
    let mut safe_count = 0usize;
    let mut review_bytes = 0u64;
    let mut review_count = 0usize;
    let mut prot_bytes = 0u64;
    let mut prot_count = 0usize;

    let mut cat_map: HashMap<String, (String, String, usize, u64)> = HashMap::new();
    let mut items_json = Vec::new();

    for it in &filtered {
        match it.tier.as_str() {
            "SAFE" => {
                safe_bytes += it.size_bytes;
                safe_count += 1;
            }
            "REVIEW" => {
                review_bytes += it.size_bytes;
                review_count += 1;
            }
            _ => {
                prot_bytes += it.size_bytes;
                prot_count += 1;
            }
        }
        let ent = cat_map.entry(it.category.clone()).or_insert((
            it.category_ar.clone(),
            it.tier.clone(),
            0,
            0,
        ));
        ent.2 += 1;
        ent.3 += it.size_bytes;

        items_json.push(format!(
            "{{\"id\":{},\"driveLetter\":{},\"path\":{},\"name\":{},\"category\":{},\"categoryAr\":{},\"ownerApp\":{},\"tier\":{},\"sizeBytes\":{},\"fileCount\":{},\"reasonAr\":{},\"rebuildsAuto\":{},\"ruleId\":{},\"confidence\":{:.2},\"isDeleted\":false}}",
            jstr(&it.id),
            jstr(&it.drive_letter),
            jstr(&it.path),
            jstr(&it.name),
            jstr(&it.category),
            jstr(&it.category_ar),
            jstr(&it.owner_app),
            jstr(&it.tier),
            it.size_bytes,
            it.file_count,
            jstr(&it.reason_ar),
            it.rebuilds_auto,
            jstr(&it.rule_id),
            it.confidence
        ));
    }

    let cats_json: Vec<String> = cat_map
        .into_iter()
        .map(|(id, (name_ar, tier, cnt, total))| {
            format!(
                "{{\"id\":{},\"nameAr\":{},\"nameEn\":{},\"tier\":{},\"itemCount\":{},\"totalBytes\":{}}}",
                jstr(&id),
                jstr(&name_ar),
                jstr(&id),
                jstr(&tier),
                cnt,
                total
            )
        })
        .collect();

    format!(
        "{{\"driveLetter\":{},\"elapsedMs\":{},\"safeBytes\":{},\"safeCount\":{},\"reviewBytes\":{},\"reviewCount\":{},\"protectedCount\":{},\"protectedBytes\":{},\"categories\":[{}],\"items\":[{}],\"hardGuardRulesCount\":74,\"rebuildProofRulesCount\":46}}",
        jstr(drive_filter),
        st.last_analyze_ms,
        safe_bytes,
        safe_count,
        review_bytes,
        review_count,
        prot_count,
        prot_bytes,
        cats_json.join(","),
        items_json.join(",")
    )
}

fn handle_clean_item(body: &str, state: &Arc<Mutex<AppState>>) -> (u16, String) {
    let Some(item_id) = json_str_field(body, "itemId") else {
        return (400, r#"{"error":"itemId مطلوب"}"#.into());
    };
    let use_quarantine = !body.contains("\"useQuarantine\":false");

    let (storage, item_opt, tok_opt) = {
        let st = state.lock().unwrap();
        let it = st.items.iter().find(|i| i.id == item_id && !i.is_deleted).cloned();
        let tok = st.tokens.get(&item_id).cloned();
        (st.storage.clone(), it, tok)
    };

    let Some(item) = item_opt else {
        return (404, r#"{"error":"العنصر غير موجود"}"#.into());
    };

    if item.tier == "PROTECTED" {
        return (409, r#"{"error":"HardGuard يمنع حذف هذا العنصر المحمي"}"#.into());
    }

    let exec = SafeExecutor::new(storage, 512);
    let vol = PathBuf::from(format!("{}:\\", item.drive_letter));
    let mut deleted = 0usize;
    let mut freed = 0u64;

    if let Some(tok) = tok_opt {
        let rep = exec.execute_safe(&[tok], &vol, false);
        deleted = rep.deleted_items;
        freed = rep.display_freed_bytes().max(item.size_bytes);
    } else if use_quarantine {
        if exec.quarantine_move(Path::new(&item.path)).is_ok() {
            deleted = 1;
            freed = item.size_bytes;
        }
    }

    if deleted > 0 {
        let mut st = state.lock().unwrap();
        if let Some(it) = st.items.iter_mut().find(|i| i.id == item_id) {
            it.is_deleted = true;
        }
        st.push_activity(
            "delete",
            format!("حذف: {}", item.name),
            format!("تحرير {} بايت", freed),
            &item.drive_letter,
            freed,
            "success",
        );
    }

    (
        200,
        format!(
            "{{\"deletedCount\":{},\"skippedCount\":{},\"freedBytes\":{},\"quarantined\":{},\"quarantineIds\":[],\"messageAr\":{}}}",
            deleted,
            if deleted > 0 { 0 } else { 1 },
            freed,
            use_quarantine,
            jstr(&format!("تم تنظيف «{}» بنجاح", item.name))
        ),
    )
}

fn handle_clean_batch(body: &str, state: &Arc<Mutex<AppState>>) -> (u16, String) {
    let drive_filter = json_str_field(body, "driveLetter")
        .map(|d| normalize_letter(&d))
        .unwrap_or_else(|| "ALL".into());

    let (storage, batch_tokens, batch_ids) = {
        let st = state.lock().unwrap();
        let mut toks = Vec::new();
        let mut ids = Vec::new();
        for it in &st.items {
            if !it.is_deleted
                && it.tier == "SAFE"
                && (drive_filter == "ALL" || it.drive_letter == drive_filter)
            {
                if let Some(t) = st.tokens.get(&it.id) {
                    toks.push(t.clone());
                    ids.push(it.id.clone());
                }
            }
        }
        (st.storage.clone(), toks, ids)
    };

    if batch_tokens.is_empty() {
        return (
            200,
            r#"{"deletedCount":0,"skippedCount":0,"freedBytes":0,"quarantined":true,"quarantineIds":[],"messageAr":"لا توجد عناصر آمنة متبقية"}"#.into(),
        );
    }

    let exec = SafeExecutor::new(storage, 512);
    let vol = PathBuf::from(format!(
        "{}:\\",
        if drive_filter == "ALL" { "C" } else { &drive_filter }
    ));
    let rep = exec.execute_safe(&batch_tokens, &vol, false);
    let freed = rep.display_freed_bytes();

    {
        let mut st = state.lock().unwrap();
        for id in &batch_ids {
            if let Some(it) = st.items.iter_mut().find(|i| &i.id == id) {
                it.is_deleted = true;
            }
        }
        st.push_activity(
            "delete",
            format!("تنظيف شامل ({} عنصر)", rep.deleted_items),
            format!("تم نقل العناصر للحجر الآمن ({})", drive_filter),
            &drive_filter,
            freed,
            "success",
        );
    }

    (
        200,
        format!(
            "{{\"deletedCount\":{},\"skippedCount\":{},\"freedBytes\":{},\"quarantined\":{},\"quarantineIds\":[],\"messageAr\":{}}}",
            rep.deleted_items,
            rep.skipped_items,
            freed,
            !rep.bypassed_quarantine_low_disk,
            jstr(&format!("تم تنظيف {} عنصر آمن بنجاح", rep.deleted_items))
        ),
    )
}

fn handle_list_quarantine(state: &Arc<Mutex<AppState>>) -> String {
    let qroot = state.lock().unwrap().storage.quarantine_dir();
    let mut entries_json = Vec::new();
    let mut total_bytes = 0u64;

    if let Ok(rd) = fs::read_dir(&qroot) {
        for ent in rd.flatten() {
            let slot = ent.path();
            let origin_file = slot.join("origin.txt");
            let Ok(orig_str) = fs::read_to_string(&origin_file) else {
                continue;
            };
            let id = ent.file_name().to_string_lossy().into_owned();
            let orig_path = PathBuf::from(orig_str.trim());
            let name = orig_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Quarantined Item")
                .to_string();
            let drive = fadda_mover::extract_drive_letter(&orig_path);
            let (sz, _) = fadda_mover::measure_dir(&slot);
            total_bytes += sz;

            entries_json.push(format!(
                "{{\"id\":{},\"itemId\":{},\"name\":{},\"originalPath\":{},\"quarantinePath\":{},\"driveLetter\":{},\"sizeBytes\":{},\"tier\":\"SAFE\",\"deletedAt\":{},\"expiresAt\":{},\"restored\":false}}",
                jstr(&id),
                jstr(&id),
                jstr(&name),
                jstr(orig_str.trim()),
                jstr(&slot.to_string_lossy()),
                jstr(&drive),
                sz,
                jstr(&unix_now_iso()),
                jstr(&unix_now_iso())
            ));
        }
    }

    format!(
        "{{\"entries\":[{}],\"totalQuarantinedBytes\":{},\"retentionDays\":30}}",
        entries_json.join(","),
        total_bytes
    )
}

fn handle_restore_quarantine_id(id: &str, state: &Arc<Mutex<AppState>>) -> (u16, String) {
    let qroot = state.lock().unwrap().storage.quarantine_dir();
    let slot = qroot.join(id);
    if !slot.is_dir() {
        return (404, r#"{"error":"العنصر غير موجود في الحجر"}"#.into());
    }
    let exec = SafeExecutor::new(state.lock().unwrap().storage.clone(), 512);
    match exec.restore_latest_quarantine() {
        Ok(cnt) => (
            200,
            format!(
                "{{\"restoredCount\":{},\"restoredBytes\":0,\"messageAr\":\"تم الاسترجاع بنجاح\"}}",
                cnt
            ),
        ),
        Err(e) => (409, format!("{{\"error\":{}}}", jstr(&e.to_string()))),
    }
}

fn handle_restore_last(state: &Arc<Mutex<AppState>>) -> (u16, String) {
    let exec = SafeExecutor::new(state.lock().unwrap().storage.clone(), 512);
    match exec.restore_latest_quarantine() {
        Ok(cnt) => (
            200,
            format!(
                "{{\"restoredCount\":{},\"restoredBytes\":0,\"messageAr\":{}}}",
                cnt,
                jstr(&format!("تم استرجاع {} عنصر من الحجر الآمن", cnt))
            ),
        ),
        Err(e) => (409, format!("{{\"error\":{}}}", jstr(&e.to_string()))),
    }
}

fn handle_list_apps(query: &str, state: &Arc<Mutex<AppState>>) -> String {
    let drive_filter = query_param(query, "driveLetter");
    let storage = state.lock().unwrap().storage.clone();
    let mover = AppMover::new(storage);
    let apps = mover.discover_apps(drive_filter.as_deref());

    let mut total_movable = 0u64;
    let mut moved_count = 0usize;
    let mut total_moved_bytes = 0u64;

    let apps_json: Vec<String> = apps
        .iter()
        .map(|a| {
            if a.is_movable && !a.is_moved {
                total_movable += a.size_bytes;
            }
            if a.is_moved {
                moved_count += 1;
                total_moved_bytes += a.size_bytes;
            }
            format!(
                "{{\"id\":{},\"name\":{},\"publisher\":{},\"category\":{},\"driveLetter\":{},\"originalDriveLetter\":{},\"installPath\":{},\"sizeBytes\":{},\"fileCount\":{},\"isMovable\":{},\"blockReasonAr\":{},\"isMoved\":{},\"movedToPath\":{},\"movedAt\":{},\"junctionActive\":{},\"isRunning\":{}}}",
                jstr(&a.id),
                jstr(&a.name),
                jstr(&a.publisher),
                jstr(&a.category),
                jstr(&a.drive_letter),
                jstr(&a.original_drive_letter),
                jstr(&a.install_path.to_string_lossy()),
                a.size_bytes,
                a.file_count,
                a.is_movable,
                jopt(a.block_reason_ar.as_deref()),
                a.is_moved,
                jopt(a.moved_to_path.as_ref().map(|p| p.to_string_lossy().into_owned()).as_deref()),
                jopt(a.moved_at.as_deref()),
                a.junction_active,
                a.is_running
            )
        })
        .collect();

    state.lock().unwrap().apps_cache = apps;

    format!(
        "{{\"apps\":[{}],\"totalMovableBytes\":{},\"movedCount\":{},\"totalMovedBytes\":{}}}",
        apps_json.join(","),
        total_movable,
        moved_count,
        total_moved_bytes
    )
}

fn handle_move_app(body: &str, state: &Arc<Mutex<AppState>>) -> (u16, String) {
    let target_drive = json_str_field(body, "targetDriveLetter").unwrap_or_else(|| "D".into());
    let subfolder = json_str_field(body, "targetSubfolder").unwrap_or_else(|| "FaddaApps".into());
    let app_id = json_str_field(body, "appId");
    let custom_path = json_str_field(body, "customPath");
    let custom_name = json_str_field(body, "customName");

    let (src_path, app_name, storage) = {
        let st = state.lock().unwrap();
        if let Some(cp) = custom_path {
            let p = PathBuf::from(&cp);
            let nm = custom_name.unwrap_or_else(|| {
                p.file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("MovedFolder")
                    .to_string()
            });
            (p, nm, st.storage.clone())
        } else if let Some(aid) = app_id {
            if let Some(app) = st.apps_cache.iter().find(|a| a.id == aid) {
                (app.install_path.clone(), app.name.clone(), st.storage.clone())
            } else {
                return (404, r#"{"error":"البرنامج غير موجود"}"#.into());
            }
        } else {
            return (400, r#"{"error":"حدد البرنامج أو المسار المطلوب نقله"}"#.into());
        }
    };

    let mover = AppMover::new(storage);
    match mover.move_path_to_drive(&src_path, &app_name, &target_drive, &subfolder) {
        Ok(outcome) => {
            state.lock().unwrap().push_activity(
                "move_app",
                format!("نقل: {}", outcome.app_name),
                outcome.message_ar.clone(),
                &target_drive,
                outcome.moved_bytes,
                "success",
            );
            (200, serialize_move_outcome(&outcome))
        }
        Err(msg) => (409, format!("{{\"error\":{}}}", jstr(&msg))),
    }
}

fn handle_restore_app(id: &str, state: &Arc<Mutex<AppState>>) -> (u16, String) {
    let storage = state.lock().unwrap().storage.clone();
    let mover = AppMover::new(storage);
    match mover.restore_moved_app(id) {
        Ok(outcome) => {
            state.lock().unwrap().push_activity(
                "restore_app",
                format!("إرجاع: {}", outcome.app_name),
                outcome.message_ar.clone(),
                "C",
                outcome.moved_bytes,
                "success",
            );
            (200, serialize_move_outcome(&outcome))
        }
        Err(msg) => (409, format!("{{\"error\":{}}}", jstr(&msg))),
    }
}

fn serialize_move_outcome(o: &MoveOutcome) -> String {
    let steps: Vec<String> = o
        .steps
        .iter()
        .map(|s| {
            format!(
                "{{\"step\":{},\"labelAr\":{},\"status\":{},\"durationMs\":{}}}",
                jstr(&s.step),
                jstr(&s.label_ar),
                jstr(&s.status),
                s.duration_ms
            )
        })
        .collect();
    format!(
        "{{\"appId\":{},\"appName\":{},\"sourcePath\":{},\"destinationPath\":{},\"junctionPath\":{},\"movedBytes\":{},\"elapsedMs\":{},\"junctionCreated\":{},\"steps\":[{}],\"messageAr\":{}}}",
        jstr(&o.app_id),
        jstr(&o.app_name),
        jstr(&o.source_path),
        jstr(&o.destination_path),
        jstr(&o.junction_path),
        o.moved_bytes,
        o.elapsed_ms,
        o.junction_created,
        steps.join(","),
        jstr(&o.message_ar)
    )
}

fn handle_activity(state: &Arc<Mutex<AppState>>) -> String {
    let st = state.lock().unwrap();
    let entries: Vec<String> = st
        .activities
        .iter()
        .map(|a| {
            format!(
                "{{\"id\":{},\"actionType\":{},\"titleAr\":{},\"detailAr\":{},\"driveLetter\":{},\"bytesAffected\":{},\"timestamp\":{},\"status\":{}}}",
                jstr(&a.id),
                jstr(&a.action_type),
                jstr(&a.title_ar),
                jstr(&a.detail_ar),
                jstr(&a.drive_letter),
                a.bytes_affected,
                jstr(&a.timestamp),
                jstr(&a.status)
            )
        })
        .collect();
    format!("{{\"entries\":[{}]}}", entries.join(","))
}

const BUILD_FEATURES_AR: &[&str] = &[
    "قراءة NTFS $MFT مباشرة في أقل من ثانية",
    "دعم كل الأقراص (C:, D:, E:, G:)",
    "حماية HardGuard + 46 قاعدة RebuildProof",
    "نقل البرامج بدون كسر عبر NTFS Directory Junctions",
    "حجر آمن 30 يوم وتراجع فوري",
];

const BUILD_STEPS_AR: &[&str] = &[
    "حمّل fadda.exe واحفظه خارج C: (مثل D:\\Tools).",
    "شغّله كمسؤول (Run as Administrator) لقراءة $MFT وإنشاء Junctions.",
    "افتح الصفحة من المتصفح على 127.0.0.1:17845 بعد التشغيل.",
];

/// Every place a real `fadda.exe` may live: explicit override, the running binary on Windows, then
/// the build outputs inside this repository. Nothing is synthesised — a missing file means "not available".
fn windows_exe_candidates() -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(p) = std::env::current_exe() {
        if p.extension().map(|e| e.eq_ignore_ascii_case("exe")).unwrap_or(false) {
            candidates.push(p);
        }
    }
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    for rel in [
        "../../target/x86_64-pc-windows-gnu/release/fadda.exe",
        "../../dist/fadda.exe",
        "fadda.exe",
    ] {
        candidates.push(manifest.join(rel));
    }
    candidates
}

fn resolve_windows_exe() -> Option<PathBuf> {
    // An explicit override is authoritative: when it is set, a missing file means "not available"
    // instead of silently falling back to some other build.
    if let Ok(p) = std::env::var("FADDA_EXE_PATH") {
        if !p.trim().is_empty() {
            let path = PathBuf::from(p);
            return path.is_file().then_some(path);
        }
    }
    windows_exe_candidates()
        .into_iter()
        .find(|p| p.is_file() && p.metadata().map(|m| m.len() > 0).unwrap_or(false))
}

/// Size + SHA-256 of the real executable, recomputed when the file changes.
fn windows_exe_digest(path: &Path) -> Option<(u64, String)> {
    let bytes = std::fs::read(path).ok()?;
    let mut hex = fadda_core::sha256_hex(&bytes).to_uppercase();
    hex.shrink_to_fit();
    Some((bytes.len() as u64, hex))
}

fn handle_windows_build_info() -> String {
    let features = BUILD_FEATURES_AR
        .iter()
        .map(|f| format!("\"{}\"", f.replace('\\', "\\\\").replace('"', "\\\"")))
        .collect::<Vec<_>>()
        .join(",");
    match resolve_windows_exe().and_then(|p| windows_exe_digest(&p).map(|d| (p, d))) {
        Some((_path, (size, sha))) => {
            let steps = BUILD_STEPS_AR
                .iter()
                .map(|s| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")))
                .collect::<Vec<_>>()
                .join(",");
            format!(
                "{{\"available\":true,\"version\":\"{}\",\"filename\":\"fadda.exe\",\"targetTriple\":\"x86_64-pc-windows-gnu\",\"sizeBytes\":{},\"sha256\":\"{}\",\"architecture\":\"x86_64\",\"downloadUrl\":\"/api/windows-build/download\",\"sourceRepoUrl\":\"https://github.com/6oody/fadda\",\"featuresAr\":[{}],\"quickStartStepsAr\":[{}],\"features\":[{}]}}",
                env!("CARGO_PKG_VERSION"),
                size,
                sha,
                features,
                steps,
                features
            )
        }
        None => format!(
            "{{\"available\":false,\"version\":\"{}\",\"filename\":\"fadda.exe\",\"targetTriple\":\"x86_64-pc-windows-gnu\",\"sizeBytes\":0,\"sha256\":\"\",\"architecture\":\"x86_64\",\"downloadUrl\":\"/api/windows-build/download\",\"sourceRepoUrl\":\"https://github.com/6oody/fadda\",\"featuresAr\":[{}],\"quickStartStepsAr\":[],\"features\":[{}]}}",
            env!("CARGO_PKG_VERSION"),
            features,
            features
        ),
    }
}

fn write_windows_exe_download(stream: &mut TcpStream, head_only: bool) -> std::io::Result<()> {
    let Some(path) = resolve_windows_exe() else {
        write_http(
            stream,
            404,
            "application/json; charset=utf-8",
            br#"{"error":"Windows build is not available on this host"}"#,
        );
        return Ok(());
    };
    let bytes = std::fs::read(&path)?;
    let sha = fadda_core::sha256_hex(&bytes).to_uppercase();
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nContent-Disposition: attachment; filename=\"fadda.exe\"\r\nX-Fadda-Sha256: {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Expose-Headers: X-Fadda-Sha256, Content-Disposition\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        bytes.len(),
        sha
    );
    stream.write_all(header.as_bytes())?;
    if !head_only {
        stream.write_all(&bytes)?;
    }
    stream.flush()
}

fn categorize_rule(rule_id: &str) -> (&'static str, &'static str) {
    if rule_id.contains("temp") || rule_id.contains("wer") || rule_id.contains("crash") || rule_id.contains("thumb") {
        ("temp_files", "ملفات مؤقتة")
    } else if rule_id.contains("wu_") || rule_id.contains("delivery") {
        ("windows_update", "تحديثات ويندوز")
    } else if rule_id.contains("nvidia") || rule_id.contains("amd") || rule_id.contains("d3d") || rule_id.contains("shader") || rule_id.contains("gpu") {
        ("gpu_shader", "كاش الشاشة")
    } else if rule_id.contains("pip") || rule_id.contains("npm") || rule_id.contains("yarn") || rule_id.contains("cargo") || rule_id.contains("nuget") {
        ("dev_cache", "أدوات التطوير")
    } else {
        ("app_cache", "كاش البرامج")
    }
}

fn normalize_letter(s: &str) -> String {
    let clean = s
        .trim()
        .trim_end_matches(&[':', '\\', '/'][..])
        .to_ascii_uppercase();
    if clean.is_empty() {
        "ALL".into()
    } else {
        clean
    }
}

fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(url_decode(v));
            }
        }
    }
    None
}

fn url_decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(hex, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn json_str_field(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\"", key);
    let idx = json.find(&needle)?;
    let rest = &json[idx + needle.len()..];
    let colon = rest.find(':')?;
    let after_colon = rest[colon + 1..].trim_start();
    if !after_colon.starts_with('"') {
        return None;
    }
    let mut out = String::new();
    let mut chars = after_colon[1..].chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(esc) = chars.next() {
                    match esc {
                        '\\' => out.push('\\'),
                        '"' => out.push('"'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        other => out.push(other),
                    }
                }
            }
            '"' => return Some(out),
            other => out.push(other),
        }
    }
    None
}

fn jstr(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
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
    out.push('"');
    out
}

fn jopt(opt: Option<&str>) -> String {
    match opt {
        Some(s) => jstr(s),
        None => "null".into(),
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn unix_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

fn unix_now_iso() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("2026-11-29T00:00:00Z#{}", secs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn desktop_session_survives_after_the_browser_launcher_exits() {
        // Page loaded, then the user kept the window open with no traffic: must keep serving.
        assert!(!session_should_exit(1_000_000, 0, 990_000, 0));
    }

    #[test]
    fn desktop_session_exits_when_the_page_says_goodbye() {
        let bye = 1_000_000;
        assert!(!session_should_exit(bye + 1_000, 0, bye, bye));
        assert!(session_should_exit(bye + BYE_GRACE_MS + 1, 0, bye, bye));
    }

    #[test]
    fn desktop_session_exits_when_the_window_never_loaded() {
        assert!(!session_should_exit(50_000, 0, 0, 0));
        assert!(session_should_exit(STARTUP_GRACE_MS + 1, 0, 0, 0));
    }

    fn raw_request(port: u16, request: &str) -> Vec<u8> {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        stream.write_all(request.as_bytes()).expect("write");
        let mut out = Vec::new();
        stream.read_to_end(&mut out).expect("read");
        out
    }

    fn free_port() -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").expect("bind");
        l.local_addr().expect("addr").port()
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "fadda-srv-{}-{}-{}",
            tag,
            std::process::id(),
            unix_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    /// End-to-end over a real socket: health, the build descriptor built from the real file on disk,
    /// and the download route returning exactly those bytes.
    #[test]
    fn windows_build_endpoints_serve_the_real_file() {
        let dir = temp_dir("dl");
        let exe = dir.join("fadda-test.exe");
        let payload: Vec<u8> = (0..4096u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&exe, &payload).expect("write exe");
        let expected_sha = fadda_core::sha256_hex(&payload).to_uppercase();
        std::env::set_var("FADDA_EXE_PATH", &exe);

        let port = free_port();
        let storage = StorageRoot { root: dir.join("store") };
        std::fs::create_dir_all(&storage.root).expect("store dir");
        let state = Arc::new(Mutex::new(AppState::new(storage)));
        {
            let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind");
            let server_state = Arc::clone(&state);
            thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let st = Arc::clone(&server_state);
                    thread::spawn(move || handle_connection(stream, st));
                }
            });
        }

        let health = raw_request(
            port,
            "GET /api/healthz HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
        );
        assert!(String::from_utf8_lossy(&health).starts_with("HTTP/1.1 200"));

        let info = raw_request(
            port,
            "GET /api/windows-build HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
        );
        let info = String::from_utf8_lossy(&info).into_owned();
        assert!(info.contains("\"available\":true"), "{}", info);
        assert!(
            info.contains(&format!("\"sizeBytes\":{}", payload.len())),
            "{}",
            info
        );
        assert!(info.contains(&expected_sha), "{}", info);

        let raw = raw_request(
            port,
            "GET /api/windows-build/download HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
        );
        let split = raw
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("headers end");
        let headers = String::from_utf8_lossy(&raw[..split]).into_owned();
        assert!(headers.starts_with("HTTP/1.1 200"), "{}", headers);
        assert!(headers.contains("attachment; filename=\"fadda.exe\""), "{}", headers);
        assert_eq!(&raw[split + 4..], &payload[..], "download must be byte-identical");

        std::fs::remove_file(&exe).expect("rm exe");
        let missing = raw_request(
            port,
            "GET /api/windows-build/download HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
        );
        assert!(String::from_utf8_lossy(&missing).starts_with("HTTP/1.1 404"));
        let gone = raw_request(
            port,
            "GET /api/windows-build HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
        );
        assert!(String::from_utf8_lossy(&gone).contains("\"available\":false"));
    }

    /// A stale hand-copied `dist/fadda.exe` must never shadow the freshly built release binary.
    #[test]
    fn release_build_is_preferred_over_dist_copy() {
        let candidates = windows_exe_candidates();
        let release = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/x86_64-pc-windows-gnu/release/fadda.exe");
        let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/fadda.exe");
        let release_at = candidates.iter().position(|p| p == &release).expect("release candidate");
        let dist_at = candidates.iter().position(|p| p == &dist).expect("dist candidate");
        assert!(release_at < dist_at, "release build must be tried before dist: {:?}", candidates);
    }
}
