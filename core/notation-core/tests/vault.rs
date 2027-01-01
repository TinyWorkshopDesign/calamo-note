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

fn write(nb: &mut Notebook, text: &str) {
    let page = nb.page_ids()[0].clone();
    let content = serde_json::json!({ "page": page, "x": 5000, "y": 5000, "width": 20000, "height": 2000, "text": text, "size": 1700, "color": "#1c1c1eff" });
    nb.add_text(serde_json::from_value(content).unwrap()).unwrap();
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
    let mut nb = secure(&id, &package, "nb1", "Diary of secrets");
    write(&mut nb, "Dear diary");
    nb.flush().unwrap();
    // The list shows the title; nothing of what is inside can be read.
    let all = all_bytes(&package);
    assert!(contains(&all, "Diary of secrets") && !contains(&all, "Dear diary") && !contains(&all, "addPage"));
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
    write(&mut nb, "Written inside");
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
    assert!(contains(&all_bytes(&from), "Written inside") && !contains(&all_bytes(&sealed), "Written inside"));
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
    assert!(contains(&all_bytes(&back), "Written inside"));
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

#[test]
fn a_locked_notebook_is_listed_and_filed() {
    let (_guard, dir) = start("listed");
    let a = dir.join("a.notation");
    let id = vault::create("pw").unwrap();
    let mut nb = secure(&id, &a, "nb1", "Pin");
    write(&mut nb, "1234");
    nb.set_folder("Bank");
    nb.flush().unwrap();
    assert!(!nb.is_locked() && !nb.is_listing_old());
    vault::lock_all();

    assert!(Notebook::open(&a, "deviceB").is_err());
    let mut listed = Notebook::open_listed(&a, "deviceB").unwrap();
    let info = listed.info();
    assert!(listed.is_locked() && info.pages.is_empty() && info.modified >= info.created);
    assert_eq!((info.title.as_str(), info.folder.as_str()), ("Pin", "Bank"));
    // Moved, renamed and deleted without the password, on another device.
    listed.set_folder("Bank/Cards");
    listed.set_title("Pins");
    listed.set_deleted(5);
    listed.flush().unwrap();
    // Anything else can not be written without the key.
    listed.add_page(PageTemplate::Grid);
    assert!(listed.flush().is_err());
    assert_eq!(Notebook::open_listed(&a, "deviceC").unwrap().info().folder, "Bank/Cards");

    vault::unlock(&a, "pw").unwrap();
    let mut nb = Notebook::open_listed(&a, "deviceA").unwrap();
    let info = nb.info();
    assert!(!nb.is_locked() && !nb.is_listing_old());
    assert_eq!((info.title.as_str(), info.folder.as_str(), info.deleted, info.pages.len()), ("Pins", "Bank/Cards", 5, 1));
    // And back, by one that has the key.
    nb.set_deleted(0);
    nb.flush().unwrap();
    vault::lock_all();
    assert_eq!(Notebook::open_listed(&a, "deviceB").unwrap().info().deleted, 0);

    // A notebook that is not secure is opened as always, and what is not one is not.
    let plain = dir.join("p.notation");
    Notebook::create(&plain, "deviceA", "nb2", "Plain", PageTemplate::Lined).unwrap();
    assert!(!Notebook::open_listed(&plain, "deviceB").unwrap().is_locked());
    assert!(Notebook::open_listed(&dir.join("none.notation"), "deviceB").is_err());

    // What was changed while locked stays when the protection is taken away.
    vault::unlock(&a, "pw").unwrap();
    let back = dir.join("back.notation");
    vault::unprotect(&a, &back, "nb3").unwrap();
    let info = Notebook::open(&back, "deviceA").unwrap().info();
    assert_eq!((info.title.as_str(), info.folder.as_str()), ("Pins", "Bank/Cards"));
}

#[test]
fn only_what_is_listed_is_taken_in_clear() {
    let (_guard, dir) = start("planted");
    let a = dir.join("a.notation");
    let id = vault::create("pw").unwrap();
    secure(&id, &a, "nb1", "Mine").flush().unwrap();
    let page = r#"{"type":"addPage","page":"x","template":"lined"}"#;
    let line = format!("{{\"lamport\":9,\"time\":1,\"listed\":[{page},{{\"type\":\"setFolder\",\"folder\":\"There\"}}]}}\n");
    fs::write(a.join("ops/deviceZ.jsonl"), line).unwrap();
    let nb = Notebook::open(&a, "deviceB").unwrap();
    assert_eq!((nb.page_ids().len(), nb.info().folder.as_str()), (1, "There"));
}

#[test]
fn notebooks_of_older_versions_are_listed_once_unlocked() {
    let (_guard, dir) = start("older");
    let a = dir.join("a.notation");
    let id = vault::create("pw").unwrap();
    let mut nb = secure(&id, &a, "nb1", "Old");
    nb.set_folder("Bank");
    nb.flush().unwrap();
    // As they were written: everything encrypted.
    let log = a.join("ops/deviceA.jsonl");
    let lines: Vec<String> = fs::read_to_string(&log).unwrap().lines().map(|l| {
        let mut l: serde_json::Value = serde_json::from_str(l).unwrap();
        l.as_object_mut().unwrap().remove("listed").unwrap();
        l.to_string() + "\n"
    }).collect();
    fs::write(&log, lines.concat()).unwrap();
    vault::lock_all();
    let mut locked = Notebook::open_listed(&a, "deviceB").unwrap();
    assert!(locked.is_locked() && locked.info().title.is_empty() && !locked.update_listing());

    vault::unlock(&a, "pw").unwrap();
    let mut nb = Notebook::open(&a, "deviceB").unwrap();
    let before = nb.info().modified;
    assert!(nb.is_listing_old() && nb.update_listing());
    nb.flush().unwrap();
    assert!(!nb.is_listing_old() && !nb.update_listing());
    assert_eq!(nb.info().modified, before);
    vault::lock_all();
    let info = Notebook::open_listed(&a, "deviceC").unwrap().info();
    assert_eq!((info.title.as_str(), info.folder.as_str()), ("Old", "Bank"));
}

#[test]
fn protecting_asks_for_no_password() {
    let (_guard, dir) = start("left");
    let (from, sealed) = (dir.join("a.notation"), dir.join("b.notation"));
    let mut nb = Notebook::create(&from, "deviceA", "nb1", "Pin", PageTemplate::Lined).unwrap();
    write(&mut nb, "1234 5678");
    nb.set_folder("Bank");
    nb.flush().unwrap();
    fs::write(dir.join("source"), b"a document").unwrap();
    vault::add_asset(&from, "assets/a.pdf", &dir.join("source")).unwrap();
    let id = vault::create("pw").unwrap();
    let lock = vault::lock_of(&id).unwrap();
    let secret = vault::secret(&id).unwrap();
    vault::lock_all();

    assert!(vault::can_protect(&lock));
    vault::protect_locked(&from, &sealed, "nb2", &lock).unwrap();
    // Closed, also for who closed it.
    assert!(vault::unlocked_vaults().is_empty() && Notebook::open(&sealed, "deviceA").is_err());
    let all = all_bytes(&sealed);
    assert!(!contains(&all, "1234 5678") && !contains(&all, "a document"));
    // Older versions leave it alone, instead of taking its lock for a damaged one.
    assert_eq!(store::read_manifest(&sealed).unwrap().version, 3);
    let info = Notebook::open_listed(&sealed, "deviceA").unwrap().info();
    assert_eq!((info.title.as_str(), info.folder.as_str()), ("Pin", "Bank"));

    assert!(vault::unlock(&sealed, "wrong").is_err());
    assert_eq!(vault::unlock(&sealed, "pw").unwrap(), id);
    let pages = |nb: &Notebook| serde_json::to_string(&nb.info().pages).unwrap();
    assert_eq!(pages(&Notebook::open(&sealed, "deviceA").unwrap()), pages(&Notebook::open(&from, "deviceA").unwrap()));
    assert_eq!(vault::read_asset(&sealed, "assets/a.pdf").unwrap(), b"a document");
    vault::lock_all();
    vault::restore(&secret).unwrap();
    assert!(Notebook::open(&sealed, "deviceA").is_ok());
    // It takes another password as the others do.
    vault::change_password(&id, "second").unwrap();
    let old = vault::lock_revision(&sealed).unwrap();
    assert!(vault::update_lock(&sealed).unwrap() && vault::lock_revision(&sealed).unwrap() > old);
    vault::lock_all();
    assert!(vault::unlock(&sealed, "pw").is_err());
    vault::unlock(&sealed, "second").unwrap();
    assert!(Notebook::open(&sealed, "deviceA").is_ok());

    // The key of another notebook, or of another vault, does not open it.
    vault::protect(&from, &dir.join("c.notation"), "nb3", &id).unwrap();
    fs::copy(dir.join("c.notation/lock.json"), sealed.join("lock.json")).unwrap();
    assert!(Notebook::open(&sealed, "deviceA").is_err());

    // A lock kept by an older version has no public key: the password is needed once.
    let mut old: serde_json::Value = serde_json::from_str(&lock).unwrap();
    old.as_object_mut().unwrap().remove("publicKey").unwrap();
    assert!(!vault::can_protect(&old.to_string()));
    assert!(vault::protect_locked(&from, &dir.join("d.notation"), "nb4", &old.to_string()).is_err());
    assert!(!dir.join("d.notation").exists() && !dir.join(".d.notation.partial").exists());
    vault::lock_all();
    assert_eq!(vault::unlock_with(&old.to_string(), "pw").unwrap(), id);
}

#[test]
fn pending_edits_survive_a_lock_and_are_recovered_only_once() {
    let (_guard, dir) = start("recovery");
    let (book, local) = (dir.join("book"), dir.join("local"));
    let id = vault::create("password").unwrap();
    let mut nb = secure(&id, &book, "book", "Title");
    write(&mut nb, "pending text");
    fs::rename(&book, dir.join("away")).unwrap();
    assert!(nb.flush().is_err());
    nb.secure_recovery(&local, true).unwrap();
    assert!(!contains(&all_bytes(&local), "pending text"));
    drop(nb);
    vault::lock_all();
    fs::rename(dir.join("away"), &book).unwrap();
    assert!(Notebook::open(&book, "deviceA").is_err());
    vault::unlock(&book, "password").unwrap();
    let mut nb = Notebook::open(&book, "deviceA").unwrap();
    let file = fs::read_dir(&local).unwrap().next().unwrap().unwrap().path();
    let sealed = fs::read(&file).unwrap();
    nb.secure_recovery(&local, false).unwrap();
    assert_eq!(nb.info().pages[0].texts.len(), 1);
    let before = all_bytes(&book);
    fs::write(&file, sealed).unwrap();
    nb.secure_recovery(&local, false).unwrap();
    assert_eq!(all_bytes(&book), before);
    assert!(!file.exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_unwritable_recovery_folder_keeps_the_sealed_edits_in_memory() {
    let (_guard, dir) = start("recovery-memory");
    let (book, local) = (dir.join("book"), dir.join("local"));
    let id = vault::create("password").unwrap();
    let mut nb = secure(&id, &book, "book", "Title");
    write(&mut nb, "still pending");
    fs::write(&local, "not a directory").unwrap();
    assert!(nb.secure_recovery(&local, true).is_err());
    drop(nb);
    vault::lock_all();
    fs::remove_file(&local).unwrap();
    vault::unlock(&book, "password").unwrap();
    let mut nb = Notebook::open(&book, "deviceA").unwrap();
    nb.secure_recovery(&local, false).unwrap();
    assert_eq!(nb.info().pages[0].texts.len(), 1);
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn symlink_assets_and_excessive_kdf_memory_are_refused() {
    use std::os::unix::fs::symlink;
    let (_guard, dir) = start("symlink-kdf");
    let secret = dir.join("secret.txt");
    fs::write(&secret, "top secret").unwrap();
    let plain = dir.join("plain.notation");
    Notebook::create(&plain, "deviceA", "nb1", "Plain", PageTemplate::Lined).unwrap().flush().unwrap();
    fs::create_dir_all(plain.join("assets")).unwrap();
    symlink(&secret, plain.join("assets/leak.pdf")).unwrap();
    assert!(vault::read_asset(&plain, "assets/leak.pdf").is_err());
    let id = vault::create("pw").unwrap();
    assert!(vault::protect(&plain, &dir.join("sealed.notation"), "nb2", &id).is_err());
    let mut lock: serde_json::Value = serde_json::from_str(&vault::lock_of(&id).unwrap()).unwrap();
    lock["kdf"]["memory"] = serde_json::json!(512 << 10);
    vault::lock_all();
    assert!(vault::unlock_with(&lock.to_string(), "pw").is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn a_linked_assets_directory_is_refused() {
    use std::os::unix::fs::symlink;
    let (_guard, dir) = start("linked-assets");
    let plain = dir.join("plain.notation");
    Notebook::create(&plain, "deviceA", "nb1", "Plain", PageTemplate::Lined).unwrap().flush().unwrap();
    let outside = dir.join("outside");
    fs::create_dir(&outside).unwrap();
    let source = outside.join("original.pdf");
    fs::write(&source, "document").unwrap();
    symlink(&outside, plain.join("assets")).unwrap();

    assert!(vault::read_asset(&plain, "assets/original.pdf").is_err());
    assert!(vault::add_asset(&plain, "assets/new.pdf", &source).is_err());
    assert!(!outside.join("new.pdf").exists());
    let id = vault::create("pw").unwrap();
    assert!(vault::protect(&plain, &dir.join("sealed.notation"), "nb2", &id).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn rotation_creates_an_independent_encrypted_copy() {
    let (_guard, root) = start("rotation");
    let old = vault::create("old password").unwrap();
    let new = vault::create("new password").unwrap();
    let from = root.join("original.notation");
    let to = root.join("rotated.notation");
    secure(&old, &from, "original", "Private").flush().unwrap();
    fs::write(root.join("doc"), b"private document").unwrap();
    vault::add_asset(&from, "assets/doc.pdf", &root.join("doc")).unwrap();
    assert!(vault::rekey(&from, &to, "rotated", &old).is_err());
    vault::rekey(&from, &to, "rotated", &new).unwrap();
    assert!(!contains(&all_bytes(&to), "private document"));
    assert!(store::read_manifest(&to).unwrap().replaces.is_none());
    vault::lock_all();
    assert_eq!(vault::unlock(&from, "old password").unwrap(), old);
    assert!(vault::unlock(&to, "old password").is_err());
    assert!(vault::read_asset(&to, "assets/doc.pdf").is_err());
    assert_eq!(vault::unlock(&to, "new password").unwrap(), new);
    assert_eq!(vault::read_asset(&to, "assets/doc.pdf").unwrap(), b"private document");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn forged_lock_does_not_replace_genuine_lock_during_merge() {
    let (_guard, dir) = start("forged-merge");
    let (a, b) = (dir.join("a.notation"), dir.join("b.notation"));
    let id = vault::create("first").unwrap();
    secure(&id, &a, "nb1", "One").flush().unwrap();
    copy(&a, &b);
    let path = a.join(vault::LOCK_FILE);
    let mut forged: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    forged["revision"] = serde_json::json!(u64::MAX);
    forged["vaultKey"] = serde_json::json!("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");
    fs::write(&path, forged.to_string()).unwrap();
    // Vault is unlocked: merge_package refuses to overwrite b's valid lock with a forged one.
    merge_package(&a, &b).unwrap();
    vault::lock_all();
    assert_eq!(vault::unlock(&b, "first").unwrap(), id);
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn symlink_manifest_lock_and_ops_are_refused() {
    use std::os::unix::fs::symlink;
    let (_guard, dir) = start("symlink-core");
    let outside = dir.join("outside.txt");
    fs::write(&outside, "outside").unwrap();
    let plain = dir.join("plain.notation");
    let mut nb = Notebook::create(&plain, "deviceA", "nb1", "Plain", PageTemplate::Lined).unwrap();
    nb.flush().unwrap();

    // Symlinked log file must not be read or appended to.
    let target = dir.join("victim.jsonl");
    fs::write(&target, "").unwrap();
    symlink(&target, plain.join("ops/deviceB.jsonl")).unwrap();
    assert!(Notebook::open(&plain, "deviceB").is_err());
    let mut writer = Notebook::create(&dir.join("w.notation"), "deviceB", "nb2", "W", PageTemplate::Lined).unwrap();
    fs::remove_file(dir.join("w.notation/ops/deviceB.jsonl")).unwrap();
    symlink(&target, dir.join("w.notation/ops/deviceB.jsonl")).unwrap();
    writer.set_title("Injected");
    assert!(writer.flush().is_err());
    assert_eq!(fs::read_to_string(&target).unwrap(), "");

    // Symlinked ops directory must be refused.
    let linked_ops = dir.join("linked_ops.notation");
    copy(&plain, &linked_ops);
    fs::remove_dir_all(linked_ops.join("ops")).unwrap();
    let external_dir = dir.join("external_dir");
    fs::create_dir(&external_dir).unwrap();
    symlink(&external_dir, linked_ops.join("ops")).unwrap();
    assert!(Notebook::open(&linked_ops, "deviceC").is_err());

    // Symlinked manifest must be refused.
    let linked_manifest = dir.join("linked_manifest.notation");
    fs::create_dir_all(linked_manifest.join("ops")).unwrap();
    symlink(&outside, linked_manifest.join("manifest.json")).unwrap();
    assert!(store::read_manifest(&linked_manifest).is_err());

    // Oversized manifest (> 1 MiB) must be refused.
    let big = dir.join("big.notation");
    fs::create_dir_all(big.join("ops")).unwrap();
    let f = fs::File::create(big.join("manifest.json")).unwrap();
    f.set_len((1 << 20) + 1).unwrap();
    drop(f);
    assert!(store::read_manifest(&big).is_err());

    fs::remove_dir_all(dir).unwrap();
}
