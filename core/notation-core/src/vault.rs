//! Secure notebooks: everything in the package but its id and date is encrypted.
//!
//! A vault has a random key, itself encrypted with a password. Each secure notebook
//! has a key of its own, encrypted with that of its vault, and carries both in
//! `lock.json`: a package can be opened anywhere with the password alone. Vault keys
//! are kept in memory while unlocked, for all the notebooks opened meanwhile.
//! A vault also has a public key, with which a notebook can be made secure while the
//! vault is locked: only its password opens it afterwards. Title, folder, cover and the
//! like are also written in clear, for the list to show and change them while locked.
//! Algorithms: Argon2id, XChaCha20-Poly1305, X25519 and BLAKE2b. See docs/file-format.md.

use crate::ops::{Change, Op};
use crate::store::{self, Manifest, ASSETS_DIR, OPS_DIR};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::prelude::{Engine, BASE64_STANDARD};
use blake2::digest::consts::U32;
use blake2::{Blake2b, Digest};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroizing;

pub const LOCK_FILE: &str = "lock.json";
const KEY: usize = 32;
const NONCE: usize = 24;
const TAG: usize = 16;

/// First bytes of an encrypted document, then the first 16 of its nonces.
const ASSET_MAGIC: &[u8; 8] = b"NTSEAL1\n";
const ASSET_CHUNK: usize = 1 << 20;

/// Key of a vault or of a notebook, erased from memory with the last copy.
#[derive(Clone)]
pub struct Key(Arc<Zeroizing<[u8; KEY]>>);

impl Key {
    fn random() -> io::Result<Key> {
        let mut k = Zeroizing::new([0; KEY]);
        fill(&mut *k)?;
        Ok(Key(Arc::new(k)))
    }

    fn from_slice(bytes: &[u8]) -> io::Result<Key> {
        let k: [u8; KEY] = bytes.try_into().map_err(|_| invalid("invalid key"))?;
        Ok(Key(Arc::new(Zeroizing::new(k))))
    }

    fn cipher(&self) -> XChaCha20Poly1305 {
        XChaCha20Poly1305::new((&**self.0).into())
    }

    /// Random nonce, then the encrypted text. `about` is not in it but has to be the same to open it.
    pub(crate) fn seal(&self, text: &[u8], about: &str) -> io::Result<Vec<u8>> {
        let mut nonce = [0; NONCE];
        fill(&mut nonce)?;
        let mut out = nonce.to_vec();
        out.extend(self.encrypt(&nonce, text, about)?);
        Ok(out)
    }

    pub(crate) fn open(&self, sealed: &[u8], about: &str) -> Option<Zeroizing<Vec<u8>>> {
        let (nonce, text) = sealed.split_at_checked(NONCE)?;
        self.decrypt(nonce.try_into().ok()?, text, about)
    }

    fn encrypt(&self, nonce: &[u8; NONCE], text: &[u8], about: &str) -> io::Result<Vec<u8>> {
        self.cipher().encrypt(&XNonce::from(*nonce), Payload { msg: text, aad: about.as_bytes() }).map_err(|_| invalid("encryption failed"))
    }

    fn decrypt(&self, nonce: &[u8; NONCE], text: &[u8], about: &str) -> Option<Zeroizing<Vec<u8>>> {
        self.cipher().decrypt(&XNonce::from(*nonce), Payload { msg: text, aad: about.as_bytes() }).ok().map(Zeroizing::new)
    }
}

/// How the key of a vault is encrypted with its password.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Wrap {
    vault: String,
    /// When the password was set, in milliseconds since 1970: the latest counts.
    revision: u64,
    kdf: Kdf,
    vault_key: String,
    /// All of the above, sealed with the key of the vault: a damaged or false copy is
    /// recognized before it takes the place of the good ones.
    proof: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Kdf {
    name: String,
    /// In KiB.
    memory: u32,
    passes: u32,
    lanes: u32,
    salt: String,
}

/// `lock.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Lock {
    #[serde(flatten)]
    wrap: Wrap,
    /// If the notebook was made secure while the vault was locked: with this public key
    /// and the secret one of the vault, the key `notebook_key` is sealed with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sender: Option<String>,
    notebook_key: String,
}

/// What a device keeps of a vault in its settings: nothing opens with it alone.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Known {
    #[serde(flatten)]
    wrap: Wrap,
    /// To make notebooks secure while it is locked. It comes from the vault itself when
    /// it was unlocked, never from a file others can write.
    #[serde(default)]
    public_key: Option<String>,
}

/// What a device keeps in its keychain to unlock without the password.
#[derive(Serialize, Deserialize)]
struct Secret {
    key: String,
    #[serde(flatten)]
    wrap: Wrap,
}

