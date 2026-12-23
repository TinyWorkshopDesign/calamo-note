//! Secure notebooks: what is on disk, what opens them and what does not.

use notation_core::transfer::merge_package;
use notation_core::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// The unlocked vaults belong to the whole process.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn start(name: &str) -> (MutexGuard<'static, ()>, PathBuf) {
    let guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    vault::lock_all();
    let dir = std::env::temp_dir().join(format!("notation-vault-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    (guard, dir)
}

fn secure(vault: &str, dir: &Path, id: &str, title: &str) -> Notebook {
    Notebook::create_secure(vault, dir, "deviceA", id, title, PageTemplate::Lined).unwrap()
}

/// Everything in a package, to look for what must not be there.
fn all_bytes(dir: &Path) -> Vec<u8> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        out.extend(if p.is_dir() { all_bytes(&p) } else { fs::read(&p).unwrap() });
    }
    out
}

fn contains(all: &[u8], what: &str) -> bool {
    all.windows(what.len()).any(|w| w == what.as_bytes())
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let dest = to.join(p.file_name().unwrap());
        if p.is_dir() { copy(&p, &dest) } else { fs::copy(&p, &dest).map(|_| ()).unwrap() }
    }
}

#[test]
fn only_the_password_opens_it() {
    let (_guard, dir) = start("password");
    let package = dir.join("a.notation");
    let id = vault::create("correct horse").unwrap();
    secure(&id, &package, "nb1", "Diary of secrets").flush().unwrap();
    assert!(!contains(&all_bytes(&package), "secrets"));
    assert_eq!(vault::vault_of(&package).unwrap(), Some(id.clone()));
    assert_eq!(Notebook::open(&package, "deviceB").unwrap().info().title, "Diary of secrets");

    vault::lock_all();
    assert!(Notebook::open(&package, "deviceB").is_err());
    assert!(vault::unlock(&package, "wrong").is_err());
    assert!(vault::unlocked_vaults().is_empty());
    assert_eq!(vault::unlock(&package, "correct horse").unwrap(), id);
    assert_eq!(Notebook::open(&package, "deviceB").unwrap().info().title, "Diary of secrets");

    // As with a fingerprint.
    let secret = vault::secret(&id).unwrap();
    vault::lock_all();
    assert_eq!(vault::restore(&secret).unwrap(), id);
    assert!(Notebook::open(&package, "deviceB").is_ok());
    assert!(vault::is_password(&id, "correct horse").unwrap());
    assert!(!vault::is_password(&id, "wrong").unwrap());
}

#[test]
fn a_vault_without_notebooks_is_remembered() {
    let (_guard, dir) = start("empty");
    let id = vault::create("correct horse").unwrap();
    let lock = vault::lock_of(&id).unwrap();
    vault::lock_all();
    assert!(vault::unlock_with(&lock, "wrong").is_err() && vault::unlock_with("{}", "wrong").is_err());
    assert!(vault::unlocked_vaults().is_empty());
    assert_eq!(vault::unlock_with(&lock, "correct horse").unwrap(), id);
    secure(&id, &dir.join("a.notation"), "nb1", "First").flush().unwrap();
}

#[test]
fn changing_the_password() {
    let (_guard, dir) = start("change");
    let (a, b) = (dir.join("a.notation"), dir.join("b.notation"));
    let id = vault::create("first").unwrap();
    secure(&id, &a, "nb1", "One").flush().unwrap();
    secure(&id, &b, "nb2", "Two").flush().unwrap();
    let old = dir.join("old.notation");
    copy(&a, &old);
    vault::change_password(&id, "second").unwrap();
    assert!(vault::is_lock_old(&a));
    assert!(vault::update_lock(&a).unwrap());
    assert!(!vault::is_lock_old(&a) && !vault::update_lock(&a).unwrap());

    vault::lock_all();
    assert!(vault::unlock(&a, "first").is_err());
    vault::unlock(&a, "second").unwrap();
    // One that was away takes the new password when it is seen again.
    assert_eq!(Notebook::open(&b, "deviceA").unwrap().info().title, "Two");
    assert!(vault::update_lock(&b).unwrap());
    vault::lock_all();
    vault::unlock(&b, "second").unwrap();

    // Joining copies keeps the last password, in both directions.
    let (into_old, into_new) = (dir.join("1.notation"), dir.join("2.notation"));
    copy(&old, &into_old);
    copy(&a, &into_new);
    merge_package(&a, &into_old).unwrap();
    merge_package(&old, &into_new).unwrap();
    for p in [into_old, into_new] {
        vault::lock_all();
        assert!(vault::unlock(&p, "first").is_err());
        vault::unlock(&p, "second").unwrap();
    }
}

#[test]
fn a_false_lock_is_not_spread() {
    let (_guard, dir) = start("false");
    let (a, b) = (dir.join("a.notation"), dir.join("b.notation"));
    let id = vault::create("first").unwrap();
    secure(&id, &a, "nb1", "One").flush().unwrap();
    secure(&id, &b, "nb2", "Two").flush().unwrap();
    let path = a.join(vault::LOCK_FILE);
    let mut lock: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    lock["revision"] = serde_json::json!(lock["revision"].as_u64().unwrap() + 1_000_000);
    fs::write(&path, lock.to_string()).unwrap();
    assert!(Notebook::open(&a, "deviceA").is_ok());
    assert!(!vault::update_lock(&b).unwrap());
    vault::lock_all();
    vault::unlock(&b, "first").unwrap();
}

