//! Text recognized by one device for the others.

use notation_core::recognized::{add, stamp, Reading, Recognized, Texts, RECOGNIZED_DIR};
use notation_core::{bridge, transfer, vault, Notebook, PageTemplate, RawSample, StrokeStyle, Tool, Color};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("notation-recognized-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn make(dir: &Path) {
    Notebook::create(dir, "linux", "id", "Notes", PageTemplate::Lined).unwrap().flush().unwrap();
}

fn reading(text: &str) -> Reading {
    Reading { text: text.into(), words: vec![0, text.len() as i32, 100, 200, 300, 120], lines: vec![0] }
}

fn line(key: u64, language: &str, text: &str) -> Recognized {
    Recognized::Line { key, languages: vec![language.into()], readings: vec![reading(text)] }
}

fn scan(page: u32, turns: u32, text: &str) -> Recognized {
    Recognized::Scan { asset: "assets/a.pdf".into(), page, turns, reading: reading(text) }
}

fn texts(package: &Path, key: u64) -> Vec<String> {
    Texts::load(package).unwrap().line(key).unwrap_or_default().into_iter().map(|r| r.text.clone()).collect()
}

#[test]
fn only_what_is_new_is_written() {
    let root = temp_dir("new");
    let nb = root.join("a.notation");
    make(&nb);
    let found = || vec![line(u64::MAX, "it-IT", "ciao"), line(7, "it-IT", "mondo"), scan(0, 1, "a page")];
    assert_eq!(add(&nb, "mac", found(), true).unwrap(), 3);
    assert!(!nb.join(RECOGNIZED_DIR).exists() && stamp(&nb).is_empty());
    assert_eq!(add(&nb, "mac", found(), false).unwrap(), 3);
    let before = stamp(&nb);
    assert_eq!(add(&nb, "mac", found(), false).unwrap(), 0);
    // Nor what another device has read.
    assert_eq!(add(&nb, "other", found(), false).unwrap(), 0);
    assert_eq!(stamp(&nb), before);
    let all = Texts::load(&nb).unwrap();
    assert_eq!(all.line(u64::MAX), Some(vec![&reading("ciao")]));
    assert_eq!(all.line(8), None);
    assert_eq!(all.scan("assets/a.pdf", 0, 1), Some(&reading("a page")));
    assert_eq!(all.scan("assets/a.pdf", 0, 0), None);
    // Read again in other languages, it takes the place of what the device had read.
    assert_eq!(add(&nb, "mac", vec![line(7, "en-US", "moon")], false).unwrap(), 1);
    assert_eq!(texts(&nb, 7), ["moon"]);
    assert_eq!(add(&nb, "other", vec![line(7, "fr-FR", "monde")], false).unwrap(), 1);
    assert_eq!(texts(&nb, 7), ["moon", "monde"]);
    // The notebook is what it was.
    assert_eq!(Notebook::open(&nb, "reader").unwrap().info().title, "Notes");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_line_cut_short_is_ignored() {
    let root = temp_dir("torn");
    let nb = root.join("a.notation");
    make(&nb);
    add(&nb, "mac", vec![line(1, "it", "uno")], false).unwrap();
    let log = nb.join(RECOGNIZED_DIR).join("mac.jsonl");
    fs::OpenOptions::new().append(true).open(&log).unwrap().write_all(b"{\"type\":\"line\",\"key\":2,").unwrap();
    assert_eq!(texts(&nb, 1), ["uno"]);
    assert_eq!(add(&nb, "mac", vec![line(2, "it", "due")], false).unwrap(), 1);
    assert_eq!((texts(&nb, 1), texts(&nb, 2)), (vec!["uno".to_string()], vec!["due".to_string()]));
    // One that Syncthing set aside is read too.
    fs::write(nb.join(RECOGNIZED_DIR).join("mac.sync-conflict-20261224-101010-ABCDEFG.jsonl"), format!("{}\n", serde_json::to_string(&line(3, "it", "tre")).unwrap())).unwrap();
    assert_eq!(texts(&nb, 3), ["tre"]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn nothing_is_written_beside_secure_notebooks_or_where_there_is_none() {
    let root = temp_dir("secure");
    let id = vault::create("a password").unwrap();
    let nb = root.join("s.notation");
    Notebook::create_secure(&id, &nb, "linux", "s", "Secret", PageTemplate::Lined).unwrap().flush().unwrap();
    assert_eq!(add(&nb, "mac", vec![line(1, "it", "uno")], false).unwrap(), 0);
    assert!(!nb.join(RECOGNIZED_DIR).exists());
    let gone = root.join("gone.notation");
    assert!(add(&gone, "mac", vec![line(1, "it", "uno")], false).is_err());
    assert!(!gone.exists());
    assert!(add(&nb, "../mac", Vec::new(), false).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_copy_gets_what_was_read_later() {
    let root = temp_dir("copy");
    let (main, copy, state) = (root.join("main"), root.join("copy"), root.join("state.json"));
    fs::create_dir_all(&main).unwrap();
    fs::create_dir_all(&copy).unwrap();
    let (a, b) = (main.join("a.notation"), copy.join("a.notation"));
    make(&a);
    let pass = || {
        for c in bridge::plan(&main, &copy, &state, 1).unwrap().join {
            assert!(!bridge::bring(&main, &copy, &c.name).unwrap());
            bridge::joined(&main, &copy, &state, &c).unwrap();
        }
    };
    for (key, text) in [(1, "uno"), (2, "due")] {
        add(&a, "mac", vec![line(key, "it", text)], false).unwrap();
        pass();
        // Once more, as the other folder has changed.
        pass();
        assert!(bridge::plan(&main, &copy, &state, 1).unwrap().join.is_empty());
        assert_eq!(texts(&b, key), [text]);
    }
    transfer::merge_package(&b, &a).unwrap();
    assert_eq!(texts(&a, 1), ["uno"]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn handwriting_is_known_by_its_line() {
    let root = temp_dir("ink");
    let nb = root.join("a.notation");
    make(&nb);
    let write = |x: f32| {
        let mut n = Notebook::open(&nb, "linux").unwrap();
        let page = n.info().pages[0].id.clone();
        n.begin_stroke(&page, StrokeStyle::new(Tool::Pen, Color(0x1c1c1eff), 2.0));
        for i in 0..12 {
            let at = i as f32;
            n.add_samples(&[RawSample { x: x + at, y: 100.0 + (at * 0.9).sin() * 8.0, pressure: 0.4, altitude: 1.2, azimuth: 0.0, timestamp: at as f64 * 0.01 }]);
        }
        n.end_stroke();
        n.flush().unwrap();
        n.writing(&page).into_iter().map(|(l, _)| l.key).collect::<Vec<_>>()
    };
    let first = write(50.0);
    assert_eq!(first.len(), 1);
    add(&nb, "mac", vec![line(first[0], "it", "i")], false).unwrap();
    assert_eq!(texts(&nb, first[0]), ["i"]);
    // Something was added to the line: it has to be read again.
    let second = write(66.0);
    assert_eq!(second.len(), 1);
    assert!(Texts::load(&nb).unwrap().line(second[0]).is_none());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn places_are_by_character() {
    // An emoji is two units of UTF-16.
    let r = Reading { text: "😀 però sì".into(), words: vec![0, 2, 0, 0, 100, 100, 3, 4, 200, 0, 400, 100, 8, 2, 0, 200, 200, 100], lines: vec![0, 8] };
    assert_eq!(r.rects((2, 6)), vec![[20.0, 0.0, 40.0, 10.0]]);
    assert_eq!(r.rects((4, 6)), vec![[40.0, 0.0, 20.0, 10.0]]);
    assert_eq!(r.rects((0, 9)), vec![[0.0, 0.0, 60.0, 10.0], [0.0, 20.0, 20.0, 10.0]]);
    // Whatever is in the file.
    assert!(Reading { text: "a".into(), words: vec![5, i32::MAX, 0, 0, 1], lines: vec![] }.rects((0, 1)).is_empty());
}

#[test]
fn fields_come_in_any_order() {
    let json = r#"[{"readings":[],"key":18446744073709551615,"languages":["it-IT"],"type":"line"},
        {"turns":1,"reading":{"lines":[],"words":[],"text":""},"page":2,"asset":"assets/a.pdf","type":"scan"}]"#;
    let found: Vec<Recognized> = serde_json::from_str(json).unwrap();
    assert_eq!(found[0], Recognized::Line { key: u64::MAX, languages: vec!["it-IT".into()], readings: Vec::new() });
    assert_eq!(found[1], Recognized::Scan { asset: "assets/a.pdf".into(), page: 2, turns: 1, reading: Reading::default() });
}