struct Unlocked {
    key: Key,
    wrap: Wrap,
}

static UNLOCKED: Mutex<BTreeMap<String, Unlocked>> = Mutex::new(BTreeMap::new());

fn unlocked() -> MutexGuard<'static, BTreeMap<String, Unlocked>> {
    UNLOCKED.lock().unwrap_or_else(|e| e.into_inner())
}

fn fill(bytes: &mut [u8]) -> io::Result<()> {
    getrandom::fill(bytes).map_err(|e| io::Error::other(e.to_string()))
}

fn invalid(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

fn is_locked() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "this notebook is locked")
}

fn decode(s: &str) -> io::Result<Vec<u8>> {
    BASE64_STANDARD.decode(s).map_err(|_| invalid("damaged lock"))
}

// MARK: - Public key

fn digest(parts: &[&[u8]]) -> Zeroizing<[u8; KEY]> {
    let mut hash = Blake2b::<U32>::new();
    for p in parts {
        hash.update(p);
    }
    Zeroizing::new(hash.finalize().into())
}

/// The secret half of the pair of a vault, made of its key.
fn secret_of(vault: &Key) -> StaticSecret {
    StaticSecret::from(*digest(&[b"notation-vault-pair:", &vault.0[..]]))
}

/// Key two halves have in common.
fn shared(secret: &StaticSecret, other: &PublicKey, sender: &PublicKey, vault: &PublicKey) -> io::Result<Key> {
    let common = secret.diffie_hellman(other);
    if !common.was_contributory() {
        return Err(invalid("damaged lock"));
    }
    Ok(Key(Arc::new(digest(&[b"notation-sender:", common.as_bytes(), sender.as_bytes(), vault.as_bytes()]))))
}

fn public_key(text: &str) -> io::Result<PublicKey> {
    let bytes: [u8; KEY] = decode(text)?.try_into().map_err(|_| invalid("damaged lock"))?;
    Ok(PublicKey::from(bytes))
}

// MARK: - Password

impl Kdf {
    fn new() -> io::Result<Kdf> {
        let mut salt = [0; 16];
        fill(&mut salt)?;
        // Tests would take minutes with the real cost.
        let memory = if cfg!(test) { 64 } else { 64 << 10 };
        Ok(Kdf { name: "argon2id".into(), memory, passes: 3, lanes: 1, salt: BASE64_STANDARD.encode(salt) })
    }

    fn key(&self, password: &str) -> io::Result<Key> {
        // A file from elsewhere must not exhaust memory (e.g. on mobile) or stall forever.
        if self.name != "argon2id" || self.memory > 256 << 10 || self.passes > 8 || self.lanes > 8 {
            return Err(invalid("this lock is not supported"));
        }
        let params = Params::new(self.memory, self.passes, self.lanes, Some(KEY)).map_err(|e| invalid(&e.to_string()))?;
        let mut out = Zeroizing::new([0; KEY]);
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(password.as_bytes(), &decode(&self.salt)?, &mut *out)
            .map_err(|e| invalid(&e.to_string()))?;
        Ok(Key(Arc::new(out)))
    }
}

impl Wrap {
    fn new(vault: &str, key: &Key, password: &str, after: u64) -> io::Result<Wrap> {
        if password.is_empty() {
            return Err(invalid("the password is empty"));
        }
        let kdf = Kdf::new()?;
        let vault_key = BASE64_STANDARD.encode(kdf.key(password)?.seal(&key.0[..], &Self::about(vault))?);
        let mut wrap = Wrap { vault: vault.into(), revision: crate::notebook::now_ms().max(after.saturating_add(1)), kdf, vault_key, proof: String::new() };
        wrap.proof = BASE64_STANDARD.encode(key.seal(&[], &wrap.contents())?);
        Ok(wrap)
    }

    fn contents(&self) -> String {
        let k = &self.kdf;
        format!("notation-lock:{}:{}:{}:{}:{}:{}:{}:{}", self.vault, self.revision, k.name, k.memory, k.passes, k.lanes, k.salt, self.vault_key)
    }

    fn is_well_formed(&self) -> bool {
        let k = &self.kdf;
        k.name == "argon2id"
            && k.memory > 0
            && k.memory <= 256 << 10
            && k.passes > 0
            && k.passes <= 8
            && k.lanes > 0
            && k.lanes <= 8
            && ![&self.vault, &k.name, &k.salt, &self.vault_key].iter().any(|field| field.contains(':'))
            && decode(&k.salt).is_ok_and(|b| !b.is_empty())
            && decode(&self.vault_key).is_ok_and(|b| b.len() >= NONCE + KEY + TAG)
            && decode(&self.proof).is_ok_and(|b| b.len() >= NONCE + TAG)
    }

