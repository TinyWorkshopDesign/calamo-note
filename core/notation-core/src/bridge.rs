//! Keeps the notebooks of two folders the same, where a sync service brings one to some
//! devices and another service brings the other to the rest. See docs/file-format.md.
//!
//! One of the two is the main one: a notebook removed there is to be removed from the
//! other too, but one removed from the other comes back. Secure notebooks stay where they are.

use crate::library::LIBRARY_DIR;
use crate::store::{device_of_log, read_manifest, replace, Manifest, PACKAGE_EXTENSION};
use crate::transfer::{self, files, join_logs, merge_package};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;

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
pub struct Plan {
    pub join: Vec<Changed>,
    /// Names of the packages to be taken out of the other folder.
    pub gone: Vec<String>,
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

/// None: it is still arriving, or it is a secure one.
fn open_manifest(package: &Path) -> Option<Manifest> {
    read_manifest(package).ok().filter(|m| !m.secure)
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
    for name in here.union(&there) {
        let (a, b) = (main.join(name), copy.join(name));
        let known = state.known.get_mut(name);
        let changed = || Changed { name: name.clone(), seen: format!("{}\n{}", look(&a, true), look(&b, true)), copy: look(&b, false) };
        if there.contains(name) && open_manifest(&b).is_none() {
            continue;
        }
        if here.contains(name) {
            if open_manifest(&a).is_none() {
                continue;
            }
            let changed = changed();
            match known {
                Some(k) => {
                    k.missing = 0;
                    if k.seen != changed.seen {
                        plan.join.push(changed);
                    }
                }
                None => plan.join.push(changed),
            }
            continue;
        }
        // Still in the cloud, under the name iCloud Drive gives it.
        if main.join(format!(".{name}.icloud")).exists() {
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
    let (a, b) = (main.join(name), copy.join(name));
    if a.exists() {
        // It can have become secure since the plan was made.
        if read_manifest(&a)?.secure {
            return Ok(false);
        }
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
