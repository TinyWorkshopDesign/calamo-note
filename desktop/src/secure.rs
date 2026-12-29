//! Secure notes: the password that encrypts them, unlocking and locking. Argon2 is slow
//! on purpose, so what asks for it runs apart from the window and tells `Done`.

use crate::config::KnownVault;
use crate::lang::tr;
use crate::library::{Copied, Library};
use notation_core::vault;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

/// The shortest password that can be chosen.
pub const SHORTEST: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    /// There is no password yet.
    None,
    Locked,
    Unlocked,
}

pub fn state(library: &Library, known: Option<&KnownVault>) -> State {
    if !vault::unlocked_vaults().is_empty() {
        State::Unlocked
    } else if !library.has_secure() && known.is_none() {
        State::None
    } else {
        State::Locked
    }
}

/// The same password is typed with different characters on different systems.
fn normal(password: &str) -> String {
    password.nfc().collect()
}

/// What was done apart from the window.
pub enum Done {
    /// False: it is not the password of any of them.
    Unlocked(bool),
    /// The first password; or why it could not be set.
    VaultMade(Result<String, String>),
    PasswordChanged(Result<(), String>),
    /// Notebooks copied to another folder, of how many.
    Copying(usize, usize),
    Copied { to: PathBuf, outcome: Copied },
    /// Notebooks made secure, or not any more.
    Converted(Result<(), String>),
    /// Notebooks made of documents, or why they could not be.
    Imported(Vec<Result<PathBuf, String>>),
}

/// Vault for new secure notebooks: devices set up apart can have made more than one,
/// and the one most notebooks are in is taken.
pub fn vault_in_use(library: &Library) -> Option<String> {
    let mut used: HashMap<String, usize> = HashMap::new();
    for v in library.vaults() {
        *used.entry(v.to_owned()).or_default() += 1;
    }
    vault::unlocked_vaults().into_iter().max_by_key(|v| (used.get(v).copied().unwrap_or(0), std::cmp::Reverse(v.clone())))
}

/// The lock of a vault, to be kept in the settings.
pub fn known(vault_id: &str) -> Option<KnownVault> {
    vault::lock_of(vault_id).ok().map(|lock| KnownVault { id: vault_id.to_owned(), lock })
}

/// The vault kept in the settings. Not one without notebooks when others have some: a
/// password was chosen here before those of the other devices had arrived.
pub fn kept<'a>(library: &Library, known: Option<&'a KnownVault>) -> Option<&'a KnownVault> {
    known.filter(|k| !library.has_secure() || library.vaults().any(|v| v == k.id))
}

/// What to keep in the settings once something was unlocked. One opened for a single
/// notebook does not take the place of the one most are in.
pub fn to_keep(library: &Library, before: Option<&KnownVault>) -> Option<KnownVault> {
    let id = vault_in_use(library)?;
    let count = |id: &str| library.vaults().filter(|v| *v == id).count();
    let stays = kept(library, before).is_some_and(|k| k.id != id && count(&k.id) >= count(&id));
    if stays { None } else { known(&id) }
}

/// Notebooks can be made secure without asking for the password: it is needed only to
/// open them. Not before this computer has been given it once.
pub fn can_protect(known: Option<&KnownVault>) -> bool {
    !vault::unlocked_vaults().is_empty() || known.is_some_and(|k| vault::can_protect(&k.lock))
}

/// Tries the password on one notebook of every vault that is locked, and on the vault
/// kept in the settings: they can have the same password. Or only on the notebook `one`.
pub fn unlock(library: &Library, known: Option<&KnownVault>, one: Option<&Path>, password: &str) -> impl FnOnce() -> Done + Send + 'static {
    // Of a vault, the one with its latest password.
    let mut doors: HashMap<String, (u64, PathBuf)> = HashMap::new();
    let only = one.map(|dir| library.closed().find(|e| e.dir == dir).and_then(|e| e.vault.clone()));
    for e in library.closed().filter(|e| only.as_ref().is_none_or(|v| &e.vault == v)) {
        let Some(v) = &e.vault else { continue };
        let revision = vault::lock_revision(&e.dir).unwrap_or(0);
        let door = doors.entry(v.clone()).or_insert_with(|| (revision, e.dir.clone()));
        if revision > door.0 {
            *door = (revision, e.dir.clone());
        }
    }
    // That of a notebook counts more: the password can have been changed elsewhere.
    let lock = kept(library, known).filter(|k| one.is_none() && !doors.contains_key(&k.id)).map(|k| k.lock.clone());
    // Bound a bulk request. A specific notebook always selects its own vault.
    let mut doors: Vec<_> = doors.into_iter().collect();
    doors.sort_by(|(a, _), (b, _)| a.cmp(b));
    doors.truncate(8);
    let password = normal(password);
    move || {
        let opened = doors.iter().filter(|(_, (_, dir))| vault::unlock(dir, &password).is_ok()).count();
        let by_lock = lock.is_some_and(|l| vault::unlock_with(&l, &password).is_ok());
        Done::Unlocked(opened > 0 || by_lock)
    }
}

pub fn make(password: &str) -> impl FnOnce() -> Done + Send + 'static {
    let password = normal(password);
    move || Done::VaultMade(vault::create(&password).map_err(|e| e.to_string()))
}

/// Checks the old password and sets the new one in every vault it opens, then in the
/// notebooks of those: one that can not be reached now takes it when it is seen again.
pub fn change(old: &str, new: &str, packages: Vec<PathBuf>) -> impl FnOnce() -> Done + Send + 'static {
    let (old, new) = (normal(old), normal(new));
    move || {
        let run = || -> Result<(), String> {
            let vaults: Vec<String> = vault::unlocked_vaults().into_iter().filter(|v| vault::is_password(v, &old).unwrap_or(false)).collect();
            if vaults.is_empty() {
                return Err(tr("The current password is not right."));
            }
            for v in &vaults {
                vault::change_password(v, &new).map_err(|e| e.to_string())?;
            }
            for p in packages.iter().filter(|p| vault::is_lock_old(p)) {
                let _ = vault::update_lock(p);
            }
            Ok(())
        };
        Done::PasswordChanged(run())
    }
}

/// Forgets every key. Notebooks that are open keep theirs: they have to be closed.
pub fn lock() {
    vault::lock_all();
}
