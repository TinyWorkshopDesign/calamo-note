//! Notebook package on disk: `manifest.json` plus one append-only log per device.
//! See docs/file-format.md.

use crate::ops::{parse_log, Op};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub const FORMAT_NAME: &str = "notation-notebook";
pub const FORMAT_VERSION: u32 = 1;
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
    let text = fs::read_to_string(manifest_path(dir))?;
    let m: Manifest = serde_json::from_str(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if m.format != FORMAT_NAME {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not a notation notebook"));
    }
    if m.version > FORMAT_VERSION {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "notebook written by a newer version"));
    }
    Ok(m)
}

/// Valid device ids: 1...64 characters of [A-Za-z0-9_-]. They are file names.
pub fn is_valid_device_id(d: &str) -> bool {
    !d.is_empty() && d.len() <= 64 && d.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Reads every device log. Ops whose `device` does not match the log's file name
/// are ignored: each device only ever writes its own file.
pub fn read_logs(dir: &Path) -> io::Result<Vec<(String, Vec<Op>)>> {
    read_logs_in(&dir.join(OPS_DIR))
}

/// The logs in a directory; none if it is not there.
pub fn read_logs_in<C: DeserializeOwned>(ops_dir: &Path) -> io::Result<Vec<(String, Vec<Op<C>>)>> {
    let mut out = Vec::new();
    let entries = match fs::read_dir(ops_dir) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) != Some(LOG_EXTENSION) {
            continue;
        }
        let Some(device) = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else { continue };
        if !is_valid_device_id(&device) {
            continue;
        }
        let bytes = fs::read(&path)?;
        let text = String::from_utf8_lossy(&bytes);
        let ops = parse_log(&text).into_iter().filter(|op: &Op<C>| op.device == device).collect();
        out.push((device, ops));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// Appends ops to this device's log. If the file does not end with a newline
/// (torn write), a newline is written first so the next line parses.
pub fn append_ops(dir: &Path, device: &str, ops: &[Op]) -> io::Result<()> {
    append_ops_in(&dir.join(OPS_DIR), device, ops)
}

/// The same for the log of a device in any directory, made if needed.
pub fn append_ops_in<C: Serialize>(ops_dir: &Path, device: &str, ops: &[Op<C>]) -> io::Result<()> {
    if ops.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(ops_dir)?;
    let path = ops_dir.join(format!("{device}.{LOG_EXTENSION}"));
    let mut f = OpenOptions::new().read(true).append(true).create(true).open(&path)?;
    let len = f.metadata()?.len();
    let mut buf = String::new();
    if len > 0 {
        let mut last = [0u8; 1];
        f.seek(SeekFrom::Start(len - 1))?;
        f.read_exact(&mut last)?;
        if last[0] != b'\n' {
            buf.push('\n');
        }
    }
    for op in ops {
        buf.push_str(&op.to_line());
    }
    f.write_all(buf.as_bytes())?;
    f.sync_data()
}
