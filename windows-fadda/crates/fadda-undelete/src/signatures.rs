//! Extended 55+ file signature database + safe Hex/Text file previewer (Disk Drill Pro parity).

use crate::{DeletedFileEntry, PayloadLocation};

#[derive(Debug, Clone, Copy)]
pub struct FileSignature {
    pub magic: &'static [u8],
    pub offset: usize,
    pub ext: &'static str,
    pub category: &'static str,
    pub default_max_bytes: u64,
    pub footer: Option<&'static [u8]>,
}

/// Comprehensive signature table (55+ real-world formats across Photos, RAW, Video, Audio,
/// Documents, Archives, Databases, Email, Disk Images, and Executables).
pub const EXTENDED_SIGNATURES: &[FileSignature] = &[
    // Images & Camera RAW
    FileSignature {
        magic: b"\xFF\xD8\xFF",
        offset: 0,
        ext: "jpg",
        category: "Images",
        default_max_bytes: 12 * 1024 * 1024,
        footer: Some(b"\xFF\xD9"),
    },
    FileSignature {
        magic: b"\x89PNG\r\n\x1A\n",
        offset: 0,
        ext: "png",
        category: "Images",
        default_max_bytes: 16 * 1024 * 1024,
        footer: Some(b"IEND\xAE\x42\x60\x82"),
    },
    FileSignature {
        magic: b"GIF89a",
        offset: 0,
        ext: "gif",
        category: "Images",
        default_max_bytes: 12 * 1024 * 1024,
        footer: Some(b"\x00\x3B"),
    },
    FileSignature {
        magic: b"GIF87a",
        offset: 0,
        ext: "gif",
        category: "Images",
        default_max_bytes: 12 * 1024 * 1024,
        footer: Some(b"\x00\x3B"),
    },
    FileSignature {
        magic: b"WEBP",
        offset: 8,
        ext: "webp",
        category: "Images",
        default_max_bytes: 10 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"8BPS",
        offset: 0,
        ext: "psd",
        category: "Images",
        default_max_bytes: 64 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"II\x2A\x00\x10\x00\x00\x00CR",
        offset: 0,
        ext: "cr2",
        category: "Images",
        default_max_bytes: 40 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"II\x2A\x00",
        offset: 0,
        ext: "tif",
        category: "Images",
        default_max_bytes: 32 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"MM\x00\x2A",
        offset: 0,
        ext: "tif",
        category: "Images",
        default_max_bytes: 32 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"ftypheic",
        offset: 4,
        ext: "heic",
        category: "Images",
        default_max_bytes: 16 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"ftypavif",
        offset: 4,
        ext: "avif",
        category: "Images",
        default_max_bytes: 16 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"ftypcrx ",
        offset: 4,
        ext: "cr3",
        category: "Images",
        default_max_bytes: 48 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"\x00\x00\x01\x00",
        offset: 0,
        ext: "ico",
        category: "Images",
        default_max_bytes: 512 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"BM",
        offset: 0,
        ext: "bmp",
        category: "Images",
        default_max_bytes: 16 * 1024 * 1024,
        footer: None,
    },
    // Documents & Office
    FileSignature {
        magic: b"%PDF-",
        offset: 0,
        ext: "pdf",
        category: "Documents",
        default_max_bytes: 32 * 1024 * 1024,
        footer: Some(b"%%EOF"),
    },
    FileSignature {
        magic: b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1",
        offset: 0,
        ext: "doc",
        category: "Documents",
        default_max_bytes: 24 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"{\\rtf1",
        offset: 0,
        ext: "rtf",
        category: "Documents",
        default_max_bytes: 8 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"AT&TFORM",
        offset: 0,
        ext: "djvu",
        category: "Documents",
        default_max_bytes: 24 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"\xE4\x52\x5C\x7B\x8C\xD8\xA7\x4D",
        offset: 0,
        ext: "one",
        category: "Documents",
        default_max_bytes: 32 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"%!PS-Adobe-",
        offset: 0,
        ext: "ps",
        category: "Documents",
        default_max_bytes: 16 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"<!DOCTYPE html",
        offset: 0,
        ext: "html",
        category: "Documents",
        default_max_bytes: 2 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"<?xml ",
        offset: 0,
        ext: "xml",
        category: "Documents",
        default_max_bytes: 4 * 1024 * 1024,
        footer: None,
    },
    // Archives & Disk Images
    FileSignature {
        magic: b"PK\x03\x04",
        offset: 0,
        ext: "zip",
        category: "Archives",
        default_max_bytes: 64 * 1024 * 1024,
        footer: Some(b"PK\x05\x06"),
    },
    FileSignature {
        magic: b"7z\xBC\xAF\x27\x1C",
        offset: 0,
        ext: "7z",
        category: "Archives",
        default_max_bytes: 64 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"Rar!\x1A\x07\x01\x00",
        offset: 0,
        ext: "rar",
        category: "Archives",
        default_max_bytes: 64 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"Rar!\x1A\x07\x00",
        offset: 0,
        ext: "rar",
        category: "Archives",
        default_max_bytes: 64 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"\x1F\x8B\x08",
        offset: 0,
        ext: "gz",
        category: "Archives",
        default_max_bytes: 32 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"BZh",
        offset: 0,
        ext: "bz2",
        category: "Archives",
        default_max_bytes: 32 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"\xFD7zXZ\x00",
        offset: 0,
        ext: "xz",
        category: "Archives",
        default_max_bytes: 32 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"\x28\xB5\x2F\xFD",
        offset: 0,
        ext: "zst",
        category: "Archives",
        default_max_bytes: 32 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"MSCF\x00\x00\x00\x00",
        offset: 0,
        ext: "cab",
        category: "Archives",
        default_max_bytes: 32 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"MSWIM\x00\x00\x00",
        offset: 0,
        ext: "wim",
        category: "Archives",
        default_max_bytes: 128 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"vhdxfile",
        offset: 0,
        ext: "vhdx",
        category: "Archives",
        default_max_bytes: 128 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"conectix",
        offset: 0,
        ext: "vhd",
        category: "Archives",
        default_max_bytes: 128 * 1024 * 1024,
        footer: None,
    },
    // Video
    FileSignature {
        magic: b"ftypisom",
        offset: 4,
        ext: "mp4",
        category: "Video",
        default_max_bytes: 128 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"ftypmp42",
        offset: 4,
        ext: "mp4",
        category: "Video",
        default_max_bytes: 128 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"ftypMSNV",
        offset: 4,
        ext: "mp4",
        category: "Video",
        default_max_bytes: 128 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"ftypqt  ",
        offset: 4,
        ext: "mov",
        category: "Video",
        default_max_bytes: 128 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"ftyp3gp",
        offset: 4,
        ext: "3gp",
        category: "Video",
        default_max_bytes: 64 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"\x1A\x45\xDF\xA3",
        offset: 0,
        ext: "mkv",
        category: "Video",
        default_max_bytes: 128 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"AVI ",
        offset: 8,
        ext: "avi",
        category: "Video",
        default_max_bytes: 128 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"FLV\x01",
        offset: 0,
        ext: "flv",
        category: "Video",
        default_max_bytes: 64 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"\x30\x26\xB2\x75\x8E\x66\xCF\x11",
        offset: 0,
        ext: "wmv",
        category: "Video",
        default_max_bytes: 64 * 1024 * 1024,
        footer: None,
    },
    // Audio
    FileSignature {
        magic: b"ID3",
        offset: 0,
        ext: "mp3",
        category: "Audio",
        default_max_bytes: 16 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"WAVE",
        offset: 8,
        ext: "wav",
        category: "Audio",
        default_max_bytes: 32 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"fLaC",
        offset: 0,
        ext: "flac",
        category: "Audio",
        default_max_bytes: 48 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"OggS",
        offset: 0,
        ext: "ogg",
        category: "Audio",
        default_max_bytes: 16 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"ftypM4A ",
        offset: 4,
        ext: "m4a",
        category: "Audio",
        default_max_bytes: 24 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"MThd",
        offset: 0,
        ext: "mid",
        category: "Audio",
        default_max_bytes: 512 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"AIFF",
        offset: 8,
        ext: "aiff",
        category: "Audio",
        default_max_bytes: 32 * 1024 * 1024,
        footer: None,
    },
    // Databases, Email, Security & System
    FileSignature {
        magic: b"SQLite format 3\x00",
        offset: 0,
        ext: "sqlite",
        category: "Databases",
        default_max_bytes: 64 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"!BDN",
        offset: 0,
        ext: "pst",
        category: "Databases",
        default_max_bytes: 128 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"\x03\xD9\xA2\x9A\x67\xFB\x4B\xB5",
        offset: 0,
        ext: "kdbx",
        category: "Databases",
        default_max_bytes: 8 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"regf",
        offset: 0,
        ext: "dat",
        category: "System",
        default_max_bytes: 32 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"ElfFile\x00",
        offset: 0,
        ext: "evtx",
        category: "System",
        default_max_bytes: 32 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"wOFF",
        offset: 0,
        ext: "woff",
        category: "Other",
        default_max_bytes: 2 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"wOF2",
        offset: 0,
        ext: "woff2",
        category: "Other",
        default_max_bytes: 2 * 1024 * 1024,
        footer: None,
    },
    FileSignature {
        magic: b"\x00asm\x01\x00\x00\x00",
        offset: 0,
        ext: "wasm",
        category: "Other",
        default_max_bytes: 16 * 1024 * 1024,
        footer: None,
    },
];

