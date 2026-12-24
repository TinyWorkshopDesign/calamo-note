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

#[test]
fn secure_notebooks_stay_where_they_are() {
    let t = Two::new("secure");
    make(&t.main, "pad", "one");
    make(&t.main, "pad", "two");
    t.pass(1);
    t.pass(2);
    let id = vault::create("password").unwrap();
    vault::protect(&t.main.join("one.notation"), &t.main.join("safe.notation"), "safe", &id).unwrap();
    fs::remove_dir_all(t.main.join("one.notation")).unwrap();
    t.pass(10);
    // The copy that was not encrypted goes away too.
    assert_eq!(t.pass(10 + MISSING_MS), ["one.notation"]);
    assert!(!t.copy.join("safe.notation").exists());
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
