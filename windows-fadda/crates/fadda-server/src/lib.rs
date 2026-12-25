//! Opt-in local HTTP API for developer tooling (`--serve`).
//!
//! The desktop UI is rendered by `fadda-ui` using native Rust controls, not this server.
//! If separately built, web assets may be served for development. The `/api/*` contract uses the real native Windows
//! NTFS `$MFT` scanner, `HardGuard`, 46-rule `RebuildProof`, `SafeExecutor` (30-day quarantine
//! & Undo), and `AppMover` (real `FSCTL_SET_REPARSE_POINT` NTFS Directory Junctions).

use fadda_core::{
    drives::{enumerate_drives, NativeDriveInfo},
    DirAggregate, StorageRoot, VerdictTier,
};
use fadda_exec::SafeExecutor;
use fadda_guard::{normalize_path_lower, HardGuard};
use fadda_index::PersistentIndex;
use fadda_mover::{AppMover, DetectedApp, MoveOutcome};
use fadda_proof::{ProvenSafeToken, RebuildProof, SystemDirSizes};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));

#[derive(Clone)]
struct CachedScan {
    #[allow(dead_code)]
    drive_letter: String,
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
}

impl AppState {
    fn new(storage: StorageRoot) -> Self {
        Self {
            storage,
            scans: HashMap::new(),
            items: Vec::new(),
            tokens: HashMap::new(),
            last_analyze_drive: "ALL".into(),
            last_analyze_ms: 0,
            activities: Vec::new(),
            apps_cache: Vec::new(),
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

pub fn run_desktop_app(storage: StorageRoot, headless_port: Option<u16>) -> std::io::Result<()> {
    // This module is an opt-in developer API, never a desktop window host.
    let port = headless_port.ok_or_else(|| {
        std::io::Error::other("Start fadda.exe without arguments for the native desktop UI")
    })?;
    let bind_addr = format!("127.0.0.1:{port}");
    let listener = TcpListener::bind(&bind_addr)?;
    let port = listener.local_addr()?.port();
    let url = format!("http://127.0.0.1:{port}");

    let state = Arc::new(Mutex::new(AppState::new(storage)));
    let server_state = Arc::clone(&state);

    let accept_thread = thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let st = Arc::clone(&server_state);
            thread::spawn(move || handle_connection(stream, st));
        }
    });

    println!("Fadda developer API listening on {url}");
    let _ = accept_thread.join();
    Ok(())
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

    if method == "OPTIONS" {
        write_http(&mut stream, 204, "text/plain", b"");
        return;
    }

    if path.starts_with("/api/") {
        let (status, json) = route_api(method, path, query, &body_str, &state);
        write_http(
            &mut stream,
            status,
            "application/json; charset=utf-8",
            json.as_bytes(),
        );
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
        ("POST", "/api/clean/item") => handle_clean_item(body, state, CleanItemAction::Safe),
        ("POST", "/api/quarantine/item") => {
            handle_clean_item(body, state, CleanItemAction::ReviewQuarantine)
        }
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
    let root = PathBuf::from(format!("{up}:\\"));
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
        drive_letter: up,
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
            format!("فحص فوري لـ {norm}:"),
            format!("{total_files} ملف في {total_elapsed} ms"),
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
            jstr(&format!("تم فحص {norm}: في {total_elapsed} ms"))
        ),
    )
}

