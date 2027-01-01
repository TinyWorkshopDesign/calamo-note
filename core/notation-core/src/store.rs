//! Notebook package on disk: `manifest.json` plus one append-only log per device.
//! See docs/file-format.md.

use crate::ops::{parse_log, Op};
use crate::vault::{self, Key};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

pub const FORMAT_NAME: &str = "notation-notebook";
pub const FORMAT_VERSION: u32 = 1;
/// Of secure notebooks, which older readers must not take for empty ones.
pub const SECURE_VERSION: u32 = 2;
/// Of those made secure while their vault was locked: the key in `lock.json` is another way.
pub const LEFT_VERSION: u32 = 3;
pub const MANIFEST_FILE: &str = "manifest.json";
pub const OPS_DIR: &str = "ops";
/// Imported documents (written once, never modified; unique file names).
pub const ASSETS_DIR: &str = "assets";
pub const LOG_EXTENSION: &str = "jsonl";
/// File name extension of a notebook package folder.
pub const PACKAGE_EXTENSION: &str = "notation";

/// Written once when the notebook is created and never modified afterwards.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub version: u32,
    pub id: String,
    /// Milliseconds since 1970.
    pub created: u64,
    /// Everything else is encrypted: see `vault`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub secure: bool,
    /// The notebook this one was made of, when it was made secure or not any more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces: Option<Replaced>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Replaced {
    pub id: String,
    /// Highest number of an operation in the log of each device, as it was then.
    pub last: BTreeMap<String, u64>,
}

impl Manifest {
    pub fn new(id: &str, created: u64, secure: bool) -> Manifest {
        let version = if secure { SECURE_VERSION } else { FORMAT_VERSION };
        Manifest { format: FORMAT_NAME.into(), version, id: id.into(), created, secure, replaces: None }
    }
}

pub fn manifest_path(dir: &Path) -> PathBuf {
    dir.join(MANIFEST_FILE)
}

pub fn log_path(dir: &Path, device: &str) -> PathBuf {
    dir.join(OPS_DIR).join(format!("{device}.{LOG_EXTENSION}"))
}

pub fn write_manifest(dir: &Path, m: &Manifest) -> io::Result<()> {
    fs::create_dir_all(dir.join(OPS_DIR))?;
    let path = manifest_path(dir);
    let mut f = OpenOptions::new().write(true).create_new(true).open(path)?;
    f.write_all(serde_json::to_string_pretty(m).expect("manifest serializes").as_bytes())?;
    f.write_all(b"\n")?;
    f.sync_all()
}

pub fn read_manifest(dir: &Path) -> io::Result<Manifest> {
    let bytes = read_regular_limited(&manifest_path(dir), MAX_META_BYTES, "manifest")?;
    let m: Manifest = serde_json::from_slice(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if m.format != FORMAT_NAME {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not a notation notebook"));
    }
    if m.version > LEFT_VERSION {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "notebook written by a newer version"));
    }
    Ok(m)
}

/// Valid device ids: 1...64 characters of [A-Za-z0-9_-]. They are file names.
pub fn is_valid_device_id(d: &str) -> bool {
    !d.is_empty() && d.len() <= 64 && d.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// What Syncthing adds to the name of a file it sets aside when it finds two versions
/// of it: `<device>.sync-conflict-<date>-<time>-<machine>.jsonl`.
const SET_ASIDE: &str = ".sync-conflict-";

/// Whose log a file is, by its name; also one that a sync service set aside.
pub fn device_of_log(name: &str) -> Option<&str> {
    let stem = name.strip_suffix(LOG_EXTENSION)?.strip_suffix('.')?;
    let device = stem.split_once(SET_ASIDE).map_or(stem, |(device, _)| device);
    is_valid_device_id(device).then_some(device)
}

/// The logs in a directory by device; of each, first its own file, then those set
/// aside. None if the directory is not there.
pub(crate) fn log_files(ops_dir: &Path) -> io::Result<BTreeMap<String, Vec<PathBuf>>> {
    let mut out: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    ensure_real_dir(ops_dir)?;
    let entries = match fs::read_dir(ops_dir) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if let Some(device) = path.file_name().and_then(|n| n.to_str()).and_then(device_of_log) {
            if !entry.file_type()?.is_file() {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "symlinks and special files are not allowed in notebooks"));
            }
            out.entry(device.to_owned()).or_default().push(path);
        }
    }
    for files in out.values_mut() {
        // The shortest is the one without anything added.
        files.sort_by_key(|p| (p.as_os_str().len(), p.clone()));
    }
    Ok(out)
}

pub(crate) const MAX_LOG_BYTES: u64 = 128 << 20;
pub(crate) const MAX_META_BYTES: u64 = 1 << 20;