/// Matches the first signature found in a cluster header buffer (min 16 bytes).
pub fn match_extended_signature(cluster: &[u8]) -> Option<&'static FileSignature> {
    for sig in EXTENDED_SIGNATURES {
        let end = sig.offset + sig.magic.len();
        if cluster.len() >= end && &cluster[sig.offset..end] == sig.magic {
            // Avoid overly noisy 2-byte BMP matches unless DIB header size looks plausible
            if sig.ext == "bmp" && cluster.len() >= 18 {
                let dib = u32::from_le_bytes([cluster[14], cluster[15], cluster[16], cluster[17]]);
                if !matches!(dib, 12 | 40 | 52 | 56 | 108 | 124) {
                    continue;
                }
            }
            // Refine ZIP subtype to docx/xlsx/pptx/epub when internal name appears in first 512 bytes
            return Some(sig);
        }
    }
    None
}

/// Refines a generic `zip` match into `docx`/`xlsx`/`pptx`/`epub` when the local header reveals it.
pub fn refine_zip_extension(cluster: &[u8]) -> (&'static str, &'static str) {
    let probe = &cluster[..cluster.len().min(512)];
    if probe.windows(5).any(|w| w == b"word/") {
        ("docx", "Documents")
    } else if probe.windows(3).any(|w| w == b"xl/") {
        ("xlsx", "Documents")
    } else if probe.windows(4).any(|w| w == b"ppt/") {
        ("pptx", "Documents")
    } else if probe.windows(8).any(|w| w == b"mimetype") && probe.windows(4).any(|w| w == b"epub") {
        ("epub", "Documents")
    } else {
        ("zip", "Archives")
    }
}