    fn is_genuine(&self, key: &Key) -> bool {
        // Preserve the on-disk proof format, but require unambiguous fields.
        if [&self.vault, &self.kdf.name, &self.kdf.salt, &self.vault_key].iter().any(|field| field.contains(':')) {
            return false;
        }
        decode(&self.proof).is_ok_and(|p| key.open(&p, &self.contents()).is_some())
    }

    fn about(vault: &str) -> String {
        format!("notation-vault:{vault}")
    }

    fn open(&self, password: &str) -> io::Result<Key> {
        let key = self.kdf.key(password)?.open(&decode(&self.vault_key)?, &Self::about(&self.vault));
        Key::from_slice(&key.ok_or_else(|| io::Error::new(io::ErrorKind::PermissionDenied, "wrong password"))?)
    }
}

/// Makes a vault with a password, unlocked; returns its id. Passwords are UTF-8 in
/// normalization form C, which is up to the caller.
pub fn create(password: &str) -> io::Result<String> {
    let mut id = [0u8; 8];
    fill(&mut id)?;
    let id: String = id.iter().map(|b| format!("{b:02x}")).collect();
    let key = Key::random()?;
    let wrap = Wrap::new(&id, &key, password, 0)?;
    unlocked().insert(id.clone(), Unlocked { key, wrap });
    Ok(id)
}

/// Unlocks the vault of a secure notebook, and with it all of its notebooks.
pub fn unlock(package: &Path, password: &str) -> io::Result<String> {
    let lock = read_lock(package)?;
    let key = lock.wrap.open(password)?;
    // Does it open this notebook too?
    notebook_key_in(&lock, &key, &store::read_manifest(package)?.id)?;
    let id = lock.wrap.vault.clone();
    keep(key, lock.wrap)?;
    Ok(id)
}

/// The lock of an unlocked vault, without its key: what `unlock_with` needs with the
/// password, and `protect_locked` without it. For a vault that has no notebooks yet,
/// which would be forgotten, and to make notebooks secure without asking.
pub fn lock_of(vault: &str) -> io::Result<String> {
    let all = unlocked();
    let u = all.get(vault).ok_or_else(is_locked)?;
    let public_key = Some(BASE64_STANDARD.encode(PublicKey::from(&secret_of(&u.key)).as_bytes()));
    Ok(serde_json::to_string(&Known { wrap: u.wrap.clone(), public_key }).expect("lock serializes"))
}

/// Whether notebooks can be made secure with this lock while its vault is locked. One
/// kept by an older version can not.
pub fn can_protect(lock: &str) -> bool {
    serde_json::from_str::<Known>(lock).is_ok_and(|k| k.public_key.is_some_and(|p| public_key(&p).is_ok()))
}

pub fn unlock_with(lock: &str, password: &str) -> io::Result<String> {
    let wrap: Wrap = serde_json::from_str(lock).map_err(|_| invalid("damaged lock"))?;
    let key = wrap.open(password)?;
    let id = wrap.vault.clone();
    keep(key, wrap)?;
    Ok(id)
}

fn keep(key: Key, wrap: Wrap) -> io::Result<()> {
    if !wrap.is_genuine(&key) {
        return Err(invalid("damaged lock"));
    }
    let mut all = unlocked();
    match all.get(&wrap.vault) {
        Some(u) if u.key.0 != key.0 => return Err(invalid("damaged lock")),
        // Of two passwords the last one set is kept.
        Some(u) if u.wrap.revision > wrap.revision => {}
        _ => {
            all.insert(wrap.vault.clone(), Unlocked { key, wrap });
        }
    }
    Ok(())
}

/// Ids of the vaults that are unlocked.
pub fn unlocked_vaults() -> Vec<String> {
    unlocked().keys().cloned().collect()
}

/// Forgets every key. Notebooks that are open keep theirs until they are closed.
pub fn lock_all() {
    unlocked().clear();
}

/// What unlocks a vault without its password, to be kept in the system's keychain.
pub fn secret(vault: &str) -> io::Result<String> {
    let all = unlocked();
    let u = all.get(vault).ok_or_else(is_locked)?;
    let s = Secret { key: BASE64_STANDARD.encode(&u.key.0[..]), wrap: u.wrap.clone() };
    Ok(serde_json::to_string(&s).expect("secret serializes"))
}

pub fn restore(secret: &str) -> io::Result<String> {
    let s: Secret = serde_json::from_str(secret).map_err(|_| invalid("damaged key"))?;
    let key = Key::from_slice(&Zeroizing::new(decode(&s.key)?))?;
    let id = s.wrap.vault.clone();
    keep(key, s.wrap)?;
    Ok(id)
}

