use notation_core::store;
use notation_core::*;
use std::path::PathBuf;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("notation-test-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("Test.notation")
}

const PEN: StrokeStyle = StrokeStyle::new(Tool::Pen, Color(0x1c1c1eff), 2.0);

fn draw(nb: &mut Notebook, page: &str, y: f32) -> String {
    assert!(nb.begin_stroke(page, PEN));
    let samples: Vec<RawSample> = (0..60)
        .map(|i| RawSample { x: 50.0 + i as f32 * 3.0, y, pressure: 0.15, altitude: 1.2, azimuth: 0.3, timestamp: 10.0 + i as f64 / 240.0 })
        .collect();
    nb.add_samples(&samples[..30]);
    nb.set_predicted(&samples[30..32]);
    assert!(!nb.active_mesh().is_empty());
    nb.add_samples(&samples[30..]);
    nb.end_stroke().unwrap()
}

fn visible_strokes(nb: &Notebook) -> Vec<(String, Vec<i32>)> {
    let d = nb.document();
    let mut out = Vec::new();
    for p in d.visible_pages() {
        for s in d.page_strokes(p) {
            out.push((s.id.clone(), s.points.iter().flat_map(notation_core::ops::encode_point).collect()));
        }
    }
    out
}

#[test]
fn create_draw_save_reopen() {
    let dir = temp_dir("reopen");
    let mut nb = Notebook::create(&dir, "deviceA", "nb1", "Physics", PageTemplate::Lined).unwrap();
    let page = nb.page_ids()[0].clone();
    draw(&mut nb, &page, 100.0);
    draw(&mut nb, &page, 140.0);
    let p2 = nb.add_page(PageTemplate::Grid);
    draw(&mut nb, &p2, 100.0);
    assert!(!nb.page_mesh(&page).is_empty());
    nb.flush().unwrap();

    let again = Notebook::open(&dir, "deviceA").unwrap();
    assert_eq!(again.info().title, "Physics");
    assert_eq!(again.page_ids(), vec![page.clone(), p2.clone()]);
    assert_eq!(again.info().pages[1].template, PageTemplate::Grid);
    assert_eq!(visible_strokes(&again), visible_strokes(&nb));
    // The page mesh after loading equals the mesh drawn before saving.
    let mut nb2 = again;
    assert_eq!(nb2.page_mesh(&page), nb.page_mesh(&page));
}

#[test]
fn undo_redo_and_persistence() {
    let dir = temp_dir("undo");
    let mut nb = Notebook::create(&dir, "deviceA", "nb", "T", PageTemplate::Blank).unwrap();
    let page = nb.page_ids()[0].clone();
    let a = draw(&mut nb, &page, 100.0);
    let b = draw(&mut nb, &page, 200.0);
    assert!(nb.undo());
    assert!(!nb.document().is_stroke_visible(&b));
    assert!(nb.document().is_stroke_visible(&a));
    assert!(nb.redo());
    assert!(nb.document().is_stroke_visible(&b));
    // Partial erase through the middle of both strokes is one undo step.
    nb.begin_group();
    assert!(nb.erase(&page, Eraser { a: (100.0, 50.0), b: (100.0, 120.0), radius: 4.0 }, true));
    assert!(nb.erase(&page, Eraser { a: (100.0, 120.0), b: (100.0, 250.0), radius: 4.0 }, true));
    nb.end_group();
    assert_eq!(visible_strokes(&nb).len(), 4);
    assert!(nb.undo());
    let ids: Vec<String> = visible_strokes(&nb).into_iter().map(|s| s.0).collect();
    assert_eq!(ids, vec![a.clone(), b.clone()]);
    assert!(nb.redo());
    assert_eq!(visible_strokes(&nb).len(), 4);
    // Whole-stroke erase.
    nb.begin_group();
    assert!(nb.erase(&page, Eraser { a: (60.0, 100.0), b: (60.0, 100.0), radius: 3.0 }, false));
    nb.end_group();
    assert_eq!(visible_strokes(&nb).len(), 3);
    // Template change and undo.
    assert!(nb.set_page_template(&page, PageTemplate::Dotted));
    assert!(nb.undo());
    assert_eq!(nb.info().pages[0].template, PageTemplate::Blank);
    nb.flush().unwrap();
    let again = Notebook::open(&dir, "deviceA").unwrap();
    assert_eq!(visible_strokes(&again), visible_strokes(&nb));
    assert_eq!(again.info().pages[0].template, PageTemplate::Blank);
}