#[test]
fn copies_are_joined_while_locked() {
    let (_guard, dir) = start("join");
    let (a, b) = (dir.join("a.notation"), dir.join("b.notation"));
    let id = vault::create("pw").unwrap();
    let mut one = secure(&id, &a, "nb1", "One");
    one.flush().unwrap();
    copy(&a, &b);
    let mut two = Notebook::open(&b, "deviceB").unwrap();
    two.add_page(PageTemplate::Grid);
    two.flush().unwrap();
    one.add_page(PageTemplate::Grid);
    one.flush().unwrap();
    vault::lock_all();
    merge_package(&b, &a).unwrap();
    vault::unlock(&a, "pw").unwrap();
    assert_eq!(Notebook::open(&a, "deviceA").unwrap().page_ids().len(), 3);
}

#[test]
fn moved_and_plain_lines_are_ignored() {
    let (_guard, dir) = start("lines");
    let (plain, a) = (dir.join("p.notation"), dir.join("a.notation"));
    let id = vault::create("pw").unwrap();
    secure(&id, &a, "nb1", "Mine").flush().unwrap();
    let mut other = Notebook::create(&plain, "deviceZ", "nb1", "Planted", PageTemplate::Lined).unwrap();
    other.set_title("Planted twice");
    other.flush().unwrap();
    // A log written in clear, and one of ours under the name of another device.
    fs::copy(plain.join("ops/deviceZ.jsonl"), a.join("ops/deviceZ.jsonl")).unwrap();
    fs::copy(a.join("ops/deviceA.jsonl"), a.join("ops/deviceY.jsonl")).unwrap();
    let nb = Notebook::open(&a, "deviceB").unwrap();
    assert_eq!(nb.info().title, "Mine");
    assert_eq!(nb.page_ids().len(), 1);
}

#[test]
fn protecting_and_unprotecting() {
    let (_guard, dir) = start("convert");
    let (from, sealed, back) = (dir.join("a.notation"), dir.join("b.notation"), dir.join("c.notation"));
    let mut nb = Notebook::create(&from, "deviceA", "nb1", "Plain words", PageTemplate::Lined).unwrap();
    nb.add_page(PageTemplate::Grid);
    nb.flush().unwrap();
    // An empty document, one of exactly a part, one of more.
    let sizes = [0usize, 1 << 20, (1 << 20) + 5, 3 << 20];
    for n in sizes {
        let source = dir.join("source");
        fs::write(&source, (0..n).map(|i| (i % 251) as u8).collect::<Vec<_>>()).unwrap();
        vault::add_asset(&from, &format!("assets/{n}.pdf"), &source).unwrap();
    }
    let id = vault::create("pw").unwrap();
    vault::protect(&from, &sealed, "nb2", &id).unwrap();
    assert!(!contains(&all_bytes(&sealed), "Plain words"));
    let copy = Notebook::open(&sealed, "deviceA").unwrap();
    assert_eq!((copy.info().title, copy.page_ids()), (nb.info().title, nb.page_ids()));
    for n in sizes {
        let path = format!("assets/{n}.pdf");
        let clear = fs::read(from.join(&path)).unwrap();
        assert_eq!(vault::read_asset(&sealed, &path).unwrap(), clear);
        assert_ne!(fs::read(sealed.join(&path)).unwrap(), clear);
    }
    // One cut at the end of a part, or with another name, is refused.
    let big = fs::read(sealed.join("assets/3145728.pdf")).unwrap();
    fs::write(sealed.join("assets/cut.pdf"), &big[..24 + 2 * ((1 << 20) + 16)]).unwrap();
    fs::write(sealed.join("assets/moved.pdf"), &big).unwrap();
    assert!(vault::read_asset(&sealed, "assets/cut.pdf").is_err());
    assert!(vault::read_asset(&sealed, "assets/moved.pdf").is_err());
    fs::remove_file(sealed.join("assets/cut.pdf")).unwrap();
    // A damaged document stops the conversion and leaves nothing behind.
    assert!(vault::unprotect(&sealed, &back, "nb3").is_err());
    assert!(!back.exists() && !dir.join(".c.notation.partial").exists());
    fs::remove_file(sealed.join("assets/moved.pdf")).unwrap();
    vault::unprotect(&sealed, &back, "nb3").unwrap();
    assert!(contains(&all_bytes(&back), "Plain words"));
    assert_eq!(vault::vault_of(&back).unwrap(), None);
    assert_eq!(Notebook::open(&back, "deviceA").unwrap().page_ids(), nb.page_ids());
    for bad in ["../x", "assets/../lock.json", "/etc/hosts", "lock.json", "assets"] {
        assert!(vault::read_asset(&back, bad).is_err(), "{bad}");
    }
}

#[test]
fn secure_is_never_written_in_clear() {
    let (_guard, dir) = start("clear");
    let a = dir.join("a.notation");
    let id = vault::create("pw").unwrap();
    secure(&id, &a, "nb1", "Mine").flush().unwrap();
    let path = a.join("manifest.json");
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"version\": 2"), "{text}");
    fs::write(&path, text.replace("\"secure\": true", "\"secure\": false")).unwrap();
    assert!(Notebook::open(&a, "deviceA").is_err());
}
