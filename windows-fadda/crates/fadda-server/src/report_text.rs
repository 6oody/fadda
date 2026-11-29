//! Text helpers shared by native front-ends: they turn the engine's JSON report strings into
//! the lines a window shows. Pure functions, so they run and are tested on every platform.

/// Splits the objects of a JSON array body into their raw `{...}` chunks.
pub fn split_objects(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    let mut start = 0usize;
    for (idx, ch) in body.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' => {
                if depth == 0 {
                    start = idx;
                }
                depth += 1;
            }
            '}' => {
                depth -= 1;
                if depth == 0 {
                    out.push(body[start..=idx].to_string());
                }
            }
            _ => {}
        }
    }
    out
}

/// Returns the raw body of the array stored under `key`.
pub fn array_body<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{}\":[", key);
    let at = json.find(&needle)? + needle.len();
    let rest = &json[at..];
    let mut depth = 1i32;
    let mut in_string = false;
    let mut escaped = false;
    for (idx, ch) in rest.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&rest[..idx]);
                }
            }
            _ => {}
        }
    }
    None
}

/// Reads a field as raw text (strings are unescaped, numbers keep their literal form).
pub fn field_raw(obj: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\":", key);
    let at = obj.find(&needle)? + needle.len();
    let rest = obj[at..].trim_start();
    if let Some(after_quote) = rest.strip_prefix('"') {
        let mut out = String::new();
        let mut escaped = false;
        for ch in after_quote.chars() {
            if escaped {
                out.push(match ch {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    c => c,
                });
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                return Some(out);
            } else {
                out.push(ch);
            }
        }
        return None;
    }
    let end = rest
        .find(|c: char| c == ',' || c == '}' || c == ']')
        .unwrap_or(rest.len());
    Some(rest[..end].trim().to_string())
}

pub fn field_u64(obj: &str, key: &str) -> u64 {
    field_raw(obj, key)
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0)
}

pub fn json_quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn human(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * MB;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} جيجابايت", b / GB)
    } else if b >= MB {
        format!("{:.0} ميجابايت", b / MB)
    } else {
        format!("{:.0} كيلوبايت", b / 1024.0)
    }
}

/// One display line per analysed item: size, path and the safety tier in Arabic.
pub fn parse_item_lines(report: &str) -> Vec<String> {
    let Some(body) = array_body(report, "items") else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    for obj in split_objects(body) {
        let tier = field_raw(&obj, "tier").unwrap_or_default();
        let path = field_raw(&obj, "path").unwrap_or_default();
        if path.is_empty() {
            continue;
        }
        let size = human(field_u64(&obj, "sizeBytes"));
        let mark = match tier.as_str() {
            "SAFE" => "آمن",
            "REVIEW" => "للمراجعة",
            _ => "محمي",
        };
        lines.push(format!("{}  —  {}  [{}]", size, path, mark));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_item_lines_from_analysis_report() {
        let report = r#"{"driveLetter":"C:","items":[{"id":"a","path":"C:\\Temp\\x.tmp","tier":"SAFE","sizeBytes":1048576},{"id":"b","path":"C:\\Windows\\y","tier":"REVIEW","sizeBytes":2097152}]}"#;
        let lines = parse_item_lines(report);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("x.tmp"));
        assert!(lines[0].contains("آمن"));
        assert!(lines[1].contains("للمراجعة"));
    }

    #[test]
    fn splits_nested_and_escaped_objects() {
        let body = r#"{"a":{"b":1},"c":"x}y"},{"a":2}"#;
        assert_eq!(split_objects(body).len(), 2);
    }

    #[test]
    fn reads_numeric_and_string_fields() {
        let obj = r#"{"path":"C:\\a\\b","sizeBytes":42,"tier":"SAFE"}"#;
        assert_eq!(field_raw(obj, "path").unwrap(), "C:\\a\\b");
        assert_eq!(field_u64(obj, "sizeBytes"), 42);
    }

    #[test]
    fn formats_sizes_in_arabic_units() {
        assert!(human(3 * 1024 * 1024 * 1024).contains("جيجابايت"));
        assert!(human(5 * 1024 * 1024).contains("ميجابايت"));
    }

    #[test]
    fn quotes_values_for_request_bodies() {
        assert_eq!(json_quote(r#"C:\x"#), r#""C:\\x""#);
    }
}
