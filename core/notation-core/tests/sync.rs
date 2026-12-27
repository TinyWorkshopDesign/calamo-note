//! Two devices, each with its own folder, and a service that brings files from one
//! to the other as Syncthing does: whole files, in any order, late, and with what it
//! can not decide about set aside under another name.

use notation_core::library::{self, LibraryChange};
use notation_core::{transfer, vault, Color, Notebook, PageTemplate, RawSample, StrokeStyle, Tool};
use std::fs;
use std::path::{Path, PathBuf};

struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Temp {
        let dir = std::env::temp_dir().join(format!("notation-sync-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The same numbers at every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

fn write(nb: &mut Notebook, page: &str, x: f32) {
    nb.begin_stroke(page, StrokeStyle::new(Tool::Pen, Color(0x1c1c1eff), 2.0));
    let points: Vec<RawSample> =
        (0..12).map(|i| RawSample { x: x + i as f32 * 3.0, y: 100.0 + x, pressure: 0.3, altitude: 1.0, azimuth: 0.5, timestamp: i as f64 * 0.01 }).collect();
    nb.add_samples(&points);
    assert!(nb.end_stroke().is_some());
}

/// Everything a notebook shows, to compare it on two devices.
fn shown(nb: &Notebook) -> String {
    let doc = nb.document();
    let mut out = format!("{:?}\n", doc.title.value);
    for p in doc.visible_pages() {
        out += &format!("{} {:?} {:?}\n", p.id, p.template.value, doc.page_strokes(p).collect::<Vec<_>>());
    }
    out
}

/// Brings one file: first under the name of what is being received, then its own.
fn bring(from: &Path, to: &Path, file: &str) {
    let dest = to.join(file);
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    let tmp = dest.with_file_name(format!(".syncthing.{}.tmp", dest.file_name().unwrap().to_str().unwrap()));
    fs::copy(from.join(file), &tmp).unwrap();
    fs::rename(tmp, dest).unwrap();
}

#[test]
fn two_devices_end_up_with_the_same_notebook() {
    for seed in 1..=40 {
        let t = Temp::new(&format!("random-{seed}"));
        let mut dice = Dice(seed * 0x9E37_79B9);
        let dirs = [t.0.join("a/n.notation"), t.0.join("b/n.notation")];
        let first = Notebook::create(&dirs[0], "aaaa", "n", "Notes", PageTemplate::Lined).unwrap();
        for file in ["ops/aaaa.jsonl", "manifest.json"] {
            bring(&dirs[0], &dirs[1], file);
        }
        let mut nbs = [first, Notebook::open(&dirs[1], "bbbb").unwrap()];
        let logs = ["ops/aaaa.jsonl", "ops/bbbb.jsonl"];
        for step in 0..60 {
            let i = dice.roll(2) as usize;
            let pages: Vec<String> = nbs[i].document().visible_pages().map(|p| p.id.clone()).collect();
            let page = pages[dice.roll(pages.len() as u64) as usize].clone();
            match dice.roll(9) {
                0 => nbs[i].set_title(&format!("Title {step}")),
                1 => drop(nbs[i].add_page_after(Some(&page), None)),
                2 => _ = nbs[i].delete_page(&page),
                3 => _ = nbs[i].undo(),
                4 | 5 => write(&mut nbs[i], &page, dice.roll(300) as f32),
                6 => nbs[i].flush().unwrap(),
                // What the other wrote so far, seen while this one is open.
                7 if dirs[1 - i].join(logs[1 - i]).exists() => {
                    bring(&dirs[1 - i], &dirs[i], logs[1 - i]);
                    nbs[i].reload().unwrap();
                }
                // It is here, but nobody looked yet.
                _ if dirs[1 - i].join(logs[1 - i]).exists() => bring(&dirs[1 - i], &dirs[i], logs[1 - i]),
                _ => {}
            }
        }
        for i in [0, 1] {
            let page = nbs[i].document().visible_pages().next().unwrap().id.clone();
            write(&mut nbs[i], &page, 5.0);
            nbs[i].flush().unwrap();
        }
        for i in [0, 1] {
            bring(&dirs[1 - i], &dirs[i], logs[1 - i]);
        }
        for nb in &mut nbs {
            nb.reload().unwrap();
        }
        assert_eq!(shown(&nbs[0]), shown(&nbs[1]), "seed {seed}");
        for (dir, nb) in dirs.iter().zip(&nbs) {
            assert_eq!(shown(&Notebook::open(dir, "cccc").unwrap()), shown(nb), "seed {seed}, opened again");
            assert!(!nb.has_pending());
        }
    }
}

#[test]
fn half_a_log_is_read_as_far_as_it_goes() {
    let t = Temp::new("half");
    let (a, b) = (t.0.join("a.notation"), t.0.join("b.notation"));
    let mut nb = Notebook::create(&a, "aaaa", "n", "Notes", PageTemplate::Lined).unwrap();
    let page = nb.document().visible_pages().next().unwrap().id.clone();
    for x in 0..5 {
        write(&mut nb, &page, x as f32 * 20.0);
    }
    nb.flush().unwrap();
    bring(&a, &b, "manifest.json");
    let log = fs::read(a.join("ops/aaaa.jsonl")).unwrap();
    // No log at all, then cut anywhere, then whole.
    let mut other = Notebook::open(&b, "bbbb").unwrap();
    assert_eq!(other.document().visible_pages().count(), 0);
    fs::create_dir_all(b.join("ops")).unwrap();
    for cut in (0..log.len()).step_by(97).chain([log.len()]) {
        fs::write(b.join("ops/aaaa.jsonl"), &log[..cut]).unwrap();
        other.reload().unwrap();
    }
    assert_eq!(shown(&other), shown(&nb));
}

#[test]
fn a_log_that_was_set_aside_is_read_too() {
    let t = Temp::new("aside");
    let dir = t.0.join("n.notation");
    let mut nb = Notebook::create(&dir, "aaaa", "n", "Notes", PageTemplate::Lined).unwrap();
    let page = nb.document().visible_pages().next().unwrap().id.clone();
    let log = dir.join("ops/aaaa.jsonl");
    let start = fs::read(&log).unwrap();
    write(&mut nb, &page, 10.0);
    nb.flush().unwrap();
    let whole = shown(&nb);

    // An old version took the place of the last one, which was set aside.
    fs::rename(&log, dir.join("ops/aaaa.sync-conflict-20261224-101112-ABCDEFG.jsonl")).unwrap();
    fs::write(&log, start).unwrap();
    let mut other = Notebook::open(&dir, "bbbb").unwrap();
    assert_eq!(shown(&other), whole);
    // What is written next comes after all of it.
    write(&mut other, &page, 40.0);
    other.flush().unwrap();
    nb.reload().unwrap();
    assert_eq!(shown(&nb), shown(&other));

    // Not logs: a file being received, one of a name that is not a device's.
    fs::write(dir.join("ops/.syncthing.aaaa.jsonl.tmp"), "{\"lamport\":99").unwrap();
    fs::write(dir.join("ops/a copy.jsonl"), "{}\n").unwrap();
    assert_eq!(shown(&Notebook::open(&dir, "cccc").unwrap()), shown(&other));

    // They go along when the notebook is taken somewhere else.
    let moved = t.0.join("moved.notation");
    transfer::merge_package(&dir, &moved).unwrap();
    assert_eq!(shown(&Notebook::open(&moved, "cccc").unwrap()), shown(&other));
}

#[test]
fn a_log_set_aside_is_not_lost_when_a_notebook_becomes_secure() {
    let t = Temp::new("secure");
    let (dir, secure) = (t.0.join("n.notation"), t.0.join("s.notation"));
    let mut nb = Notebook::create(&dir, "aaaa", "n", "Notes", PageTemplate::Lined).unwrap();
    let page = nb.document().visible_pages().next().unwrap().id.clone();
    let start = fs::read(dir.join("ops/aaaa.jsonl")).unwrap();
    write(&mut nb, &page, 10.0);
    nb.flush().unwrap();
    fs::rename(dir.join("ops/aaaa.jsonl"), dir.join("ops/aaaa.sync-conflict-20261224-101112-ABCDEFG.jsonl")).unwrap();
    fs::write(dir.join("ops/aaaa.jsonl"), start).unwrap();
    let id = vault::create("password").unwrap();
    vault::protect(&dir, &secure, "s", &id).unwrap();
    assert_eq!(shown(&Notebook::open(&secure, "bbbb").unwrap()), shown(&nb));
}

#[test]
fn operations_added_in_the_middle_of_a_log_are_found() {
    let t = Temp::new("middle");
    let dir = t.0.join("n.notation");
    let mut nb = Notebook::create(&dir, "aaaa", "n", "Notes", PageTemplate::Lined).unwrap();
    let page = nb.document().visible_pages().next().unwrap().id.clone();
    for x in [10.0, 50.0] {
        write(&mut nb, &page, x);
        nb.flush().unwrap();
    }
    let log = dir.join("ops/aaaa.jsonl");
    let whole = fs::read_to_string(&log).unwrap();
    let lines: Vec<&str> = whole.lines().collect();
    fs::write(&log, format!("{}\n{}\n", lines[0], lines[2])).unwrap();
    let mut other = Notebook::open(&dir, "bbbb").unwrap();
    assert_ne!(shown(&other), shown(&nb));
    fs::write(&log, whole).unwrap();
    assert!(other.reload().unwrap());
    assert_eq!(shown(&other), shown(&nb));
    assert!(!other.reload().unwrap(), "nothing new");
}

#[test]
fn a_notebook_that_was_removed_is_not_half_made_again() {
    let t = Temp::new("removed");
    let dir = t.0.join("n.notation");
    let mut nb = Notebook::create(&dir, "aaaa", "n", "Notes", PageTemplate::Lined).unwrap();
    let aside = t.0.join("aside");
    fs::rename(&dir, &aside).unwrap();
    nb.set_title("Later");
    assert!(nb.flush().is_err());
    assert!(nb.has_pending() && !dir.exists());
    // It was only a disk that went away for a while.
    fs::rename(&aside, &dir).unwrap();
    nb.flush().unwrap();
    assert_eq!(Notebook::open(&dir, "bbbb").unwrap().document().title.value, "Later");
}

#[test]
fn folders_do_without_a_library_and_with_one_set_aside() {
    let t = Temp::new("library");
    assert!(library::folders(&t.0).unwrap().is_empty());
    assert!(!t.0.join("library").exists());
    let list = |f: &str| vec![LibraryChange::SetFolderListed { folder: f.into(), listed: true }];
    library::change(&t.0, "aaaa", list("School")).unwrap();
    let log = t.0.join("library/aaaa.jsonl");
    let start = fs::read(&log).unwrap();
    library::change(&t.0, "aaaa", list("Work")).unwrap();
    fs::rename(&log, t.0.join("library/aaaa.sync-conflict-20261224-101112-ABCDEFG.jsonl")).unwrap();
    fs::write(&log, start).unwrap();
    assert_eq!(library::folders(&t.0).unwrap().len(), 2);
}

#[test]
fn concurrent_deletions_keep_the_same_last_page_and_its_ink() {
    let t = Temp::new("last-page");
    let (a, b) = (t.0.join("a.notation"), t.0.join("b.notation"));
    let mut left = Notebook::create(&a, "left", "id", "title", PageTemplate::Blank).unwrap();
    let second = left.add_page(PageTemplate::Grid);
    write(&mut left, &second, 20.0);
    left.flush().unwrap();
    transfer::merge_package(&a, &b).unwrap();
    let mut right = Notebook::open(&b, "right").unwrap();
    let first = left.page_ids()[0].clone();
    assert!(left.delete_page(&first));
    assert!(right.delete_page(&second));
    left.flush().unwrap();
    right.flush().unwrap();
    transfer::merge_package(&a, &b).unwrap();
    transfer::merge_package(&b, &a).unwrap();
    left.reload().unwrap();
    right.reload().unwrap();
    assert_eq!(shown(&left), shown(&right));
    for path in [&a, &b] {
        let reopened = Notebook::open(path, "reader").unwrap();
        assert_eq!(reopened.page_ids(), [second.clone()]);
        assert_eq!(reopened.info().pages[0].stroke_count, 1);
    }
    left.add_page(PageTemplate::Blank);
    left.flush().unwrap();
    assert_eq!(Notebook::open(&a, "left").unwrap().page_ids().len(), 2);
}
