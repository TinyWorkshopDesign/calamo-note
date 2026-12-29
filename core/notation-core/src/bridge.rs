//! Keeps the notebooks of two folders the same, where a sync service brings one to some
//! devices and another service brings the other to the rest. See docs/file-format.md.
//!
//! One of the two is the main one: a notebook removed there is to be removed from the
//! other too, but one removed from the other comes back. Secure notebooks are brought as
//! they are, encrypted; the one a notebook was before it was made secure is not left in
//! clear in either folder (`is_replaced`).

use crate::library::LIBRARY_DIR;
use crate::store::{device_of_log, log_files, read_log, read_manifest, replace, Manifest, Replaced, ASSETS_DIR, OPS_DIR, PACKAGE_EXTENSION};
use crate::transfer::{self, files, join_logs, merge_package};
use crate::vault::LOCK_FILE;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// A notebook has to be missing from the main folder this long: services take folders
/// away and bring them back, one notebook at a time, when an account or a disk changes.
pub const MISSING_MS: u64 = 60 * 60 * 1000;

/// What is remembered of the notebooks that were in both folders.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    main: String,
    copy: String,
    known: BTreeMap<String, Known>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Known {
    /// `look` of both when they were last joined.
    seen: String,
    /// `sizes` of the one in the other folder.
    copy: String,
    /// Since when it is missing from the main folder; 0: it is there.
    missing: u64,
}

/// A notebook that changed in one of the folders.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Changed {
    /// Of the package.
    pub name: String,
    /// To be given to `joined`.
    pub seen: String,
    pub copy: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub join: Vec<Changed>,
    /// Names of the packages to be taken out of the other folder.
    pub gone: Vec<String>,
    /// To be removed from the other folder at once and for good: all that is in them is in
    /// the notebooks made of them, in both folders.
    pub replaced: Vec<String>,
    /// The same in the main folder, after they were removed from the other: they were made
    /// secure there. Where they can be found again, as what is encrypted can not be read here.
    pub replaced_main: Vec<String>,
}

/// Names and sizes of the files of a package, with their dates if asked.
fn look(dir: &Path, dates: bool) -> String {
    let mut out = String::new();
    for path in files(dir).unwrap_or_default() {
        let Ok(m) = fs::metadata(dir.join(&path)) else { continue };
        out += &format!("{}:{}", path.display(), m.len());
        if dates {
            let date = m.modified().ok().and_then(|d| d.duration_since(std::time::UNIX_EPOCH).ok());
            out += &format!(":{}", date.map_or(0, |d| d.as_nanos()));
        }
        out.push('\n');
    }
    out
}

fn packages(root: &Path) -> io::Result<BTreeSet<String>> {
    let mut out = BTreeSet::new();
    for entry in fs::read_dir(root)? {
        let Ok(name) = entry?.file_name().into_string() else { continue };
        if !name.starts_with('.') && Path::new(&name).extension().is_some_and(|e| e == PACKAGE_EXTENSION) {
            out.insert(name);
        }
    }
    Ok(out)
}

/// None: it is still arriving.
fn arrived(package: &Path) -> Option<Manifest> {
    read_manifest(package).ok().filter(|m| m.secure == package.join(LOCK_FILE).exists())
}

/// The numbers of the operations in the logs of a notebook, which can be read also if it
/// is encrypted. None if there is something else in them.
fn numbers(package: &Path) -> Option<BTreeMap<String, BTreeSet<u64>>> {
    let mut out: BTreeMap<String, BTreeSet<u64>> = BTreeMap::new();
    for (device, files) in log_files(&package.join(OPS_DIR)).ok()? {
        let numbers = out.entry(device).or_default();
        for path in files {
            for line in read_log(&path).ok()??.lines().filter(|l| !l.is_empty()) {
                numbers.insert(serde_json::from_str::<serde_json::Value>(line).ok()?.get("lamport")?.as_u64()?);
            }
        }
    }
    Some(out)
}

/// Whether all that is in the notebook `old` is in `new`, which was made of it: nothing
/// was written in it since, and `new` is not still arriving.
fn is_replaced(old: &Path, new: &Path, by: &Replaced) -> bool {
    let (Some(before), Some(after)) = (numbers(old), numbers(new)) else { return false };
    let has_logs = before.iter().all(|(device, numbers)| {
        let last = by.last.get(device).copied().unwrap_or(0);
        numbers.iter().all(|n| *n <= last && after.get(device).is_some_and(|a| a.contains(n)))
    });
    let assets = |package: &Path| -> Option<Vec<PathBuf>> { Some(files(package).ok()?.into_iter().filter(|p| p.starts_with(ASSETS_DIR)).collect()) };
    let (Some(before), Some(after)) = (assets(old), assets(new)) else { return false };
    has_logs && before.iter().all(|p| after.contains(p))
}

fn save(state: &State, file: &Path) -> io::Result<()> {
    replace(file, &mut serde_json::to_vec(state)?.as_slice())
}

/// State of these two folders; a new one if others were joined before.
fn load(main: &Path, copy: &Path, file: &Path) -> io::Result<State> {
    let (main, copy) = (main.canonicalize()?, copy.canonicalize()?);
    if main.starts_with(&copy) || copy.starts_with(&main) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "one folder is inside the other"));
    }
    let (main, copy) = (main.to_string_lossy().into_owned(), copy.to_string_lossy().into_owned());
    let old: State = match fs::read(file) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => State::default(),
        Err(e) => return Err(e),
    };
    Ok(if old.main == main && old.copy == copy { old } else { State { main, copy, ..Default::default() } })
}

