//! Staged, crate-private read-only Fadda-owned evidence receipt.
//! The only currently demonstrated issuer is the hosted synthetic producer.
//! Production has no issuer constructor or arbitrary-path entry point.
//! A receipt is immutable observation evidence, not Safe/token/action
//! authority or a current lease after verification returns. Fixture writes
//! and issuer creation are compiled only in tests, under hosted opt-in.

use std::collections::HashSet;
use std::ffi::c_void;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
#[cfg(test)]
use std::io::Write;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, TryLockError};
#[cfg(test)]
use std::sync::{atomic::{AtomicU64, Ordering}, mpsc};
#[cfg(test)]
use std::thread;
#[cfg(test)]
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_BYTES: usize = 128;
const MAX_MEMBERS: usize = 2;
const RECIPE: u32 = 1;
const FILE_SHARE_READ: u32 = 1;
const FILE_SHARE_WRITE: u32 = 2;
const FILE_FLAG_OPEN_NO_RECALL: u32 = 0x0010_0000;
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
const FILE_ATTRIBUTE_OFFLINE: u32 = 0x1000;
const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x0004_0000;
const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
const FILE_ID_INFO_CLASS: i32 = 0x12;
#[cfg(test)]
static NEXT: AtomicU64 = AtomicU64::new(0);
#[cfg(test)]
static NEXT_PRODUCER: AtomicU64 = AtomicU64::new(1);

/// Process-local trusted producer instance identity, not an app name, path,
/// digest supplied by a user, or persistent/cross-process attestation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ProducerIdentity(u64);

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct FileIdentity {
    volume_serial: u64,
    file_id: [u8; 16],
}

#[link(name = "kernel32")]
extern "system" {
    fn GetFileInformationByHandleEx(
        file: *mut c_void,
        class: i32,
        data: *mut c_void,
        len: u32,
    ) -> i32;
}

fn not_verified(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

fn identity(file: &File) -> io::Result<FileIdentity> {
    let mut data = FileIdentity { volume_serial: 0, file_id: [0; 16] };
    // FILE_ID_INFO is read-only, 128-bit identity from an already owned handle.
    // The initialized repr(C) buffer matches the documented 24-byte structure.
    assert_eq!(std::mem::size_of::<FileIdentity>(), 24);
    let ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FILE_ID_INFO_CLASS,
            (&mut data as *mut FileIdentity).cast(),
            std::mem::size_of::<FileIdentity>() as u32,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    if data.file_id == [0; 16] {
        return Err(not_verified("fixture file identity unavailable"));
    }
    Ok(data)
}

fn ordinary_metadata(meta: &fs::Metadata, directory: bool) -> io::Result<()> {
    let attrs = meta.file_attributes();
    if attrs & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS) != 0
        || meta.file_type().is_symlink()
        || (directory && !meta.is_dir())
        || (!directory && !meta.is_file())
    {
        return Err(not_verified("fixture entry is not ordinary expected local type"));
    }
    Ok(())
}

#[cfg(test)]
fn hosted_fixture_root() -> io::Result<PathBuf> {
    if std::env::var("RUNNER_ENVIRONMENT").ok().as_deref() != Some("github-hosted")
        || std::env::var("RUNNER_OS").ok().as_deref() != Some("Windows")
        || std::env::var("RUNNER_ARCH").ok().as_deref() != Some("X64")
        || std::env::var("FADDA_OWNED_CACHE_REVIEW_FIXTURE").ok().as_deref() != Some("1")
    {
        return Err(not_verified("explicit hosted fixture authorization required"));
    }
    let temp = PathBuf::from(std::env::var_os("RUNNER_TEMP")
        .ok_or_else(|| not_verified("RUNNER_TEMP missing"))?);
    if !temp.is_absolute() {
        return Err(not_verified("RUNNER_TEMP is not absolute"));
    }
    ordinary_metadata(&fs::symlink_metadata(&temp)?, true)?;
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH)
        .map_err(|_| not_verified("clock unavailable"))?.as_nanos();
    let root = temp.join(format!(
        "fadda-owned-review-fixture-{}-{nanos}-{}",
        std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed),
    ));
    // Exclusive new root; never reuse or remove an existing entry.
    fs::create_dir(&root)?;
    ordinary_metadata(&fs::symlink_metadata(&root)?, true)?;
    Ok(root)
}

