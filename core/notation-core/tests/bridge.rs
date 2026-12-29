//! Two folders kept the same by a device that sees both.

use notation_core::bridge::{bring, bring_library, joined, plan, MISSING_MS};
use notation_core::library::{self, LibraryChange};
use notation_core::{transfer, vault, Notebook, PageTemplate};
use std::fs;
use std::path::{Path, PathBuf};

struct Two {
    base: PathBuf,
    main: PathBuf,
    copy: PathBuf,
    state: PathBuf,
}

impl Two {
    fn new(name: &str) -> Two {
        let base = std::env::temp_dir().join(format!("notation-bridge-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (main, copy) = (base.join("main"), base.join("copy"));
        fs::create_dir_all(&main).unwrap();
        fs::create_dir_all(&copy).unwrap();
        Two { state: base.join("state.json"), base, main, copy }
    }

    /// What the app does; returns the names of the packages that were taken out.
    fn pass(&self, now: u64) -> Vec<String> {
        let plan = plan(&self.main, &self.copy, &self.state, now).unwrap();
        for c in &plan.join {
            if bring(&self.main, &self.copy, &c.name).unwrap() {
                transfer::merge_package(&self.copy.join(&c.name), &self.main.join(&c.name)).unwrap();
            }
            joined(&self.main, &self.copy, &self.state, c).unwrap();
        }
        for name in &plan.gone {
            fs::remove_dir_all(self.copy.join(name)).unwrap();
        }
        for (root, names) in [(&self.copy, &plan.replaced), (&self.main, &plan.replaced_main)] {
            for name in names {
                fs::remove_dir_all(root.join(name)).unwrap();
            }
        }
        plan.gone
    }

    fn is_quiet(&self, now: u64) -> bool {
        plan(&self.main, &self.copy, &self.state, now).unwrap() == Default::default()
    }
}

impl Drop for Two {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

fn make(root: &Path, device: &str, id: &str) -> Notebook {
    Notebook::create(&root.join(format!("{id}.notation")), device, id, id, PageTemplate::Lined).unwrap()
}

fn title(root: &Path, id: &str) -> String {
    Notebook::open(&root.join(format!("{id}.notation")), "reader").unwrap().info().title
}

#[test]
fn both_sides_get_everything() {
    let t = Two::new("both");
    let mut pad = make(&t.main, "pad", "one");
    make(&t.copy, "linux", "two");
    t.pass(1);
    assert_eq!((title(&t.copy, "one"), title(&t.main, "two")), ("one".into(), "two".into()));
    // The files that were just made are looked at once more, then nothing is left.
    t.pass(2);
    assert!(t.is_quiet(3));

    // The same notebook written on both sides, open on both.
    let mut linux = Notebook::open(&t.copy.join("one.notation"), "linux").unwrap();
    for n in 0..5 {
        pad.add_page(PageTemplate::Grid);
        linux.add_page(PageTemplate::Dotted);
        pad.flush().unwrap();
        linux.flush().unwrap();
        t.pass(4 + n);
        pad.reload().unwrap();
        linux.reload().unwrap();
        assert_eq!(pad.info().pages.len(), 3 + 2 * n as usize);
        assert_eq!(pad.info().pages.iter().map(|p| &p.id).collect::<Vec<_>>(), linux.info().pages.iter().map(|p| &p.id).collect::<Vec<_>>());
    }
    t.pass(20);
    assert!(t.is_quiet(21));
}

#[test]
fn what_is_removed_from_the_main_folder_is_taken_out_later() {
    let t = Two::new("removed");
    for id in ["one", "two", "three"] {
        make(&t.main, "pad", id);
    }
    t.pass(1);
    t.pass(2);
    fs::remove_dir_all(t.main.join("one.notation")).unwrap();
    fs::remove_dir_all(t.main.join("two.notation")).unwrap();
    assert!(t.pass(1000).is_empty());
    assert!(t.pass(999 + MISSING_MS).is_empty(), "not yet");
    // Written in on the other side: it is wanted.
    let mut nb = Notebook::open(&t.copy.join("two.notation"), "linux").unwrap();
    nb.set_title("Wanted");
    nb.flush().unwrap();
    assert_eq!(t.pass(1000 + MISSING_MS), ["one.notation"]);
    assert_eq!(title(&t.main, "two"), "Wanted");
    // Removed from the other side only: it comes back.
    fs::remove_dir_all(t.copy.join("three.notation")).unwrap();
    t.pass(2000 + MISSING_MS);
    assert_eq!(title(&t.copy, "three"), "three");
}

#[test]
fn a_main_folder_that_is_away_takes_nothing_out() {
    let t = Two::new("away");
    make(&t.main, "pad", "one");
    make(&t.main, "pad", "two");
    t.pass(1);
    t.pass(2);
    let aside = t.base.join("aside");
    fs::rename(&t.main, &aside).unwrap();
    assert!(plan(&t.main, &t.copy, &t.state, 3).is_err());
    // Made again empty, then filled a notebook at a time.
    fs::create_dir(&t.main).unwrap();
    assert!(t.pass(10).is_empty() && t.pass(10 + 2 * MISSING_MS).is_empty());
    fs::rename(aside.join("one.notation"), t.main.join("one.notation")).unwrap();
    assert!(t.pass(20 + 2 * MISSING_MS).is_empty());
    fs::rename(aside.join("two.notation"), t.main.join("two.notation")).unwrap();
    assert!(t.pass(20 + 4 * MISSING_MS).is_empty());
    // Another main folder: what was known of the first does not count.
    let other = t.base.join("other");
    fs::create_dir(&other).unwrap();
    make(&other, "pad", "three");
    let p = plan(&other, &t.copy, &t.state, 30 + 9 * MISSING_MS).unwrap();
    assert!(p.gone.is_empty() && p.join.len() == 3);
}

/// Makes a notebook secure in one of the folders, as the apps do.
fn protect(root: &Path, from: &str, into: &str, vault: &str) {
    let old = root.join(format!("{from}.notation"));
    vault::protect(&old, &root.join(format!("{into}.notation")), into, vault).unwrap();
    fs::remove_dir_all(old).unwrap();
}

fn names(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(root).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().replace(".notation", "")).collect();
    out.sort();
    out
}

/// No file in the folder has these words.
fn is_nowhere(root: &Path, words: &str) -> bool {
    fs::read_dir(root).unwrap().all(|e| {
        let path = e.unwrap().path();
        if path.is_dir() { is_nowhere(&path, words) } else { !String::from_utf8_lossy(&fs::read(path).unwrap()).contains(words) }
    })
}

fn write_text(nb: &mut Notebook, words: &str) {
    let page = nb.info().pages[0].id.clone();
    let text = serde_json::json!({ "page": page, "x": 0, "y": 0, "width": 10000, "height": 2000, "text": words, "size": 1700, "color": "#000000ff" });
    nb.add_text(serde_json::from_value(text).unwrap()).unwrap();
    nb.flush().unwrap();
}

#[test]
fn secure_notebooks_are_brought_encrypted_and_the_old_ones_go_at_once() {
    let t = Two::new("secure");
    write_text(&mut make(&t.main, "pad", "one"), "the secret words");
    make(&t.main, "pad", "two");
    t.pass(1);
    t.pass(2);
    assert!(!is_nowhere(&t.copy, "the secret words"));
    let id = vault::create("password").unwrap();
    protect(&t.main, "one", "safe", &id);
    // Brought first; then the one in clear is not waited for an hour.
    t.pass(10);
    assert_eq!(names(&t.copy), ["one", "safe", "two"]);
    t.pass(11);
    assert_eq!((names(&t.copy), names(&t.main)), (vec!["safe".into(), "two".into()], vec!["safe".to_string(), "two".into()]));
    assert!(is_nowhere(&t.copy, "the secret words"));
    assert!(vault::vault_of(&t.copy.join("safe.notation")).unwrap() == Some(id.clone()));
    assert_eq!(title(&t.copy, "safe"), "one");

    // Written on both sides, and with another password.
    let mut linux = Notebook::open(&t.copy.join("safe.notation"), "linux").unwrap();
    write_text(&mut linux, "other words");
    vault::change_password(&id, "another").unwrap();
    assert!(vault::update_lock(&t.main.join("safe.notation")).unwrap());
    t.pass(12);
    t.pass(13);
    assert!(t.is_quiet(14));
    let revision = |root: &Path| vault::lock_revision(&root.join("safe.notation")).unwrap();
    assert_eq!(revision(&t.main), revision(&t.copy));
    assert_eq!(Notebook::open(&t.main.join("safe.notation"), "reader").unwrap().info().pages[0].texts.len(), 2);
    assert!(is_nowhere(&t.main, "other words"));

    // Not secure any more: the encrypted one goes too.
    vault::unprotect(&t.main.join("safe.notation"), &t.main.join("open.notation"), "open").unwrap();
    fs::remove_dir_all(t.main.join("safe.notation")).unwrap();
    t.pass(20);
    t.pass(21);
    assert_eq!((names(&t.copy), title(&t.copy, "open")), (vec!["open".into(), "two".into()], "one".into()));
}

#[test]
fn notebooks_made_secure_in_the_other_folder_do_not_come_back_in_clear() {
    let t = Two::new("secure-there");
    write_text(&mut make(&t.main, "pad", "one"), "the secret words");
    t.pass(1);
    t.pass(2);
    let id = vault::create("password").unwrap();
    protect(&t.copy, "one", "safe", &id);
    for now in 10..13 {
        t.pass(now);
        assert_eq!(names(&t.copy), ["safe"]);
    }
    assert_eq!(names(&t.main), ["safe"]);
    assert!(is_nowhere(&t.main, "the secret words"));

    // The one in clear was removed there before the other arrived: it was put again.
    write_text(&mut make(&t.main, "pad", "late"), "more secret words");
    t.pass(20);
    t.pass(21);
    let aside = t.base.join("aside");
    fs::create_dir(&aside).unwrap();
    fs::rename(t.copy.join("late.notation"), aside.join("late.notation")).unwrap();
    protect(&aside, "late", "safe2", &id);
    t.pass(22);
    assert_eq!(names(&t.copy), ["late", "safe"]);
    fs::rename(aside.join("safe2.notation"), t.copy.join("safe2.notation")).unwrap();
    for now in 23..27 {
        t.pass(now);
    }
    assert_eq!((names(&t.copy), names(&t.main)), (vec!["safe".to_string(), "safe2".into()], vec!["safe".to_string(), "safe2".into()]));
    assert!(is_nowhere(&t.copy, "more secret words") && is_nowhere(&t.main, "more secret words"));
}

#[test]
fn nothing_that_only_the_old_one_has_is_lost() {
    let t = Two::new("secure-late");
    make(&t.main, "pad", "one");
    make(&t.main, "pad", "two");
    make(&t.main, "pad", "three");
    t.pass(1);
    t.pass(2);
    let id = vault::create("password").unwrap();
    // Written in the other folder after it was made secure.
    let mut linux = Notebook::open(&t.copy.join("one.notation"), "linux").unwrap();
    protect(&t.main, "one", "safe", &id);
    write_text(&mut linux, "written late");
    for now in 10..14 {
        t.pass(now);
    }
    assert_eq!(names(&t.copy), ["one", "safe", "three", "two"]);
    assert_eq!(Notebook::open(&t.main.join("one.notation"), "reader").unwrap().info().pages[0].texts.len(), 1);

    // The new one is there only in part: without its log, then without its lock.
    protect(&t.copy, "two", "safe2", &id);
    for file in ["ops/pad.jsonl", "lock.json"] {
        let (path, aside) = (t.copy.join("safe2.notation").join(file), t.base.join("part"));
        fs::rename(&path, &aside).unwrap();
        t.pass(20);
        t.pass(21);
        assert!(t.main.join("two.notation").exists(), "{file}");
        fs::rename(&aside, &path).unwrap();
    }
    for now in 30..34 {
        t.pass(now);
    }
    assert!(names(&t.copy) == names(&t.main) && !t.main.join("two.notation").exists() && t.main.join("safe2.notation").exists());

    // One in clear never takes the place of an encrypted one, nor is joined with it.
    fs::remove_dir_all(t.copy.join("three.notation")).unwrap();
    vault::protect(&t.main.join("three.notation"), &t.copy.join("three.notation"), "other", &id).unwrap();
    assert!(transfer::merge_package(&t.main.join("three.notation"), &t.copy.join("three.notation")).is_err());
}

#[test]
fn files_on_their_way_wait() {
    let t = Two::new("arriving");
    let nb = make(&t.base, "linux", "one");
    let dir = t.copy.join("one.notation");
    fs::create_dir_all(dir.join("ops")).unwrap();
    fs::write(dir.join("ops/.syncthing.linux.jsonl.tmp"), "{").unwrap();
    fs::copy(nb.dir().join("ops/linux.jsonl"), dir.join("ops/linux.jsonl")).unwrap();
    assert!(t.is_quiet(1));
    fs::copy(nb.dir().join("manifest.json"), dir.join("manifest.json")).unwrap();
    t.pass(2);
    assert_eq!(title(&t.main, "one"), "one");
    assert!(!t.main.join("one.notation/ops/.syncthing.linux.jsonl.tmp").exists());
}

#[test]
fn folders_go_both_ways_and_one_inside_the_other_is_refused() {
    let t = Two::new("library");
    let list = |f: &str| vec![LibraryChange::SetFolderListed { folder: f.into(), listed: true }];
    assert!(!bring_library(&t.main, &t.copy, false).unwrap());
    library::change(&t.main, "pad", list("School")).unwrap();
    library::change(&t.copy, "linux", list("Work")).unwrap();
    assert!(bring_library(&t.main, &t.copy, false).unwrap());
    assert!(bring_library(&t.copy, &t.main, true).unwrap() && library::folders(&t.main).unwrap().len() == 1);
    assert!(bring_library(&t.copy, &t.main, false).unwrap());
    assert_eq!(library::folders(&t.main).unwrap(), library::folders(&t.copy).unwrap());
    assert!(!bring_library(&t.main, &t.copy, false).unwrap() && !bring_library(&t.copy, &t.main, false).unwrap());

    assert!(plan(&t.base, &t.copy, &t.state, 1).is_err());
    assert!(plan(&t.main, &t.main, &t.state, 1).is_err());
}

#[test]
fn deletion_after_the_first_copy_is_respected() {
    let t = Two::new("fast");
    make(&t.main, "pad", "one");
    make(&t.main, "pad", "two");
    t.pass(1);
    fs::remove_dir_all(t.main.join("one.notation")).unwrap();
    t.pass(2);
    assert!(
        !t.main.join("one.notation").exists(),
        "deleted notebook reappeared"
    );
}

#[test]
fn a_cloud_placeholder_restarts_the_grace_period() {
    let t = Two::new("placeholder");
    make(&t.main, "pad", "one");
    make(&t.main, "pad", "two");
    t.pass(1);
    t.pass(2);
    fs::remove_dir_all(t.main.join("one.notation")).unwrap();
    t.pass(3);
    let cloud = t.main.join(".one.notation.icloud");
    fs::write(&cloud, "").unwrap();
    t.pass(4);
    t.pass(MISSING_MS + 5);
    fs::remove_file(cloud).unwrap();
    assert!(
        t.pass(MISSING_MS + 6).is_empty(),
        "deleted immediately after placeholder"
    );
}

#[test]
fn recheck_before_removing_a_replaced_notebook() {
    let t = Two::new("latewrite");
    make(&t.main, "pad", "one");
    t.pass(1);
    t.pass(2);
    let id = vault::create("password").unwrap();
    protect(&t.main, "one", "safe", &id);
    t.pass(3);
    let p = plan(&t.main, &t.copy, &t.state, 4).unwrap();
    assert_eq!(p.replaced, ["one.notation"]);
    let mut n = Notebook::open(&t.copy.join("one.notation"), "linux").unwrap();
    n.set_title("Late edit");
    n.flush().unwrap();
    // As in the coordinated write on the Mac, ask again before removal.
    let current = plan(&t.main, &t.copy, &t.state, 5).unwrap();
    assert!(current.replaced.is_empty());
    assert!(current.join.iter().any(|item| item.name == "one.notation"));
    t.pass(6);
    assert_eq!(title(&t.main, "one"), "Late edit");
    assert_eq!(title(&t.copy, "one"), "Late edit");
}

#[test]
fn replacement_requires_matching_document_and_operation_contents() {
    let t = Two::new("content");
    make(&t.main, "pad", "one");
    let original = t.main.join("one.notation");
    fs::create_dir_all(original.join("assets")).unwrap();
    fs::write(original.join("assets/doc.pdf"), b"original").unwrap();
    t.pass(1);
    let id = vault::create("password").unwrap();
    protect(&t.main, "one", "safe", &id);
    t.pass(2);
    let can_remove = || !plan(&t.main, &t.copy, &t.state, 3).unwrap().replaced.is_empty();
    assert!(can_remove());
    let old = t.copy.join("one.notation");
    fs::write(old.join("assets/doc.pdf"), b"modified").unwrap();
    assert!(!can_remove());
    let later = plan(&t.main, &t.copy, &t.state, 4 + MISSING_MS).unwrap();
    assert!(later.gone.is_empty());
    assert!(later.join.iter().any(|change| change.name == "one.notation"));
    fs::write(old.join("assets/doc.pdf"), b"original").unwrap();
    assert!(can_remove());
    let log = old.join("ops/pad.jsonl");
    let text = fs::read_to_string(&log).unwrap();
    let changed = text.replace("one", "two");
    assert_ne!(changed, text);
    fs::write(&log, changed).unwrap();
    assert!(!can_remove());
    fs::write(&log, text).unwrap();
    fs::write(t.copy.join("safe.notation/assets/doc.pdf"), []).unwrap();
    assert!(!can_remove());
}