/// What there is to do. `now`: milliseconds since 1970.
pub fn plan(main: &Path, copy: &Path, state_file: &Path, now: u64) -> io::Result<Plan> {
    let mut state = load(main, copy, state_file)?;
    let (here, there) = (packages(main)?, packages(copy)?);
    let before = serde_json::to_string(&state)?;
    let mut plan = Plan::default();
    state.known.retain(|name, _| here.contains(name) || there.contains(name));
    // Those made of others, by the id of the other.
    let mut made: BTreeMap<String, (&String, Replaced)> = BTreeMap::new();
    for name in here.union(&there) {
        let manifest = [main, copy].into_iter().find_map(|root| arrived(&root.join(name)));
        if let Some(by) = manifest.and_then(|m| m.replaces) {
            made.insert(by.id.clone(), (name, by));
        }
    }
    for name in here.union(&there) {
        let (a, b) = (main.join(name), copy.join(name));
        let old = if here.contains(name) { &a } else { &b };
        if let Some((new, by)) = arrived(old).and_then(|m| made.get(&m.id)) {
            let has = |root: &Path| arrived(&root.join(new)).is_some() && [(&a, &here), (&b, &there)].iter().all(|(old, all)| !all.contains(name) || is_replaced(old, &root.join(new), by));
            let (in_main, in_copy) = (has(main), has(copy));
            if in_main && in_copy {
                let list = if there.contains(name) { &mut plan.replaced } else { &mut plan.replaced_main };
                list.push(name.clone());
            }
            // In one only: the new one gets to the other folder first.
            if in_main || in_copy {
                continue;
            }
        }
        let changed = || Changed {
            name: name.clone(),
            seen: format!("{}\n{}", look(&a, true), look(&b, true)),
            // A first copy will have the source files. Do not count the copy
            // itself as a remote edit if the original disappears before the next pass.
            copy: look(if there.contains(name) { &b } else { &a }, false),
        };
        // An incomplete package or an iCloud placeholder interrupts the
        // absence just as a fully downloaded notebook does.
        if here.contains(name) || main.join(format!(".{name}.icloud")).try_exists()? {
            if let Some(k) = state.known.get_mut(name) {
                k.missing = 0;
            }
            if !here.contains(name) {
                continue;
            }
        }
        let known = state.known.get_mut(name);
        if there.contains(name) && arrived(&b).is_none() {
            continue;
        }
        if here.contains(name) {
            if arrived(&a).is_none() {
                continue;
            }
            let changed = changed();
            match known {
                Some(k) => {
                    if k.seen != changed.seen {
                        plan.join.push(changed);
                    }
                }
                None => plan.join.push(changed),
            }
            continue;
        }
        match known {
            // Not written in since: it was removed from the main folder.
            Some(k) if k.copy == look(&b, false) => {
                if here.is_empty() {
                    // More likely the whole folder that is away.
                    k.missing = 0;
                } else if k.missing == 0 || k.missing > now {
                    k.missing = now;
                } else if now - k.missing >= MISSING_MS {
                    plan.gone.push(name.clone());
                }
            }
            _ => plan.join.push(changed()),
        }
    }
    if serde_json::to_string(&state)? != before {
        save(&state, state_file)?;
    }
    Ok(plan)
}

/// Brings to the other folder what a notebook has in the main one. True if there is also
/// something to bring back, with `merge_package`.
pub fn bring(main: &Path, copy: &Path, name: &str) -> io::Result<bool> {
    let mut parts = Path::new(name).components();
    match (parts.next(), parts.next()) {
        (Some(std::path::Component::Normal(_)), None) if !name.starts_with('.') => {}
        _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid package name")),
    }
    let (a, b) = (main.join(name), copy.join(name));
    if a.exists() {
        merge_package(&a, &b)?;
    }
    Ok(!transfer::has_all(&b, &a))
}

/// The two copies of a notebook are the same, as they were when the plan was made.
pub fn joined(main: &Path, copy: &Path, state_file: &Path, changed: &Changed) -> io::Result<()> {
    let mut state = load(main, copy, state_file)?;
    state.known.insert(changed.name.clone(), Known { seen: changed.seen.clone(), copy: changed.copy.clone(), missing: 0 });
    save(&state, state_file)
}

/// Adds the folders listed beside the notebooks of `from` to those of `into`. True if
/// there were some to add; with `only_look` they are not.
pub fn bring_library(from: &Path, into: &Path, only_look: bool) -> io::Result<bool> {
    let (from, into) = (from.join(LIBRARY_DIR), into.join(LIBRARY_DIR));
    let entries = match fs::read_dir(&from) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    let mut added = false;
    for entry in entries {
        let name = entry?.file_name();
        if name.to_str().and_then(device_of_log).is_none() {
            continue;
        }
        let dest = into.join(&name);
        let old = if dest.exists() { fs::read(&dest)? } else { Vec::new() };
        if let Some(joined) = join_logs(&fs::read(from.join(&name))?, &old)? {
            added = true;
            if !only_look {
                replace(&dest, &mut joined.as_slice())?;
            }
        }
    }
    Ok(added)
}