fn open_read(path: &Path, directory: bool) -> io::Result<File> {
    let flags = FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL
        | if directory { FILE_FLAG_BACKUP_SEMANTICS } else { 0 };
    let share = if directory { FILE_SHARE_READ | FILE_SHARE_WRITE } else { FILE_SHARE_READ };
    let file = OpenOptions::new().read(true).share_mode(share)
        .custom_flags(flags).open(path)?;
    ordinary_metadata(&file.metadata()?, directory)?;
    Ok(file)
}

#[cfg(test)]
fn write_new(path: &Path, bytes: &[u8]) -> io::Result<FileIdentity> {
    if bytes.len() > MAX_BYTES {
        return Err(not_verified("synthetic fixture input too large"));
    }
    let mut file = OpenOptions::new().read(true).write(true).create_new(true).share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    ordinary_metadata(&file.metadata()?, false)?;
    identity(&file)
}

fn read_small(file: &mut File) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.take((MAX_BYTES + 1) as u64).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_BYTES {
        return Err(not_verified("fixture read exceeds budget"));
    }
    Ok(bytes)
}

fn names(path: &Path) -> io::Result<Vec<String>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(path)? {
        let name = entry?.file_name().into_string()
            .map_err(|_| not_verified("unknown fixture entry name"))?;
        out.push(name);
        if out.len() > MAX_MEMBERS + 1 {
            return Err(not_verified("fixture inventory exceeds scope budget"));
        }
    }
    out.sort();
    Ok(out)
}

fn input_name(index: usize) -> String { format!("input-{index}.bin") }
fn output_name(index: usize) -> String { format!("preview-{index}.bin") }

fn render_synthetic(input: &[u8]) -> Vec<u8> {
    // Deterministic tiny local toy output, not real user thumbnails or app data.
    let mut out = b"FADDA-PILOT-1:".to_vec();
    out.extend(input.iter().map(|b| b.rotate_left(1) ^ 0x35));
    out
}

#[derive(Debug, Clone)]
struct MemberRecord {
    source_name: String,
    output_name: String,
    source_id: FileIdentity,
    output_id: FileIdentity,
    source_digest: [u8; 32],
    output_digest: [u8; 32],
    output_len: usize,
}

#[derive(Debug, Clone)]
struct ProducerRecord {
    producer: ProducerIdentity,
    root_id: FileIdentity,
    retained_dir_id: FileIdentity,
    generated_dir_id: FileIdentity,
    epoch: u64,
    recipe: u32,
    members: Vec<MemberRecord>,
}

#[derive(Default)]
struct ProducerState {
    epoch: u64,
    record: Option<ProducerRecord>,
}

// No production constructor exists: a real Fadda-owned producer must first
// establish its independently verified lifecycle/manifest contract.
struct OwnedProducer {
    identity: ProducerIdentity,
    root: PathBuf,
    // Trusted in-process generation state, not a tag file or path assertion.
    state: Mutex<ProducerState>,
}

#[derive(Debug, PartialEq, Eq)]
enum Withheld {
    UnknownProducer,
    ProducerMismatch,
    Active,
    ActivityUnknown,
    StaleRecord,
    UnknownRecipe,
    InventoryMismatch,
    IdentityChanged,
    SourceChanged,
    OutputChanged,
    IoUnverified,
}

