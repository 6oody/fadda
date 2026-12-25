// Hosted review-only fixture writer: no path or variable scale arguments.
// The exact-branch harness validates the fresh owned X: and G: image identities,
// creates the empty X:\synthetic root, and revalidates after this child.
use std::{env, fs, io::{self, Write}, path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering}, thread, time::{Duration, Instant}};
use std::os::windows::fs::MetadataExt;

const ROOT: &str = r"X:\synthetic";
const GROUPS: usize = 65_536;
const FILES: usize = 16;
const WORKERS: usize = 4;
const REPARSE_POINT: u32 = 0x400;
const REF: &str = "refs/heads/dot/fadda-owned-1048576-native-seed-20261225";
const WORKFLOW_REF: &str = "6oody/fadda/.github/workflows/r39-owned-1048576-native-seed.yml@refs/heads/dot/fadda-owned-1048576-native-seed-20261225";

fn refusal(message: &str) -> io::Error { io::Error::other(message) }
fn context_matches(host: &str, runner_os: &str, runner_arch: &str, repository: &str,
                   event: &str, branch: &str, workflow: &str, sha: &str,
                   workflow_sha: &str, actions: &str, system: &str) -> bool {
    host == "github-hosted" && runner_os == "Windows" && runner_arch == "X64" &&
    repository == "6oody/fadda" && event == "push" && branch == REF &&
    workflow == WORKFLOW_REF && sha.len() == 40 &&
    sha.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) &&
    workflow_sha == sha && actions == "true" &&
    system.len() == 2 && system.as_bytes()[0].is_ascii_alphabetic() &&
    system.as_bytes()[1] == b':' && !system.eq_ignore_ascii_case("X:")
}
fn budget_ms(value: &str) -> Option<u64> {
    value.parse::<u64>().ok().filter(|n| (1..=420_000).contains(n))
}
fn generated_group(group: usize) -> String { format!("group-{group:04}") }
fn generated_file(file: usize) -> String { format!("item-{file:02}.bin") }
fn payload() -> [u8; 1024] { let mut bytes = [0; 1024]; bytes[0] = 97; bytes }
fn ordinary_directory(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_dir() || meta.file_attributes() & REPARSE_POINT != 0 {
        return Err(refusal("review seed directory is not ordinary"));
    }
    Ok(())
}
fn check_budget(deadline: Instant, stop: &AtomicBool) -> io::Result<()> {
    if stop.load(Ordering::Acquire) || Instant::now() >= deadline {
        return Err(refusal("review seed refused remaining work"));
    }
    Ok(())
}
fn seed_lane(root: &Path, lane: usize, deadline: Instant, stop: &AtomicBool) -> io::Result<usize> {
    let bytes = payload();
    let mut count = 0usize;
    for group in (lane..GROUPS).step_by(WORKERS) {
        check_budget(deadline, stop)?;
        ordinary_directory(root)?;
        let dir = root.join(generated_group(group));
        // Exclusive new group; no reuse or recursive creation.
        fs::create_dir(&dir)?;
        ordinary_directory(&dir)?;
        for file in 0..FILES {
            check_budget(deadline, stop)?;
            // Fixed new name, no overwrite, deletion, or supplied payload.
            let path = dir.join(generated_file(file));
            let mut handle = fs::OpenOptions::new().write(true).create_new(true).open(path)?;
            handle.write_all(&bytes)?;
            count += 1;
        }
    }
    Ok(count)
}
fn main() -> io::Result<()> {
    if env::args_os().count() != 1 ||
        !context_matches(
            &env::var("RUNNER_ENVIRONMENT").unwrap_or_default(),
            &env::var("RUNNER_OS").unwrap_or_default(),
            &env::var("RUNNER_ARCH").unwrap_or_default(),
            &env::var("GITHUB_REPOSITORY").unwrap_or_default(),
            &env::var("GITHUB_EVENT_NAME").unwrap_or_default(),
            &env::var("GITHUB_REF").unwrap_or_default(),
            &env::var("GITHUB_WORKFLOW_REF").unwrap_or_default(),
            &env::var("GITHUB_SHA").unwrap_or_default(),
            &env::var("GITHUB_WORKFLOW_SHA").unwrap_or_default(),
            &env::var("GITHUB_ACTIONS").unwrap_or_default(),
            &env::var("SystemDrive").unwrap_or_default(),
        ) {
        return Err(refusal("review seed workflow context refused"));
    }
    let remaining_ms = budget_ms(&env::var("FADDA_REVIEW_SEED_BUDGET_MS").unwrap_or_default())
        .ok_or_else(|| refusal("review seed budget refused"))?;
    let deadline = Instant::now() + Duration::from_millis(remaining_ms);
    let root = PathBuf::from(ROOT);
    if env::current_dir()?.as_os_str() != root.as_os_str() {
        return Err(refusal("review seed current directory refused"));
    }
    ordinary_directory(&root)?;
    if fs::read_dir(&root)?.next().is_some() {
        return Err(refusal("review seed root must be empty"));
    }
    let stop = AtomicBool::new(false);
    let written = thread::scope(|scope| -> io::Result<usize> {
        let mut handles = Vec::new();
        for lane in 0..WORKERS {
            let root = &root;
            let stop = &stop;
            handles.push(scope.spawn(move || {
                let result = seed_lane(root, lane, deadline, stop);
                if result.is_err() { stop.store(true, Ordering::Release); }
                result
            }));
        }
        let mut count = 0;
        let mut failure = None;
        for handle in handles {
            match handle.join() {
                Ok(Ok(n)) => count += n,
                Ok(Err(e)) => { if failure.is_none() { failure = Some(e); } }
                Err(_) => {
                    stop.store(true, Ordering::Release);
                    if failure.is_none() { failure = Some(refusal("review seed worker failed")); }
                }
            }
        }
        if let Some(e) = failure { return Err(e); }
        Ok(count)
    })?;
    check_budget(deadline, &stop)?;
    if written != GROUPS * FILES { return Err(refusal("review seed count refused")); }
    // The independent original witness, not this count, qualifies actual names/lengths.
    println!("R39_REVIEW_SEED_GENERATOR_FILES={written}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
    fn scope(branch: &str, workflow: &str, system: &str, sha: &str, workflow_sha: &str) -> bool {
        context_matches("github-hosted", "Windows", "X64", "6oody/fadda",
            "push", branch, workflow, sha, workflow_sha, "true", system)
    }
    #[test]
    fn exact_workflow_scope_only() {
        assert!(scope(REF, WORKFLOW_REF, "C:", SHA, SHA));
        assert!(!scope("refs/heads/other", WORKFLOW_REF, "C:", SHA, SHA));
        assert!(!scope(REF, "wrong", "C:", SHA, SHA));
        assert!(!scope(REF, WORKFLOW_REF, "X:", SHA, SHA));
        assert!(!scope(REF, WORKFLOW_REF, "x:", SHA, SHA));
        assert!(!scope(REF, WORKFLOW_REF, "", SHA, SHA));
        assert!(!scope(REF, WORKFLOW_REF, "C:", SHA, "different"));
        assert!(!scope(REF, WORKFLOW_REF, "C:", "z", "z"));
    }
    #[test]
    fn bounded_budget_only() {
        assert_eq!(budget_ms("1"), Some(1));
        assert_eq!(budget_ms("420000"), Some(420_000));
        for bad in ["", "0", "-1", "420001", "abc"] { assert_eq!(budget_ms(bad), None); }
    }
    #[test]
    fn exact_manifest_names() {
        assert_eq!(ROOT, r"X:\synthetic");
        assert_eq!(generated_group(0), "group-0000");
        assert_eq!(generated_group(9999), "group-9999");
        assert_eq!(generated_group(10000), "group-10000");
        assert_eq!(generated_group(65535), "group-65535");
        assert_eq!(generated_file(0), "item-00.bin");
        assert_eq!(generated_file(15), "item-15.bin");
        assert_eq!(GROUPS * FILES, 1_048_576);
    }
    #[test]
    fn exact_payload() {
        let bytes = payload();
        assert_eq!(bytes.len(), 1024);
        assert_eq!(bytes[0], 97);
        assert!(bytes[1..].iter().all(|b| *b == 0));
    }
    #[test]
    fn disjoint_fixed_worker_lanes() {
        let mut counts = vec![0u8; GROUPS];
        for lane in 0..WORKERS {
            for group in (lane..GROUPS).step_by(WORKERS) { counts[group] += 1; }
        }
        assert!(counts.iter().all(|c| *c == 1));
    }
}
