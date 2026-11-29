//! End-to-end HTTP tests against a real listening server and a real file on disk.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use fadda_core::StorageRoot;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "fadda-it-{}-{}-{}",
        tag,
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn request(port: u16, method: &str, path: &str) -> Vec<u8> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream
        .write_all(format!("{} {} HTTP/1.1\r\nHost: test\r\nConnection: close\r\n\r\n", method, path).as_bytes())
        .expect("write");
    let mut out = Vec::new();
    stream.read_to_end(&mut out).expect("read");
    out
}

fn body(raw: &[u8]) -> Vec<u8> {
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("headers");
    raw[split + 4..].to_vec()
}

#[test]
fn serves_health_and_the_built_executable() {
    let dir = temp_dir("api");
    let exe = dir.join("fadda.exe");
    let payload: Vec<u8> = (0..8192u32).map(|i| (i % 253) as u8).collect();
    std::fs::write(&exe, &payload).expect("write exe");
    std::env::set_var("FADDA_EXE_PATH", &exe);

    let storage = StorageRoot { root: dir.join("store") };
    std::fs::create_dir_all(&storage.root).expect("store");
    let port = fadda_server::start_headless(storage, 0).expect("start server");

    let health = request(port, "GET", "/api/healthz");
    let health_text = String::from_utf8_lossy(&health).into_owned();
    assert!(health_text.starts_with("HTTP/1.1 200"), "{}", health_text);

    let info = String::from_utf8_lossy(&request(port, "GET", "/api/windows-build")).into_owned();
    assert!(info.contains("\"available\":true"), "{}", info);
    assert!(info.contains(&format!("\"sizeBytes\":{}", payload.len())), "{}", info);
    assert!(
        info.contains(&fadda_core::sha256_hex(&payload).to_uppercase()),
        "{}",
        info
    );

    let download = request(port, "GET", "/api/windows-build/download");
    let headers = String::from_utf8_lossy(&download).into_owned();
    assert!(headers.starts_with("HTTP/1.1 200"), "{}", headers);
    assert!(headers.contains("attachment; filename=\"fadda.exe\""));
    assert_eq!(body(&download), payload, "download must be byte-identical");

    let head = request(port, "HEAD", "/api/windows-build/download");
    let head_text = String::from_utf8_lossy(&head).into_owned();
    assert!(head_text.starts_with("HTTP/1.1 200"), "{}", head_text);
    assert!(body(&head).is_empty(), "HEAD must not send a body");

    let unknown = String::from_utf8_lossy(&request(port, "GET", "/api/nope")).into_owned();
    assert!(unknown.starts_with("HTTP/1.1 404"), "{}", unknown);
}