/// Immutable presentation snapshot. Its fields and sole constructor are
/// private to this verifier; it contains no candidate path, delete route,
/// action key or capability. The live producer lease ended at return.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReviewOnlyReceipt {
    producer: ProducerIdentity,
    epoch: u64,
    generated_members: usize,
    retained_inputs: usize,
    observed_output_bytes: usize,
    observed_retained_bytes: usize,
    // This pilot remains the only actually demonstrated producer scope.
    // It cannot attest to external or current real-app caches.
    pilot_only: bool,
    no_action_authority: bool,
}

impl ReviewOnlyReceipt {
    pub(crate) fn epoch(&self) -> u64 { self.epoch }
    pub(crate) fn generated_members(&self) -> usize { self.generated_members }
    pub(crate) fn retained_inputs(&self) -> usize { self.retained_inputs }
    pub(crate) fn observed_output_bytes(&self) -> usize { self.observed_output_bytes }
    pub(crate) fn observed_retained_bytes(&self) -> usize { self.observed_retained_bytes }
    pub(crate) fn is_pilot_only(&self) -> bool { self.pilot_only }
    pub(crate) fn no_action_authority(&self) -> bool { self.no_action_authority }
}

impl OwnedProducer {
    #[cfg(test)]
    fn new() -> io::Result<Self> {
        let id = NEXT_PRODUCER.fetch_add(1, Ordering::Relaxed);
        if id == 0 || id == u64::MAX {
            return Err(not_verified("test producer identity unavailable"));
        }
        Ok(Self {
            identity: ProducerIdentity(id),
            root: hosted_fixture_root()?,
            state: Mutex::new(ProducerState::default()),
        })
    }

    fn retained(&self) -> PathBuf { self.root.join("retained") }
    fn generated(&self) -> PathBuf { self.root.join("generated") }

    #[cfg(test)]
    fn generate(&self, inputs: &[&[u8]]) -> io::Result<()> {
        if inputs.is_empty() || inputs.len() > MAX_MEMBERS {
            return Err(not_verified("fixture member count outside predeclared scope"));
        }
        let mut state = self.state.lock().map_err(|_| not_verified("producer state unknown"))?;
        if state.record.is_some() {
            return Err(not_verified("fixture generation already recorded"));
        }
        state.epoch = state.epoch.checked_add(1).ok_or_else(|| not_verified("epoch overflow"))?;
        fs::create_dir(self.retained())?;
        fs::create_dir(self.generated())?;
        let root_pin = open_read(&self.root, true)?;
        let source_pin = open_read(&self.retained(), true)?;
        let output_pin = open_read(&self.generated(), true)?;
        let mut members = Vec::new();
        for (i, source) in inputs.iter().enumerate() {
            let src_name = input_name(i);
            let out_name = output_name(i);
            let output = render_synthetic(source);
            let source_id = write_new(&self.retained().join(&src_name), source)?;
            let output_id = write_new(&self.generated().join(&out_name), &output)?;
            members.push(MemberRecord {
                source_name: src_name,
                output_name: out_name,
                source_id,
                output_id,
                source_digest: fadda_core::sha256(source),
                output_digest: fadda_core::sha256(&output),
                output_len: output.len(),
            });
        }
        // Journal created by the actual producer only after all owned writes
        // finish; independent verification opens/reads the resulting files.
        state.record = Some(ProducerRecord {
            producer: self.identity,
            root_id: identity(&root_pin)?,
            retained_dir_id: identity(&source_pin)?,
            generated_dir_id: identity(&output_pin)?,
            epoch: state.epoch,
            recipe: RECIPE,
            members,
        });
        Ok(())
    }