/// Reject symlinks and special files where a package directory belongs.
/// Missing directories are allowed so callers can create or skip them.
pub(crate) fn ensure_real_dir(dir: &Path) -> io::Result<()> {
    match fs::symlink_metadata(dir) {
        Ok(meta) if meta.file_type().is_dir() => Ok(()),
        Ok(_) => Err(io::Error::new(io::ErrorKind::InvalidData, "symlinks and special files are not allowed in notebooks")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Reads a regular file (never following symlinks) up to `max` bytes.
pub(crate) fn read_regular_limited(path: &Path, max: u64, what: &str) -> io::Result<Vec<u8>> {
    if !fs::symlink_metadata(path)?.file_type().is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "symlinks and special files are not allowed in notebooks"));
    }
    let file = File::open(path)?;
    let meta = file.metadata()?;
    if !meta.file_type().is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "symlinks and special files are not allowed in notebooks"));
    }
    let too_large = || io::Error::new(io::ErrorKind::InvalidData, format!("{what} exceeds {} MiB", max >> 20));
    if meta.len() > max { return Err(too_large()); }
    let mut bytes = Vec::new();
    file.take(max + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max { return Err(too_large()); }
    Ok(bytes)
}

/// Bound allocation even if a sync provider grows the file during the read.
pub(crate) fn log_bytes(path: &Path) -> io::Result<Vec<u8>> {
    read_regular_limited(path, MAX_LOG_BYTES, "log")
}

/// A log that was listed a moment ago; None if it was taken away meanwhile, as when a
/// sync service puts a new version in its place.
pub(crate) fn read_log(path: &Path) -> io::Result<Option<String>> {
    match log_bytes(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Reads every device log. Ops whose `device` does not match the log's file name
/// are ignored: each device only ever writes its own file. What is only in a version
/// that was set aside is read too.
pub fn read_logs(dir: &Path) -> io::Result<Vec<(String, Vec<Op>)>> {
    read_logs_with(dir, None)
}

/// The same with the key of a secure notebook.
pub fn read_logs_with(dir: &Path, key: Option<&Key>) -> io::Result<Vec<(String, Vec<Op>)>> {
    read_logs_from(&dir.join(OPS_DIR), key)
}

/// The logs in a directory; none if it is not there.
pub fn read_logs_in<C: DeserializeOwned>(ops_dir: &Path) -> io::Result<Vec<(String, Vec<Op<C>>)>> {
    read_logs_from(ops_dir, None)
}

fn read_logs_from<C: DeserializeOwned>(ops_dir: &Path, key: Option<&Key>) -> io::Result<Vec<(String, Vec<Op<C>>)>> {
    let mut out = Vec::new();
    for (device, files) in log_files(ops_dir)? {
        let mut ops: Vec<Op<C>> = Vec::new();
        for path in files {
            let Some(text) = read_log(&path)? else { continue };
            let clear = key.map(|k| vault::open_log(k, &device, &text));
            let known: HashSet<u64> = ops.iter().map(|op| op.lamport).collect();
            let found = parse_log(clear.as_ref().map_or(&*text, |c| c.as_str())).into_iter();
            ops.extend(found.filter(|op: &Op<C>| op.device == device && !known.contains(&op.lamport)));
        }
        out.push((device, ops));
    }
    Ok(out)
}

/// What can be read of a secure notebook without its key: the changes the list shows,
/// and the highest number of any operation.
pub(crate) fn read_listed(dir: &Path) -> io::Result<(Vec<(String, Vec<Op>)>, u64)> {
    let mut last = 0;
    let mut out = Vec::new();
    for (device, files) in log_files(&dir.join(OPS_DIR))? {
        let mut ops: Vec<Op> = Vec::new();
        for path in files {
            let Some(text) = read_log(&path)? else { continue };
            let (listed, highest) = vault::listed_log(&device, &text);
            last = last.max(highest);
            let known: HashSet<u64> = ops.iter().map(|op| op.lamport).collect();
            ops.extend(parse_log(&listed).into_iter().filter(|op: &Op| !known.contains(&op.lamport)));
        }
        out.push((device, ops));
    }
    Ok((out, last))
}

/// When a log of the notebook was last written, in milliseconds since 1970.
pub(crate) fn last_written(dir: &Path) -> Option<u64> {
    let logs = log_files(&dir.join(OPS_DIR)).ok()?;
    let dates = logs.values().flatten().filter_map(|p| fs::metadata(p).ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok());
    dates.map(|d| d.as_millis() as u64).max()
}

/// Appends to this device's log what was changed in a secure notebook that is locked.
pub(crate) fn append_listed(dir: &Path, device: &str, ops: &[Op]) -> io::Result<()> {
    append_each(&dir.join(OPS_DIR), device, ops, |op| vault::listed_line(op.to_line().trim_end()))
}

/// Appends ops to this device's log. If the file does not end with a newline
/// (torn write), a newline is written first so the next line parses.
pub fn append_ops(dir: &Path, device: &str, ops: &[Op]) -> io::Result<()> {
    append_ops_with(dir, device, ops, None)
}

/// The same with the key of a secure notebook.
pub fn append_ops_with(dir: &Path, device: &str, ops: &[Op], key: Option<&Key>) -> io::Result<()> {
    append_ops_to(&dir.join(OPS_DIR), device, ops, key)
}

/// The same for the log of a device in any directory, made if needed.
pub fn append_ops_in<C: Serialize>(ops_dir: &Path, device: &str, ops: &[Op<C>]) -> io::Result<()> {
    append_ops_to(ops_dir, device, ops, None)
}

fn append_ops_to<C: Serialize>(ops_dir: &Path, device: &str, ops: &[Op<C>], key: Option<&Key>) -> io::Result<()> {
    append_each(ops_dir, device, ops, |op| {
        let mut line = op.to_line();
        line.pop();
        match key {
            Some(key) => vault::seal_line(key, device, op.lamport, &Zeroizing::new(line)),
            None => Ok(line),
        }
    })
}

fn append_each<C>(ops_dir: &Path, device: &str, ops: &[Op<C>], line: impl Fn(&Op<C>) -> io::Result<String>) -> io::Result<()> {
    if ops.is_empty() {
        return Ok(());
    }
    let mut buf = String::new();
    for op in ops {
        buf.push_str(&line(op)?);
        buf.push('\n');
    }
    append_lines(ops_dir, device, &buf)
}

/// Appends complete lines to the log of a device in a directory, made if needed.
pub(crate) fn append_lines(dir: &Path, device: &str, lines: &str) -> io::Result<()> {
    if !is_valid_device_id(device) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid device id"));
    }
    ensure_real_dir(dir)?;
    fs::create_dir_all(dir)?;
    let path = dir.join(format!("{device}.{LOG_EXTENSION}"));
    match fs::symlink_metadata(&path) {
        Ok(meta) if !meta.file_type().is_file() => {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "symlinks and special files are not allowed in notebooks"));
        }
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut f = OpenOptions::new().read(true).append(true).create(true).open(&path)?;
    let len = f.metadata()?.len();
    let mut last = [b'\n'];
    if len > 0 {
        f.seek(SeekFrom::Start(len - 1))?;
        f.read_exact(&mut last)?;
    }
    // In one write, also the end of a line cut short.
    let start = if last[0] == b'\n' { "" } else { "\n" };
    if len.saturating_add((start.len() + lines.len()) as u64) > MAX_LOG_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "log exceeds 128 MiB"));
    }
    f.write_all(format!("{start}{lines}").as_bytes())?;
    f.sync_data()
}

