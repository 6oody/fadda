//! Lightweight zero-dependency Arabic contextual shaping + BiDi visual reordering
//! for `egui 0.29`, which renders text left-to-right without HarfBuzz shaping.

#[derive(Clone, Copy)]
struct ArabicForms {
    isolated: char,
    final_form: char,
    initial: Option<char>,
    medial: Option<char>,
}

fn is_arabic_diacritic(c: char) -> bool {
    matches!(c, '\u{064B}'..='\u{065F}' | '\u{0670}')
}

pub fn contains_arabic(s: &str) -> bool {
    s.chars()
        .any(|c| matches!(c, '\u{0600}'..='\u{06FF}' | '\u{FE70}'..='\u{FEFF}'))
}

fn lookup_forms(c: char) -> Option<ArabicForms> {
    let f = match c {
        '\u{0621}' => ('\u{FE80}', '\u{FE80}', None, None), // ء
        '\u{0622}' => ('\u{FE81}', '\u{FE82}', None, None), // آ
        '\u{0623}' => ('\u{FE83}', '\u{FE84}', None, None), // أ
        '\u{0624}' => ('\u{FE85}', '\u{FE86}', None, None), // ؤ
        '\u{0625}' => ('\u{FE87}', '\u{FE88}', None, None), // إ
        '\u{0626}' => ('\u{FE89}', '\u{FE8A}', Some('\u{FE8B}'), Some('\u{FE8C}')), // ئ
        '\u{0627}' => ('\u{FE8D}', '\u{FE8E}', None, None), // ا
        '\u{0628}' => ('\u{FE8F}', '\u{FE90}', Some('\u{FE91}'), Some('\u{FE92}')), // ب
        '\u{0629}' => ('\u{FE93}', '\u{FE94}', None, None), // ة
        '\u{062A}' => ('\u{FE95}', '\u{FE96}', Some('\u{FE97}'), Some('\u{FE98}')), // ت
        '\u{062B}' => ('\u{FE99}', '\u{FE9A}', Some('\u{FE9B}'), Some('\u{FE9C}')), // ث
        '\u{062C}' => ('\u{FE9D}', '\u{FE9E}', Some('\u{FE9F}'), Some('\u{FEA0}')), // ج
        '\u{062D}' => ('\u{FEA1}', '\u{FEA2}', Some('\u{FEA3}'), Some('\u{FEA4}')), // ح
        '\u{062E}' => ('\u{FEA5}', '\u{FEA6}', Some('\u{FEA7}'), Some('\u{FEA8}')), // خ
        '\u{062F}' => ('\u{FEA9}', '\u{FEAA}', None, None), // د
        '\u{0630}' => ('\u{FEAB}', '\u{FEAC}', None, None), // ذ
        '\u{0631}' => ('\u{FEAD}', '\u{FEAE}', None, None), // ر
        '\u{0632}' => ('\u{FEAF}', '\u{FEB0}', None, None), // ز
        '\u{0633}' => ('\u{FEB1}', '\u{FEB2}', Some('\u{FEB3}'), Some('\u{FEB4}')), // س
        '\u{0634}' => ('\u{FEB5}', '\u{FEB6}', Some('\u{FEB7}'), Some('\u{FEB8}')), // ش
        '\u{0635}' => ('\u{FEB9}', '\u{FEBA}', Some('\u{FEBB}'), Some('\u{FEBC}')), // ص
        '\u{0636}' => ('\u{FEBD}', '\u{FEBE}', Some('\u{FEBF}'), Some('\u{FEC0}')), // ض
        '\u{0637}' => ('\u{FEC1}', '\u{FEC2}', Some('\u{FEC3}'), Some('\u{FEC4}')), // ط
        '\u{0638}' => ('\u{FEC5}', '\u{FEC6}', Some('\u{FEC7}'), Some('\u{FEC8}')), // ظ
        '\u{0639}' => ('\u{FEC9}', '\u{FECA}', Some('\u{FECB}'), Some('\u{FECC}')), // ع
        '\u{063A}' => ('\u{FECD}', '\u{FECE}', Some('\u{FECF}'), Some('\u{FED0}')), // غ
        '\u{0640}' => ('\u{0640}', '\u{0640}', Some('\u{0640}'), Some('\u{0640}')), // ـ
        '\u{0641}' => ('\u{FED1}', '\u{FED2}', Some('\u{FED3}'), Some('\u{FED4}')), // ف
        '\u{0642}' => ('\u{FED5}', '\u{FED6}', Some('\u{FED7}'), Some('\u{FED8}')), // ق
        '\u{0643}' => ('\u{FED9}', '\u{FEDA}', Some('\u{FEDB}'), Some('\u{FEDC}')), // ك
        '\u{0644}' => ('\u{FEDD}', '\u{FEDE}', Some('\u{FEDF}'), Some('\u{FEE0}')), // ل
        '\u{0645}' => ('\u{FEE1}', '\u{FEE2}', Some('\u{FEE3}'), Some('\u{FEE4}')), // م
        '\u{0646}' => ('\u{FEE5}', '\u{FEE6}', Some('\u{FEE7}'), Some('\u{FEE8}')), // ن
        '\u{0647}' => ('\u{FEE9}', '\u{FEEA}', Some('\u{FEEB}'), Some('\u{FEEC}')), // ه
        '\u{0648}' => ('\u{FEED}', '\u{FEEE}', None, None), // و
        '\u{0649}' => ('\u{FEEF}', '\u{FEF0}', None, None), // ى
        '\u{064A}' => ('\u{FEF1}', '\u{FEF2}', Some('\u{FEF3}'), Some('\u{FEF4}')), // ي
        _ => return None,
    };
    Some(ArabicForms {
        isolated: f.0,
        final_form: f.1,
        initial: f.2,
        medial: f.3,
    })
}

