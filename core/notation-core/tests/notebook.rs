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
fn deletion_can_be_taken_back_and_expires_after_the_last_change() {
    use notation_core::notebook::DELETED_KEPT_MS;
    let dir = temp_dir("deleted");
    let mut a = Notebook::create(&dir, "aaaa", "nb", "T", PageTemplate::Blank).unwrap();
    let modified = a.info().modified;
    assert_eq!((a.info().deleted, a.info().expires), (0, 0));
    a.set_deleted(modified + 1000);
    a.flush().unwrap();
    assert!(!a.can_undo());

    let mut b = Notebook::open(&dir, "bbbb").unwrap();
    let info = b.info();
    assert_eq!((info.deleted, info.modified), (modified + 1000, modified));
    assert_eq!(info.expires, modified + 1000 + DELETED_KEPT_MS);

    // Deleted long ago, but written in just now: kept from now.
    b.set_deleted(5);
    let page = b.page_ids()[0].clone();
    draw(&mut b, &page, 100.0);
    assert_eq!(b.info().deleted, 5);
    assert_eq!(b.info().expires, b.info().modified + DELETED_KEPT_MS);

    b.set_deleted(0);
    b.flush().unwrap();
    a.reload().unwrap();
    assert_eq!((a.info().deleted, a.info().expires), (0, 0));
    assert_eq!(a.page_ids().len(), 1);
}

#[test]
fn favorite_merges_and_does_not_count_as_a_modification() {
    let dir = temp_dir("favorite");
    let mut a = Notebook::create(&dir, "aaaa", "nb", "T", PageTemplate::Blank).unwrap();
    let modified = a.info().modified;
    assert!(!a.info().favorite);
    a.set_favorite(true);
    a.flush().unwrap();
    assert!(!a.can_undo());

    let mut b = Notebook::open(&dir, "bbbb").unwrap();
    assert_eq!((b.info().favorite, b.info().modified), (true, modified));
    b.set_favorite(false);
    b.flush().unwrap();
    a.reload().unwrap();
    assert!(!a.info().favorite);
}

