//! One explicitly ignored, hosted-owned, read-only manifest capture witness.
//! Test-only scope. No production path API/selector, worker, WinGet invocation,
//! network access, arbitrary path, additional leaf, negative-path IO or cleanup.
//! Controlled ordinary root, NOT an arbitrary-parent no-follow race proof.
use crate::state::{ActiveTab, AppState, TransferSubTab};
use fadda_core::crypto::sha256_hex;
use fadda_mover::{WinGetWarningDeclaration, MAX_WINGET_EXPORT_REVIEW_BYTES};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    FileAttributeTagInfo, FileBasicInfo, FileIdInfo, FileStandardInfo, GetDriveTypeW,
    GetFileInformationByHandleEx, GetFileType, GetFinalPathNameByHandleW,
    GetVolumeNameForVolumeMountPointW, FILE_ATTRIBUTE_DEVICE, FILE_ATTRIBUTE_DIRECTORY,
    FILE_ATTRIBUTE_ENCRYPTED, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
    FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_TAG_INFO,
    FILE_BASIC_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_INFO,
    FILE_INFO_BY_HANDLE_CLASS, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, FILE_STANDARD_INFO, FILE_TYPE_DISK, VOLUME_NAME_GUID,
};

const BRANCH: &str = "refs/heads/dot/fadda-winget-manifest-ingest-owned-fixture-20261225";
const CHUNK: usize = 16 * 1024;
const FIXTURE: &[u8] = br#"{"$schema":"https://aka.ms/winget-packages.schema.2.0.json","Sources":[{"SourceDetails":{"Name":"Synthetic","Identifier":"Example.Source","Argument":"synthetic-only","Type":"Microsoft.PreIndexed.Package"},"Packages":[{"PackageIdentifier":"Example.ManifestFixture","Version":"1.2.3"}]}]}"#;
const FIXTURE_LEN: usize = 286;
const FIXTURE_SHA256: &str = "5c86690385902f786099bc09be03e1dc5e9940f7c735cafc2dd3b42a9aca7371";
const UNSAFE_ATTRS: u32 = FILE_ATTRIBUTE_DEVICE.0
    | FILE_ATTRIBUTE_ENCRYPTED.0
    | FILE_ATTRIBUTE_OFFLINE.0
    | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0
    | FILE_ATTRIBUTE_RECALL_ON_OPEN.0
    | FILE_ATTRIBUTE_REPARSE_POINT.0;
const SHARE_DIR: u32 = FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0 | FILE_SHARE_DELETE.0;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Identity {
    volume: u64,
    file: [u8; 16],
}

#[derive(Clone, Copy)]
struct Snapshot {
    identity: Identity,
    attrs: u32,
    length: usize,
    links: u32,
    creation: i64,
    write: i64,
    change: i64,
}

#[derive(Debug)]
enum Refusal {
    Metadata,
    Path,
    Identity,
    Size,
    Cancelled,
    Read,
    Changed,
    Digest,
}

fn file_handle(file: &File) -> HANDLE {
    HANDLE(file.as_raw_handle())
}

// Only the fixed matching SDK structures/classes below call this private
// helper. No variable class or pointer originates in a manifest.
fn query<T: Default>(file: &File, class: FILE_INFO_BY_HANDLE_CLASS) -> Result<T, Refusal> {
    let mut value = T::default();
    unsafe {
        GetFileInformationByHandleEx(
            file_handle(file),
            class,
            (&mut value as *mut T).cast(),
            std::mem::size_of::<T>() as u32,
        )
    }
    .map_err(|_| Refusal::Metadata)?;
    Ok(value)
}

fn id(file: &File) -> Result<Identity, Refusal> {
    let result: FILE_ID_INFO = query(file, FileIdInfo)?;
    let identity = Identity {
        volume: result.VolumeSerialNumber,
        file: result.FileId.Identifier,
    };
    if identity.volume == 0 || identity.file == [0; 16] {
        return Err(Refusal::Identity);
    }
    Ok(identity)
}

