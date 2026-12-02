//! PC-to-PC Direct LAN Transfer (EaseUS PCTrans "PC to PC" replacement).
//!
//! Pure-Rust local TCP transfer with 6-digit PIN handshake and per-file SHA-256 verification.
//! Zero cloud, zero accounts, zero external crates.
//! Strictly refuses writing received files to `C:`.

use fadda_core::sha256_hex;
use std::fs;
use std::io::{BufReader, BufWriter, Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const DEFAULT_LAN_PORT: u16 = 47921;
const LAN_MAGIC: &[u8; 8] = b"FADDLAN1";

#[derive(Debug, Clone)]
pub struct LanTransferSummary {
    pub files_transferred: u64,
    pub total_bytes: u64,
    pub message_ar: String,
}

#[derive(Debug, Clone)]
pub struct LanSessionInfo {
    pub local_ip: String,
    pub port: u16,
    pub pin: String,
    pub dest_dir: PathBuf,
}

fn is_c_drive(p: &Path) -> bool {
    let s = p.to_string_lossy();
    s.chars()
        .next()
        .is_some_and(|c| c.eq_ignore_ascii_case(&'c'))
        && s.as_bytes().get(1) == Some(&b':')
}

/// Detects the machine's primary LAN IPv4 address without sending any packets.
pub fn detect_local_ipv4() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                return addr.ip().to_string();
            }
        }
    }
    "127.0.0.1".into()
}

/// Generates a 6-digit PIN derived from high-resolution system clock + PID.
pub fn generate_pin() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(123456);
    let pid = std::process::id() as u128;
    let mixed = nanos.wrapping_mul(6364136223846793005).wrapping_add(pid);
    let code = 100_000 + (mixed % 900_000) as u32;
    format!("{code:06}")
}

/// Receives one authenticated PC-to-PC transfer on `listener` (waiting up to `timeout`),
/// verifying the 6-digit PIN and per-file SHA-256, and writing strictly into `dest_dir` (non-`C:`).
pub fn receive_once_on_listener(
    listener: &TcpListener,
    expected_pin: &str,
    dest_dir: &Path,
    timeout: Duration,
) -> Result<LanTransferSummary, String> {
    if is_c_drive(dest_dir) {
        return Err("ممنوع استقبال الملفات على القرص C: — اختر قرصاً آخر".into());
    }
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("خطأ تهيئة الشبكة: {e}"))?;

    let deadline = std::time::Instant::now() + timeout;
    let stream = loop {
        match listener.accept() {
            Ok((s, _)) => break s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if std::time::Instant::now() >= deadline {
                    return Err("انتهت مهلة الانتظار دون اتصال جهاز مُرسِل".into());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(format!("فشل استقبال الاتصال: {e}")),
        }
    };
    stream
        .set_nonblocking(false)
        .map_err(|e| format!("خطأ الشبكة: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));

    handle_incoming_stream(stream, expected_pin, dest_dir)
}

fn handle_incoming_stream(
    mut stream: TcpStream,
    expected_pin: &str,
    dest_dir: &Path,
) -> Result<LanTransferSummary, String> {
    let mut r = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);

    let mut magic = [0u8; 8];
    r.read_exact(&mut magic)
        .map_err(|_| "اتصال غير صالح من الجهاز المُرسِل".to_string())?;
    if &magic != LAN_MAGIC {
        return Err("بروتوكول غير متوافق".into());
    }

    let mut pin_buf = [0u8; 6];
    r.read_exact(&mut pin_buf)
        .map_err(|_| "تعذّر قراءة رمز PIN".to_string())?;
    let ok_pin = constant_time_eq(&pin_buf, expected_pin.as_bytes());
    if !ok_pin {
        let _ = stream.write_all(b"NO");
        return Err("تم رفض الاتصال: رمز PIN غير صحيح".into());
    }
    stream
        .write_all(b"OK")
        .map_err(|e| format!("فشل تأكيد الاتصال: {e}"))?;

    let count = read_u64(&mut r)?;
    fs::create_dir_all(dest_dir).map_err(|e| format!("تعذّر إنشاء مجلد الاستقبال: {e}"))?;

    let mut total_bytes = 0u64;
    for _ in 0..count {
        let rel_len = read_u32(&mut r)? as usize;
        if rel_len == 0 || rel_len > 4096 {
            return Err("مسار ملف غير صالح من الشبكة".into());
        }
        let mut rel_b = vec![0u8; rel_len];
        r.read_exact(&mut rel_b)
            .map_err(|_| "انقطع الاتصال أثناء استقبال المسار".to_string())?;
        let rel = String::from_utf8_lossy(&rel_b).into_owned();
        let safe_rel = sanitize_rel(&rel)?;

        let file_len = read_u64(&mut r)?;
        let mut hash_b = [0u8; 64];
        r.read_exact(&mut hash_b)
            .map_err(|_| "انقطع الاتصال أثناء قراءة SHA-256".to_string())?;
        let expected_hash = String::from_utf8_lossy(&hash_b).into_owned();

        let mut data = vec![0u8; file_len as usize];
        r.read_exact(&mut data)
            .map_err(|_| format!("انقطع الاتصال أثناء استقبال {rel}"))?;

        if sha256_hex(&data) != expected_hash {
            return Err(format!("فشل تحقق SHA-256 للملف المستقبَل {rel}"));
        }

        let target = dest_dir.join(&safe_rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("تعذّر إنشاء مجلد: {e}"))?;
        }
        fs::write(&target, &data).map_err(|e| format!("تعذّر حفظ {rel}: {e}"))?;
        total_bytes += file_len;
    }

    let _ = stream.write_all(b"DONE");
    let mb = total_bytes as f64 / (1024.0 * 1024.0);
    Ok(LanTransferSummary {
        files_transferred: count,
        total_bytes,
        message_ar: format!(
            "تم استقبال {count} ملف ({mb:.1} MB) بنجاح عبر الشبكة المحلية إلى {}",
            dest_dir.display()
        ),
    })
}

