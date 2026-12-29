use notation_core::library::{change, folders, Folder, LibraryChange, LIBRARY_DIR};
use std::path::PathBuf;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("notation-library-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn listed(folder: &str, listed: bool) -> LibraryChange {
    LibraryChange::SetFolderListed { folder: folder.into(), listed }
}

fn style(folder: &str, color: &str, symbol: &str) -> LibraryChange {
    LibraryChange::SetFolderStyle { folder: folder.into(), color: color.into(), symbol: symbol.into() }
}

fn folder(path: &str, listed: bool, color: &str, symbol: &str) -> Folder {
    Folder { path: path.into(), listed, color: color.into(), symbol: symbol.into() }
}

#[test]
fn folders_merge_between_devices() {
    let (a, b) = (temp_dir("a"), temp_dir("b"));
    assert!(folders(&a).unwrap().is_empty());
    change(&a, "one", vec![listed("School", true), style("School", "#c0392b", "school"), listed("School/Physics", true)]).unwrap();
    // The other device has not seen it, and makes the same folder in another color.
    change(&b, "two", vec![listed("School", true), style("School", "#2e86c1", "book")]).unwrap();
    let copy = |from: &PathBuf, to: &PathBuf, device: &str| {
        let file = format!("{LIBRARY_DIR}/{device}.jsonl");
        std::fs::copy(from.join(&file), to.join(&file)).unwrap();
    };
    copy(&a, &b, "one");
    copy(&b, &a, "two");
    let merged = folders(&a).unwrap();
    assert_eq!(merged, folders(&b).unwrap());
    // Same clock: the later device id wins.
    assert_eq!(merged, [folder("School", true, "#2e86c1", "book"), folder("School/Physics", true, "", "")]);

    // A change made after seeing both wins over both, whatever the device.
    change(&a, "one", vec![listed("School/Physics", false), style("School", "", "")]).unwrap();
    copy(&a, &b, "one");
    assert_eq!(folders(&b).unwrap(), [folder("School", true, "", ""), folder("School/Physics", false, "", "")]);
}

#[test]
fn damaged_and_newer_logs() {
    let dir = temp_dir("damaged");
    change(&dir, "one", vec![listed("A", true)]).unwrap();
    let log = dir.join(LIBRARY_DIR).join("one.jsonl");
    let mut text = std::fs::read_to_string(&log).unwrap();
    text.push_str("{\"lamport\":2,\"device\":\"one\",\"changes\":[{\"type\":\"fromTheFuture\"}]}\n{\"lamport\":3,\"dev");
    std::fs::write(&log, text).unwrap();
    change(&dir, "one", vec![listed("B", true)]).unwrap();
    assert_eq!(folders(&dir).unwrap().len(), 2);
}

#[test]
fn invalid_folders_are_refused() {
    let dir = temp_dir("invalid");
    for bad in ["", "/", "A/", "/A", "A//B", " A", "A/ B", ".", "..", "A/../B", "A/.\nB"] {
        assert!(change(&dir, "one", vec![listed(bad, true)]).is_err(), "{bad:?}");
    }
    assert!(change(&dir, "../one", vec![listed("A", true)]).is_err());
    assert!(!dir.exists());
}