/// Whether this is the password of an unlocked vault.
pub fn is_password(vault: &str, password: &str) -> io::Result<bool> {
    let wrap = unlocked().get(vault).ok_or_else(is_locked)?.wrap.clone();
    match wrap.open(password) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => Ok(false),
        Err(e) => Err(e),
    }
}

/// Sets another password. Notebooks take it with `update_lock`; until then they
/// open with the old one too.
pub fn change_password(vault: &str, password: &str) -> io::Result<()> {
    let (key, after) = {
        let all = unlocked();
        let u = all.get(vault).ok_or_else(is_locked)?;
        (u.key.clone(), u.wrap.revision)
    };
    let wrap = Wrap::new(vault, &key, password, after)?;
    keep(key, wrap)
}

// MARK: - Packages

fn read_lock(package: &Path) -> io::Result<Lock> {
    let bytes = store::read_regular_limited(&package.join(LOCK_FILE), store::MAX_META_BYTES, "lock")?;
    serde_json::from_slice(&bytes).map_err(|_| invalid("damaged lock"))
}

fn write_lock(package: &Path, lock: &Lock) -> io::Result<()> {
    let text = serde_json::to_string_pretty(lock).expect("lock serializes") + "\n";
    store::replace(&package.join(LOCK_FILE), &mut text.as_bytes())
}

/// When the password of a secure notebook was set: of several of a vault, the latest
/// has the one in use.
pub fn lock_revision(package: &Path) -> io::Result<u64> {
    Ok(read_lock(package)?.wrap.revision)
}

/// Vault of a secure notebook; None if it is not one.
pub fn vault_of(package: &Path) -> io::Result<Option<String>> {
    if store::read_manifest(package)?.secure { Ok(Some(read_lock(package)?.wrap.vault)) } else { Ok(None) }
}

fn about_notebook(id: &str) -> String {
    format!("notation-notebook:{id}")
}

fn notebook_key_in(lock: &Lock, vault: &Key, id: &str) -> io::Result<Key> {
    let common = match &lock.sender {
        Some(sender) => {
            let (secret, sender) = (secret_of(vault), public_key(sender)?);
            Some(shared(&secret, &sender, &sender, &PublicKey::from(&secret))?)
        }
        None => None,
    };
    let key = common.as_ref().unwrap_or(vault).open(&decode(&lock.notebook_key)?, &about_notebook(id));
    Key::from_slice(&key.ok_or_else(|| invalid("damaged lock"))?)
}

/// Key of a notebook; None if it is not a secure one.
pub fn notebook_key(package: &Path, manifest: &Manifest) -> io::Result<Option<Key>> {
    if !manifest.secure {
        // Never write in clear what was secure.
        return if package.join(LOCK_FILE).exists() { Err(invalid("damaged notebook")) } else { Ok(None) };
    }
    let lock = read_lock(package)?;
    let vault = unlocked().get(&lock.wrap.vault).map(|u| u.key.clone()).ok_or_else(is_locked)?;
    let key = notebook_key_in(&lock, &vault, &manifest.id)?;
    // The password may have been changed on another device. If this lock is damaged,
    // the notebook opens all the same and the lock is left where it is.
    let _ = keep(vault, lock.wrap);
    Ok(Some(key))
}

/// Writes the lock of a new notebook of an unlocked vault.
pub fn make_lock(package: &Path, id: &str, vault: &str) -> io::Result<Key> {
    let (vault, wrap) = {
        let all = unlocked();
        let u = all.get(vault).ok_or_else(is_locked)?;
        (u.key.clone(), u.wrap.clone())
    };
    let key = Key::random()?;
    let notebook_key = BASE64_STANDARD.encode(vault.seal(&key.0[..], &about_notebook(id))?);
    write_lock(package, &Lock { wrap, sender: None, notebook_key })?;
    Ok(key)
}

/// The same with the lock kept of a vault (`lock_of`), that can be locked.
fn make_lock_left(package: &Path, id: &str, known: &str) -> io::Result<Key> {
    let known: Known = serde_json::from_str(known).map_err(|_| invalid("damaged lock"))?;
    let vault = public_key(&known.public_key.ok_or_else(is_locked)?)?;
    let mut secret = Zeroizing::new([0; KEY]);
    fill(&mut *secret)?;
    let secret = StaticSecret::from(*secret);
    let sender = PublicKey::from(&secret);
    let key = Key::random()?;
    let notebook_key = BASE64_STANDARD.encode(shared(&secret, &vault, &sender, &vault)?.seal(&key.0[..], &about_notebook(id))?);
    write_lock(package, &Lock { wrap: known.wrap, sender: Some(BASE64_STANDARD.encode(sender.as_bytes())), notebook_key })?;
    Ok(key)
}