fn final_guid_name(file: &File) -> Result<String, Refusal> {
    // Default name normalization + volume GUID. Only admitted owned runner
    // directory/leaf handles reach this call, no SMB/network candidate.
    let mut output = [0u16; 1024];
    let len = unsafe { GetFinalPathNameByHandleW(file_handle(file), &mut output, VOLUME_NAME_GUID) }
        as usize;
    if len == 0 || len >= output.len() {
        return Err(Refusal::Path);
    }
    String::from_utf16(&output[..len]).map_err(|_| Refusal::Path)
}

fn snapshot(file: &File, expected: Identity, expected_name: &str) -> Result<Snapshot, Refusal> {
    if unsafe { GetFileType(file_handle(file)) } != FILE_TYPE_DISK {
        return Err(Refusal::Metadata);
    }
    let identity = id(file)?;
    if identity != expected || !final_guid_name(file)?.eq_ignore_ascii_case(expected_name) {
        return Err(Refusal::Identity);
    }
    let tag: FILE_ATTRIBUTE_TAG_INFO = query(file, FileAttributeTagInfo)?;
    let standard: FILE_STANDARD_INFO = query(file, FileStandardInfo)?;
    let basic: FILE_BASIC_INFO = query(file, FileBasicInfo)?;
    if tag.FileAttributes & (UNSAFE_ATTRS | FILE_ATTRIBUTE_DIRECTORY.0) != 0
        || basic.FileAttributes != tag.FileAttributes
        || standard.Directory.0 != 0
        || standard.DeletePending.0 != 0
        || standard.NumberOfLinks != 1
    {
        return Err(Refusal::Metadata);
    }
    let length = usize::try_from(standard.EndOfFile).map_err(|_| Refusal::Size)?;
    if length > MAX_WINGET_EXPORT_REVIEW_BYTES || length != FIXTURE_LEN {
        return Err(Refusal::Size);
    }
    Ok(Snapshot {
        identity,
        attrs: tag.FileAttributes,
        length,
        links: standard.NumberOfLinks,
        creation: basic.CreationTime,
        write: basic.LastWriteTime,
        change: basic.ChangeTime,
    })
}

// Atime can change as a result of reading. Deliberately do not compare or
// restore LastAccessTime; this is not a full unchanged-metadata claim.
fn stable(before: Snapshot, after: Snapshot) -> bool {
    before.identity == after.identity
        && before.attrs == after.attrs
        && before.length == after.length
        && before.links == after.links
        && before.creation == after.creation
        && before.write == after.write
        && before.change == after.change
}