/// Writes a file under another name, then gives it its own.
pub(crate) fn replace(dest: &Path, content: &mut dyn Read) -> io::Result<()> {
    let dir = dest.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid destination"))?;
    fs::create_dir_all(dir)?;
    write_atomic(dest, |file| io::copy(content, file).map(|_| ()))
}

/// Write beside the destination so even a failed export leaves the old file
/// intact. Syncthing ignores the temporary name, including for large assets.
pub fn write_atomic(dest: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let (part, mut file) = loop {
        let part = dest.with_file_name(format!(".syncthing.notation-{}-{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&part) {
            Ok(f) => break (part, f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = write(&mut file).and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| fs::rename(&part, dest));
    if result.is_err() { let _ = fs::remove_file(part); }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_logs_are_rejected_before_allocation() {
        let path = std::env::temp_dir().join(format!("notation-large-log-{}", std::process::id()));
        let f = std::fs::File::create_new(&path).unwrap();
        f.set_len((128 << 20) + 1).unwrap();
        drop(f);
        let result = super::read_log(&path);
        std::fs::remove_file(path).unwrap();
        assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::InvalidData);
    }

    #[test]
    fn failed_write_preserves_the_previous_export() {
        let dir = std::env::temp_dir().join(format!("notation-export-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("old.pdf");
        fs::write(&path, "original").unwrap();
        assert!(write_atomic(&path, |f| {
            f.write_all(b"partial")?;
            Err(io::Error::other("disk full"))
        }).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"original");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        write_atomic(&path, |f| f.write_all(b"complete")).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"complete");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_being_replaced_is_not_sent_by_syncthing() {
        struct Look<'a>(&'a Path, Vec<String>);
        impl Read for Look<'_> {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                self.1 = fs::read_dir(self.0)?.map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
                Ok(0)
            }
        }
        let dir = std::env::temp_dir().join(format!("notation-replace-{}", std::process::id()));
        let mut look = Look(&dir, Vec::new());
        replace(&dir.join("aaaa.jsonl"), &mut look).unwrap();
        assert!(look.1.iter().any(|n| n.starts_with(".syncthing.") && n.ends_with(".tmp")));
        assert!(look.1.iter().all(|n| device_of_log(n).is_none()));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }
}