#[test]
fn devices_merge_deterministically() {
    let dir = temp_dir("merge");
    let mut a = Notebook::create(&dir, "aaaa", "nb", "Shared", PageTemplate::Blank).unwrap();
    let page = a.page_ids()[0].clone();
    let s = draw(&mut a, &page, 100.0);
    a.flush().unwrap();

    // Device B opens the same package (as if synced) and edits concurrently with A.
    let mut b = Notebook::open(&dir, "bbbb").unwrap();
    assert_eq!(visible_strokes(&b), visible_strokes(&a));
    draw(&mut b, &page, 300.0);
    b.set_page_template(&page, PageTemplate::Grid);
    b.set_title("From B");
    // A erases half of the shared stroke and changes the template at the same time.
    assert!(a.erase(&page, Eraser { a: (100.0, 100.0), b: (100.0, 100.0), radius: 5.0 }, true));
    a.set_page_template(&page, PageTemplate::Dotted);
    a.flush().unwrap();
    b.flush().unwrap();
    // Each device wrote only its own file.
    assert!(store::log_path(&dir, "aaaa").exists());
    assert!(store::log_path(&dir, "bbbb").exists());

    assert!(a.reload().unwrap());
    assert!(b.reload().unwrap());
    let c = Notebook::open(&dir, "cccc").unwrap();
    assert_eq!(visible_strokes(&a), visible_strokes(&b));
    assert_eq!(visible_strokes(&a), visible_strokes(&c));
    assert!(!visible_strokes(&a).iter().any(|x| x.0 == s));
    assert_eq!(visible_strokes(&a).len(), 3);
    assert_eq!(a.info().pages[0].template, b.info().pages[0].template);
    assert_eq!(a.info().pages[0].template, c.info().pages[0].template);
    assert_eq!(a.info().title, "From B");
    assert_eq!(c.info().title, "From B");

    // New local ops after a merge are ordered after everything seen.
    let t = draw(&mut a, &page, 500.0);
    a.flush().unwrap();
    assert!(b.reload().unwrap());
    assert!(b.document().is_stroke_visible(&t));
    assert!(!b.reload().unwrap());
}

#[test]
fn folder_merges_and_does_not_count_as_a_modification() {
    let dir = temp_dir("folder");
    let mut a = Notebook::create(&dir, "aaaa", "nb", "T", PageTemplate::Blank).unwrap();
    assert_eq!(a.info().folder, "");
    let modified = a.info().modified;
    let mut b = Notebook::open(&dir, "bbbb").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    // Filed in different folders at the same time: the same one wins everywhere.
    a.set_folder("School");
    b.set_folder("Work");
    let page = b.page_ids()[0].clone();
    a.flush().unwrap();
    b.flush().unwrap();
    a.reload().unwrap();
    b.reload().unwrap();
    assert_eq!(a.info().folder, "Work");
    assert_eq!(b.info().folder, "Work");
    assert_eq!(a.info().modified, modified);
    assert!(!a.can_undo());
    draw(&mut b, &page, 100.0);
    assert!(b.info().modified > modified);
    b.set_folder("");
    b.flush().unwrap();
    assert_eq!(Notebook::open(&dir, "cccc").unwrap().info().folder, "");
}

#[test]
fn torn_log_line_is_ignored_and_repaired() {
    let dir = temp_dir("torn");
    let mut nb = Notebook::create(&dir, "dev", "nb", "T", PageTemplate::Blank).unwrap();
    let page = nb.page_ids()[0].clone();
    draw(&mut nb, &page, 100.0);
    nb.flush().unwrap();
    // Simulate a crash in the middle of writing a line.
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().append(true).open(store::log_path(&dir, "dev")).unwrap();
    f.write_all(b"{\"lamport\":99,\"dev").unwrap();
    drop(f);
    let mut again = Notebook::open(&dir, "dev").unwrap();
    assert_eq!(visible_strokes(&again).len(), 1);
    draw(&mut again, &page, 200.0);
    again.flush().unwrap();
    let third = Notebook::open(&dir, "dev").unwrap();
    assert_eq!(visible_strokes(&third).len(), 2);
}