/// Whether a notebook still has an older password than its vault.
pub fn is_lock_old(package: &Path) -> bool {
    let Ok(lock) = read_lock(package) else { return false };
    unlocked().get(&lock.wrap.vault).is_some_and(|u| u.wrap.revision > lock.wrap.revision)
}

/// Gives a notebook the last password of its vault. True if it had another.
pub fn update_lock(package: &Path) -> io::Result<bool> {
    let mut lock = read_lock(package)?;
    let wrap = unlocked().get(&lock.wrap.vault).ok_or_else(is_locked)?.wrap.clone();
    if wrap.revision <= lock.wrap.revision {
        return Ok(false);
    }
    lock.wrap = wrap;
    write_lock(package, &lock)?;
    Ok(true)
}

/// Of two copies of a lock, whether the first has a later password.
pub(crate) fn is_newer_lock(a: &Path, b: &Path) -> bool {
    let read = |p: &Path| {
        store::read_regular_limited(p, store::MAX_META_BYTES, "lock")
            .ok()
            .and_then(|t| serde_json::from_slice::<Lock>(&t).ok())
    };
    let accepts = |lock: &Lock| {
        if !lock.wrap.is_well_formed() {
            return false;
        }
        match unlocked().get(&lock.wrap.vault) {
            Some(u) => lock.wrap.is_genuine(&u.key),
            None => true,
        }
    };
    match (read(a), read(b)) {
        (Some(a), Some(b)) => {
            a.wrap.vault == b.wrap.vault && a.notebook_key == b.notebook_key && a.wrap.revision > b.wrap.revision && accepts(&a)
        }
        (Some(a), None) => accepts(&a),
        (None, _) => false,
    }
}

// MARK: - Logs

/// A line of an encrypted log. The number stays readable: copies of a notebook can
/// be joined without its key.
#[derive(Serialize, Deserialize)]
struct SealedOp {
    lamport: u64,
    /// Absent: written while the notebook was locked, `listed` is all there is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sealed: Option<String>,
    /// When it was written, if not sealed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    time: Option<u64>,
    /// Those of its changes that the list shows, in clear (`Change::LISTED`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    listed: Vec<Value>,
}

impl SealedOp {
    /// The line it would be in a log in clear, of what is listed only: anything else
    /// there was put by someone without the key.
    fn listed_line(self, device: &str) -> Option<String> {
        let changes: Vec<Value> = self.listed.into_iter().filter(is_listed).collect();
        (!changes.is_empty()).then(|| json!({ "lamport": self.lamport, "device": device, "time": self.time.unwrap_or(0), "changes": changes }).to_string())
    }
}

fn is_listed(change: &Value) -> bool {
    change["type"].as_str().is_some_and(|t| Change::LISTED.contains(&t))
}

fn changes_of(line: &Value) -> Vec<Value> {
    line["changes"].as_array().cloned().unwrap_or_default()
}

fn about_op(device: &str, lamport: u64) -> String {
    format!("notation-op:{device}:{lamport}")
}

/// A line of a log, encrypted; without the line end, like what it returns.
pub(crate) fn seal_line(key: &Key, device: &str, lamport: u64, line: &str) -> io::Result<String> {
    let sealed = Some(BASE64_STANDARD.encode(key.seal(line.as_bytes(), &about_op(device, lamport))?));
    // Most lines are ink: not read again to find that there is nothing to list.
    let listed = if Change::LISTED.iter().any(|t| line.contains(t)) {
        serde_json::from_str::<Value>(line).map(|l| changes_of(&l).into_iter().filter(is_listed).collect()).unwrap_or_default()
    } else {
        Vec::new()
    };
    Ok(serde_json::to_string(&SealedOp { lamport, sealed, time: None, listed }).expect("line serializes"))
}

/// A line written without the key; only of what is listed.
pub(crate) fn listed_line(line: &str) -> io::Result<String> {
    let op: Value = serde_json::from_str(line)?;
    let listed = changes_of(&op);
    match op["lamport"].as_u64() {
        Some(lamport) if listed.iter().all(is_listed) => {
            Ok(serde_json::to_string(&SealedOp { lamport, sealed: None, time: op["time"].as_u64(), listed }).expect("line serializes"))
        }
        _ => Err(is_locked()),
    }
}

/// What is listed of an encrypted log, as a log in clear, and its highest number.
pub(crate) fn listed_log(device: &str, log: &str) -> (String, u64) {
    let (mut out, mut last) = (String::new(), 0);
    for line in log.split_inclusive('\n').filter(|l| l.ends_with('\n')) {
        let Ok(op) = serde_json::from_str::<SealedOp>(line) else { continue };
        last = last.max(op.lamport);
        if let Some(line) = op.listed_line(device) {
            out.push_str(&line);
            out.push('\n');
        }
    }
    (out, last)
}