#[test]
fn motif_covers_travel_between_devices_as_the_others() {
    use notation_core::cover::{catalog, render, seed_of};
    let dir = temp_dir("motifs");
    let mut a = Notebook::create(&dir, "aaaa", "nb", "Studies", PageTemplate::Blank).unwrap();
    let mut b = Notebook::open(&dir, "bbbb").unwrap();
    for design in catalog().iter().filter(|d| ["rosette", "waves", "orbit", "leaf"].contains(&d.id)) {
        for v in &design.variants {
            let cover = Cover { design: design.id.into(), color: format!("#{:06x}", v.color), ..Default::default() };
            // Only what was always there: nothing new for other readers to understand.
            assert_eq!(serde_json::to_string(&cover).unwrap(), format!(r##"{{"design":"{}","color":"#{:06x}"}}"##, design.id, v.color));
            a.set_cover(cover.clone());
            a.set_title(v.name);
            a.flush().unwrap();
            b.reload().unwrap();
            assert_eq!((b.info().cover, b.info().title), (cover.clone(), v.name.to_string()));
            assert!(render(&b.info().cover, seed_of(&b.info().id), 60, None).is_some());
        }
    }
    // A title edit preserves the automatic choice. A legacy cover with no color
    // remains distinct even when it uses exactly the same design.
    let manual: Cover = serde_json::from_str(r#"{"design":"rosette"}"#).unwrap();
    assert_eq!(serde_json::to_string(&manual).unwrap(), r#"{"design":"rosette"}"#);
    let automatic = Cover { automatic: true, ..manual.clone() };
    a.set_cover(automatic.clone());
    a.flush().unwrap();
    b.reload().unwrap();
    b.set_title("Renamed");
    b.flush().unwrap();
    a.reload().unwrap();
    assert_eq!(a.info().cover, automatic);
    a.set_cover(manual.clone());
    a.flush().unwrap();
    b.reload().unwrap();
    assert_eq!(b.info().cover, manual);
    // A design from later on is kept as it is by who can not draw it.
    let later = Cover { design: "fromTheFuture".into(), color: "#010203".into(), label: "new".into(), ..Default::default() };
    a.set_cover(later.clone());
    a.flush().unwrap();
    b.reload().unwrap();
    b.set_title("Changed here");
    b.flush().unwrap();
    assert_eq!(Notebook::open(&dir, "cccc").unwrap().info().cover, later);
}

#[test]
fn cover_is_kept_and_does_not_count_as_a_modification() {
    let dir = temp_dir("cover");
    let mut a = Notebook::create(&dir, "aaaa", "nb", "T", PageTemplate::Genkoyoshi).unwrap();
    assert_eq!(a.info().cover, Cover::default());
    let modified = a.info().modified;
    std::thread::sleep(std::time::Duration::from_millis(5));
    let cover = Cover { design: "seigaiha".into(), color: "#1f3f68".into(), ..Default::default() };
    a.set_cover(cover.clone());
    a.flush().unwrap();
    let mut b = Notebook::open(&dir, "bbbb").unwrap();
    assert_eq!(b.info().cover, cover);
    assert_eq!(b.info().modified, modified);
    assert_eq!(b.info().pages[0].template, PageTemplate::Genkoyoshi);
    assert!(!a.can_undo());
    // Back to the first page.
    b.set_cover(Cover::default());
    b.flush().unwrap();
    assert_eq!(Notebook::open(&dir, "cccc").unwrap().info().cover, Cover::default());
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
    assert_eq!(nb.select_lasso(&page, &lasso, false), 1);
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

/// Points of the visible strokes on a page, as shown.
fn shown(nb: &Notebook, page: &str) -> Vec<Vec<InkPoint>> {
    let d = nb.document();
    d.page_strokes(d.page(page).unwrap()).map(|s| s.points.clone()).collect()
}

fn rotations(nb: &Notebook) -> Vec<u32> {
    nb.info().pages.iter().map(|p| p.rotation).collect()
}

fn mesh_bounds(m: &Mesh) -> notation_core::geometry::Rect {
    let mut r = notation_core::geometry::Rect::empty();
    for v in &m.vertices {
        r.include(v.x, v.y);
    }
    r
}

fn mesh_area(m: &Mesh) -> f32 {
    m.indices
        .chunks_exact(3)
        .map(|t| {
            let [a, b, c] = [0, 1, 2].map(|k| &m.vertices[t[k] as usize]);
            ((b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y)).abs() * 0.5
        })
        .sum()
}

#[test]
fn turning_a_page_keeps_the_shape_of_fountain_pen_strokes() {
    let dir = temp_dir("rotatenib");
    let mut nb = Notebook::create(&dir, "dev", "nb", "T", PageTemplate::Blank).unwrap();
    let p = nb.page_ids()[0].clone();
    // Along the nib's edge: the thinnest line this pen makes.
    let line = |nb: &mut Notebook, angle: f32| {
        assert!(nb.begin_stroke(&p, StrokeStyle::new(Tool::Fountain, Color(0xff), 3.0)));
        let samples: Vec<RawSample> = (0..60)
            .map(|i| RawSample { x: 200.0 + angle.cos() * i as f32 * 2.0, y: 300.0 + angle.sin() * i as f32 * 2.0, pressure: 0.15, altitude: 1.2, azimuth: 0.3, timestamp: i as f64 / 240.0 })
            .collect();
        nb.add_samples(&samples);
        let live = mesh_area(&nb.active_mesh());
        nb.end_stroke().unwrap();
        live
    };
    let nib = notation_core::ink::NIB_ANGLE;
    let thin = line(&mut nb, nib);
    let close = |a: f32, b: f32| (a / b - 1.0).abs() < 0.02;
    for _ in 0..4 {
        assert!(nb.rotate_page(&p, 1, false));
        let m = mesh_area(&nb.page_mesh(&p));
        assert!(close(m, thin), "{m} {thin}");
    }
    // Writing on a turned page: the nib is held as usual, before and after saving.
    nb.rotate_page(&p, 1, false);
    let live = line(&mut nb, nib);
    assert!(close(live, thin));
    let both = mesh_area(&nb.page_mesh(&p));
    assert!(close(both, 2.0 * thin), "{both} {thin}");
    nb.flush().unwrap();
    let again = mesh_area(&Notebook::open(&dir, "dev").unwrap().page_mesh(&p));
    assert!(close(again, both));
}

#[test]
fn turning_a_page_turns_its_ink() {
    let dir = temp_dir("rotate");
    let mut nb = Notebook::create(&dir, "dev", "nb", "T", PageTemplate::Blank).unwrap();
    let first = nb.page_ids()[0].clone();
    let ids = nb.insert_document_pages(Some(&first), "assets/doc.pdf", &[(612.0, 792.0), (300.0, 400.0)]);
    let p = ids[1].clone();
    draw(&mut nb, &p, 100.0);
    let before = shown(&nb, &p);
    let upright = nb.page_mesh(&p);

    assert!(nb.rotate_page(&p, 1, false));
    assert_eq!(rotations(&nb), vec![0, 0, 90]);
    let paper = nb.info().pages[2].paper;
    assert_eq!((paper.width, paper.height), (400.0, 300.0));
    let after = shown(&nb, &p);
    assert!((after[0][0].x - (400.0 - before[0][0].y)).abs() < 1e-3 && (after[0][0].y - before[0][0].x).abs() < 1e-3);
    // The mesh is not the one cached before turning, and has the same shape.
    let turned = nb.page_mesh(&p);
    let (a, b) = (mesh_bounds(&upright), mesh_bounds(&turned));
    for (was, is) in [(400.0 - a.max_y, b.min_x), (400.0 - a.min_y, b.max_x), (a.min_x, b.min_y), (a.max_x, b.max_y)] {
        assert!((was - is).abs() < 0.05, "{a:?} {b:?}");
    }
    assert!((mesh_area(&turned) / mesh_area(&upright) - 1.0).abs() < 0.01);

    // Writing, selecting and erasing on the turned page use its shown coordinates.
    let s = draw(&mut nb, &p, 250.0);
    assert!((nb.document().strokes[&s].stroke.points[0].y - 250.0).abs() < 0.01);
    assert_eq!(nb.select_lasso(&p, &[(40.0, 240.0), (240.0, 240.0), (240.0, 260.0), (40.0, 260.0)], false), 1);
    nb.set_selection_transform(notation_core::geometry::Affine::translation(10.0, 5.0));
    assert!(nb.commit_selection_transform());
    assert!((shown(&nb, &p)[1][0].y - 255.0).abs() < 0.01);
    nb.clear_selection();
    assert!(nb.erase(&p, Eraser { a: (150.0, 250.0), b: (150.0, 260.0), radius: 5.0 }, true));
    assert_eq!(shown(&nb, &p).len(), 3);

    // A copy looks the same; the file gives the same page back.
    let copy = nb.duplicate_page(&p).unwrap();
    assert_eq!(shown(&nb, &copy), shown(&nb, &p));
    assert_eq!(rotations(&nb), vec![0, 0, 90, 90]);
    nb.flush().unwrap();
    let again = Notebook::open(&dir, "dev").unwrap();
    assert_eq!(rotations(&again), rotations(&nb));
    assert_eq!(visible_strokes(&again), visible_strokes(&nb));

    // Four quarter turns are none; undo turns back.
    let start = shown(&nb, &p);
    for _ in 0..4 {
        assert!(nb.rotate_page(&p, 1, false));
    }
    assert_eq!(shown(&nb, &p), start);
    assert!(nb.undo());
    assert_eq!(rotations(&nb)[2], 0);
    assert_eq!(shown(&nb, &p)[0], before[0]);
}

#[test]
fn turning_a_whole_document_and_paper_of_turned_pages() {
    let dir = temp_dir("rotatedoc");
    let mut nb = Notebook::create(&dir, "dev", "nb", "T", PageTemplate::Blank).unwrap();
    let first = nb.page_ids()[0].clone();
    let a = nb.insert_document_pages(Some(&first), "assets/a.pdf", &[(300.0, 400.0), (300.0, 400.0)]);
    let b = nb.insert_document_pages(Some(&a[1]), "assets/b.pdf", &[(300.0, 400.0)]);
    nb.rotate_page(&a[1], 2, false);
    // Each page turns from where it is; other documents and pages stay.
    assert!(nb.rotate_page(&a[0], -1, true));
    assert_eq!(rotations(&nb), vec![0, 270, 90, 0]);
    assert!(nb.undo());
    assert_eq!(rotations(&nb), vec![0, 0, 180, 0]);
    assert!(nb.redo());
    // Without a document only the page itself turns.
    assert!(nb.rotate_page(&first, 1, true));
    assert_eq!(rotations(&nb), vec![90, 270, 90, 0]);
    assert!(!nb.rotate_page(&b[0], 4, false));
    // Paper is given as shown.
    let wide = Paper { width: 842.0, height: 595.0, ..Paper::default() };
    assert!(nb.set_paper(None, wide));
    assert!(nb.info().pages.iter().all(|p| p.paper == wide));
    assert!(!nb.set_paper(None, wide));
    // A page added after a turned one has the paper seen there.
    let new = nb.add_page_after(Some(&a[0]), None);
    let info = nb.info();
    let new = info.pages.iter().find(|p| p.id == new).unwrap();
    assert_eq!((new.paper, new.rotation), (wide, 0));
}

#[test]
fn ink_and_turns_from_two_devices_merge() {
    let dir = temp_dir("rotatemerge");
    let mut a = Notebook::create(&dir, "aaaa", "nb", "T", PageTemplate::Blank).unwrap();
    let first = a.page_ids()[0].clone();
    let p = a.insert_document_pages(Some(&first), "assets/a.pdf", &[(300.0, 400.0)])[0].clone();
    a.flush().unwrap();
    let mut b = Notebook::open(&dir, "bbbb").unwrap();
    // One writes on the upright page while the other turns it (and writes too).
    draw(&mut b, &p, 100.0);
    let upright = shown(&b, &p)[0][0];
    a.rotate_page(&p, 1, false);
    draw(&mut a, &p, 200.0);
    let turned = shown(&a, &p)[0][0];
    a.flush().unwrap();
    b.flush().unwrap();
    a.reload().unwrap();
    b.reload().unwrap();
    assert_eq!(visible_strokes(&a), visible_strokes(&b));
    // Both strokes are where they were written on the document.
    let all = shown(&a, &p);
    assert_eq!(all.len(), 2);
    assert!(all.iter().any(|s| (s[0].x - (400.0 - upright.y)).abs() < 1e-3 && (s[0].y - upright.x).abs() < 1e-3));
    assert!(all.iter().any(|s| s[0] == turned));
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

#[test]
fn erasing_twice_over_the_same_place_is_undone_at_once() {
    let dir = temp_dir("erase-twice");
    let mut nb = Notebook::create(&dir, "deviceA", "nb", "T", PageTemplate::Blank).unwrap();
    let page = nb.page_ids()[0].clone();
    draw(&mut nb, &page, 100.0);
    let whole = visible_strokes(&nb);
    // The second time it cuts a piece left by the first one.
    nb.begin_group();
    for x in [100.0, 160.0] {
        assert!(nb.erase(&page, Eraser { a: (x, 90.0), b: (x, 110.0), radius: 4.0 }, true));
    }
    nb.end_group();
    let cut = visible_strokes(&nb);
    assert_eq!(cut.len(), 3);
    assert!(nb.undo());
    assert_eq!(visible_strokes(&nb), whole);
    assert!(nb.redo());
    assert_eq!(visible_strokes(&nb), cut);
}

fn text_box(page: &str, x: i32, y: i32, text: &str) -> TextBox {
    TextBox {
        id: String::new(),
        page: page.into(),
        frame: TextFrame { x, y, width: 10000, height: 2000, angle: 0 },
        content: TextContent {
            text: text.into(),
            font: "serif".into(),
            size: 1600,
            color: Color(0x1c1c1eff),
            align: TextAlign::Center,
            bold: true,
            italic: false,
            underline: false,
            strike: false,
            spacing: 100,
            runs: Vec::new(),
            lists: Vec::new(),
        },
    }
}

fn texts(nb: &Notebook, page: usize) -> Vec<TextBox> {
    nb.info().pages[page].texts.clone()
}

#[test]
fn text_is_written_undone_and_saved() {
    let dir = temp_dir("text");
    let mut nb = Notebook::create(&dir, "deviceA", "nb", "T", PageTemplate::Blank).unwrap();
    let page = nb.page_ids()[0].clone();
    assert!(nb.add_text(text_box("nowhere", 0, 0, "Lost")).is_none());

    // Typing is saved now and then, and is one step to undo.
    nb.begin_group();
    let id = nb.add_text(text_box(&page, 5000, 6000, "He")).unwrap();
    let mut t = texts(&nb, 0)[0].clone();
    assert_eq!(t.id, id);
    let revision = nb.info().pages[0].revision;
    t.content.text = "Hello".into();
    assert!(nb.update_text(t.clone()));
    assert!(!nb.update_text(t.clone()));
    assert!(nb.info().pages[0].revision > revision);
    t.content.text = "Hello world".into();
    t.frame.height = 4000;
    assert!(nb.update_text(t.clone()));
    nb.end_group();
    assert!(nb.undo());
    assert!(texts(&nb, 0).is_empty());
    assert!(nb.redo());
    assert_eq!(texts(&nb, 0), [t.clone()]);

    // Two edits of the same text in one step.
    nb.begin_group();
    for text in ["Hello world!", "Hello world!?"] {
        assert!(nb.update_text(TextBox { content: TextContent { text: text.into(), ..t.content.clone() }, ..t.clone() }));
    }
    nb.end_group();
    assert!(nb.undo());
    assert_eq!(texts(&nb, 0), [t.clone()]);
    assert!(nb.redo());
    assert_eq!(texts(&nb, 0)[0].content.text, "Hello world!?");
    assert!(nb.undo());

    // Copied with the page, on its own.
    let copy = nb.duplicate_page(&page).unwrap();
    assert!(nb.delete_text(&id));
    assert!(!nb.delete_text(&id));
    assert!(!nb.update_text(t.clone()));
    assert!(texts(&nb, 0).is_empty());
    assert_eq!((&texts(&nb, 1)[0].content, &texts(&nb, 1)[0].page), (&t.content, &copy));
    nb.flush().unwrap();
    let again = Notebook::open(&dir, "deviceA").unwrap();
    assert_eq!(texts(&again, 1), texts(&nb, 1));
    assert!(texts(&again, 0).is_empty());
}

#[test]
fn text_moved_and_edited_on_two_devices_keeps_both() {
    let dir = temp_dir("text-merge");
    let mut a = Notebook::create(&dir, "deviceA", "nb", "T", PageTemplate::Blank).unwrap();
    let page = a.page_ids()[0].clone();
    a.add_text(text_box(&page, 5000, 6000, "One")).unwrap();
    a.flush().unwrap();
    let mut b = Notebook::open(&dir, "deviceB").unwrap();
    let t = texts(&a, 0)[0].clone();
    a.update_text(TextBox { frame: TextFrame { x: 9000, ..t.frame }, ..t.clone() });
    b.update_text(TextBox { content: TextContent { text: "Two".into(), ..t.content.clone() }, ..t });
    a.flush().unwrap();
    b.flush().unwrap();
    a.reload().unwrap();
    b.reload().unwrap();
    assert_eq!(texts(&a, 0), texts(&b, 0));
    assert_eq!((texts(&a, 0)[0].frame.x, texts(&a, 0)[0].content.text.as_str()), (9000, "Two"));
}

#[test]
fn text_turns_with_its_page() {
    let dir = temp_dir("text-turn");
    let mut nb = Notebook::create(&dir, "deviceA", "nb", "T", PageTemplate::Blank).unwrap();
    let page = nb.page_ids()[0].clone();
    nb.add_text(text_box(&page, 5000, 6000, "Before")).unwrap();
    let before = texts(&nb, 0);
    assert!(nb.rotate_page(&page, 1, false));
    let height = (nb.info().pages[0].paper.width * 100.0).round() as i32;
    let turned = &texts(&nb, 0)[0].frame;
    assert_eq!((turned.x, turned.y, turned.angle), (height - 6000, 5000, 9000));
    // Written upright on the turned page.
    nb.add_text(text_box(&page, 1000, 2000, "After")).unwrap();
    assert_eq!(texts(&nb, 0)[1].frame, text_box(&page, 1000, 2000, "").frame);
    assert!(nb.rotate_page(&page, -1, false));
    assert_eq!(texts(&nb, 0)[0], before[0]);
    assert_eq!(texts(&nb, 0)[1].frame.angle, 27000);
}

#[test]
fn lasso_takes_text_with_the_ink() {
    let dir = temp_dir("text-lasso");
    let mut nb = Notebook::create(&dir, "deviceA", "nb", "T", PageTemplate::Blank).unwrap();
    let page = nb.page_ids()[0].clone();
    draw(&mut nb, &page, 100.0);
    let id = nb.add_text(text_box(&page, 6000, 12000, "Label")).unwrap();
    nb.add_text(text_box(&page, 6000, 60000, "Far")).unwrap();
    let around = [(20.0, 80.0), (260.0, 80.0), (260.0, 160.0), (20.0, 160.0)];
    assert_eq!(nb.select_lasso(&page, &around, false), 2);
    assert_eq!(nb.selection_text_ids(), [id.clone()]);
    let b = nb.selection_bounds().unwrap();
    assert!((b.max_y - 140.0).abs() < 0.01);

    // Twice as large around the origin: one step, same text box.
    nb.set_selection_transform(geometry::Affine { a: 2.0, b: 0.0, c: 0.0, d: 2.0, tx: 0.0, ty: 0.0 });
    assert!(nb.commit_selection_transform());
    let t = texts(&nb, 0)[0].clone();
    assert_eq!((t.frame.x, t.frame.width, t.content.size), (12000, 20000, 3200));
    assert_eq!(nb.selection_count(), 2);
    assert!(nb.recolor_selection(Color(0xd2281eff)));
    assert_eq!(texts(&nb, 0)[0].content.color, Color(0xd2281eff));

    let copied = nb.selection_json().unwrap();
    assert_eq!(nb.paste_json(&page, &copied, (300.0, 400.0)), 2);
    assert_eq!(texts(&nb, 0).len(), 3);
    let p = nb.selection_bounds().unwrap();
    assert!(((p.min_x + p.max_x) / 2.0 - 300.0).abs() < 0.1 && ((p.min_y + p.max_y) / 2.0 - 400.0).abs() < 0.1);
    assert!(nb.delete_selection());
    assert_eq!(texts(&nb, 0).len(), 2);
    for _ in 0..4 {
        assert!(nb.undo());
    }
    assert_eq!(texts(&nb, 0)[0].frame, text_box(&page, 6000, 12000, "").frame);
    assert_eq!(texts(&nb, 0)[0].content.size, 1600);

    // Copies made before there was text are lists of strokes.
    let only_ink = "[{\"id\":\"\",\"page\":\"\",\"tool\":\"pen\",\"color\":\"#1c1c1eff\",\"width\":2.0,\"points\":[0,0,100,1200,0,0,1000,0,100,1200,0,4]}]";
    assert_eq!(nb.paste_json(&page, only_ink, (100.0, 100.0)), 1);
}

#[test]
fn clicks_select_what_is_on_top() {
    let dir = temp_dir("select-at");
    let mut nb = Notebook::create(&dir, "deviceA", "nb", "T", PageTemplate::Blank).unwrap();
    let page = nb.page_ids()[0].clone();
    draw(&mut nb, &page, 100.0);
    draw(&mut nb, &page, 200.0);
    // Turned by 90 degrees: it covers x from 80 to 100 and y from 90 to 190.
    let mut t = text_box(&page, 10000, 9000, "Label");
    t.frame.angle = 9000;
    let text = nb.add_text(t).unwrap();

    assert!(!nb.select_at(&page, (300.0, 400.0), 4.0, false));
    assert!(nb.select_at(&page, (90.0, 101.0), 4.0, false));
    assert_eq!((nb.selection_count(), nb.selection_text_ids().len()), (1, 0));
    assert!(nb.select_at(&page, (90.0, 150.0), 4.0, false));
    assert_eq!(nb.selection_text_ids(), [text.clone()]);
    assert_eq!(nb.selection_count(), 1);
    // More, one at a time; again, and it leaves.
    assert!(nb.select_at(&page, (150.0, 100.0), 4.0, true));
    assert!(nb.select_at(&page, (150.0, 200.0), 4.0, true));
    assert_eq!(nb.selection_count(), 3);
    assert!(nb.select_at(&page, (85.0, 150.0), 4.0, true));
    assert_eq!((nb.selection_count(), nb.selection_text_ids().len()), (2, 0));
    assert!(!nb.select_at(&page, (300.0, 400.0), 4.0, true));
    assert_eq!(nb.selection_count(), 2);

    // An area adds to it, without taking anything twice.
    let around = [(20.0, 80.0), (260.0, 80.0), (260.0, 195.0), (20.0, 195.0)];
    assert_eq!(nb.select_lasso(&page, &around, true), 3);
    assert_eq!(nb.select_lasso(&page, &around, false), 2);
    assert!(nb.select_at(&page, (150.0, 100.0), 4.0, true));
    assert!(nb.select_at(&page, (90.0, 150.0), 4.0, true));
    assert_eq!((nb.selection_count(), nb.selection_page()), (0, None));
}

fn at(x: f32, y: f32) -> RawSample {
    RawSample { x, y, pressure: 0.15, altitude: 1.2, azimuth: 0.3, timestamp: 0.0 }
}

/// A slash as high as a letter, from x, y.
fn letter(nb: &mut Notebook, page: &str, x: f32, y: f32) {
    assert!(nb.begin_stroke(page, PEN));
    nb.add_samples(&[at(x, y), at(x + 6.0, y + 10.0)]);
    nb.end_stroke().unwrap();
}

#[test]
fn writing_is_split_in_lines_and_its_key_follows_it() {
    let dir = temp_dir("writing");
    let mut nb = Notebook::create(&dir, "a", "id", "t", PageTemplate::Lined).unwrap();
    let page = nb.page_ids()[0].clone();
    assert_eq!((nb.info().pages[0].ink, nb.writing(&page).len()), (0, 0));
    for y in [100.0, 130.0] {
        for x in [50.0, 60.0, 70.0] {
            letter(&mut nb, &page, x, y);
        }
    }
    let ink = nb.info().pages[0].ink;
    let lines = nb.writing(&page);
    assert_eq!(lines.iter().map(|(_, s)| s.len()).collect::<Vec<_>>(), [3, 3]);
    let first = lines[0].0.key;

    // Only the line written in changes; undone, both are as before.
    letter(&mut nb, &page, 80.0, 130.0);
    let now = nb.writing(&page);
    assert_eq!(now[0].0.key, first);
    assert_ne!(nb.info().pages[0].ink, ink);
    nb.undo();
    assert_eq!(nb.info().pages[0].ink, ink);

    // Highlighters are not writing; the key is the same when opened again.
    let hl = StrokeStyle { tool: Tool::Highlighter, ..PEN };
    nb.begin_stroke(&page, hl);
    nb.add_samples(&[at(50.0, 100.0), at(90.0, 100.0)]);
    nb.end_stroke().unwrap();
    nb.flush().unwrap();
    assert_eq!(Notebook::open(&dir, "b").unwrap().info().pages[0].ink, ink);
}

/// Nothing changes on the page when the Pencil lifts: the line that was being drawn is the one kept.
#[test]
fn pencil_looks_the_same_live_and_saved() {
    let dir = temp_dir("pencil-live");
    let mut nb = Notebook::create(&dir, "deviceA", "nb1", "Sketch", PageTemplate::Blank).unwrap();
    let page = nb.page_ids()[0].clone();
    assert!(nb.begin_stroke(&page, StrokeStyle::new(Tool::Pencil, Color(0x38383cff), 2.4)));
    let samples: Vec<RawSample> = (0..120)
        .map(|i| {
            let u = i as f32 / 119.0;
            // From light to firm, and from upright to leaning.
            RawSample { x: 50.0 + u * 200.0, y: 100.0 + 9.0 * (u * 20.0).sin(), pressure: 0.01 + 0.4 * u, altitude: 1.2 - 0.9 * u, azimuth: 0.6, timestamp: 1.0 + i as f64 / 240.0 }
        })
        .collect();
    nb.add_samples(&samples);
    let live = nb.active_mesh();
    nb.end_stroke().unwrap();
    let same = |a: &notation_core::mesh::Mesh, b: &notation_core::mesh::Mesh| {
        assert_eq!(a.indices, b.indices);
        for (v, w) in a.vertices.iter().zip(&b.vertices) {
            assert!((v.x - w.x).abs() < 0.05 && (v.y - w.y).abs() < 0.05, "{v:?} {w:?}");
            assert_eq!((v.edge, v.material, v.texture_scale), (w.edge, w.material, w.texture_scale));
            assert!((v.color >> 24).abs_diff(w.color >> 24) <= 2, "{v:?} {w:?}");
        }
    };
    let kept = nb.page_mesh(&page);
    same(&live, &kept);
    nb.flush().unwrap();
    same(&kept, &Notebook::open(&dir, "deviceA").unwrap().page_mesh(&page));
}

#[test]
fn rapid_parallel_strokes_keep_both_ends_and_visible_meshes() {
    for tool in [Tool::Pen, Tool::Pencil] {
        check_parallel_lines(tool, 12.0, 2);
        check_parallel_lines(tool, 360.0, 97);
    }
}

fn check_parallel_lines(tool: Tool, length: f32, count: usize) {
    let dir = temp_dir("parallel");
    let mut nb = Notebook::create(&dir, "deviceA", "nb", "Lines", PageTemplate::Blank).unwrap();
    let page = nb.page_ids()[0].clone();
    let mut time = 10.0;
    let mut expected = Vec::new();
    for i in 0..100 {
        let x = 30.0 + i as f32 * 5.0;
        let style = StrokeStyle::new(tool, PEN.color, 2.0);
        assert!(nb.begin_stroke(&page, style));
        let samples: Vec<_> = (0..count).map(|j| RawSample {
            x,
            y: 50.0 + length * j as f32 / (count - 1) as f32,
            pressure: if i % 2 == 0 || j == 0 || j == count - 1 { 0.0 } else { 0.12 },
            altitude: 1.1,
            azimuth: 0.3,
            timestamp: time + j as f64 / 240.0,
        }).collect();
        time = samples.last().unwrap().timestamp + 0.001;
        nb.add_samples(&samples[..1]);
        nb.set_predicted(&[RawSample { y: 500.0, ..samples[0] }]);
        assert!(!nb.active_mesh().is_empty());
        for batch in samples[1..].chunks(4) {
            nb.add_samples(batch);
        }
        nb.set_predicted(&[]);
        let live = nb.active_mesh();
        assert!(live.vertices.iter().any(|v| v.y >= 50.0 + length && v.color >> 24 > 0));
        expected.push((nb.end_stroke().unwrap(), x, 50.0 + length));
        if i % 10 == 9 {
            nb.flush().unwrap();
        }
    }
    let check = |book: &mut Notebook| {
        let doc = book.document();
        let lines: Vec<_> = doc.page_strokes(doc.page(&page).unwrap()).collect();
        assert_eq!(lines.len(), expected.len());
        for (line, (id, x, end)) in lines.iter().zip(&expected) {
            assert_eq!(&line.id, id);
            let first = line.points.first().unwrap();
            let last = line.points.last().unwrap();
            assert_eq!((first.x, first.y, last.x, last.y), (*x, 50.0, *x, *end));
        }
        let mesh = book.page_mesh(&page);
        for (_, x, end) in &expected {
            let mut column = mesh.indices.iter().map(|&i| mesh.vertices[i as usize])
                .filter(|v| (v.x - x).abs() < 2.5 && v.color >> 24 > 0 && v.z < 1.0);
            assert!(column.clone().any(|v| v.y <= 50.0) && column.any(|v| v.y >= *end));
        }
    };
    check(&mut nb);
    check(&mut Notebook::open(&dir, "deviceA").unwrap());
}

#[test]
fn pencil_to_pen_keeps_only_the_received_part_of_an_interrupted_line() {
    // The canvas commits the real prefix on UIKit cancellation, just as on lift.
    // Run the same batches continuously, across a flush, and after reopening.
    for transition in ["continuous", "flush", "reopen"] {
        let dir = temp_dir(&format!("interrupted-{transition}"));
        let mut nb = Notebook::create(&dir, "deviceA", "nb", "Test", PageTemplate::Blank).unwrap();
        let page = nb.page_ids()[0].clone();
        for i in 0..30 {
            if i == 20 && transition != "continuous" {
                nb.flush().unwrap();
                if transition == "reopen" {
                    nb = Notebook::open(&dir, "deviceA").unwrap();
                }
            }
            let tool = if i < 20 { Tool::Pencil } else { Tool::Pen };
            assert!(nb.begin_stroke(&page, StrokeStyle::new(tool, PEN.color, 2.0)));
            let samples: Vec<_> = (0..=48).map(|j| RawSample {
                x: 30.0 + i as f32 * 8.0,
                y: 50.0 + j as f32 * 2.0,
                pressure: 0.1,
                altitude: 1.1,
                azimuth: 0.3,
                timestamp: 0.201 * i as f64 + j as f64 / 240.0,
            }).collect();
            nb.add_samples(&samples[..25]);
            nb.set_predicted(&samples[25..29]);
            assert!(!nb.active_mesh().is_empty());
            if i != 24 {
                nb.add_samples(&samples[25..]);
            }
            nb.set_predicted(&[]);
            assert!(nb.end_stroke().is_some());
        }
        nb.flush().unwrap();
        let again = Notebook::open(&dir, "deviceA").unwrap();
        let doc = again.document();
        let strokes: Vec<_> = doc.page_strokes(doc.page(&page).unwrap()).collect();
        assert_eq!(strokes.len(), 30);
        for (i, s) in strokes.iter().enumerate() {
            assert_eq!(s.style.tool, if i < 20 { Tool::Pencil } else { Tool::Pen });
            assert_eq!(s.points.first().unwrap().y, 50.0);
            assert_eq!(s.points.last().unwrap().y, if i == 24 { 98.0 } else { 146.0 });
        }
    }
}