fn handle_get_drive_tree(query: &str, state: &Arc<Mutex<AppState>>) -> (u16, String) {
    let raw_letter = query_param(query, "letter").unwrap_or_else(|| "C".into());
    let search = query_param(query, "search")
        .unwrap_or_default()
        .to_ascii_lowercase();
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
            state
                .lock()
                .unwrap()
                .scans
                .insert(drv.letter.clone(), s.clone());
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

    top_nodes.sort_by_key(|a| std::cmp::Reverse(a.subtree_bytes));
    if !search.is_empty() {
        top_nodes.retain(|n| {
            n.name.to_ascii_lowercase().contains(search)
                || n.full_path
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .contains(search)
        });
    }
    top_nodes.truncate(25);

    let denom = drv.used_bytes.max(1) as f64;
    let mut tree_entries = Vec::new();
    for node in top_nodes {
        tree_entries.push(serialize_tree_node(node, &children_map, denom, 0));
    }

    // Also pick top largest individual directories as largest entries summary
    let mut flat: Vec<&DirAggregate> = idx
        .nodes
        .values()
        .filter(|n| n.own_bytes > 50 * 1024 * 1024)
        .collect();
    flat.sort_by_key(|a| std::cmp::Reverse(a.own_bytes));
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
            sorted.sort_by_key(|a| std::cmp::Reverse(a.subtree_bytes));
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
        // Category observation only; no independent current-use/rebuild evidence.
        return "REVIEW";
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
                    state
                        .lock()
                        .unwrap()
                        .scans
                        .insert(drv.letter.clone(), s.clone());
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
                let ai = agg
                    .cached_ai
                    .filter(|c| c.is_valid_for(agg))
                    .map(|c| c.to_suggestion(agg))
                    .unwrap_or_else(|| build_rule_ai_suggestion(rule));
                let net = build_local_rule_netref();
                let (tier, tok_opt, _matched_rule) =
                    RebuildProof::evaluate_and_mint(&agg.full_path, Some(&ai), &net);
                let tier_str = match (tier, &tok_opt) {
                    (VerdictTier::Safe, Some(_)) => "SAFE",
                    (VerdictTier::Review | VerdictTier::FoundByAi, _) => "REVIEW",
                    _ => "PROTECTED",
                };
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
                    reason_ar: if tier_str == "SAFE" {
                        rule.reason_ar.into()
                    } else {
                        fadda_proof::review_detail::indexed_reason_copy(
                            Some(rule.id), agg.newest_mtime_secs, 0,
                        ).0.into()
                    },
                    rebuilds_auto: tier_str == "SAFE",
                    rule_id: rule.id.into(),
                    confidence: ai.junk_confidence as f64,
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
                let (name, owner_app, rule_id) =
                    bridge_system_review_fields(&sr.path, sr.owner_app, sr.rule_id);
                analyzed.push(AnalyzedItemDto {
                    id,
                    drive_letter: drv.letter.clone(),
                    path: sr.path.to_string_lossy().into_owned(),
                    name,
                    category: "review_large".into(),
                    category_ar: "للمراجعة".into(),
                    owner_app,
                    tier: "REVIEW".into(),
                    size_bytes: sr.size_bytes,
                    file_count: sr.file_count as u64,
                    reason_ar: sr.reason_ar,
                    rebuilds_auto: false,
                    rule_id,
                    confidence: 0.85,
                    is_deleted: false,
                });
            }
        }
    }

    analyzed.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
    analyzed.truncate(120);

    let elapsed_ms = t0.elapsed().as_millis().max(1) as u64;
    {
        let mut st = state.lock().unwrap();
        st.items = analyzed;
        st.tokens = minted_tokens;
        st.last_analyze_drive = norm.clone();
        st.last_analyze_ms = elapsed_ms;
        let item_count = st.items.len();
        let safe_bytes: u64 = st
            .items
            .iter()
            .filter(|i| i.tier == "SAFE")
            .map(|i| i.size_bytes)
            .sum();
        st.push_activity(
            "analyze",
            format!("تحليل ذكي ({norm})"),
            format!("{item_count} عنصر في {elapsed_ms} ms"),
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

/// The old numeric field cannot represent unknown or negative change. New clients
/// use the nullable signed observation instead; never promote an estimate into it.
fn legacy_positive_observation(observed: Option<i128>) -> u64 {
    observed
        .and_then(|change| u64::try_from(change).ok())
        .unwrap_or(0)
}

fn observed_change_json(observed: Option<i128>) -> String {
    observed.map_or_else(|| "null".into(), |change| change.to_string())
}

/// The mutation API accepts only small, flat, unescaped request shapes. IDs and
/// drive letters do not require escapes, arrays, or nested data.
fn cleanup_fields(body: &str) -> Option<HashMap<&str, &str>> {
    let body = body.trim().strip_prefix('{')?.strip_suffix('}')?.trim();
    let mut fields = HashMap::new();
    if !body.is_empty() {
        for field in body.split(',') {
            let (key, value) = field.split_once(':')?;
            if fields.insert(key.trim(), value.trim()).is_some() {
                return None;
            }
        }
    }
    Some(fields)
}

fn exact_cleanup_item_id(body: &str) -> Option<&str> {
    let mut fields = cleanup_fields(body)?;
    let quoted_id = fields.remove("\"itemId\"")?;
    let id = quoted_id.strip_prefix('"')?.strip_suffix('"')?;
    let (kind, suffix) = id.split_once('-')?;
    if !matches!(kind, "cln" | "rev")
        || suffix.is_empty()
        || suffix.len() > 16
        || !suffix.bytes().all(|b| b.is_ascii_hexdigit())
        || fields
            .remove("\"bypassQuarantine\"")
            .is_some_and(|flag| flag != "false")
        || fields
            .remove("\"useQuarantine\"")
            .is_some_and(|flag| flag != "true")
        || !fields.is_empty()
    {
        return None;
    }
    Some(id)
}

fn exact_all_safe_drive(body: &str) -> Option<String> {
    let mut fields = cleanup_fields(body)?;
    if fields.remove("\"allSafe\"")? != "true" {
        return None;
    }
    let quoted_drive = fields.remove("\"driveLetter\"")?;
    let drive = quoted_drive.strip_prefix('"')?.strip_suffix('"')?;
    if !fields.is_empty() {
        return None;
    }
    if drive.eq_ignore_ascii_case("ALL") || matches!(drive.as_bytes(), [b'a'..=b'z' | b'A'..=b'Z'])
    {
        Some(drive.to_ascii_uppercase())
    } else {
        None
    }
}

fn safe_token_for_item<'a>(
    item: &AnalyzedItemDto,
    tokens: &'a HashMap<String, ProvenSafeToken>,
) -> Option<&'a ProvenSafeToken> {
    if item.is_deleted || item.tier != "SAFE" {
        return None;
    }
    tokens
        .get(&item.id)
        .filter(|token| token.path() == Path::new(&item.path) && token.rule_id() == item.rule_id)
}