    fn inventory_matches(&self, record: &ProducerRecord) -> Result<(), Withheld> {
        if record.members.is_empty() || record.members.len() > MAX_MEMBERS {
            return Err(Withheld::InventoryMismatch);
        }
        let expected_sources: Vec<_> = (0..record.members.len()).map(input_name).collect();
        let expected_outputs: Vec<_> = (0..record.members.len()).map(output_name).collect();
        // Do not use arbitrary journal strings as path components.
        if record.members.iter().map(|m| &m.source_name).ne(expected_sources.iter())
            || record.members.iter().map(|m| &m.output_name).ne(expected_outputs.iter())
        {
            return Err(Withheld::InventoryMismatch);
        }
        if names(&self.root).map_err(|_| Withheld::IoUnverified)?
            != vec!["generated".to_string(), "retained".to_string()]
            || names(&self.retained()).map_err(|_| Withheld::IoUnverified)? != expected_sources
            || names(&self.generated()).map_err(|_| Withheld::IoUnverified)? != expected_outputs
        {
            return Err(Withheld::InventoryMismatch);
        }
        Ok(())
    }

    fn review(&self) -> Result<ReviewOnlyReceipt, Withheld> {
        #[cfg(test)]
        { self.verify_read_only(|| {}) }
        #[cfg(not(test))]
        { self.verify_read_only() }
    }

    #[cfg(test)]
    fn review_with_witness(&self, witness: impl FnOnce()) -> Result<ReviewOnlyReceipt, Withheld> {
        self.verify_read_only(witness)
    }

    fn verify_read_only(
        &self,
        // The contention test hook does not exist in shipped code.
        #[cfg(test)] witness: impl FnOnce(),
    ) -> Result<ReviewOnlyReceipt, Withheld> {
        // Hold the real cooperative mutex through complete verification. Any
        // competing producer activity that uses this state must wait/refuse.
        let state = match self.state.try_lock() {
            Ok(s) => s,
            Err(TryLockError::WouldBlock) => return Err(Withheld::Active),
            Err(TryLockError::Poisoned(_)) => return Err(Withheld::ActivityUnknown),
        };
        let record = state.record.as_ref().ok_or(Withheld::UnknownProducer)?;
        if record.producer != self.identity {
            return Err(Withheld::ProducerMismatch);
        }
        if record.epoch != state.epoch {
            return Err(Withheld::StaleRecord);
        }
        if record.recipe != RECIPE {
            return Err(Withheld::UnknownRecipe);
        }
        let root_pin = open_read(&self.root, true).map_err(|_| Withheld::IoUnverified)?;
        let source_pin = open_read(&self.retained(), true).map_err(|_| Withheld::IoUnverified)?;
        let output_pin = open_read(&self.generated(), true).map_err(|_| Withheld::IoUnverified)?;
        let mut seen = HashSet::new();
        for (handle, expected) in [
            (&root_pin, record.root_id),
            (&source_pin, record.retained_dir_id),
            (&output_pin, record.generated_dir_id),
        ] {
            let current = identity(handle).map_err(|_| Withheld::IoUnverified)?;
            if current != expected || current.volume_serial != record.root_id.volume_serial
                || !seen.insert(current)
            {
                return Err(Withheld::IdentityChanged);
            }
        }
        self.inventory_matches(record)?;
        let mut pins = Vec::new();
        let mut observed_output_bytes = 0usize;
        let mut observed_retained_bytes = 0usize;
        for member in &record.members {
            let mut source = open_read(&self.retained().join(&member.source_name), false)
                .map_err(|_| Withheld::IoUnverified)?;
            let mut output = open_read(&self.generated().join(&member.output_name), false)
                .map_err(|_| Withheld::IoUnverified)?;
            for (handle, expected) in [(&source, member.source_id), (&output, member.output_id)] {
                let current = identity(handle).map_err(|_| Withheld::IoUnverified)?;
                if current != expected || current.volume_serial != record.root_id.volume_serial
                    || !seen.insert(current)
                {
                    return Err(Withheld::IdentityChanged);
                }
            }
            let input_bytes = read_small(&mut source).map_err(|_| Withheld::IoUnverified)?;
            if fadda_core::sha256(&input_bytes) != member.source_digest {
                return Err(Withheld::SourceChanged);
            }
            observed_retained_bytes += input_bytes.len();
            let observed = read_small(&mut output).map_err(|_| Withheld::IoUnverified)?;
            // Independently regenerate from actual retained bytes, not from the
            // producer's output or a path/extension claim. Check exact contents.
            let rebuilt = render_synthetic(&input_bytes);
            if observed != rebuilt || observed.len() != member.output_len
                || fadda_core::sha256(&observed) != member.output_digest
            {
                return Err(Withheld::OutputChanged);
            }
            observed_output_bytes += observed.len();
            pins.push(source);
            pins.push(output);
        }
        // Exercise actual cooperative contention only in the test build.
        #[cfg(test)]
        witness();
        self.inventory_matches(record)?;
        if record.producer != self.identity || state.epoch != record.epoch
            || pins.len() != 2 * record.members.len() {
            return Err(Withheld::StaleRecord);
        }
        Ok(ReviewOnlyReceipt {
            producer: self.identity,
            epoch: state.epoch,
            generated_members: record.members.len(),
            retained_inputs: record.members.len(),
            observed_output_bytes,
            observed_retained_bytes,
            pilot_only: true,
            no_action_authority: true,
        })
    }
}

