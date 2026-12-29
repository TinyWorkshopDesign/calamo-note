//! Puts a notebook package in another place, joining it with the same notebook if
//! it is there already. Used to move notebooks between libraries, and to join the
//! copies a sync service makes when it sees a conflict. See docs/file-format.md.

use crate::recognized::RECOGNIZED_DIR;
use crate::store::{log_bytes, read_manifest, replace, LOG_EXTENSION, MANIFEST_FILE, OPS_DIR};
use crate::vault::{is_newer_lock, LOCK_FILE};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// Adds everything in the package `from` to the package `into`, made if needed.
/// `from` is not touched. Ok only if all of it was found in `into` afterwards, so
/// that `from` can be removed. After an error `into` can have part of it, which
/// does no harm: it is valid, and trying again goes on from there.
pub fn merge_package(from: &Path, into: &Path) -> io::Result<()> {
    let manifest = read_manifest(from)?;
    if same_place(from, into) {
        return Err(refused("a notebook can not be moved onto itself"));
    }
    if !into.exists() {
        // Under another name until it is complete: nobody opens half of it.
        let name = into.file_name().ok_or_else(|| refused("invalid destination"))?.to_string_lossy().into_owned();
        let partial = into.with_file_name(format!(".{name}.partial"));
        if partial.exists() {
            // Left by an attempt that did not end.
            fs::remove_dir_all(&partial)?;
        }
        add(from, &partial)?;
        check(from, &partial)?;
        return fs::rename(&partial, into);
    }
    // Check existing destination directories before writing through them.
    files(into)?;
    let there = read_manifest(into)?;
    // Nor one in clear with one that is encrypted.
    if there.id != manifest.id || there.secure != manifest.secure {
        return Err(refused("another notebook is in its place"));
    }
    add(from, into)?;
    check(from, into)
}

fn refused(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

fn same_place(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Relative paths of the files in a package, without those of the system.
/// Symlinks and non-regular entries are refused so an imported package cannot
/// copy files from outside itself.
pub(crate) fn files(dir: &Path) -> io::Result<Vec<PathBuf>> {
    fn visit(dir: &Path, at: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
        for entry in fs::read_dir(dir.join(at))? {
            let entry = entry?;
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                return Err(refused("symlinks are not allowed in notebooks"));
            }
            let path = at.join(entry.file_name());
            if kind.is_dir() {
                visit(dir, &path, out)?
            } else if kind.is_file() {
                out.push(path)
            } else {
                return Err(refused("unsupported file type in notebook"));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    visit(dir, Path::new(""), &mut out)?;
    // The manifest last: a package without it is not one yet.
    out.sort_by_key(|p| (p == Path::new(MANIFEST_FILE), p.clone()));
    Ok(out)
}

fn is_log(path: &Path) -> bool {
    path.parent().is_some_and(|d| d == Path::new(OPS_DIR) || d == Path::new(RECOGNIZED_DIR)) && path.extension().is_some_and(|e| e == LOG_EXTENSION)
}

fn open_regular(path: &Path) -> io::Result<File> {
    if !fs::symlink_metadata(path)?.file_type().is_file() {
        return Err(refused("symlinks and special files are not allowed in notebooks"));
    }
    File::open(path)
}

fn add(from: &Path, into: &Path) -> io::Result<()> {
    for path in files(from)? {
        let (source, dest) = (from.join(&path), into.join(&path));
        if !dest.exists() {
            replace(&dest, &mut open_regular(&source)?)?;
        } else if is_log(&path) {
            if let Some(joined) = join_logs(&log_bytes(&source)?, &log_bytes(&dest)?)? {
                replace(&dest, &mut joined.as_slice())?;
            }
        } else if path == Path::new(LOCK_FILE) && is_newer_lock(&source, &dest) {
            replace(&dest, &mut open_regular(&source)?)?;
        }
    }
    Ok(())
}

/// Lines of a log that are complete, without their ends.
fn lines(log: &[u8]) -> Vec<&[u8]> {
    let mut out: Vec<&[u8]> = log.split(|b| *b == b'\n').collect();
    // After the last end: nothing, or a line cut short.
    out.pop();
    out.retain(|l| !l.is_empty());
    out
}

fn lamport(line: &[u8]) -> Option<u64> {
    serde_json::from_slice::<serde_json::Value>(line).ok()?.get("lamport")?.as_u64()
}

/// The log `into` with the lines only `from` has at its end; None if it has them all.
/// Both are of one device, which numbers its operations: two different ones with the
/// same number mean that it wrote in both places, and they can not be told apart.
pub(crate) fn join_logs(from: &[u8], into: &[u8]) -> io::Result<Option<Vec<u8>>> {
    let (new, old) = (lines(from), lines(into));
    let known: HashSet<&[u8]> = old.iter().copied().collect();
    let missing: Vec<&[u8]> = new.into_iter().filter(|l| !known.contains(l)).collect();
    if missing.is_empty() {
        return Ok(None);
    }
    let numbers: HashSet<u64> = old.iter().filter_map(|l| lamport(l)).collect();
    if missing.iter().filter_map(|l| lamport(l)).any(|n| numbers.contains(&n)) {
        return Err(refused("the two copies of this notebook were changed separately on this device"));
    }
    let size: usize = old.iter().chain(&missing).map(|line| line.len() + 1).sum();
    if size as u64 > crate::store::MAX_LOG_BYTES { return Err(refused("merged log exceeds 128 MiB")); }
    let mut out = Vec::with_capacity(size);
    for line in old.into_iter().chain(missing) {
        out.extend_from_slice(line);
        out.push(b'\n');
    }
    Ok(Some(out))
}

/// Whether everything in the package `from` is also in `into`.
pub(crate) fn has_all(from: &Path, into: &Path) -> bool {
    files(into).is_ok() && check(from, into).is_ok()
}

/// Ok if everything in `from` is in `into`.
fn check(from: &Path, into: &Path) -> io::Result<()> {
    for path in files(from)? {
        let (a, b) = (from.join(&path), into.join(&path));
        let complete = if is_log(&path) {
            join_logs(&log_bytes(&a)?, &log_bytes(&b)?)?.is_none()
        } else if path == Path::new(LOCK_FILE) {
            // The password can have been changed in one of the two.
            !is_newer_lock(&a, &b)
        } else {
            same_content(&a, &b)?
        };
        if !complete {
            return Err(refused(&format!("{} is different in the two places", path.display())));
        }
    }
    Ok(())
}

/// Documents can be large: compared a part at a time.
fn same_content(a: &Path, b: &Path) -> io::Result<bool> {
    let (mut a, mut b) = (open_regular(a)?, open_regular(b)?);
    if a.metadata()?.len() != b.metadata()?.len() {
        return Ok(false);
    }
    let (mut x, mut y) = (vec![0; 1 << 16], vec![0; 1 << 16]);
    loop {
        let n = a.read(&mut x)?;
        if n == 0 {
            return Ok(true);
        }
        b.read_exact(&mut y[..n])?;
        if x[..n] != y[..n] {
            return Ok(false);
        }
    }
}