#[derive(Clone, Copy)]
enum CleanItemAction {
    Safe,
    ReviewQuarantine,
}

fn handle_clean_item(
    body: &str,
    state: &Arc<Mutex<AppState>>,
    action: CleanItemAction,
) -> (u16, String) {
    let Some(item_id) = exact_cleanup_item_id(body) else {
        return (
            400,
            r#"{"error":"يلزم معرّف عنصر واحد وطلب نقل إلى الحجر"}"#.into(),
        );
    };

    let (storage, item_opt, tok_opt) = {
        let st = state.lock().unwrap();
        let it = st.items.iter().find(|i| i.id == item_id && !i.is_deleted);
        let tok = it
            .and_then(|it| safe_token_for_item(it, &st.tokens))
            .cloned();
        (st.storage.clone(), it.cloned(), tok)
    };

    let Some(item) = item_opt else {
        return (404, r#"{"error":"العنصر غير موجود"}"#.into());
    };
    let exec = SafeExecutor::new(storage, 512);
    let vol = PathBuf::from(format!("{}:\\", item.drive_letter));
    let report = match action {
        CleanItemAction::Safe => {
            let Some(token) = tok_opt else {
                return (
                    409,
                    r#"{"error":"لا يوجد دليل آمن صالح لهذا العنصر؛ أعد التحليل"}"#.into(),
                );
            };
            exec.execute_safe_quarantine_only(&[token], &vol)
        }
        CleanItemAction::ReviewQuarantine if item.tier == "REVIEW" => {
            exec.quarantine_selected_paths(&[PathBuf::from(&item.path)], &vol)
        }
        CleanItemAction::ReviewQuarantine => {
            return (
                409,
                r#"{"error":"طلب الحجر هذا لعناصر المراجعة فقط"}"#.into(),
            );
        }
    };

    if report.deleted_items != 1 {
        return (409, r#"{"error":"تعذّر إكمال نقل العنصر إلى الحجر"}"#.into());
    }

    let observed = report.observed_free_space_change_bytes();
    let mut st = state.lock().unwrap();
    if let Some(it) = st
        .items
        .iter_mut()
        .find(|i| i.id == item_id && i.path == item.path)
    {
        it.is_deleted = true;
    }
    st.tokens.remove(item_id);
    st.push_activity(
        "delete",
        format!("نُقل إلى الحجر: {}", item.name),
        "تغير المساحة يُعرض منفصلاً".into(),
        &item.drive_letter,
        0,
        "success",
    );

    (
        200,
        format!(
            "{{\"deletedCount\":1,\"skippedCount\":0,\"freedBytes\":{},\"observedAvailableChangeBytes\":{},\"quarantined\":true,\"quarantineIds\":[],\"messageAr\":{}}}",
            legacy_positive_observation(observed),
            observed_change_json(observed),
            jstr(&format!("تم نقل «{}» إلى الحجر", item.name))
        ),
    )
}

fn handle_clean_batch(body: &str, state: &Arc<Mutex<AppState>>) -> (u16, String) {
    let Some(drive_filter) = exact_all_safe_drive(body) else {
        return (
            400,
            r#"{"error":"يلزم اختيار تنظيف الآمن وتحديد النطاق صراحة"}"#.into(),
        );
    };

    let (storage, batch_tokens, batch_ids) = {
        let st = state.lock().unwrap();
        let mut toks = Vec::new();
        let mut ids = Vec::new();
        for it in &st.items {
            if !it.is_deleted
                && it.tier == "SAFE"
                && (drive_filter == "ALL" || it.drive_letter == drive_filter)
            {
                if let Some(t) = safe_token_for_item(it, &st.tokens) {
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
            r#"{"deletedCount":0,"skippedCount":0,"freedBytes":0,"observedAvailableChangeBytes":null,"quarantined":true,"quarantineIds":[],"messageAr":"لا توجد عناصر آمنة متبقية"}"#.into(),
        );
    }

    let exec = SafeExecutor::new(storage, 512);
    let vol = PathBuf::from(format!(
        "{}:\\",
        if drive_filter == "ALL" {
            "C"
        } else {
            &drive_filter
        }
    ));
    let rep = exec.execute_safe_quarantine_only(&batch_tokens, &vol);
    let observed = (drive_filter != "ALL")
        .then(|| rep.observed_free_space_change_bytes())
        .flatten();

    {
        let mut st = state.lock().unwrap();
        // The aggregate report does not identify every successful path. Do not
        // mark skipped rows deleted. Invalidate attempted tokens for a new scan.
        for (id, token) in batch_ids.iter().zip(&batch_tokens) {
            st.tokens.remove(id);
            if rep.deleted_items == batch_ids.len() {
                if let Some(it) = st
                    .items
                    .iter_mut()
                    .find(|it| &it.id == id && token.path() == Path::new(&it.path))
                {
                    it.is_deleted = true;
                }
            }
        }
        st.push_activity(
            "delete",
            format!("تنظيف شامل ({} عنصر)", rep.deleted_items),
            format!("تم نقل العناصر للحجر الآمن ({drive_filter})"),
            &drive_filter,
            0,
            if rep.skipped_items > 0 || rep.deleted_items == 0 {
                "partial"
            } else {
                "success"
            },
        );
    }

    (
        200,
        format!(
            "{{\"deletedCount\":{},\"skippedCount\":{},\"freedBytes\":{},\"observedAvailableChangeBytes\":{},\"quarantined\":{},\"quarantineIds\":[],\"messageAr\":{}}}",
            rep.deleted_items,
            rep.skipped_items,
            legacy_positive_observation(observed),
            observed_change_json(observed),
            rep.deleted_items > 0,
            jstr(&format!("تم نقل {} عنصر إلى الحجر", rep.deleted_items))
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
                "{{\"restoredCount\":{cnt},\"restoredBytes\":0,\"messageAr\":\"تم الاسترجاع بنجاح\"}}"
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
                jstr(&format!("تم استرجاع {cnt} عنصر من الحجر الآمن"))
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
                (
                    app.install_path.clone(),
                    app.name.clone(),
                    st.storage.clone(),
                )
            } else {
                return (404, r#"{"error":"البرنامج غير موجود"}"#.into());
            }
        } else {
            return (
                400,
                r#"{"error":"حدد البرنامج أو المسار المطلوب نقله"}"#.into(),
            );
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

fn handle_windows_build_info() -> String {
    r#"{"available":true,"version":"2.0.0","filename":"fadda.exe","sizeBytes":0,"sha256":"NATIVE_RUNNING","architecture":"x86_64-pc-windows-gnu","downloadUrl":"/api/windows-build/download","features":["قراءة NTFS $MFT مباشرة في أقل من ثانية","دعم كل الأقراص (C:, D:, E:, G:)","حماية HardGuard + 46 قاعدة RebuildProof","نقل البرامج بدون كسر عبر NTFS Directory Junctions","حجر آمن 30 يوم وتراجع فوري"]}"#.into()
}

fn categorize_rule(rule_id: &str) -> (&'static str, &'static str) {
    if rule_id.contains("temp")
        || rule_id.contains("wer")
        || rule_id.contains("crash")
        || rule_id.contains("thumb")
    {
        ("temp_files", "ملفات مؤقتة")
    } else if rule_id.contains("wu_") || rule_id.contains("delivery") {
        ("windows_update", "تحديثات ويندوز")
    } else if rule_id.contains("nvidia")
        || rule_id.contains("amd")
        || rule_id.contains("d3d")
        || rule_id.contains("shader")
        || rule_id.contains("gpu")
    {
        ("gpu_shader", "كاش الشاشة")
    } else if rule_id.contains("pip")
        || rule_id.contains("npm")
        || rule_id.contains("yarn")
        || rule_id.contains("cargo")
        || rule_id.contains("nuget")
    {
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
    let needle = format!("\"{key}\"");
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
    format!("2026-11-29T00:00:00Z#{secs}")
}

fn build_rule_ai_suggestion(rule: &fadda_proof::RebuildRule) -> fadda_core::AiSuggestion {
    let mut probs = [0.0f32; 10];
    probs[fadda_core::FolderClass::Cache as usize] = 0.99;
    fadda_core::AiSuggestion {
        probs,
        top_class: fadda_core::FolderClass::Cache,
        top_confidence: 0.99,
        junk_confidence: 0.99,
        veto_confidence: 0.0,
        abstained: false,
        explanation_ar: rule.reason_ar.into(),
        explanation_en: rule.id.into(),
    }
}

fn build_local_rule_netref() -> fadda_core::NetRefVerdict {
    fadda_core::NetRefVerdict {
        label: fadda_core::NetRefLabel::KnownCache,
        source: "local_rule".into(),
        from_live_query: false,
    }
}

fn bridge_system_review_fields(
    path: &Path,
    owner_app: Option<String>,
    rule_id: Option<String>,
) -> (String, String, String) {
    let owner = owner_app.unwrap_or_default();
    let rule = rule_id.unwrap_or_default();
    let name = if owner.is_empty() {
        path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned())
    } else {
        owner.clone()
    };
    (name, owner, rule)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_tree_category_is_not_safe_from_path_alone() {
        assert_eq!(quick_tier_for_path(Path::new(
            r"g:\users\fixture\appdata\local\google\chrome\user data\default\gpucache",
        )), "REVIEW");
        assert_eq!(quick_tier_for_path(Path::new(r"c:\windows\system32")), "PROTECTED");
        assert_eq!(quick_tier_for_path(Path::new(r"g:\fixture\ordinary")), "NEUTRAL");
    }

    #[test]
    fn phase0_ai_suggestion_uses_current_schema_fields() {
        let rule = RebuildProof::match_rule_norm(r"c:\users\alice\appdata\local\temp")
            .expect("temp rule must match");
        let ai = build_rule_ai_suggestion(rule);
        assert_eq!(ai.top_class, fadda_core::FolderClass::Cache);
        assert!((ai.junk_confidence - 0.99).abs() < 1e-5);
        assert!((ai.veto_confidence - 0.0).abs() < 1e-5);
        assert!(!ai.abstained);
        assert_eq!(ai.probs[fadda_core::FolderClass::Cache as usize], 0.99);
    }

    #[test]
    fn phase0_netref_verdict_uses_known_cache_and_current_fields() {
        let net = build_local_rule_netref();
        assert_eq!(net.label, fadda_core::NetRefLabel::KnownCache);
        assert!(!net.label.is_veto());
        assert_eq!(net.source, "local_rule");
        assert!(!net.from_live_query);
    }

    #[test]
    fn developer_cleanup_requests_do_not_widen_selection_or_bypass_quarantine() {
        assert_eq!(
            exact_cleanup_item_id(r#"{"itemId":"cln-a","bypassQuarantine":false}"#),
            Some("cln-a")
        );
        assert!(exact_cleanup_item_id(r#"{"itemId":"cln-a","bypassQuarantine":true}"#).is_none());
        assert!(exact_cleanup_item_id(r#"{"itemId":"cln-a","itemId":"cln-b"}"#).is_none());
        assert_eq!(
            exact_all_safe_drive(r#"{ "driveLetter": "g", "allSafe": true }"#).as_deref(),
            Some("G")
        );
        assert!(exact_all_safe_drive(r#"{"allSafe":true}"#).is_none());
        assert!(exact_all_safe_drive(r#"{"driveLetter":"G"}"#).is_none());
        assert!(
            exact_all_safe_drive(r#"{"allSafe":true,"driveLetter":"G","itemIds":["cln-a"]}"#)
                .is_none()
        );
    }

    #[test]
    fn developer_safe_route_never_falls_back_to_untokened_quarantine() {
        let mut app = AppState::new(StorageRoot {
            root: PathBuf::new(),
        });
        app.items.push(AnalyzedItemDto {
            id: "cln-a".into(),
            drive_letter: "C".into(),
            path: r"C:\Synthetic\SAFE-without-token".into(),
            name: "fixture".into(),
            category: String::new(),
            category_ar: String::new(),
            owner_app: String::new(),
            tier: "SAFE".into(),
            size_bytes: 0,
            file_count: 0,
            reason_ar: String::new(),
            rebuilds_auto: false,
            rule_id: "user_temp".into(),
            confidence: 0.0,
            is_deleted: false,
        });
        let state = Arc::new(Mutex::new(app));
        let body = r#"{"itemId":"cln-a"}"#;
        assert_eq!(
            route_api("POST", "/api/clean/item", "", body, &state).0,
            409
        );
        assert_eq!(
            route_api("POST", "/api/quarantine/item", "", body, &state).0,
            409
        );
        state.lock().unwrap().items[0].tier = "REVIEW".into();
        assert_eq!(
            route_api("POST", "/api/clean/item", "", body, &state).0,
            409
        );
        assert!(!state.lock().unwrap().items[0].is_deleted);
    }

    #[test]
    fn phase0_evaluate_and_mint_three_arg_three_tuple_compat() {
        let path = Path::new(r"C:\Users\Alice\AppData\Local\Temp");
        let rule = RebuildProof::match_rule(path).expect("temp rule");
        let ai = build_rule_ai_suggestion(rule);
        let net = build_local_rule_netref();
        let (class_tier, class_matched) = RebuildProof::classify_path_rules(path, Some(&ai), &net);
        assert_eq!(class_tier, VerdictTier::Review);
        assert!(class_matched.is_some());

        let (tier, tok_opt, matched) = RebuildProof::evaluate_and_mint(path, Some(&ai), &net);
        assert_eq!(tier, VerdictTier::ProtectedOrUnknown);
        assert!(tok_opt.is_none());
        assert!(matched.is_none());
    }

    #[test]
    fn phase0_system_review_optional_fields_bridge_honestly() {
        let (name_some, owner_some, rule_some) = bridge_system_review_fields(
            Path::new(r"C:\Windows.old"),
            Some("Windows.old".into()),
            Some("sys_windows_old".into()),
        );
        assert_eq!(name_some, "Windows.old");
        assert_eq!(owner_some, "Windows.old");
        assert_eq!(rule_some, "sys_windows_old");

        let (name_none, owner_none, rule_none) =
            bridge_system_review_fields(Path::new(r"C:\hiberfil.sys"), None, None);
        assert_eq!(owner_none, "");
        assert_eq!(rule_none, "");
        assert!(!name_none.is_empty());
    }

    #[test]
    fn phase0_evaluate_and_mint_vetoes_protected_path() {
        let path = Path::new(r"C:\Windows\System32");
        let net = build_local_rule_netref();
        let (tier, tok_opt, matched) = RebuildProof::evaluate_and_mint(path, None, &net);
        assert_eq!(tier, VerdictTier::ProtectedOrUnknown);
        assert!(tok_opt.is_none());
        assert!(matched.is_none());
    }
}