/// Connects to a receiver at `addr` (e.g. `192.168.1.15:47921`) with the 6-digit `pin`
/// and sends all files under `sources` with SHA-256 verification.
pub fn send_paths_over_lan(
    addr: &str,
    pin: &str,
    sources: &[(String, PathBuf)],
) -> Result<LanTransferSummary, String> {
    if pin.len() != 6 || !pin.bytes().all(|b| b.is_ascii_digit()) {
        return Err("رمز PIN يجب أن يتكون من 6 أرقام بالضبط".into());
    }
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for (tag, p) in sources {
        collect_lan_files(p, p, tag, &mut files);
    }
    if files.is_empty() {
        return Err("لا توجد ملفات للإرسال".into());
    }

    let mut stream = TcpStream::connect(addr)
        .map_err(|e| format!("تعذّر الاتصال بالجهاز {addr} — تأكد أنه في وضع الاستقبال: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));

    let mut w = BufWriter::with_capacity(64 * 1024, stream.try_clone().map_err(|e| e.to_string())?);
    w.write_all(LAN_MAGIC).map_err(|e| e.to_string())?;
    w.write_all(pin.as_bytes()).map_err(|e| e.to_string())?;
    w.flush().map_err(|e| e.to_string())?;

    let mut ack = [0u8; 2];
    stream
        .read_exact(&mut ack)
        .map_err(|_| "لم يرد الجهاز المستقبِل".to_string())?;
    if &ack != b"OK" {
        return Err("رفض الجهاز المستقبِل الاتصال — تحقق من رمز PIN".into());
    }

    w.write_all(&(files.len() as u64).to_le_bytes())
        .map_err(|e| e.to_string())?;

    let mut total_bytes = 0u64;
    for (rel, path) in &files {
        let data = fs::read(path).map_err(|e| format!("تعذّر قراءة {}: {e}", path.display()))?;
        let digest = sha256_hex(&data);
        let rel_b = rel.as_bytes();
        w.write_all(&(rel_b.len() as u32).to_le_bytes())
            .map_err(|e| e.to_string())?;
        w.write_all(rel_b).map_err(|e| e.to_string())?;
        w.write_all(&(data.len() as u64).to_le_bytes())
            .map_err(|e| e.to_string())?;
        w.write_all(digest.as_bytes()).map_err(|e| e.to_string())?;
        w.write_all(&data).map_err(|e| e.to_string())?;
        total_bytes += data.len() as u64;
    }
    w.flush().map_err(|e| e.to_string())?;

    let mut done = [0u8; 4];
    let _ = stream.read_exact(&mut done);
    let mb = total_bytes as f64 / (1024.0 * 1024.0);
    Ok(LanTransferSummary {
        files_transferred: files.len() as u64,
        total_bytes,
        message_ar: format!(
            "تم إرسال {} ملف ({mb:.1} MB) بنجاح عبر الشبكة المحلية إلى {addr}",
            files.len()
        ),
    })
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn sanitize_rel(rel: &str) -> Result<PathBuf, String> {
    let mut out = PathBuf::new();
    for seg in rel.split(['/', '\\']) {
        if seg.is_empty() || seg == "." || seg == ".." || seg.contains(':') {
            return Err(format!("مسار غير آمن: {rel}"));
        }
        out.push(seg);
    }
    if out.as_os_str().is_empty() {
        return Err("مسار فارغ".into());
    }
    Ok(out)
}

fn collect_lan_files(base: &Path, cur: &Path, tag: &str, out: &mut Vec<(String, PathBuf)>) {
    let Ok(meta) = fs::symlink_metadata(cur) else {
        return;
    };
    if meta.file_type().is_symlink() {
        return;
    }
    if meta.is_file() {
        let rel = cur
            .strip_prefix(base)
            .ok()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let full = if rel.is_empty() {
            format!(
                "{tag}/{}",
                cur.file_name().and_then(|n| n.to_str()).unwrap_or("file")
            )
        } else {
            format!("{tag}/{rel}")
        };
        out.push((full, cur.to_path_buf()));
    } else if meta.is_dir() {
        if let Ok(rd) = fs::read_dir(cur) {
            for e in rd.flatten() {
                collect_lan_files(base, &e.path(), tag, out);
            }
        }
    }
}

fn read_u32(r: &mut impl Read) -> Result<u32, String> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b).map_err(|e| format!("خطأ شبكة: {e}"))?;
    Ok(u32::from_le_bytes(b))
}

fn read_u64(r: &mut impl Read) -> Result<u64, String> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b).map_err(|e| format!("خطأ شبكة: {e}"))?;
    Ok(u64::from_le_bytes(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lan_transfer_authenticates_pin_and_transfers_byte_identical_files() {
        let tmp = std::env::temp_dir();
        let root = if tmp.to_string_lossy().to_ascii_uppercase().starts_with("C:") {
            std::env::current_dir()
                .unwrap_or(tmp)
                .join("target")
                .join("fadda_test_tmp")
        } else {
            tmp
        };
        let base = root.join(format!(
            "fadda_lan_test_{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let src = base.join("send");
        let dst = base.join("recv");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("report.txt"), b"PC-to-PC verified payload").unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let pin = "482913".to_string();

        // 1. Wrong PIN must be rejected
        let dst_bad = dst.clone();
        let pin_bad = pin.clone();
        let l_clone = listener.try_clone().unwrap();
        let h_bad = std::thread::spawn(move || {
            receive_once_on_listener(&l_clone, &pin_bad, &dst_bad, Duration::from_secs(5))
        });
        let send_err = send_paths_over_lan(&addr, "000000", &[("Send".into(), src.clone())]);
        assert!(send_err.is_err());
        assert!(h_bad.join().unwrap().is_err());

        // 2. Correct PIN transfers cleanly
        let dst_ok = dst.clone();
        let pin_ok = pin.clone();
        let h_ok = std::thread::spawn(move || {
            receive_once_on_listener(&listener, &pin_ok, &dst_ok, Duration::from_secs(5))
        });
        let sent = send_paths_over_lan(&addr, &pin, &[("Send".into(), src)]).unwrap();
        let recvd = h_ok.join().unwrap().unwrap();
        assert_eq!(sent.files_transferred, 1);
        assert_eq!(recvd.files_transferred, 1);
        assert_eq!(
            fs::read(dst.join("Send/report.txt")).unwrap(),
            b"PC-to-PC verified payload"
        );

        let _ = fs::remove_dir_all(&base);
    }
}
