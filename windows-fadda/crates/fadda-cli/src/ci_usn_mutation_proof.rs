//! Opt-in path-free proof for the exact hosted generated USN mutation fixture.
//! Directory-level inventory and separately tracked-file projection. No file
//! opens, journal query, source mutation, cleanup calls, or device APIs here.
use fadda_core::{sha256_hex, AnalyzedItem, ScanCompletenessReport, VerdictTier};
use fadda_index::PersistentIndex;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

pub const ROOT: &str = r"X:\synthetic";
pub const GROUPS: u64 = 16_384;

#[derive(Debug, PartialEq, Eq)]
struct Projection {
    dirs: u64,
    files: u64,
    logical_bytes: u64,
    digest: String,
    identity_digest: String,
    candidate_count: usize,
    candidate_digest: String,
}

fn relative<'a>(path: &'a Path, root: &Path) -> Result<Option<&'a str>, &'static str> {
    let Ok(relative) = path.strip_prefix(root) else {
        return Ok(None);
    };
    relative.to_str().map(Some).ok_or("non-UTF scoped path")
}

fn group_number(name: &str, groups: u64) -> Option<u64> {
    let value = name.strip_prefix("group-")?;
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let group = value.parse::<u64>().ok()?;
    (group < groups && name == format!("group-{group:04}")).then_some(group)
}

fn project(index: &PersistentIndex, root: &Path, groups: u64) -> Result<Projection, String> {
    let mut root_node = None;
    let mut children = BTreeMap::new();
    for node in index.nodes.values() {
        let Some(rel) = relative(&node.full_path, root)? else {
            // Other volume inventory is outside the owned-subtree proof.
            continue;
        };
        if rel.is_empty() {
            if root_node.replace(node).is_some() {
                return Err("duplicate scoped root".into());
            }
            continue;
        }
        let group = group_number(rel, groups).ok_or("unexpected scoped directory path")?;
        if children.insert(group, node).is_some() {
            return Err("duplicate scoped group".into());
        }
    }
    let root_node = root_node.ok_or("scoped root missing")?;
    if children.len() as u64 != groups || root_node.frn == 0 ||
        root_node.own_files != 0 || root_node.own_bytes != 0
    {
        return Err("scoped directory census mismatch".into());
    }
    let mut manifest = String::new();
    let mut identity = String::new();
    writeln!(
        &mut manifest,
        ".|{}|{}|{}|{}",
        root_node.own_files, root_node.own_bytes, root_node.subtree_files, root_node.subtree_bytes
    ).unwrap();
    writeln!(&mut identity, ".|{}|{}", root_node.frn, root_node.parent_frn).unwrap();
    let mut files = 0u64;
    let mut logical_bytes = 0u64;
    for group in 0..groups {
        let node = children.get(&group).ok_or("scoped group missing")?;
        if node.parent_frn != root_node.frn || node.frn == 0 ||
            node.subtree_files != node.own_files || node.subtree_bytes != node.own_bytes
        {
            return Err("scoped group parent or aggregate mismatch".into());
        }
        files = files.checked_add(u64::from(node.own_files)).ok_or("scoped file overflow")?;
        logical_bytes = logical_bytes.checked_add(node.own_bytes).ok_or("scoped bytes overflow")?;
        let name = format!("group-{group:04}");
        writeln!(
            &mut manifest,
            "{name}|{}|{}|{}|{}",
            node.own_files, node.own_bytes, node.subtree_files, node.subtree_bytes
        ).unwrap();
        writeln!(&mut identity, "{name}|{}|{}", node.frn, node.parent_frn).unwrap();
    }
    if files != u64::from(root_node.subtree_files) || logical_bytes != root_node.subtree_bytes {
        return Err("scoped root subtree totals mismatch".into());
    }
    let mut candidates = BTreeMap::new();
    for candidate in &index.indexed_files {
        let Some(rel) = relative(&candidate.path, root)? else {
            continue;
        };
        if rel.is_empty() || rel.bytes().any(|c| {
            !(c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'\\' | b'.' | b'-'))
        }) {
            return Err("invalid scoped candidate path".into());
        }
        let value = format!("{rel}|{}|{:?}\n", candidate.size_bytes, candidate.category);
        if candidates.insert(rel, value).is_some() {
            return Err("duplicate scoped candidate path".into());
        }
    }
    let candidate_count = candidates.len();
    let candidate_rows = candidates.into_values().collect::<Vec<_>>().join("");
    Ok(Projection {
        dirs: groups + 1,
        files,
        logical_bytes,
        digest: sha256_hex(manifest.as_bytes()),
        identity_digest: sha256_hex(identity.as_bytes()),
        candidate_count,
        candidate_digest: sha256_hex(candidate_rows.as_bytes()),
    })
}