#[cfg(test)]
fn snapshot_bytes(owner: &OwnedProducer, index: usize) -> (Vec<u8>, Vec<u8>) {
    let mut source = open_read(&owner.retained().join(input_name(index)), false).unwrap();
    let mut output = open_read(&owner.generated().join(output_name(index)), false).unwrap();
    (read_small(&mut source).unwrap(), read_small(&mut output).unwrap())
}

// Overwrite only an exact previously owned synthetic fixture member in a
// dedicated negative test, same length, no truncation/removal. Identity stays
// the same; the independently observed content change must fail review.
#[cfg(test)]
fn change_owned_member(owner: &OwnedProducer, source: bool) {
    let path = if source {
        owner.retained().join(input_name(0))
    } else {
        owner.generated().join(output_name(0))
    };
    let mut existing = open_read(&path, false).unwrap();
    let before_id = identity(&existing).unwrap();
    let mut bytes = read_small(&mut existing).unwrap();
    drop(existing);
    assert!(!bytes.is_empty());
    bytes[0] ^= 0x08;
    let mut handle = OpenOptions::new().read(true).write(true).share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL)
        .open(&path).unwrap();
    ordinary_metadata(&handle.metadata().unwrap(), false).unwrap();
    assert_eq!(identity(&handle).unwrap(), before_id);
    handle.write_all(&bytes).unwrap();
    handle.sync_all().unwrap();
    assert_eq!(identity(&handle).unwrap(), before_id);
    assert_eq!(handle.metadata().unwrap().len(), bytes.len() as u64);
}

#[test]
#[ignore = "explicit github-hosted RUNNER_TEMP fixture only"]
fn hosted_owned_cache_review_positive_and_cooperative_lease() {
    let one = OwnedProducer::new().unwrap();
    one.generate(&[b"synthetic input 1"]).unwrap();
    let before_one = snapshot_bytes(&one, 0);
    let receipt = one.review().unwrap();
    assert_eq!(receipt.generated_members, 1);
    assert_eq!(receipt.retained_inputs, 1);
    assert_eq!(receipt.observed_output_bytes(), before_one.1.len());
    assert_eq!(receipt.observed_retained_bytes(), before_one.0.len());
    assert!(receipt.is_pilot_only() && receipt.no_action_authority());
    assert_eq!(snapshot_bytes(&one, 0), before_one);

    let two = OwnedProducer::new().unwrap();
    two.generate(&[b"synthetic alpha", b"synthetic beta"]).unwrap();
    let before = [snapshot_bytes(&two, 0), snapshot_bytes(&two, 1)];
    let denied = std::cell::Cell::new(false);
    let receipt = two.review_with_witness(|| {
        // A separate thread actually attempts the cooperative producer lock
        // during verification. It cannot begin a new activity epoch.
        let attempted = thread::scope(|scope| {
            scope.spawn(|| matches!(two.state.try_lock(), Err(TryLockError::WouldBlock)))
                .join().unwrap()
        });
        denied.set(attempted);
    }).unwrap();
    assert!(denied.get());
    assert_eq!(receipt.generated_members, 2);
    assert_eq!(receipt.retained_inputs, 2);
    assert_eq!(receipt.observed_output_bytes(), before[0].1.len() + before[1].1.len());
    assert_eq!(receipt.observed_retained_bytes(), before[0].0.len() + before[1].0.len());
    assert!(receipt.is_pilot_only() && receipt.no_action_authority());
    assert_eq!([snapshot_bytes(&two, 0), snapshot_bytes(&two, 1)], before);
    println!("OWNED_REVIEW_POSITIVE receipts=2 generated_members=3 retained_inputs=3 exact_regeneration=true source_output_unchanged=true cooperative_contender_blocked=true no_action_authority=true");
}

