use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn collect_files(base: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut items: Vec<_> = entries.flatten().collect();
    items.sort_by_key(|e| e.path());
    for entry in items {
        let path = entry.path();
        if path.is_dir() {
            collect_files(base, &path, out);
        } else if path.is_file() {
            if let Ok(rel) = path.strip_prefix(base) {
                let web_path = format!("/{}", rel.to_string_lossy().replace('\\', "/"));
                out.push((web_path, path));
            }
        }
    }
}

fn mime_for(path: &str) -> &'static str {
    if path.ends_with(".html") {
        "text/html; charset=utf-8"
    } else if path.ends_with(".js") || path.ends_with(".mjs") {
        "application/javascript; charset=utf-8"
    } else if path.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if path.ends_with(".svg") {
        "image/svg+xml"
    } else if path.ends_with(".png") {
        "image/png"
    } else if path.ends_with(".ico") {
        "image/x-icon"
    } else if path.ends_with(".json") {
        "application/json; charset=utf-8"
    } else if path.ends_with(".woff2") {
        "font/woff2"
    } else if path.ends_with(".woff") {
        "font/woff"
    } else {
        "application/octet-stream"
    }
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let dist_dir = manifest_dir.join("../../../artifacts/fadda/dist/public");
    println!("cargo:rerun-if-changed={}", dist_dir.display());

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let dest = out_dir.join("embedded_assets.rs");

    let mut files = Vec::new();
    if dist_dir.is_dir() {
        collect_files(&dist_dir, &dist_dir, &mut files);
    }

    let mut code = String::new();
    code.push_str(
        "pub fn get_embedded_asset(path: &str) -> Option<(&'static str, &'static [u8])> {\n",
    );
    if files.is_empty() {
        code.push_str("    let _ = path;\n");
        code.push_str("    None\n");
    } else {
        code.push_str("    match path {\n");
        for (web_path, abs_path) in &files {
            let canon = fs::canonicalize(abs_path).unwrap_or_else(|_| abs_path.clone());
            let canon_str = canon.to_string_lossy().replace('\\', "/");
            let mime = mime_for(web_path);
            println!("cargo:rerun-if-changed={}", canon.display());
            code.push_str(&format!(
                "        {web_path:?} => Some(({mime:?}, include_bytes!({canon_str:?}))),\n"
            ));
        }
        code.push_str("        _ => None,\n");
        code.push_str("    }\n");
    }
    code.push_str("}\n");

    fs::write(&dest, code).expect("failed to write embedded_assets.rs");
}