#[test]
fn highlighters_render_under_pens() {
    let dir = temp_dir("layers");
    let mut nb = Notebook::create(&dir, "dev", "nb", "T", PageTemplate::Blank).unwrap();
    let page = nb.page_ids()[0].clone();
    draw(&mut nb, &page, 100.0);
    let hl = StrokeStyle::new(Tool::Highlighter, Color(0xffd60a66), 14.0);
    nb.begin_stroke(&page, hl);
    nb.add_samples(&[
        RawSample { x: 40.0, y: 100.0, pressure: 0.5, altitude: 1.0, azimuth: 0.0, timestamp: 0.0 },
        RawSample { x: 200.0, y: 100.0, pressure: 0.5, altitude: 1.0, azimuth: 0.0, timestamp: 0.1 },
    ]);
    nb.end_stroke().unwrap();
    let m = nb.page_mesh(&page);
    let hl_color = Color(0xffd60a66).packed_le();
    let hl_z = m.vertices.iter().filter(|v| v.color == hl_color).map(|v| v.z).fold(f32::INFINITY, f32::min);
    let pen_z = m.vertices.iter().filter(|v| v.color != hl_color).map(|v| v.z).fold(f32::NEG_INFINITY, f32::max);
    assert!(pen_z < hl_z, "pen ink must be in front of the highlighter");
    // The file names the tool.
    nb.flush().unwrap();
    let text = std::fs::read_to_string(store::log_path(&dir, "dev")).unwrap_or_default();
    assert!(text.contains("\"tool\":\"pen\""));
}

#[test]
fn lasso_move_recolor_copy_paste_delete() {
    use notation_core::geometry::Affine;
    let dir = temp_dir("lasso");
    let mut nb = Notebook::create(&dir, "dev", "nb", "T", PageTemplate::Blank).unwrap();
    let page = nb.page_ids()[0].clone();
    let a = draw(&mut nb, &page, 100.0); // x 50...227
    let b = draw(&mut nb, &page, 300.0);
    // Lasso around the first stroke only.
    let lasso = [(40.0, 80.0), (240.0, 80.0), (240.0, 120.0), (40.0, 120.0)];
    assert_eq!(nb.select_lasso(&page, &lasso), 1);
    let before = nb.selection_bounds().unwrap();
    // Live transform hides the stroke from the page mesh and shows it in the selection mesh.
    nb.set_selection_transform(Affine::translation(0.0, 50.0));
    assert!(!nb.selection_mesh().is_empty());
    assert!(!nb.selection_outline_mesh(1.0).is_empty());
    assert!(nb.commit_selection_transform());
    assert!(!nb.document().is_stroke_visible(&a));
    let after = nb.selection_bounds().unwrap();
    assert!((after.min_y - before.min_y - 50.0).abs() < 0.05);
    // Scale by 2 doubles the width.
    nb.set_selection_transform(Affine { a: 2.0, d: 2.0, ..Affine::IDENTITY });
    nb.commit_selection_transform();
    assert_eq!(visible_strokes(&nb).len(), 2);
    // Recolor.
    assert!(nb.recolor_selection(Color(0xD2281EFF)));
    // Copy and paste.
    let json = nb.selection_json().unwrap();
    assert_eq!(nb.paste_json(&page, &json, (300.0, 600.0)), 1);
    assert_eq!(visible_strokes(&nb).len(), 3);
    let pasted = nb.selection_bounds().unwrap();
    assert!(((pasted.min_x + pasted.max_x) * 0.5 - 300.0).abs() < 0.1);
    // Delete the pasted copy, then undo everything back to the start.
    assert!(nb.delete_selection());
    assert_eq!(visible_strokes(&nb).len(), 2);
    while nb.can_undo() {
        nb.undo();
    }
    assert!(visible_strokes(&nb).is_empty());
    while nb.can_redo() {
        nb.redo();
    }
    assert_eq!(visible_strokes(&nb).len(), 2);
    assert!(nb.document().is_stroke_visible(&b));
    nb.flush().unwrap();
    assert_eq!(visible_strokes(&Notebook::open(&dir, "dev").unwrap()), visible_strokes(&nb));
}

