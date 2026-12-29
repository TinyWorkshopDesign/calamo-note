use notation_core::transfer::merge_package;
use notation_core::{Notebook, PageTemplate};
use std::fs;
use std::path::{Path, PathBuf};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("notation-transfer-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn titled(dir: &Path, device: &str, title: &str) {
    let mut nb = Notebook::open(dir, device).unwrap();
    nb.set_title(title);
    nb.flush().unwrap();
}

fn title(dir: &Path) -> String {
    Notebook::open(dir, "reader").unwrap().info().title
}

#[test]
fn a_notebook_is_copied_whole_and_joined_later() {
    let root = temp_dir("join");
    let (a, b) = (root.join("a.notation"), root.join("b.notation"));
    Notebook::create(&a, "mac", "id", "First", PageTemplate::Lined).unwrap().flush().unwrap();
    fs::create_dir_all(a.join("assets")).unwrap();
    fs::write(a.join("assets/one.pdf"), vec![7u8; 200_000]).unwrap();
    fs::write(a.join(".DS_Store"), "x").unwrap();
    // Left by an attempt that did not end.
    fs::create_dir_all(root.join(".b.notation.partial/ops")).unwrap();
    merge_package(&a, &b).unwrap();
    assert_eq!(title(&b), "First");
    assert_eq!(fs::read(b.join("assets/one.pdf")).unwrap().len(), 200_000);
    assert!(!b.join(".DS_Store").exists() && !root.join(".b.notation.partial").exists());

    // Changed in both places by different devices: both stay, in either direction.
    titled(&a, "mac", "From the Mac");
    titled(&b, "ipad", "From the iPad");
    fs::write(a.join("assets/two.jpg"), "photo").unwrap();
    merge_package(&a, &b).unwrap();
    merge_package(&b, &a).unwrap();
    assert_eq!(title(&a), title(&b));
    assert!(b.join("assets/two.jpg").exists());
    for dir in [&a, &b] {
        assert_eq!(fs::read_dir(dir.join("ops")).unwrap().count(), 2);
    }
    // Nothing new: the files are not written again.
    let log = b.join("ops/mac.jsonl");
    let before = fs::metadata(&log).unwrap().modified().unwrap();
    merge_package(&a, &b).unwrap();
    assert_eq!(fs::metadata(&log).unwrap().modified().unwrap(), before);
}

#[test]
fn a_shorter_or_cut_log_takes_nothing_away() {
    let root = temp_dir("short");
    let (a, b) = (root.join("a.notation"), root.join("b.notation"));
    Notebook::create(&a, "mac", "id", "First", PageTemplate::Lined).unwrap().flush().unwrap();
    merge_package(&a, &b).unwrap();
    titled(&b, "mac", "Second");
    let long = fs::read(b.join("ops/mac.jsonl")).unwrap();
    merge_package(&a, &b).unwrap();
    assert_eq!(fs::read(b.join("ops/mac.jsonl")).unwrap(), long);
    // A last line half written is left out, and comes with the whole one.
    fs::write(a.join("ops/mac.jsonl"), &long[..long.len() - 9]).unwrap();
    merge_package(&a, &b).unwrap();
    merge_package(&b, &a).unwrap();
    assert_eq!(fs::read(a.join("ops/mac.jsonl")).unwrap(), long);
}

#[test]
fn what_can_not_be_joined_is_refused() {
    let root = temp_dir("refused");
    let (a, b, c) = (root.join("a.notation"), root.join("b.notation"), root.join("c.notation"));
    Notebook::create(&a, "mac", "id", "First", PageTemplate::Lined).unwrap().flush().unwrap();
    merge_package(&a, &b).unwrap();
    // One device wrote different things under the same number.
    titled(&a, "mac", "Here");
    titled(&b, "mac", "There");
    let kept = fs::read(b.join("ops/mac.jsonl")).unwrap();
    assert!(merge_package(&a, &b).is_err());
    assert_eq!(fs::read(b.join("ops/mac.jsonl")).unwrap(), kept);
    // Another notebook, the same one, and something that is not a notebook.
    Notebook::create(&c, "mac", "other", "Other", PageTemplate::Lined).unwrap().flush().unwrap();
    assert!(merge_package(&a, &c).is_err());
    assert!(merge_package(&a, &a).is_err());
    assert!(merge_package(&root, &root.join("d.notation")).is_err());
    // A document that is not the same in the two places.
    let d = root.join("e.notation");
    merge_package(&a, &d).unwrap();
    for (dir, text) in [(&a, "one"), (&d, "two")] {
        fs::create_dir_all(dir.join("assets")).unwrap();
        fs::write(dir.join("assets/x.pdf"), text).unwrap();
    }
    assert!(merge_package(&a, &d).is_err());
}

#[cfg(unix)]
#[test]
fn symlinks_in_a_package_are_refused() {
    use std::os::unix::fs::symlink;
    let root = temp_dir("symlink");
    let secret = root.join("secret.txt");
    fs::write(&secret, "top secret").unwrap();
    let (a, b) = (root.join("a.notation"), root.join("b.notation"));
    Notebook::create(&a, "mac", "id", "First", PageTemplate::Lined).unwrap().flush().unwrap();
    fs::create_dir_all(a.join("assets")).unwrap();
    symlink(&secret, a.join("assets/leak.pdf")).unwrap();
    assert!(merge_package(&a, &b).is_err());
    assert!(!b.exists());
}

#[cfg(unix)]
#[test]
fn a_linked_assets_directory_in_the_destination_is_refused() {
    use std::os::unix::fs::symlink;
    let root = temp_dir("linked-destination");
    let (a, b) = (root.join("a.notation"), root.join("b.notation"));
    Notebook::create(&a, "mac", "id", "First", PageTemplate::Lined).unwrap().flush().unwrap();
    merge_package(&a, &b).unwrap();
    fs::create_dir(a.join("assets")).unwrap();
    fs::write(a.join("assets/new.pdf"), "document").unwrap();
    symlink(&root, b.join("assets")).unwrap();
    assert!(merge_package(&a, &b).is_err());
    assert!(!root.join("new.pdf").exists());
    fs::remove_dir_all(root).unwrap();
}