fn connects_to_next(c: char) -> bool {
    lookup_forms(c).is_some_and(|f| f.initial.is_some())
}

fn lam_alef_ligature(alef: char, prev_connects: bool) -> Option<char> {
    match (alef, prev_connects) {
        ('\u{0622}', false) => Some('\u{FEF5}'),
        ('\u{0622}', true) => Some('\u{FEF6}'),
        ('\u{0623}', false) => Some('\u{FEF7}'),
        ('\u{0623}', true) => Some('\u{FEF8}'),
        ('\u{0625}', false) => Some('\u{FEF9}'),
        ('\u{0625}', true) => Some('\u{FEFA}'),
        ('\u{0627}', false) => Some('\u{FEFB}'),
        ('\u{0627}', true) => Some('\u{FEFC}'),
        _ => None,
    }
}

fn shape_arabic_chars(line: &str) -> Vec<char> {
    // Strip combining Arabic diacritics so egui's non-HarfBuzz renderer does not draw detached marks
    let chars: Vec<char> = line.chars().filter(|&c| !is_arabic_diacritic(c)).collect();
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;

    while i < chars.len() {
        let cur = chars[i];
        let prev_connects = i > 0 && connects_to_next(chars[i - 1]);

        if cur == '\u{0644}' && i + 1 < chars.len() {
            if let Some(lig) = lam_alef_ligature(chars[i + 1], prev_connects) {
                out.push(lig);
                i += 2;
                continue;
            }
        }

        if let Some(forms) = lookup_forms(cur) {
            let next_is_arabic = i + 1 < chars.len() && lookup_forms(chars[i + 1]).is_some();
            let shaped = match (prev_connects, next_is_arabic) {
                (true, true) => forms.medial.unwrap_or(forms.final_form),
                (true, false) => forms.final_form,
                (false, true) => forms.initial.unwrap_or(forms.isolated),
                (false, false) => forms.isolated,
            };
            out.push(shaped);
        } else {
            out.push(cur);
        }
        i += 1;
    }

    out
}

fn mirror_bracket(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '«' => '»',
        '»' => '«',
        '<' => '>',
        '>' => '<',
        _ => c,
    }
}

fn is_ltr_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, ':' | '\\' | '/' | '.' | '_' | '-' | '+' | '%' | '$')
}

fn reorder_line_rtl(shaped: &[char]) -> String {
    // Group into LTR runs (Latin/numbers/paths) vs RTL/neutral characters, then reverse visual order.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum RunKind {
        Ltr,
        Rtl,
    }

    let mut runs: Vec<(RunKind, Vec<char>)> = Vec::new();
    let mut i = 0;
    while i < shaped.len() {
        let c = shaped[i];
        if c.is_ascii_alphanumeric() {
            let mut buf = vec![c];
            i += 1;
            while i < shaped.len() {
                let nc = shaped[i];
                if is_ltr_token_char(nc) {
                    buf.push(nc);
                    i += 1;
                } else if nc == ' ' && i + 1 < shaped.len() && shaped[i + 1].is_ascii_alphanumeric()
                {
                    buf.push(nc);
                    i += 1;
                } else {
                    break;
                }
            }
            // Trim trailing punctuation that belongs to RTL framing (e.g. "C: " -> keep "C:", not trailing space)
            while buf.last().is_some_and(|&ch| ch == ' ') {
                buf.pop();
                i -= 1;
            }
            runs.push((RunKind::Ltr, buf));
        } else {
            let mirrored = mirror_bracket(c);
            if let Some((RunKind::Rtl, last_buf)) = runs.last_mut() {
                last_buf.push(mirrored);
            } else {
                runs.push((RunKind::Rtl, vec![mirrored]));
            }
            i += 1;
        }
    }

    let mut result = String::with_capacity(shaped.len() * 2);
    for (kind, mut buf) in runs.into_iter().rev() {
        if kind == RunKind::Rtl {
            buf.reverse();
        }
        for ch in buf {
            result.push(ch);
        }
    }
    result
}

/// Shapes Arabic letters into connected presentation forms and reorders RTL lines
/// so `egui 0.29` displays natural connected Arabic right-to-left while preserving
/// embedded English words, numbers, and Windows paths in left-to-right order.
pub fn shape_arabic_rtl(input: &str) -> String {
    if !contains_arabic(input) {
        return input.to_string();
    }
    input
        .split('\n')
        .map(|line| {
            if !contains_arabic(line) {
                line.to_string()
            } else {
                let shaped = shape_arabic_chars(line);
                reorder_line_rtl(&shaped)
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pure_ascii_is_unchanged() {
        let s = r"G:\FaddaTask\fadda.exe (112.80 GB)";
        assert_eq!(shape_arabic_rtl(s), s);
    }

    #[test]
    fn shapes_and_reverses_fadda_word() {
        let out = shape_arabic_rtl("فضّي");
        // ف initial (FED3), ض medial (FEC0), ي final (FEF2) -> reversed visually for LTR renderer
        let expected: String = ['\u{FEF2}', '\u{FEC0}', '\u{FED3}'].into_iter().collect();
        assert_eq!(out, expected);
    }

    #[test]
    fn shapes_lam_alef_ligature() {
        let out = shape_arabic_rtl("لا");
        assert_eq!(out, "\u{FEFB}");
    }

    #[test]
    fn preserves_embedded_ltr_numbers_and_paths() {
        let out = shape_arabic_rtl("القرص C:\\ (112.80 GB)");
        assert!(out.contains("C:\\"));
        assert!(out.contains("112.80 GB"));
    }
}