fn capture(
    file: &mut File,
    identity: Identity,
    name: &str,
    mut current: impl FnMut() -> bool,
) -> Result<Vec<u8>, Refusal> {
    if !current() {
        return Err(Refusal::Cancelled);
    }
    let before = snapshot(file, identity, name)?;
    let mut bytes = Vec::with_capacity(before.length);
    let mut scratch = [0u8; CHUNK];
    while bytes.len() < before.length {
        if !current() {
            return Err(Refusal::Cancelled);
        }
        let want = CHUNK.min(before.length - bytes.len());
        let count = file.read(&mut scratch[..want]).map_err(|_| Refusal::Read)?;
        if !current() {
            return Err(Refusal::Cancelled);
        }
        if count == 0 || count > want {
            return Err(Refusal::Changed);
        }
        bytes.extend_from_slice(&scratch[..count]);
    }
    if !current() {
        return Err(Refusal::Cancelled);
    }
    // A conforming File::read consumes at most this one extra byte to reject
    // a source which grew. No second content open or read-to-end.
    if file.read(&mut scratch[..1]).map_err(|_| Refusal::Read)? != 0 {
        return Err(Refusal::Changed);
    }
    if !current() {
        return Err(Refusal::Cancelled);
    }
    if !stable(before, snapshot(file, identity, name)?) {
        return Err(Refusal::Changed);
    }
    if !current() {
        return Err(Refusal::Cancelled);
    }
    if bytes.len() != FIXTURE_LEN || sha256_hex(&bytes) != FIXTURE_SHA256 || bytes != FIXTURE {
        return Err(Refusal::Digest);
    }
    Ok(bytes)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

// This restricted ASCII lexical scope is for explicit hosted fixture paths,
// not a general Windows path parser or future user picker admission.
fn ordinary_fixture_path(text: &str) -> bool {
    let b = text.as_bytes();
    if b.len() < 4
        || b.len() > 240
        || !text.is_ascii()
        || !b[0].is_ascii_alphabetic()
        || b[1] != b':'
        || b[2] != b'\\'
    {
        return false;
    }
    text[3..].split('\\').all(|part| {
        if part.is_empty()
            || part == "."
            || part == ".."
            || part.ends_with('.')
            || part.ends_with(' ')
            || part
                .bytes()
                .any(|c| c < 32 || c == 127 || b"<>:\"/|?*".contains(&c))
        {
            return false;
        }
        let stem = part.split('.').next().unwrap_or("").to_ascii_uppercase();
        !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            && !((stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem.len() == 4
                && (b'1'..=b'9').contains(&stem.as_bytes()[3]))
    })
}

fn volume_guid(drive_root: &str) -> Result<String, Refusal> {
    // Caller supplies only the already-admitted hosted temp/SystemDrive DOS
    // root, not a selected arbitrary path or negative network candidate.
    let input = wide(drive_root);
    if unsafe { GetDriveTypeW(PCWSTR(input.as_ptr())) } != 3 {
        return Err(Refusal::Path);
    }
    let mut output = [0u16; 128];
    unsafe { GetVolumeNameForVolumeMountPointW(PCWSTR(input.as_ptr()), &mut output) }
        .map_err(|_| Refusal::Path)?;
    let len = output
        .iter()
        .position(|&unit| unit == 0)
        .ok_or(Refusal::Path)?;
    let name = String::from_utf16(&output[..len]).map_err(|_| Refusal::Path)?;
    if !name.is_ascii() || !name.starts_with(r"\\?\Volume{") || !name.ends_with("}\\") {
        return Err(Refusal::Path);
    }
    Ok(name)
}

fn directory_metadata(path: &Path) -> Result<(), Refusal> {
    let metadata = fs::symlink_metadata(path).map_err(|_| Refusal::Metadata)?;
    if !metadata.is_dir()
        || metadata.file_attributes() & FILE_ATTRIBUTE_DIRECTORY.0 == 0
        || metadata.file_attributes() & UNSAFE_ATTRS != 0
    {
        return Err(Refusal::Metadata);
    }
    Ok(())
}

fn open_directory(path: &Path) -> Result<File, Refusal> {
    // A normal directory handle; never a raw volume/device handle.
    OpenOptions::new()
        .read(true)
        .access_mode(FILE_READ_ATTRIBUTES.0)
        .share_mode(SHARE_DIR)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
        .map_err(|_| Refusal::Metadata)
}

fn verify_directory(file: &File, expected_name: &str) -> Result<Identity, Refusal> {
    if unsafe { GetFileType(file_handle(file)) } != FILE_TYPE_DISK
        || !final_guid_name(file)?.eq_ignore_ascii_case(expected_name)
    {
        return Err(Refusal::Path);
    }
    let tag: FILE_ATTRIBUTE_TAG_INFO = query(file, FileAttributeTagInfo)?;
    let standard: FILE_STANDARD_INFO = query(file, FileStandardInfo)?;
    if tag.FileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 == 0
        || tag.FileAttributes & UNSAFE_ATTRS != 0
        || standard.Directory.0 == 0
        || standard.DeletePending.0 != 0
    {
        return Err(Refusal::Metadata);
    }
    id(file)
}

struct OwnedRoot {
    path: PathBuf,
    name: String,
    file: File,
    identity: Identity,
}

impl OwnedRoot {
    fn check(&self) -> Result<(), Refusal> {
        if verify_directory(&self.file, &self.name)? != self.identity {
            return Err(Refusal::Identity);
        }
        Ok(())
    }
}

fn owned_hosted_root() -> Result<OwnedRoot, Refusal> {
    // Standard runner and exact branch checks BEFORE any fixture path use.
    if std::env::var("GITHUB_ACTIONS").as_deref() != Ok("true")
        || std::env::var("RUNNER_OS").as_deref() != Ok("Windows")
        || std::env::var("FADDA_INGEST_RUNNER_ENVIRONMENT").as_deref() != Ok("github-hosted")
        || std::env::var("GITHUB_REF").as_deref() != Ok(BRANCH)
    {
        return Err(Refusal::Path);
    }
    let run = std::env::var("GITHUB_RUN_ID").map_err(|_| Refusal::Path)?;
    let attempt = std::env::var("GITHUB_RUN_ATTEMPT").map_err(|_| Refusal::Path)?;
    if [&run, &attempt]
        .iter()
        .any(|part| part.is_empty() || part.len() > 32 || !part.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(Refusal::Path);
    }
    let temp = std::env::var("RUNNER_TEMP").map_err(|_| Refusal::Path)?;
    let system = std::env::var("SystemDrive").map_err(|_| Refusal::Path)?;
    let sb = system.as_bytes();
    if !ordinary_fixture_path(&temp)
        || sb.len() != 2
        || !sb[0].is_ascii_alphabetic()
        || sb[1] != b':'
        || temp.as_bytes()[0].eq_ignore_ascii_case(&sb[0])
        || temp.as_bytes()[0].eq_ignore_ascii_case(&b'C')
    {
        return Err(Refusal::Path);
    }
    let candidate_guid = volume_guid(&temp[..3])?;
    let system_guid = volume_guid(&format!("{system}\\"))?;
    if candidate_guid.eq_ignore_ascii_case(&system_guid) {
        return Err(Refusal::Path);
    }
    let temp_path = PathBuf::from(&temp);
    let ancestors: Vec<_> = temp_path.ancestors().collect();
    for ancestor in ancestors.into_iter().rev() {
        directory_metadata(ancestor)?;
    }
    let temp_name = format!("{candidate_guid}{}", &temp[3..]);
    let temp_dir = open_directory(&temp_path)?;
    let temp_identity = verify_directory(&temp_dir, &temp_name)?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Refusal::Path)?
        .as_nanos();
    let child = format!(
        "fadda-winget-ingest-{run}-{attempt}-{}-{nonce}",
        std::process::id()
    );
    let path = temp_path.join(child);
    let name = format!(
        "{candidate_guid}{}",
        &path.to_str().ok_or(Refusal::Path)?[3..]
    );
    if !ordinary_fixture_path(path.to_str().ok_or(Refusal::Path)?) {
        return Err(Refusal::Path);
    }
    // Exclusive new directory. No mkdir-all, no fallback, no cleanup.
    fs::create_dir(&path).map_err(|_| Refusal::Path)?;
    directory_metadata(&path)?;
    if fs::read_dir(&path)
        .map_err(|_| Refusal::Path)?
        .next()
        .is_some()
        || verify_directory(&temp_dir, &temp_name)? != temp_identity
    {
        return Err(Refusal::Path);
    }
    let file = open_directory(&path)?;
    let identity = verify_directory(&file, &name)?;
    if identity.volume != temp_identity.volume || identity == temp_identity {
        return Err(Refusal::Identity);
    }
    Ok(OwnedRoot {
        path,
        name,
        file,
        identity,
    })
}

// These are lexical strings and value-only snapshot controls. They never
// reach an OS path/API or access an actual negative fixture.
fn pure_controls_before_root() {
    assert_eq!(MAX_WINGET_EXPORT_REVIEW_BYTES, 256 * 1024);
    assert_eq!(FIXTURE.len(), FIXTURE_LEN);
    assert_eq!(sha256_hex(FIXTURE), FIXTURE_SHA256);
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert!(ordinary_fixture_path(r"D:\owned\manifest.json"));
    for inert in [
        "manifest.json",
        r"D:manifest.json",
        r"\\server\share\manifest.json",
        r"\\?\D:\manifest.json",
        r"D:\owned\..\manifest.json",
        r"D:\owned\manifest.json:stream",
        r"D:\owned\\manifest.json",
        r"D:\owned.\manifest.json",
        r"D:\owned\CON.json",
        "D:/owned/manifest.json",
    ] {
        assert!(!ordinary_fixture_path(inert));
    }
    let before = Snapshot {
        identity: Identity {
            volume: 11,
            file: [1; 16],
        },
        attrs: 0x20,
        length: FIXTURE_LEN,
        links: 1,
        creation: 1,
        write: 2,
        change: 3,
    };
    assert!(stable(before, before));
    assert!(!stable(
        before,
        Snapshot {
            identity: Identity {
                volume: 11,
                file: [2; 16]
            },
            ..before
        }
    ));
    assert!(!stable(
        before,
        Snapshot {
            identity: Identity {
                volume: 12,
                file: [1; 16]
            },
            ..before
        }
    ));
    assert!(!stable(
        before,
        Snapshot {
            length: FIXTURE_LEN + 1,
            ..before
        }
    ));
    assert!(!stable(
        before,
        Snapshot {
            attrs: FILE_ATTRIBUTE_REPARSE_POINT.0,
            ..before
        }
    ));
    assert!(!stable(
        before,
        Snapshot {
            attrs: FILE_ATTRIBUTE_OFFLINE.0,
            ..before
        }
    ));
    assert!(!stable(
        before,
        Snapshot {
            attrs: FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0,
            ..before
        }
    ));
    assert!(!stable(before, Snapshot { links: 2, ..before }));
    assert!(!stable(before, Snapshot { write: 4, ..before }));
    assert!(!stable(
        before,
        Snapshot {
            change: 4,
            ..before
        }
    ));
    let mut changed = FIXTURE.to_vec();
    changed[0] = b'[';
    assert_eq!(changed.len(), FIXTURE_LEN);
    assert_ne!(sha256_hex(&changed), FIXTURE_SHA256);
}

#[test]
#[ignore = "Explicit owned standard hosted runner fixture; not routine unit tests"]
fn owned_one_manifest_same_handle_binding() {
    pure_controls_before_root();
    let root = owned_hosted_root().expect("owned non-system ordinary hosted root");
    root.check().expect("same admitted fresh root");
    let leaf = root.path.join("manifest.json");
    assert!(ordinary_fixture_path(
        leaf.to_str().expect("known ASCII fixture")
    ));
    let expected_name = format!("{}\\manifest.json", root.name.trim_end_matches('\\'));
    // Sole explicitly owned fixture write; create new only, no external file.
    let mut created = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(&leaf)
        .expect("exclusive new owned manifest");
    created
        .write_all(FIXTURE)
        .expect("write fixed synthetic bytes");
    created.sync_all().expect("flush fixed synthetic bytes");
    let created_id = id(&created).expect("identity of created fixture");
    assert!(created_id.volume == root.identity.volume);
    assert!(final_guid_name(&created)
        .expect("same own fixture name")
        .eq_ignore_ascii_case(&expected_name));
    drop(created);
    root.check().expect("same root before read");

    let mut state = AppState::new("synthetic-only".into(), false, false, false);
    state.enable_winget_review_fixture();
    state.set_navigation_view(ActiveTab::Transfer, TransferSubTab::WinGetReview);
    let ticket = state
        .begin_winget_review_fixture()
        .expect("explicit test-only review");
    assert!(state.in_winget_review() && state.winget_review.projection().ticket == ticket);
    // The one leaf read. No write/create/truncate, no sharing fallback,
    // no following final reparse point and no second content open.
    let mut file = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(&leaf)
        .expect("read-only exclusive exact own manifest");
    let bytes = capture(&mut file, created_id, &expected_name, || {
        state.in_winget_review() && state.winget_review.projection().ticket == ticket
    })
    .expect("bounded same-handle exact fixture capture");
    root.check().expect("same root after read");
    drop(file);
    assert_eq!(bytes, FIXTURE);
    let request = state
        .accept_winget_review_fixture(ticket, bytes, WinGetWarningDeclaration::NotProvided)
        .expect("private exact captured bytes admission");
    state.complete_winget_review_fixture(request.parse());
    let projection = state.winget_review.projection();
    assert_eq!(projection.count, Some(1));
    assert_eq!(projection.rows[0].identifier(), "Example.ManifestFixture");
    assert_eq!(projection.rows[0].version().1, Some("1.2.3"));
    assert!(projection.warning.unwrap().contains("غير معروف"));
    assert!(projection.rows[0]
        .evidence()
        .iter()
        .any(|(_, label)| label.contains("لم يتم تثبيت")));
    // Leave the disposable owned directory and exactly one leaf for the
    // hosted job's normal disposal. No explicit deletion or cleanup.
    println!("OWNED_WINGET_MANIFEST_CAPTURE_PASS one_leaf=true read_only_same_handle=true bytes=286 sha256=5c86690385902f786099bc09be03e1dc5e9940f7c735cafc2dd3b42a9aca7371 explicit_fixture_only=true no_install_or_transfer=true");
}