/// Formats a compact 16-byte-per-row hex + ASCII dump for live pre-recovery file preview.
pub fn format_hex_preview(bytes: &[u8], max_bytes: usize) -> String {
    let slice = &bytes[..bytes.len().min(max_bytes)];
    let mut out = String::new();
    for (row_idx, chunk) in slice.chunks(16).enumerate() {
        let off = row_idx * 16;
        out.push_str(&format!("{off:04X}: "));
        for i in 0..16 {
            if let Some(&b) = chunk.get(i) {
                out.push_str(&format!("{b:02X} "));
            } else {
                out.push_str("   ");
            }
        }
        out.push_str(" |");
        for &b in chunk {
            let ch = if (0x20..=0x7E).contains(&b) {
                b as char
            } else {
                '.'
            };
            out.push(ch);
        }
        out.push_str("|\n");
    }
    out
}

/// Builds a human-readable preview snippet (Hex + detected header summary) for any deleted entry.
pub fn preview_entry_summary(entry: &DeletedFileEntry) -> String {
    match &entry.payload {
        PayloadLocation::Resident(bytes) => {
            let hex = format_hex_preview(bytes, 160);
            format!(
                "معاينة المحتوى الأساسي داخل MFT ({} بايت؛ من غير مقارنة بالأصل):\n{hex}",
                bytes.len()
            )
        }
        PayloadLocation::DataRuns(runs) => {
            let first = runs.first().copied().unwrap_or((0, 0));
            format!(
                "موقع بيانات المحتوى الأساسي: {} قطاع ممتد (يبدأ من الكتلة LCN {} بطول {} كتلة)\nدليل الفحص: {}",
                runs.len(),
                first.0,
                first.1,
                entry.note_ar
            )
        }
        PayloadLocation::CarvedSpan {
            cluster_offset,
            byte_length,
        } => {
            format!(
                concat!(
                    "توقيع محتمل ({}) عند الكتلة #{}.",
                    " طول المقطع المقدّر: {} بايت.\n",
                    "حجم الملف الأصلي مش معروف، والمقطع ما اتقارنش بالأصل.\n{}"
                ),
                entry.extension.to_uppercase(),
                cluster_offset,
                byte_length,
                entry.note_ar
            )
        }
        PayloadLocation::Missing => format!("لا تتوفر بيانات قابلة للمعاينة — {}", entry.note_ar),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extended_signatures_count_and_zip_ooxml_refinement() {
        assert!(EXTENDED_SIGNATURES.len() >= 55);
        assert_eq!(
            match_extended_signature(b"%PDF-1.7\n1 0 obj...")
                .unwrap()
                .ext,
            "pdf"
        );
        assert_eq!(
            match_extended_signature(b"SQLite format 3\x00xxxx")
                .unwrap()
                .ext,
            "sqlite"
        );
        let mut fake_docx = b"PK\x03\x04\x14\x00\x00\x00\x08\x00xxxxword/document.xml".to_vec();
        fake_docx.resize(64, 0);
        assert_eq!(refine_zip_extension(&fake_docx), ("docx", "Documents"));
        let hex = format_hex_preview(b"Hello Fadda!", 32);
        assert!(hex.contains("48 65 6C 6C 6F") && hex.contains("|Hello Fadda!|"));
    }
}