/// The log in clear. Lines that can not be opened are left out, and of those that were
/// not encrypted all but what is listed.
pub(crate) fn open_log(key: &Key, device: &str, log: &str) -> Zeroizing<String> {
    let mut out = Zeroizing::new(String::with_capacity(log.len()));
    for line in log.split_inclusive('\n').filter(|l| l.ends_with('\n')) {
        let Ok(op) = serde_json::from_str::<SealedOp>(line) else { continue };
        let Some(sealed) = &op.sealed else {
            if let Some(line) = op.listed_line(device) {
                out.push_str(&line);
                out.push('\n');
            }
            continue;
        };
        let Ok(sealed) = BASE64_STANDARD.decode(sealed) else { continue };
        let Some(text) = key.open(&sealed, &about_op(device, op.lamport)) else { continue };
        if let Ok(text) = std::str::from_utf8(&text) {
            out.push_str(text);
            out.push('\n');
        }
    }
    out
}

// MARK: - Documents

/// The directory can be absent until the first import. Check it separately:
/// metadata for a document alone would follow a link at the directory.
fn asset_directory(package: &Path) -> io::Result<PathBuf> {
    let dir = package.join(ASSETS_DIR);
    match fs::symlink_metadata(&dir) {
        Ok(meta) if meta.is_dir() => Ok(dir),
        Ok(_) => Err(invalid("invalid assets directory")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(dir),
        Err(e) => Err(e),
    }
}

/// Path of a document in a package; only names right inside `assets`.
fn asset_path(package: &Path, path: &str) -> io::Result<PathBuf> {
    let mut parts = Path::new(path).components();
    match (parts.next(), parts.next(), parts.next()) {
        (Some(Component::Normal(dir)), Some(Component::Normal(name)), None) if dir == ASSETS_DIR => Ok(asset_directory(package)?.join(name)),
        _ => Err(invalid("invalid document name")),
    }
}

fn chunk_nonce(prefix: &[u8; 16], n: u32, is_last: bool) -> [u8; NONCE] {
    let mut nonce = [0; NONCE];
    nonce[..16].copy_from_slice(prefix);
    nonce[16..20].copy_from_slice(&n.to_be_bytes());
    nonce[23] = is_last as u8;
    nonce
}

/// Encrypts a document a part at a time; each knows its place and which is the last.
fn seal_asset(key: &Key, path: &str, source: &mut dyn Read, dest: &mut dyn Write) -> io::Result<()> {
    let mut prefix = [0; 16];
    fill(&mut prefix)?;
    dest.write_all(ASSET_MAGIC)?;
    dest.write_all(&prefix)?;
    let read = |source: &mut dyn Read| -> io::Result<Zeroizing<Vec<u8>>> {
        let mut part = Zeroizing::new(Vec::with_capacity(ASSET_CHUNK));
        source.take(ASSET_CHUNK as u64).read_to_end(&mut part)?;
        Ok(part)
    };
    let mut part = read(source)?;
    for n in 0.. {
        let next = if part.len() == ASSET_CHUNK { read(source)? } else { Default::default() };
        dest.write_all(&key.encrypt(&chunk_nonce(&prefix, n, next.is_empty()), &part, path)?)?;
        if next.is_empty() {
            break;
        }
        part = next;
    }
    Ok(())
}

fn open_asset(key: &Key, path: &str, sealed: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    let rest = sealed.strip_prefix(ASSET_MAGIC)?;
    let (prefix, rest) = rest.split_at_checked(16)?;
    let prefix: &[u8; 16] = prefix.try_into().ok()?;
    let mut out = Zeroizing::new(Vec::with_capacity(rest.len()));
    let count = rest.len().div_ceil(ASSET_CHUNK + TAG);
    for (n, part) in rest.chunks(ASSET_CHUNK + TAG).enumerate() {
        out.extend_from_slice(&key.decrypt(&chunk_nonce(prefix, n as u32, n + 1 == count), part, path)?);
    }
    (count > 0).then_some(out)
}

/// A document of a notebook in clear, wherever it is kept encrypted or not.
pub fn read_asset(package: &Path, path: &str) -> io::Result<Vec<u8>> {
    read_asset_with(package, path, notebook_key(package, &store::read_manifest(package)?)?.as_ref())
}

fn read_asset_with(package: &Path, path: &str, key: Option<&Key>) -> io::Result<Vec<u8>> {
    let full = asset_path(package, path)?;
    if !fs::symlink_metadata(&full)?.file_type().is_file() {
        return Err(invalid("invalid document"));
    }
    let bytes = fs::read(full)?;
    match key {
        Some(key) => open_asset(key, path, &bytes).map(|b| b.to_vec()).ok_or_else(|| invalid("damaged document")),
        None => Ok(bytes),
    }
}

/// Copies a file into a notebook as the document `path`, encrypted if it is a secure one.
pub fn add_asset(package: &Path, path: &str, source: &Path) -> io::Result<()> {
    let key = notebook_key(package, &store::read_manifest(package)?)?;
    let dest = asset_path(package, path)?;
    copy_asset(source, &dest, |s, d| match &key {
        Some(key) => seal_asset(key, path, s, d),
        None => io::copy(s, d).map(|_| ()),
    })
}

fn copy_asset(source: &Path, dest: &Path, copy: impl Fn(&mut dyn Read, &mut dyn Write) -> io::Result<()>) -> io::Result<()> {
    fs::create_dir_all(dest.parent().ok_or_else(|| invalid("invalid document name"))?)?;
    store::write_atomic(dest, |file| {
        let mut out = io::BufWriter::new(file);
        copy(&mut io::BufReader::new(File::open(source)?), &mut out)?;
        out.flush()
    })
}

// MARK: - Making a notebook secure, or not any more

/// Makes at `into` a secure copy of the notebook at `from`, with another id. It is
/// read again and compared before it is there; `from` is not touched.
pub fn protect(from: &Path, into: &Path, id: &str, vault: &str) -> io::Result<()> {
    convert(from, into, id, Target::Vault(vault))
}

/// The same while the vault is locked, with the lock kept of it (`lock_of`): no password
/// is needed to close the notebook, only to open it.
pub fn protect_locked(from: &Path, into: &Path, id: &str, lock: &str) -> io::Result<()> {
    convert(from, into, id, Target::Left(lock))
}

/// The contrary: a copy that is not encrypted of a secure notebook.
pub fn unprotect(from: &Path, into: &Path, id: &str) -> io::Result<()> {
    convert(from, into, id, Target::Clear)
}

/// Copy a secure notebook into a different unlocked vault with a fresh document key.
/// The original remains an independent backup and is never scheduled for deletion.
pub fn rekey(from: &Path, into: &Path, id: &str, vault: &str) -> io::Result<()> {
    if vault_of(from)?.as_deref().is_none_or(|old| old == vault) {
        return Err(invalid("rotation requires a different vault"));
    }
    convert(from, into, id, Target::Rotate(vault))
}

/// What a notebook is converted to.
enum Target<'a> {
    Clear,
    /// The id of a vault that is unlocked.
    Vault(&'a str),
    Rotate(&'a str),
    /// The lock kept of one that can be locked.
    Left(&'a str),
}

fn convert(from: &Path, into: &Path, id: &str, how: Target) -> io::Result<()> {
    let old = store::read_manifest(from)?;
    let is_secure = !matches!(how, Target::Clear);
    let rotating = matches!(how, Target::Rotate(_));
    if old.secure != (rotating || !is_secure) || into.exists() || old.id == id {
        return Err(invalid("the notebook can not be converted"));
    }
    let old_key = notebook_key(from, &old)?;
    let name = into.file_name().ok_or_else(|| invalid("invalid destination"))?.to_string_lossy().into_owned();
    let work = into.with_file_name(format!(".{name}.partial"));
    if work.exists() {
        fs::remove_dir_all(&work)?;
    }
    let result = (|| {
        let mut manifest = Manifest::new(id, old.created, is_secure);
        if matches!(how, Target::Left(_)) {
            manifest.version = store::LEFT_VERSION;
        }
        let logs = clear_logs(from, old_key.as_ref())?;
        let last = logs.iter().filter_map(|(device, log)| Some((device.clone(), log.lines().filter_map(lamport).max()?)));
        if !rotating {
            manifest.replaces = Some(store::Replaced { id: old.id.clone(), last: last.collect() });
        }
        store::write_manifest(&work, &manifest)?;
        let new_key = match how {
            Target::Clear => None,
            Target::Vault(vault) | Target::Rotate(vault) => Some(make_lock(&work, id, vault)?),
            Target::Left(lock) => Some(make_lock_left(&work, id, lock)?),
        };
        for (device, log) in logs {
            let mut out = String::new();
            for line in log.lines() {
                // What a newer version wrote is kept too.
                let Some(n) = lamport(line) else { continue };
                match &new_key {
                    Some(key) => out.push_str(&seal_line(key, &device, n, line)?),
                    None => out.push_str(line),
                }
                out.push('\n');
            }
            store::replace(&store::log_path(&work, &device), &mut out.as_bytes())?;
        }
        for path in assets(from)? {
            let clear = Zeroizing::new(read_asset_with(from, &path, old_key.as_ref())?);
            let dest = asset_path(&work, &path)?;
            match &new_key {
                Some(key) => {
                    let mut sealed = Vec::with_capacity(clear.len() + 4096);
                    seal_asset(key, &path, &mut clear.as_slice(), &mut sealed)?;
                    store::replace(&dest, &mut sealed.as_slice())?;
                }
                None => store::replace(&dest, &mut clear.as_slice())?,
            }
            if *read_asset_with(&work, &path, new_key.as_ref())? != *clear {
                return Err(invalid("the copy is not the same"));
            }
        }
        let (a, b) = (read_ops(from, old_key.as_ref())?, read_ops(&work, new_key.as_ref())?);
        if a != b || a.iter().all(|(_, ops)| ops.is_empty()) {
            return Err(invalid("the copy is not the same"));
        }
        if operation_digests(from, old_key.as_ref())? != operation_digests(&work, new_key.as_ref())? {
            return Err(invalid("the operation logs differ"));
        }
        fs::rename(&work, into)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&work);
    }
    result
}

fn assets(package: &Path) -> io::Result<Vec<String>> {
    let entries = match fs::read_dir(asset_directory(package)?) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut out = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        if !entry.file_type()?.is_file() {
            return Err(invalid("symlinks and special files are not allowed in notebooks"));
        }
        out.push(format!("{ASSETS_DIR}/{name}"));
    }
    Ok(out)
}

/// The complete logs of a notebook in clear, by device.
fn clear_logs(package: &Path, key: Option<&Key>) -> io::Result<Vec<(String, Zeroizing<String>)>> {
    let mut out = Vec::new();
    for (device, files) in store::log_files(&package.join(OPS_DIR))? {
        let mut log = Zeroizing::new(String::new());
        for path in files {
            let Some(text) = store::read_log(&path)?.map(Zeroizing::new) else { continue };
            let clear = match key {
                Some(key) => open_log(key, &device, &text),
                None => Zeroizing::new(text[..text.rfind('\n').map_or(0, |i| i + 1)].to_owned()),
            };
            // Of one set aside, what the others do not have.
            let known: HashSet<u64> = log.lines().filter_map(lamport).collect();
            for line in clear.lines().filter(|l| lamport(l).is_some_and(|n| !known.contains(&n))) {
                log.push_str(line);
                log.push('\n');
            }
        }
        out.push((device, log));
    }
    Ok(out)
}

fn lamport(line: &str) -> Option<u64> {
    serde_json::from_str::<serde_json::Value>(line).ok()?.get("lamport")?.as_u64()
}

fn read_ops(package: &Path, key: Option<&Key>) -> io::Result<Vec<(String, Vec<Op>)>> {
    store::read_logs_with(package, key)
}

/// Match every complete operation, including unknown fields and conflict copies.
/// Never accept a partially readable log as evidence for deleting a package.
fn operation_digests(package: &Path, key: Option<&Key>) -> io::Result<BTreeMap<(String, u64), [u8; 32]>> {
    let mut out = BTreeMap::new();
    for (device, paths) in store::log_files(&package.join(OPS_DIR))? {
        for path in paths {
            let bytes = store::log_bytes(&path)?;
            let raw = Zeroizing::new(String::from_utf8(bytes).map_err(|_| invalid("invalid log"))?);
            if !raw.is_empty() && !raw.ends_with('\n') { return Err(invalid("incomplete log")); }
            let clear = match key {
                Some(key) => open_log(key, &device, &raw),
                None => Zeroizing::new(raw.to_string()),
            };
            if clear.lines().count() != raw.lines().count() { return Err(invalid("incomplete log")); }
            for line in clear.lines() {
                let n = lamport(line).ok_or_else(|| invalid("invalid operation"))?;
                let digest: [u8; 32] = Blake2b::<U32>::digest(line.as_bytes()).into();
                if out.insert((device.clone(), n), digest).is_some_and(|old| old != digest) {
                    return Err(invalid("conflicting operations"));
                }
            }
        }
    }
    Ok(out)
}

pub(crate) fn contains_original(old: &Path, a: &Manifest, new: &Path, b: &Manifest, by: &store::Replaced) -> io::Result<bool> {
    let (before, after) = (notebook_key(old, a)?, notebook_key(new, b)?);
    let source = operation_digests(old, before.as_ref())?;
    let target = operation_digests(new, after.as_ref())?;
    if source.is_empty() || !source.iter().all(|(id, digest)| {
        by.last.get(&id.0).is_some_and(|last| id.1 <= *last) && target.get(id) == Some(digest)
    }) { return Ok(false); }
    for path in assets(old)? {
        let original = Zeroizing::new(read_asset_with(old, &path, before.as_ref())?);
        let replacement = Zeroizing::new(read_asset_with(new, &path, after.as_ref())?);
        if original != replacement { return Ok(false); }
    }
    Ok(true)
}