pub fn build_proof(
    index: &PersistentIndex,
    report: &ScanCompletenessReport,
    items: &[AnalyzedItem],
    fixture_token_count: usize,
) -> Result<String, String> {
    let root = Path::new(ROOT);
    if report.target_root != r"X:\" {
        return Err("scoped fixture root mismatch".into());
    }
    let p = project(index, root, GROUPS)?;
    let fixture_safe_items = items.iter().filter(|item| {
        item.path.starts_with(root) && item.tier == VerdictTier::Safe
    }).count();
    let fixture_selected_items = items.iter().filter(|item| {
        item.path.starts_with(root) && item.selected
    }).count();
    // No actuation; these are only counts of already computed suggestions.
    Ok(format!(
        concat!(
            "{{\"schema_version\":1,\"projected_dirs\":{},\"projected_files\":{},",
            "\"projected_logical_bytes\":{},\"projection_sha256\":\"{}\",",
            "\"dir_identity_sha256\":\"{}\",\"candidate_count\":{},\"candidate_sha256\":\"{}\",",
            "\"volume_serial_sha256\":\"{}\",\"journal_id_sha256\":\"{}\",",
            "\"volume_serial_nonzero\":{},\"journal_id_nonzero\":{},\"last_usn\":{},",
            "\"fixture_safe_items\":{},\"fixture_selected_items\":{},\"fixture_safe_tokens\":{}}}"
        ),
        p.dirs, p.files, p.logical_bytes, p.digest, p.identity_digest,
        p.candidate_count, p.candidate_digest,
        sha256_hex(&index.volume_serial.to_le_bytes()),
        sha256_hex(&index.usn_journal_id.to_le_bytes()),
        index.volume_serial != 0, index.usn_journal_id != 0, index.last_usn,
        fixture_safe_items, fixture_selected_items, fixture_token_count
    ))
}

pub fn append_to_analyze_json(mut base: String, proof: Option<&str>) -> Option<String> {
    let Some(proof) = proof else {
        return Some(base);
    };
    if !base.ends_with("}\n") || !proof.starts_with('{') || !proof.ends_with('}') {
        return None;
    }
    base.truncate(base.len() - 2);
    base.push_str(",\"ci_usn_mutation_proof\":");
    base.push_str(proof);
    base.push_str("}\n");
    Some(base)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fadda_core::{DirAggregate, IndexedFileEntry, SmartFileCategory};

    fn node(frn: u64, parent: u64, path: &Path, files: u32, bytes: u64) -> DirAggregate {
        DirAggregate {
            frn,
            parent_frn: parent,
            name: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            full_path: path.to_path_buf(),
            own_bytes: bytes,
            own_files: files,
            subtree_bytes: bytes,
            subtree_files: files,
            newest_mtime_secs: 0,
            oldest_mtime_secs: 0,
            ext_hist: [0; 16],
            has_cache_tag: false,
            has_executables: false,
            dirty: false,
            cached_ai: None,
        }
    }

    fn fabricated() -> (PersistentIndex, std::path::PathBuf) {
        let root = std::path::PathBuf::from("synthetic-test");
        let mut index = PersistentIndex::new(123, 456, 789);
        let mut top = node(1, 9, &root, 0, 0);
        top.subtree_files = 3;
        top.subtree_bytes = 13;
        index.nodes.insert(1, top);
        index.nodes.insert(2, node(2, 1, &root.join("group-0000"), 1, 4));
        index.nodes.insert(3, node(3, 1, &root.join("group-0001"), 2, 9));
        index.nodes.insert(99, node(99, 0, Path::new("outside"), 100, 500));
        (index, root)
    }

    #[test]
    fn exact_projection_and_separate_candidate_gap() {
        let (mut index, root) = fabricated();
        let before = project(&index, &root, 2).unwrap();
        assert_eq!(before.dirs, 3);
        assert_eq!(before.files, 3);
        assert_eq!(before.logical_bytes, 13);
        assert_eq!(
            before.digest,
            sha256_hex(b".|0|0|3|13\ngroup-0000|1|4|1|4\ngroup-0001|2|9|2|9\n")
        );
        assert_eq!(
            before.identity_digest,
            sha256_hex(b".|1|9\ngroup-0000|2|1\ngroup-0001|3|1\n")
        );
        assert_eq!(before.candidate_count, 0);
        index.indexed_files.push(IndexedFileEntry {
            path: root.join("group-0000").join("changed-log.log"),
            name: "changed-log.log".into(),
            size_bytes: 4,
            mtime_secs: 0,
            parent_frn: 2,
            category: SmartFileCategory::LogOrDump,
        });
        let fresh = project(&index, &root, 2).unwrap();
        assert_eq!(fresh.digest, before.digest);
        assert_eq!(fresh.identity_digest, before.identity_digest);
        assert_eq!(fresh.candidate_count, 1);
        assert_ne!(fresh.candidate_digest, before.candidate_digest);
        index.indexed_files.clear();
        assert_eq!(project(&index, &root, 2).unwrap(), before);
    }

    #[test]
    fn missing_or_duplicate_scope_and_bad_aggregate_refuse() {
        let (mut index, root) = fabricated();
        index.nodes.remove(&2);
        assert!(project(&index, &root, 2).is_err());
        let (mut index, root) = fabricated();
        index.nodes.insert(4, node(4, 1, &root.join("group-0000"), 1, 4));
        assert!(project(&index, &root, 2).is_err());
        let (mut index, root) = fabricated();
        index.nodes.get_mut(&3).unwrap().subtree_bytes = 10;
        assert!(project(&index, &root, 2).is_err());
        let (mut index, root) = fabricated();
        index.nodes.get_mut(&1).unwrap().subtree_files = 4;
        assert!(project(&index, &root, 2).is_err());
        let (mut index, root) = fabricated();
        index.nodes.get_mut(&2).unwrap().parent_frn = 99;
        assert!(project(&index, &root, 2).is_err());
    }

    #[test]
    fn no_opt_in_preserves_legacy_json_bytes() {
        let base = "{\"analyze_elapsed_ms\":42}\n";
        assert_eq!(append_to_analyze_json(base.to_owned(), None), Some(base.to_owned()));
        assert_eq!(
            append_to_analyze_json(base.to_owned(), Some("{\"projected_dirs\":3}")),
            Some("{\"analyze_elapsed_ms\":42,\"ci_usn_mutation_proof\":{\"projected_dirs\":3}}\n".into())
        );
        assert!(append_to_analyze_json("bad".into(), Some("{}")).is_none());
    }
}