#[test]
fn pages_insert_move_duplicate_and_paper() {
    let dir = temp_dir("pages");
    let mut nb = Notebook::create(&dir, "dev", "nb", "T", PageTemplate::Lined).unwrap();
    let p1 = nb.page_ids()[0].clone();
    let p3 = nb.add_page(PageTemplate::Grid);
    // Insert between the two.
    let p2 = nb.add_page_after(Some(&p1), None);
    assert_eq!(nb.page_ids(), vec![p1.clone(), p2.clone(), p3.clone()]);
    // The inserted page takes the template of the page it follows.
    assert_eq!(nb.info().pages[1].template, PageTemplate::Lined);
    // Insert at the start.
    let p0 = nb.add_page_after(None, Some(PageTemplate::Blank));
    assert_eq!(nb.page_ids(), vec![p0.clone(), p1.clone(), p2.clone(), p3.clone()]);
    // Move the first page to the end and back.
    assert!(nb.move_page(&p0, 3));
    assert_eq!(nb.page_ids(), vec![p1.clone(), p2.clone(), p3.clone(), p0.clone()]);
    assert!(nb.undo());
    assert_eq!(nb.page_ids()[0], p0);
    assert!(nb.redo());
    // Duplicate a page with its strokes.
    draw(&mut nb, &p1, 100.0);
    let copy = nb.duplicate_page(&p1).unwrap();
    assert_eq!(nb.page_ids(), vec![p1.clone(), copy.clone(), p2.clone(), p3.clone(), p0.clone()]);
    assert_eq!(nb.info().pages[1].stroke_count, 1);
    // Paper: landscape A5 cream on one page, then on all.
    let a5 = Paper { width: 595.0, height: 420.0, color: Color(0xFBF7ECFF), spacing: 30.0 };
    assert!(nb.set_paper(Some(&p2), a5));
    assert_eq!(nb.info().pages[2].paper, a5);
    assert!(nb.set_paper(None, Paper::default()));
    assert!(nb.info().pages.iter().all(|p| p.paper == Paper::default()));
    assert!(nb.undo());
    assert_eq!(nb.info().pages[2].paper, a5);
    nb.flush().unwrap();
    let again = Notebook::open(&dir, "dev").unwrap();
    assert_eq!(again.page_ids(), nb.page_ids());
    assert_eq!(again.info().pages[2].paper, a5);
    // A page added by an older version (no position) keeps creation order.
    let text = std::fs::read_to_string(store::log_path(&dir, "dev")).unwrap();
    assert!(text.lines().next().unwrap().contains("\"addPage\"") && !text.lines().next().unwrap().contains("position"));
}

#[test]
fn concurrent_page_moves_converge() {
    let dir = temp_dir("pagemerge");
    let mut a = Notebook::create(&dir, "aaaa", "nb", "T", PageTemplate::Blank).unwrap();
    let p1 = a.page_ids()[0].clone();
    let p2 = a.add_page(PageTemplate::Blank);
    let p3 = a.add_page(PageTemplate::Blank);
    a.flush().unwrap();
    let mut b = Notebook::open(&dir, "bbbb").unwrap();
    a.move_page(&p1, 2);
    b.move_page(&p3, 0);
    b.add_page_after(Some(&p2), None);
    a.flush().unwrap();
    b.flush().unwrap();
    a.reload().unwrap();
    b.reload().unwrap();
    assert_eq!(a.page_ids(), b.page_ids());
    assert_eq!(a.page_ids(), Notebook::open(&dir, "cccc").unwrap().page_ids());
    assert_eq!(a.page_ids().len(), 4);
}

#[test]
fn document_pages_keep_their_background() {
    let dir = temp_dir("pdfpages");
    let mut nb = Notebook::create(&dir, "dev", "nb", "T", PageTemplate::Lined).unwrap();
    let first = nb.page_ids()[0].clone();
    let last = nb.add_page(PageTemplate::Lined);
    let ids = nb.insert_document_pages(Some(&first), "assets/doc.pdf", &[(612.0, 792.0), (792.0, 612.0), (612.0, 792.0)]);
    assert_eq!(ids.len(), 3);
    // Inserted between the two existing pages, in document order.
    let mut expected = vec![first.clone()];
    expected.extend(ids.iter().cloned());
    expected.push(last.clone());
    assert_eq!(nb.page_ids(), expected);
    let info = nb.info();
    assert_eq!(info.pages[2].background, Some(Background { asset: "assets/doc.pdf".into(), page: 1 }));
    assert_eq!(info.pages[2].paper.width, 792.0);
    assert_eq!(info.pages[2].template, PageTemplate::Blank);
    // Duplicating keeps the background; one undo removes the whole import.
    draw(&mut nb, &ids[0], 100.0);
    let dup = nb.duplicate_page(&ids[0]).unwrap();
    assert_eq!(nb.info().pages.iter().find(|p| p.id == dup).unwrap().background.as_ref().unwrap().page, 0);
    nb.flush().unwrap();
    let again = Notebook::open(&dir, "dev").unwrap();
    let bg = |i: &notation_core::NotebookInfo, id: &str| i.pages.iter().find(|p| p.id == id).unwrap().background.clone();
    for id in &ids {
        assert_eq!(bg(&again.info(), id), bg(&info, id));
    }
    nb.undo();
    nb.undo();
    nb.undo();
    assert_eq!(nb.page_ids(), vec![first, last]);
}
