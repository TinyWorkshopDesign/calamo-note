//! What belongs to the whole collection of notebooks rather than to one of them:
//! the folders, with their color and symbol, also when they are empty.
//!
//! Kept next to the notebooks as one append-only log per device, merged like
//! those of a notebook. See docs/file-format.md.

use crate::notebook::now_ms;
use crate::ops::Op;
use crate::store;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

/// Directory of the logs, beside the notebook packages.
pub const LIBRARY_DIR: &str = "library";

/// Folders are paths, `Parent/Child`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum LibraryChange {
    /// Lists a folder even if no notebook is in it, or stops doing so.
    SetFolderListed { folder: String, listed: bool },
    /// `color`: `#rrggbb`; `symbol`: a name, see docs/file-format.md. Empty: default.
    SetFolderStyle {
        folder: String,
        #[serde(default)]
        color: String,
        #[serde(default)]
        symbol: String,
    },
}

impl LibraryChange {
    fn folder(&self) -> &str {
        match self {
            LibraryChange::SetFolderListed { folder, .. } | LibraryChange::SetFolderStyle { folder, .. } => folder,
        }
    }
}

/// A folder that was listed or styled at some time.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Folder {
    pub path: String,
    pub listed: bool,
    pub color: String,
    pub symbol: String,
}

/// No empty names, dot segments, control characters, or surrounding spaces.
pub fn is_valid_folder(path: &str) -> bool {
    path.split('/').all(|name| !name.is_empty() && name != "." && name != ".." && name.trim() == name && !name.chars().any(char::is_control))
}

/// Every folder in the logs, by path, and the highest clock seen.
fn read(root: &Path) -> io::Result<(Vec<Folder>, u64)> {
    let mut ops: Vec<Op<LibraryChange>> = store::read_logs_in(&root.join(LIBRARY_DIR))?.into_iter().flat_map(|(_, ops)| ops).collect();
    ops.sort_by(|a, b| a.cmp_order(b));
    // Applied in order, so the last change of each property wins.
    let mut folders: BTreeMap<String, Folder> = BTreeMap::new();
    for change in ops.iter().flat_map(|op| &op.changes).filter(|c| is_valid_folder(c.folder())) {
        let path = change.folder().to_owned();
        let f = folders.entry(path.clone()).or_insert(Folder { path, listed: false, color: String::new(), symbol: String::new() });
        match change {
            LibraryChange::SetFolderListed { listed, .. } => f.listed = *listed,
            LibraryChange::SetFolderStyle { color, symbol, .. } => (f.color, f.symbol) = (color.clone(), symbol.clone()),
        }
    }
    Ok((folders.into_values().collect(), ops.last().map_or(0, |op| op.lamport)))
}

/// Every folder that was listed or styled, by path.
pub fn folders(root: &Path) -> io::Result<Vec<Folder>> {
    Ok(read(root)?.0)
}

/// Writes changes to this device's log as one operation.
pub fn change(root: &Path, device: &str, changes: Vec<LibraryChange>) -> io::Result<()> {
    if !store::is_valid_device_id(device) || !changes.iter().all(|c| is_valid_folder(c.folder())) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid device or folder"));
    }
    if changes.is_empty() {
        return Ok(());
    }
    let (_, clock) = read(root)?;
    let op = Op { lamport: clock + 1, device: device.to_owned(), time: now_ms(), changes, tables: Vec::new() };
    store::append_ops_in(&root.join(LIBRARY_DIR), device, &[op])
}