#[cfg(test)]
fn fixture(inputs: &[&[u8]]) -> OwnedProducer {
    let owner = OwnedProducer::new().unwrap();
    owner.generate(inputs).unwrap();
    owner
}

#[test]
#[ignore = "explicit github-hosted RUNNER_TEMP fixture only"]
fn hosted_owned_cache_review_negative_evidence_withholds() {
    let unknown = OwnedProducer::new().unwrap();
    assert_eq!(unknown.review(), Err(Withheld::UnknownProducer));

    let partial = fixture(&[b"alpha", b"beta"]);
    partial.state.lock().unwrap().record.as_mut().unwrap().members.pop();
    assert_eq!(partial.review(), Err(Withheld::InventoryMismatch));

    let extra = fixture(&[b"alpha"]);
    write_new(&extra.generated().join("untracked.bin"), b"owned synthetic extra").unwrap();
    assert_eq!(extra.review(), Err(Withheld::InventoryMismatch));

    let source_changed = fixture(&[b"alpha"]);
    change_owned_member(&source_changed, true);
    assert_eq!(source_changed.review(), Err(Withheld::SourceChanged));

    let output_changed = fixture(&[b"alpha"]);
    change_owned_member(&output_changed, false);
    assert_eq!(output_changed.review(), Err(Withheld::OutputChanged));

    let identity_changed = fixture(&[b"alpha"]);
    {
        let mut state = identity_changed.state.lock().unwrap();
        let member = &mut state.record.as_mut().unwrap().members[0];
        // Simulate a stale/corrupted producer record, not a real file
        // replacement. The actual opened output is a distinct object.
        member.output_id = member.source_id;
    }
    assert_eq!(identity_changed.review(), Err(Withheld::IdentityChanged));

    let active = fixture(&[b"alpha"]);
    let active_result = thread::scope(|scope| {
        let (ready_tx, ready_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let producer = &active;
        let worker = scope.spawn(move || {
            let mut state = producer.state.lock().unwrap();
            // Real cooperative activity epoch. Keep the lock until verifier
            // observes Active. Timeout avoids hanging a failed fixture.
            state.epoch += 1;
            ready_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        });
        ready_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        let outcome = active.review();
        release_tx.send(()).unwrap();
        worker.join().unwrap();
        outcome
    });
    assert_eq!(active_result, Err(Withheld::Active));
    // That activity changed the epoch, so old journal stays stale.
    assert_eq!(active.review(), Err(Withheld::StaleRecord));

    let recipe = fixture(&[b"alpha"]);
    recipe.state.lock().unwrap().record.as_mut().unwrap().recipe = RECIPE + 1;
    assert_eq!(recipe.review(), Err(Withheld::UnknownRecipe));
    println!("OWNED_REVIEW_NEGATIVE cases=9 no_review_receipt=true unknown_journal=true partial_inventory=true extra_inventory=true changed_source_same_id=true changed_output_same_id=true mismatched_record_id=true active_cooperative_lock=true stale_epoch=true unknown_recipe=true");
}


/// Hosted test-only issuer used by the synthetic native scene. The receipt
/// is actual verified owned fixture evidence; it is not fabricated from
/// display flags and cannot be called by the shipped application.
#[cfg(test)]
pub(crate) fn hosted_scene_review_receipt() -> ReviewOnlyReceipt {
    let owner = fixture(&[b"scene retained alpha", b"scene retained beta"]);
    let before = [snapshot_bytes(&owner, 0), snapshot_bytes(&owner, 1)];
    let receipt = owner.review().unwrap();
    assert_eq!(receipt.generated_members(), 2);
    assert_eq!(receipt.retained_inputs(), 2);
    assert_eq!(receipt.observed_retained_bytes(), before[0].0.len() + before[1].0.len());
    assert_eq!(receipt.observed_output_bytes(), before[0].1.len() + before[1].1.len());
    assert_eq!([snapshot_bytes(&owner, 0), snapshot_bytes(&owner, 1)], before);
    assert!(receipt.is_pilot_only() && receipt.no_action_authority());
    receipt
}

#[test]
#[ignore = "explicit github-hosted RUNNER_TEMP fixture only"]
fn hosted_owned_receipt_producer_and_retained_identity_checks() {
    // Foreign in-process journal: despite identical synthetic content, the
    // other producer's instance identity does not belong to this owner.
    let first = fixture(&[b"same retained bytes"]);
    let second = fixture(&[b"same retained bytes"]);
    let foreign = second.state.lock().unwrap().record.clone().unwrap();
    assert_ne!(first.identity, second.identity);
    first.state.lock().unwrap().record = Some(foreign);
    assert_eq!(first.review(), Err(Withheld::ProducerMismatch));

    // Distinct actual root/directory handles are held by the verifier;
    // corrupted scope identity in journal cannot bind to the real root.
    let wrong_scope = fixture(&[b"local retained"]);
    {
        let mut st = wrong_scope.state.lock().unwrap();
        let record = st.record.as_mut().unwrap();
        assert_ne!(record.root_id, record.retained_dir_id);
        record.root_id = record.retained_dir_id;
    }
    assert_eq!(wrong_scope.review(), Err(Withheld::IdentityChanged));

    // Retained input identity is independent of the generated output.
    // Simulate a wrong/stale retained-source record, no real replacement.
    let wrong_source = fixture(&[b"local retained"]);
    {
        let mut st = wrong_source.state.lock().unwrap();
        let member = &mut st.record.as_mut().unwrap().members[0];
        assert_ne!(member.source_id, member.output_id);
        member.source_id = member.output_id;
    }
    assert_eq!(wrong_source.review(), Err(Withheld::IdentityChanged));

    // Actual byte counts are observations of the generated output and its
    // distinct retained inputs, not reclaimed bytes or a deletion permit.
    let positive = fixture(&[b"retained alpha", b"retained beta"]);
    let before = [snapshot_bytes(&positive, 0), snapshot_bytes(&positive, 1)];
    let receipt = positive.review().unwrap();
    assert_eq!(receipt.epoch(), 1);
    assert_eq!(receipt.generated_members(), 2);
    assert_eq!(receipt.retained_inputs(), 2);
    assert_eq!(receipt.observed_retained_bytes(), before[0].0.len() + before[1].0.len());
    assert_eq!(receipt.observed_output_bytes(), before[0].1.len() + before[1].1.len());
    assert!(receipt.is_pilot_only() && receipt.no_action_authority());
    assert_eq!([snapshot_bytes(&positive, 0), snapshot_bytes(&positive, 1)], before);
    println!("OWNED_RECEIPT_ISOLATION foreign_producer_refused=true root_identity_refused=true retained_identity_refused=true actual_positive_snapshot=true retained_bytes_verified=true action_authority=false");
}
