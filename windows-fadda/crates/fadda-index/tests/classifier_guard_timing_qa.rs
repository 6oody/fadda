//! Release full-classifier timing. Synthetic strings only; default allocator.
#[path = "support/classifier_guard_qa_common.rs"]
mod common;

use common::{check_guard_text, corpus, run_classifier, slash_free, verify_all, SCENARIOS};
use std::time::Instant;

#[test]
fn exact_guard_lexical_boundaries() {
    use common::candidate_guard;
    use fadda_index::smart::{classify_file_candidate, is_system_protected_path_lower};
    use common::candidate_classify;
    use std::path::Path;

    let positive_dirs = [
        "windows/system32", "windows/syswow64", "windows/winsxs", "windows/servicing",
        "windows/boot", "windows/inf", "windows/drivers", "windows/assembly",
        "windows/microsoft.net", "system volume information", "program files/windowsapps",
        "$extend",
    ];
    let suffixes = ["pagefile.sys", "hiberfil.sys", "swapfile.sys", "bootmgr", "ntuser.dat"];
    let mut checked = 0;
    for d in positive_dirs {
        for sep in ["/", "\\"] {
            let literal = format!("q:/{d}/benign.dat").replace('/', sep);
            let near = format!("q:/{d}x/benign.dat").replace('/', sep);
            assert!(is_system_protected_path_lower(&literal));
            assert!(!is_system_protected_path_lower(&near));
            check_guard_text(&literal);
            check_guard_text(&near);
            check_guard_text(&literal.to_ascii_uppercase());
            checked += 3;
        }
    }
    for s in suffixes {
        for sep in ["/", "\\"] {
            let literal = format!("q:{sep}sample{sep}{s}");
            let near = format!("q:{sep}sample{sep}{s}x");
            assert!(is_system_protected_path_lower(&literal));
            assert!(!is_system_protected_path_lower(&near));
            check_guard_text(&literal);
            check_guard_text(&near);
            check_guard_text(&literal.to_ascii_uppercase());
            checked += 3;
        }
    }
    for path in ["", "/", "\\", "Q:/windows", "Q:/windows/system32", "Q:/Windows/system32/😀.log",
        "Q:\\windows/system32\\مجلد/ملف", "Q:/Windows//System32/a.dat", "Q:/é/é/😀/ملف",
        "Q:/Windows/System32-ish/a.zip", "Q:/.windows/system32/a", "Q:/x/../windows/system32/a",
        "Q:/pagefile.sys/other", "Q:/pagefile.sys ", "Q:/Ｄownloads/a.exe"] {
        check_guard_text(path);
        checked += 1;
    }
    assert!(!candidate_guard(""));
    let pathological = [
        "é.exe", "İnstall.exe", "😀.LOG", "ملف.tmp", "~$foo", ".dmp", "a..zip",
        "foo/bar.exe", "foo\\bar.exe", "setup.exe", "unknown",
    ];
    for name in pathological {
        for path in ["", "Q:/x", "Q:\\Downloads\\x.exe", "Q:/Windows/system32/😀"] {
            for size in [0, 262_143, 262_144, 1_048_576, 2_097_152, 5_242_880, u64::MAX] {
                let path = Path::new(path);
                assert_eq!(classify_file_candidate(name, path, size), candidate_classify(name, path, size));
                checked += 1;
            }
        }
    }

    // In-memory Windows UTF-16, including unpaired surrogate -> lossy path.
    #[cfg(windows)]
    {
        use std::ffi::OsString;
        use std::os::windows::ffi::OsStringExt;
        for prefix in ["Q:/windows/system32/", "Q:\\tmp\\", "Q:/مجلد/"] {
            let mut units: Vec<u16> = prefix.encode_utf16().collect();
            units.extend([0xd800, b'.' as u16, b'e' as u16, b'x' as u16, b'e' as u16]);
            let synthetic = OsString::from_wide(&units);
            let path = Path::new(&synthetic);
            assert_eq!(classify_file_candidate("setup.exe", path, 7_000_000), candidate_classify("setup.exe", path, 7_000_000));
            check_guard_text(&path.to_string_lossy());
            checked += 1;
        }
    }
    println!("CLASSIFIER_LEXICAL checked={checked} exact=true no_real_io=true");
}

fn timing(rows: &[common::Row], alt: bool) -> (u128, u64) {
    let start = Instant::now();
    let checksum = run_classifier(rows, alt);
    (start.elapsed().as_nanos(), checksum)
}

fn summary(mut x: Vec<u128>) -> (u128, u128, u128) {
    x.sort_unstable();
    (x[0], x[x.len()/2], x[x.len()-1])
}

#[test]
#[ignore = "release timing only"]
fn release_full_classifier() {
    assert!(!cfg!(debug_assertions), "release required");
    const ROUNDS: usize = 7;
    // Predeclared: any median regression >5% is a failure of the hypothesis.
    // Both native-only and native-heavy must independently gain >=5%.
    let mut regression_cases = 0;
    let mut native_wins = 0;
    for scenario in SCENARIOS {
        let rows = corpus(scenario);
        let no_slash = slash_free(&rows);
        verify_all(&rows);
        assert_eq!(run_classifier(&rows, false), run_classifier(&rows, true));
        let mut baseline = Vec::with_capacity(ROUNDS);
        let mut candidate = Vec::with_capacity(ROUNDS);
        for round in 0..ROUNDS {
            let (a, b) = if round % 2 == 0 {
                let b = timing(&rows, true);
                (timing(&rows, false), b)
            } else {
                (timing(&rows, false), timing(&rows, true))
            };
            assert_eq!(a.1, b.1);
            baseline.push(a.0);
            candidate.push(b.0);
        }
        let a = summary(baseline);
        let b = summary(candidate);
        if b.1 * 100 > a.1 * 105 { regression_cases += 1; }
        if (scenario.label == "native_100k" || scenario.label == "native_heavy_1m") && b.1 * 100 <= a.1 * 95 {
            native_wins += 1;
        }
        println!("CLASSIFIER_TIMING case={} rows={} slash_free={} rounds={} legacy_min_ns={} legacy_median_ns={} legacy_max_ns={} candidate_min_ns={} candidate_median_ns={} candidate_max_ns={} full_row_exact=true", scenario.label,scenario.n,no_slash,ROUNDS,a.0,a.1,a.2,b.0,b.1,b.2);
    }
    let gate = regression_cases == 0 && native_wins == 2;
    println!("CLASSIFIER_SPEED_GATE excess_regression_cases={regression_cases} native_wins={native_wins} evaluate={gate}");
    println!("CLASSIFIER_TIMING_DONE scenarios=6 rows_total=3300000 rounds=7 setup_outside=true parity_outside=true default_allocator=true no_real_io=true");
}
