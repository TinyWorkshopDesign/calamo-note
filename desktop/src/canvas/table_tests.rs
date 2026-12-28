//! What people do with tables, with keys, a mouse and fingers, and notebooks that come
//! from other devices. All data are invented.

use super::tables::*;
use super::*;
use crate::tables::{At, Area, Table};
use egui::{Key, Pos2, Vec2, pos2, vec2};
use notation_core::Locale;
use notation_core::table::Format;
use std::path::{Path, PathBuf};

struct Desk {
    dir: PathBuf,
    c: Canvas,
    tools: Tools,
    time: f64,
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn tools(kind: Kind) -> Tools {
    let mut tools = Tools::default();
    tools.choose(kind);
    tools
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("notation-tables-{name}-{}.notation", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Letters to measure with.
fn fonts() -> egui::Context {
    let ctx = egui::Context::default();
    let mut book = crate::fonts::FontBook::new().expect("fonts of the system");
    ctx.set_fonts(book.definitions(&Default::default()));
    ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
    ctx
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
        let target = to.join(e.file_name());
        if e.path().is_dir() { copy(&e.path(), &target) } else { std::fs::copy(e.path(), target).map(|_| ()).unwrap() }
    }
}

fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().map(Result::unwrap) {
        if e.path().is_dir() { out.extend(files(&e.path())) } else { out.push((e.path(), std::fs::read(e.path()).unwrap())) }
    }
    out.sort();
    out
}

fn place(s: &str) -> At {
    let letters: String = s.chars().take_while(|c| c.is_alphabetic()).collect();
    At { row: s[letters.len()..].parse::<usize>().unwrap() - 1, column: letters.bytes().fold(0, |n, b| n * 26 + (b - b'A') as usize + 1) - 1 }
}

impl Desk {
    fn on(notebook: Notebook, dir: PathBuf) -> Desk {
        let mut c = Canvas::new(notebook);
        c.sheet = Sheet::new(Locale::italian());
        c.set_around([0.0, 60.0, 0.0, 0.0]);
        c.resize((900.0, 1200.0), 1.0);
        c.refresh();
        Desk { dir, c, tools: tools(Kind::Table), time: 0.0 }
    }

    fn new(name: &str) -> Desk {
        let dir = folder(name);
        let mut notebook = Notebook::create(&dir, "test", "", "", notation_core::PageTemplate::Blank).unwrap();
        notebook.add_page_after(None, None);
        Desk::on(notebook, dir)
    }

    /// A copy of the notebook made by the Apple app.
    fn apple(name: &str) -> Desk {
        let dir = folder(name);
        copy(&Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/test/apple-tables.notation"), &dir);
        Desk::on(Notebook::open(&dir, "linux").unwrap(), dir)
    }

    fn table(&self, name: &str) -> Arc<Table> {
        self.c.sheet.all.iter().find(|t| t.name == name).unwrap_or_else(|| panic!("no table {name}")).clone()
    }

    /// As it is shown, with usual spaces.
    fn shown(&self, name: &str, cell: &str) -> String {
        self.table(name).cell(place(cell)).map_or(String::new(), |c| c.text.replace(['\u{a0}', '\u{202f}'], " "))
    }

    /// Adds one with these cells, on a page.
    fn add(&mut self, name: &str, page: usize, at: (f32, f32), rows: &[&[&str]]) -> String {
        let page = self.c.pages[page].id.clone();
        let like = Table::blank(rows.len(), rows[0].len(), 90.0 * rows[0].len() as f32, &page, at, name);
        self.c.new_table(Some(like));
        let id = self.c.open_table().unwrap().id.clone();
        for row in rows {
            for (i, text) in row.iter().enumerate() {
                if i > 0 {
                    self.c.step(Step::Tab, false);
                }
                self.c.type_text(text);
            }
            self.c.step(Step::Enter, false);
        }
        // Without the line that Enter can have added.
        while self.table(name).rows.len() > rows.len() {
            self.c.undo(true, self.time);
        }
        self.c.close_table();
        id
    }

    fn open(&mut self, name: &str, cell: &str) {
        let id = self.table(name).id.clone();
        self.c.open_cell(&id, place(cell));
    }

    fn type_in(&mut self, name: &str, cell: &str, text: &str) {
        self.open(name, cell);
        self.c.type_text(text);
        self.c.commit_cell();
    }

    fn draft(&self) -> &str {
        &self.c.sheet.open.as_ref().unwrap().draft
    }

    /// On the screen, of a point of a table.
    fn point(&self, name: &str, p: Pos2) -> Pos2 {
        let t = self.table(name);
        self.c.table_view(self.c.page_of(&t).unwrap()).point(&t, p)
    }

    fn cell(&self, name: &str, cell: &str) -> Pos2 {
        let r = self.table(name).cell_rect(place(cell));
        self.point(name, r.center())
    }

    fn touch(&self, p: Pos2, source: Source) -> Touch {
        Touch { source, x: p.x, y: p.y, pressure: None, altitude: 1.5, azimuth: 0.0, time: self.time }
    }

    fn drag_with(&mut self, source: Source, from: Pos2, to: Pos2) {
        self.time += 1.0;
        self.c.sheet.time = self.time;
        self.c.place_chrome();
        self.c.press(self.touch(from, source), &self.tools);
        if from != to {
            for i in 1..=10 {
                self.time += 0.02;
                self.c.moved(self.touch(from + (to - from) * i as f32 / 10.0, source));
            }
        }
        self.time += 0.02;
        self.c.release(self.touch(to, source));
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.drag_with(Source::Mouse, from, to);
    }

    fn click(&mut self, p: Pos2) {
        self.drag(p, p);
    }

    fn keys(&mut self, keys: &[Key]) {
        for k in keys {
            assert!(self.c.table_key(*k, false, false), "{k:?} does nothing");
        }
    }

    fn undo(&mut self) {
        self.c.undo(true, self.time);
    }
}

const PRICES: &[&[&str]] = &[&["Voce", "Pezzi", "Prezzo", "Totale"], &["Viti", "4", "2,50 €", "=B2*C2"], &["Dadi", "10", "0,20 €", "=B3*C3"], &["Totale", "", "", "=SOMMA(D2:D3)"]];

#[test]
fn keys_write_in_cells() {
    let mut d = Desk::new("keys");
    d.add("Spese", 0, (60.0, 80.0), PRICES);
    assert_eq!([d.shown("Spese", "D2"), d.shown("Spese", "D3"), d.shown("Spese", "D4")], ["10,00 €", "2,00 €", "12,00 €"]);
    // Typing takes the place of what is there; Enter goes down.
    d.open("Spese", "B2");
    d.c.type_text("5");
    d.keys(&[Key::Enter]);
    assert_eq!((d.shown("Spese", "B2").as_str(), d.shown("Spese", "D4").as_str(), d.c.table_address().as_str()), ("5", "14,50 €", "B3"));
    // One step to undo.
    d.undo();
    assert_eq!(d.shown("Spese", "D4"), "12,00 €");
    // Tab goes on to the right, and Enter goes back under the first of them.
    d.open("Spese", "A2");
    d.c.type_text("Rondelle");
    d.keys(&[Key::Tab]);
    d.c.type_text("8");
    d.keys(&[Key::Tab]);
    assert_eq!(d.c.table_address(), "C2");
    d.keys(&[Key::Enter]);
    assert_eq!((d.c.table_address().as_str(), d.shown("Spese", "A2").as_str(), d.shown("Spese", "D2").as_str()), ("A3", "Rondelle", "20,00 €"));
    // Escape leaves the cell as it was.
    d.open("Spese", "A3");
    d.c.type_text("no");
    d.keys(&[Key::Escape]);
    assert_eq!(d.shown("Spese", "A3"), "Dadi");
    // Arrows, also with Shift.
    d.open("Spese", "A2");
    d.keys(&[Key::ArrowDown, Key::ArrowRight]);
    assert!(d.c.table_key(Key::ArrowDown, false, true) && d.c.table_key(Key::ArrowRight, false, true));
    assert_eq!(d.c.table_address(), "B3:C4");
    // Delete empties them, all at once.
    d.keys(&[Key::Delete]);
    assert_eq!((d.shown("Spese", "B3").as_str(), d.shown("Spese", "C3").as_str()), ("", ""));
    d.undo();
    assert_eq!((d.shown("Spese", "B3").as_str(), d.shown("Spese", "C3").as_str()), ("10", "0,20 €"));
    // F2 writes in what is there; undo while writing only takes back the cell.
    d.open("Spese", "A3");
    d.keys(&[Key::F2]);
    d.c.type_text(" M5");
    assert_eq!(d.draft(), "Dadi M5");
    d.undo();
    assert_eq!((d.shown("Spese", "A3").as_str(), d.shown("Spese", "A2").as_str()), ("Dadi", "Rondelle"));
}

#[test]
fn what_is_written_is_saved_before_the_notebook_closes() {
    let mut d = Desk::new("close");
    d.add("Spese", 0, (60.0, 80.0), PRICES);
    d.open("Spese", "B2");
    d.c.type_text("7");
    assert!(d.c.prepare_close(1.0));
    let again = Notebook::open(&d.dir, "other").unwrap();
    let d2 = Desk::on(again, folder("close-2"));
    assert_eq!(d2.shown("Spese", "D2"), "17,50 €");
}

#[test]
fn formulas_take_cells_with_a_click_on_every_page() {
    let mut d = Desk::new("pick");
    d.add("Spese", 0, (60.0, 80.0), PRICES);
    d.add("Riepilogo", 0, (60.0, 400.0), &[&["A", "B"], &["C", ""]]);
    d.add("Altrove", 1, (60.0, 80.0), &[&["Q", ""], &["3", ""]]);
    d.open("Riepilogo", "B2");
    d.c.type_text("=");
    assert!(d.c.can_pick());
    d.click(d.cell("Spese", "D2"));
    assert_eq!(d.draft(), "=Spese!D2");
    // Another click takes its place, a drag takes more of them.
    d.drag(d.cell("Spese", "D2"), d.cell("Spese", "D3"));
    assert_eq!(d.draft(), "=Spese!D2:D3");
    d.keys(&[Key::Backspace]);
    d.c.set_caret(0, false);
    d.c.set_caret(99, true);
    d.c.type_text("=somma(");
    d.drag(d.cell("Spese", "B2"), d.cell("Spese", "B3"));
    d.c.type_text(")+");
    let o = d.c.sheet.open.as_ref().unwrap();
    assert_eq!(o.references().len(), 1);
    // On the second page the cell being written stays where it is.
    d.c.show_page(1);
    assert_eq!(d.c.away_from(), Some(0));
    d.click(d.cell("Altrove", "A2"));
    assert_eq!(d.c.sheet.open.as_ref().unwrap().references().len(), 2);
    d.c.go_home();
    assert_eq!(d.c.away_from(), None);
    d.keys(&[Key::Enter]);
    assert_eq!(d.shown("Riepilogo", "B2"), "17");
    let id = d.table("Riepilogo").id.clone();
    let cell = d.table("Riepilogo").id(place("B2")).unwrap();
    let input = d.c.notebook.cell_input(&id, (&cell.0, &cell.1), &Locale::italian()).unwrap();
    assert_eq!(input, "=SOMMA(Spese!B2:B3)+Altrove!A2");
    // The names in formulas follow the tables.
    let prices = d.table("Spese").id.clone();
    d.c.rename_table(&prices, "Officina");
    assert_eq!(d.c.notebook.cell_input(&id, (&cell.0, &cell.1), &Locale::italian()).unwrap(), "=SOMMA(Officina!B2:B3)+Altrove!A2");
    // A function under numbers takes them.
    d.type_in("Officina", "B4", "");
    d.open("Officina", "B4");
    d.c.insert_function(0);
    assert_eq!(d.draft(), "=SOMMA(B2:B3)");
    d.keys(&[Key::Enter]);
    assert_eq!(d.shown("Officina", "B4"), "14");
}

#[test]
fn errors_say_which_cell_they_come_from() {
    let mut d = Desk::new("errors");
    d.add("Costi", 0, (60.0, 80.0), &[&["Per pezzo", "=B3/B2"], &["Pezzi", ""], &["Costo", "12"]]);
    d.open("Costi", "B1");
    let look = d.c.sheet.open.as_ref().unwrap().look.clone().unwrap();
    assert_eq!(look.error, Some(notation_core::table::ErrorKind::Division));
    let cause = look.cause.unwrap();
    assert_eq!((cause.why, cause.name.as_str()), (notation_core::sheet::look::Why::Empty, "B2"));
    d.type_in("Costi", "B2", "4");
    assert_eq!(d.shown("Costi", "B1"), "3");
}

#[test]
fn cells_are_copied_moved_and_pasted_elsewhere() {
    let mut d = Desk::new("copy");
    d.add("Spese", 0, (60.0, 80.0), PRICES);
    // Formulas follow where they are pasted.
    d.open("Spese", "D2");
    let clip = d.c.copy_cells(false).unwrap();
    assert_eq!(clip.text, "=B2*C2");
    d.open("Spese", "D4");
    d.c.paste_cells(&clip, true);
    assert_eq!(d.shown("Spese", "D4"), "10,00 €");
    d.undo();
    assert_eq!(d.shown("Spese", "D4"), "12,00 €");
    d.open("Spese", "D3");
    d.c.paste_cells(&clip, false);
    assert_eq!(d.shown("Spese", "D3"), "2,00 €");
    // What is cut moves, with the formulas that read it.
    d.open("Spese", "B2");
    let clip = d.c.copy_cells(true).unwrap();
    assert!(clip.cut);
    d.open("Spese", "B4");
    assert!(d.c.paste_cells(&clip, false));
    assert_eq!((d.shown("Spese", "B2").as_str(), d.shown("Spese", "B4").as_str(), d.shown("Spese", "D2").as_str()), ("", "4", "10,00 €"));
    d.undo();
    // What was cut comes back with a second step.
    d.undo();
    assert_eq!((d.shown("Spese", "B2").as_str(), d.shown("Spese", "B4").as_str(), d.shown("Spese", "D2").as_str()), ("4", "", "10,00 €"));
    // On a page without tables, cells become one.
    d.open("Spese", "A1");
    d.c.extend_cells(place("C3"));
    let clip = d.c.copy_cells(false).unwrap();
    d.c.close_table();
    d.c.show_page(1);
    let before = d.c.sheet.all.len();
    assert!(!d.c.paste_as_table(&clip, None));
    assert_eq!(d.c.sheet.all.len(), before + 1);
    let new = d.c.sheet.all.iter().find(|t| t.page == d.c.pages[1].id).unwrap().clone();
    assert_eq!((new.rows.len(), new.columns.len(), new.cell(place("A2")).unwrap().text.as_str()), (3, 3, "Viti"));
}

#[test]
fn a_whole_table_is_copied_to_another_page_and_cut() {
    let mut d = Desk::new("whole");
    let id = d.add("Spese", 0, (60.0, 80.0), PRICES);
    let json = d.c.copy_table(&id, false).unwrap();
    d.c.close_table();
    d.c.show_page(1);
    d.c.paste(&json, None, 1.0);
    let second = d.c.pages[1].id.clone();
    let copy = d.c.sheet.all.iter().find(|t| t.page == second).unwrap().clone();
    assert_eq!((copy.rows.len(), copy.cell(place("D4")).unwrap().text.replace('\u{a0}', " ")), (4, "12,00 €".into()));
    assert_ne!(copy.name, "Spese");
    d.undo();
    assert_eq!(d.c.sheet.all.len(), 1);
    assert!(d.c.copy_table(&id, true).is_some());
    assert!(d.c.sheet.all.is_empty());
    d.undo();
    assert_eq!(d.shown("Spese", "D4"), "12,00 €");
}

#[test]
fn cells_go_on_as_they_begin() {
    let mut d = Desk::new("fill");
    d.add("N", 0, (60.0, 80.0), &[&["1", "=A1*2", "x"], &["2", "", ""], &["", "", ""], &["", "", ""], &["", "", ""]]);
    d.open("N", "A1");
    d.c.extend_cells(place("A2"));
    d.c.place_chrome();
    let dot = d.c.sheet.chrome.fill.expect("a dot to drag");
    d.drag(dot, d.cell("N", "A5"));
    assert_eq!(["A3", "A4", "A5"].map(|a| d.shown("N", a)), ["3", "4", "5"]);
    d.undo();
    assert_eq!(d.shown("N", "A3"), "");
    // Formulas read the cells beside where they go.
    d.open("N", "B1");
    d.c.start_filling();
    d.drag(d.cell("N", "B1"), d.cell("N", "B2"));
    assert_eq!(d.shown("N", "B2"), "4");
    d.open("N", "C1");
    d.c.extend_cells(place("C4"));
    d.c.fill_with_first();
    assert_eq!(["C2", "C3", "C4", "C5"].map(|a| d.shown("N", a)), ["x", "x", "x", ""]);
}

#[test]
fn lines_are_added_taken_away_moved_and_sized() {
    let mut d = Desk::new("lines");
    d.add("Spese", 0, (60.0, 80.0), PRICES);
    // The row of a sum under numbers is a total by itself; it can stop to be one.
    d.open("Spese", "A4");
    d.c.toggle_totals();
    assert_eq!(d.table("Spese").footer_rows(), 0);
    d.c.toggle_totals();
    d.c.toggle_headers(false);
    assert_eq!(d.table("Spese").header_rows(), 0);
    d.c.toggle_headers(false);
    let t = d.table("Spese");
    assert_eq!((t.header_rows(), t.footer_rows()), (1, 1));
    d.c.sheet.add_row_width = 120.0;
    // The command adds one before the total, which reads it.
    d.c.place_chrome();
    let (r, says) = d.c.sheet.chrome.add_row.unwrap();
    assert!(says && r.width() > 119.0);
    d.click(r.center());
    assert_eq!((d.table("Spese").rows.len(), d.c.table_address().as_str()), (5, "A4"));
    d.type_in("Spese", "D4", "3 €");
    assert_eq!((d.shown("Spese", "A5").as_str(), d.shown("Spese", "D5").as_str()), ("Totale", "15,00 €"));
    // Dragged, more; back, the empty ones go.
    d.c.place_chrome();
    let r = d.c.sheet.chrome.add_row.unwrap().0;
    let row = row_seen(&d);
    d.drag(r.center(), r.center() + vec2(0.0, row * 3.0));
    assert_eq!(d.table("Spese").rows.len(), 8);
    d.undo();
    assert_eq!(d.table("Spese").rows.len(), 5);
    d.c.place_chrome();
    let r = d.c.sheet.chrome.add_column.unwrap();
    let wide = d.c.table_view(0).k * 90.0;
    d.drag(r.center(), r.center() + vec2(wide * 2.0, 0.0));
    assert_eq!(d.table("Spese").columns.len(), 6);
    d.undo();
    // A row by its number, over the one before.
    d.open("Spese", "A2");
    let head = |d: &Desk, row: usize| d.point("Spese", pos2(-10.0, d.table("Spese").cell_rect(At { row, column: 0 }).center().y));
    d.drag(head(&d, 2), head(&d, 1) - vec2(0.0, row * 0.4));
    assert_eq!((d.shown("Spese", "A2").as_str(), d.shown("Spese", "D2").as_str(), d.shown("Spese", "A3").as_str()), ("Dadi", "2,00 €", "Viti"));
    d.undo();
    assert_eq!(d.shown("Spese", "A2"), "Viti");
    // The border of a column.
    let before = d.table("Spese").columns[0].size;
    let border = d.point("Spese", pos2(d.table("Spese").left[1], -8.0));
    d.drag(border, border + vec2(30.0, 0.0));
    let k = d.c.table_view(0).k;
    assert!((d.table("Spese").columns[0].size - before - 30.0 / k).abs() < 0.1);
    // Twice on it: as wide as what is written.
    d.c.sheet.fonts = Some(fonts());
    d.type_in("Spese", "A2", "Viti a testa cilindrica M5x12");
    let border = d.point("Spese", pos2(d.table("Spese").left[1], -8.0));
    d.click(border);
    d.time -= 0.9;
    d.click(border);
    assert!(d.table("Spese").columns[0].size > before + 40.0, "{}", d.table("Spese").columns[0].size);
    // Menus act on the lines selected.
    d.open("Spese", "A2");
    d.c.extend_cells(place("A3"));
    d.c.remove_lines(false);
    assert_eq!((d.table("Spese").rows.len(), d.shown("Spese", "D3").as_str()), (3, "3,00 €"));
    d.undo();
    assert_eq!(d.shown("Spese", "D5"), "15,00 €");
}

/// Of a row, on the screen.
fn row_seen(d: &Desk) -> f32 {
    crate::tables::ROW * d.c.table_view(0).k
}

#[test]
fn the_handle_takes_the_table_with_what_is_drawn_on_it() {
    let mut d = Desk::new("move");
    d.add("Spese", 0, (150.0, 150.0), PRICES);
    let pen = tools(Kind::Pen);
    let (a, b) = (d.cell("Spese", "A2"), d.cell("Spese", "C2"));
    d.tools = pen;
    d.drag_with(Source::Mouse, a, b);
    d.tools = tools(Kind::Table);
    let first = d.c.pages[0].id.clone();
    let ink = |d: &mut Desk| d.c.notebook.page_mesh(&first).vertices.iter().map(|v| [v.x, v.y]).fold([f32::MAX; 2], |m, v| [m[0].min(v[0]), m[1].min(v[1])]);
    let (before, was) = (ink(&mut d), d.table("Spese").origin);
    d.open("Spese", "A1");
    d.c.place_chrome();
    let handle = d.c.sheet.chrome.handle.unwrap();
    let k = d.c.table_view(0).k;
    d.drag(handle, handle + vec2(40.0, 90.0));
    let (now, at) = (ink(&mut d), d.table("Spese").origin);
    let by = (at.0 - was.0, at.1 - was.1);
    // Up to where it is in line with something.
    assert!((by.0 - 40.0 / k).abs() < 8.0 && (by.1 - 90.0 / k).abs() < 8.0, "{by:?}");
    assert!((now[0] - before[0] - by.0).abs() < 0.1 && (now[1] - before[1] - by.1).abs() < 0.1, "{before:?} {now:?} {by:?}");
    d.undo();
    assert_eq!((ink(&mut d), d.table("Spese").origin), (before, was));
    // Escape while it is dragged leaves it there.
    d.c.place_chrome();
    let handle = d.c.sheet.chrome.handle.unwrap();
    d.c.press(d.touch(handle, Source::Mouse), &d.tools);
    d.c.moved(d.touch(handle + vec2(60.0, 60.0), Source::Mouse));
    d.c.cancel_table_gesture();
    assert_eq!((d.table("Spese").origin, ink(&mut d)), (was, before));
    // A click on it selects all: a dot at the corner makes it larger, letters stay.
    d.click(handle);
    assert!(d.c.sheet.open.as_ref().unwrap().whole);
    d.c.place_chrome();
    let corner = d.c.sheet.chrome.dots.iter().find(|x| x.0 == Dot::Corner).unwrap().1;
    let size = d.table("Spese").size();
    d.drag(corner, corner + vec2(60.0, 24.0));
    let more = d.table("Spese").size() - size;
    assert!((more - Vec2::new(60.0, 24.0) / k).length() < 0.5, "{more:?}");
    assert_eq!(d.table("Spese").scale, 1.0);
    d.undo();
    assert_eq!(d.table("Spese").size(), size);
    // Arrows move it, and Delete takes it away.
    d.c.select_whole_table();
    d.keys(&[Key::ArrowRight]);
    assert!(d.table("Spese").origin.0 > was.0);
    d.keys(&[Key::Delete]);
    assert!(d.c.sheet.all.is_empty());
    d.undo();
    assert_eq!(d.shown("Spese", "D4"), "12,00 €");
}

#[test]
fn tables_under_it_make_room_and_the_page_ends() {
    let mut d = Desk::new("room");
    d.add("Sopra", 0, (60.0, 80.0), &[&["a"], &["b"]]);
    d.add("Sotto", 0, (60.0, 160.0), &[&["c"], &["d"]]);
    let before = d.table("Sotto").origin.1;
    d.open("Sopra", "A2");
    d.c.change_lines(false, 4, true);
    let after = d.table("Sotto").origin.1;
    assert!(after > before && after >= d.table("Sopra").origin.1 + d.table("Sopra").size().y);
    d.undo();
    assert_eq!((d.table("Sotto").origin.1, d.table("Sopra").rows.len()), (before, 2));
    // More rows than the page has room for: as many as fit, then it is said.
    d.open("Sopra", "A2");
    d.c.change_lines(false, 900, true);
    let page = d.c.pages[0].paper.height;
    assert!(d.table("Sotto").origin.1 + d.table("Sotto").size().y <= page + 0.1 && d.table("Sopra").rows.len() > 5);
    assert!(d.c.error.is_none());
    let rows = d.table("Sopra").rows.len();
    d.c.add_line(false);
    assert_eq!((d.table("Sopra").rows.len(), d.c.error.as_deref()), (rows, Some(crate::lang::tr(NO_ROOM).as_str())));
}

#[test]
fn it_asks_before_deleting_what_others_read() {
    let mut d = Desk::new("ask");
    let id = d.add("Spese", 0, (60.0, 80.0), PRICES);
    d.add("Sola", 0, (60.0, 300.0), &[&["=Spese!D4"]]);
    d.c.ask_to_lose(vec![id.clone()], Losing::Tables);
    let ask = d.c.sheet.ask.take().expect("a question");
    assert_eq!((ask.readers, d.c.sheet.all.len()), (1, 2));
    d.c.lose(&ask);
    assert_eq!((d.c.sheet.all.len(), d.shown("Sola", "A1").as_str()), (1, "#RIF!"));
    d.undo();
    assert_eq!(d.shown("Sola", "A1"), "12,00 €");
    // Also with its page, and not when nothing reads it.
    d.c.show_page(1);
    d.add("Lontana", 1, (60.0, 80.0), &[&["=Spese!D4"]]);
    let page = d.c.pages[0].id.clone();
    d.c.delete_page(&page);
    assert!(d.c.sheet.ask.take().is_some() && d.c.pages.iter().any(|p| p.id == page));
    let second = d.c.pages[1].id.clone();
    d.c.delete_page(&second);
    assert!(d.c.sheet.ask.is_none() && !d.c.pages.iter().any(|p| p.id == second));
}

#[test]
fn a_new_table_is_drawn_or_chosen_and_menus_find_their_cells() {
    let mut d = Desk::new("new");
    let v = d.c.table_view(0);
    let at = |x: f32, y: f32| v.origin + vec2(x, y) * v.k;
    d.drag(at(100.0, 100.0), at(100.0 + 270.0, 100.0 + 96.0));
    let t = d.c.open_table().unwrap().clone();
    assert_eq!((t.rows.len(), t.columns.len(), d.c.table_address().as_str()), (4, 3, "A1"));
    // The next one goes where there is room, with a name of its own.
    let like = d.c.place_for_table(4, 4).unwrap();
    assert!(like.origin.1 >= t.origin.1 + t.size().y || like.origin.1 + like.size().y <= t.origin.1);
    assert_ne!(like.name, t.name);
    d.c.close_table();
    let p = d.cell(&t.name, "B3");
    assert!(d.c.table_menu_at(p.x, p.y));
    assert_eq!((d.c.sheet.menu.unwrap().kind, d.c.table_address().as_str()), (MenuKind::Cell, "B3"));
    let head = d.point(&t.name, pos2(45.0, -8.0));
    d.c.place_chrome();
    assert!(d.c.table_menu_at(head.x, head.y));
    assert_eq!((d.c.sheet.menu.unwrap().kind, d.c.table_area().unwrap()), (MenuKind::Columns, Area { rows: (0, 3), columns: (0, 0) }));
    // Elsewhere there is none.
    let away = at(300.0, 600.0);
    assert!(!d.c.table_menu_at(away.x, away.y));
    // A finger chooses a cell, and scrolls where nothing is selected.
    d.c.close_table();
    d.drag_with(Source::Finger(0), p, p);
    assert_eq!(d.c.table_address(), "B3");
}

#[test]
fn formats_are_of_the_cells_selected() {
    let mut d = Desk::new("formats");
    d.add("N", 0, (60.0, 80.0), &[&["1,5", "0,2"], &["3", "46000"]]);
    d.open("N", "A1");
    d.c.extend_cells(place("A2"));
    d.c.toggle_format(Format::Currency);
    assert_eq!((d.shown("N", "A1").as_str(), d.shown("N", "A2").as_str()), ("1,50 €", "3,00 €"));
    d.c.style_cells(|s| s.decimals = Some(0));
    d.c.style_cells(|s| s.bold = !s.bold);
    assert!(d.table("N").is_strong(place("A1")) || d.table("N").cell(place("A1")).unwrap().bold);
    d.open("N", "B1");
    d.c.toggle_format(Format::Percent);
    assert_eq!(d.shown("N", "B1"), "20%");
    d.c.toggle_format(Format::Percent);
    assert_eq!(d.shown("N", "B1"), "0,2");
}

#[test]
fn search_finds_cells() {
    let mut d = Desk::apple("search");
    let mut s = crate::search::Search::new();
    s.query = "saldatore".into();
    s.dirty = true;
    s.update(&d.c.pages, &d.c.sheet.all, &d.c.notebook, None, 0);
    assert_eq!(s.hits.len(), 1);
    let crate::search::Place::Cell { table, row, column } = &s.hits[0].place else { panic!("not a cell") };
    assert_eq!((table, *row, *column), (&d.table("Spese").id, 3, 0));
    // Also what a formula gives.
    s.query = "40,33".into();
    s.dirty = true;
    s.update(&d.c.pages, &d.c.sheet.all, &d.c.notebook, None, 0);
    assert_eq!(s.hits.len(), 2);
    d.c.close_table();
}

// MARK: - With the Apple app and other devices

const APPLE: [(&str, &str, &str); 14] = [
    ("Materiali", "D2", "29,40 €"),
    ("Materiali", "D3", "3,36 €"),
    ("Materiali", "D4", "0,30 €"),
    ("Materiali", "D5", "33,06 €"),
    ("Materiali", "C6", "22%"),
    ("Materiali", "D6", "7,27 €"),
    ("Materiali", "D7", "40,33 €"),
    ("Spese", "B6", "106,00 €"),
    ("Spese", "C4", "Elettronica"),
    ("Per categoria", "B2", "75,70 €"),
    ("Per categoria", "B3", "8,40 €"),
    ("Per categoria", "B4", "21,90 €"),
    ("Calcoli tecnici", "B2", "#DIV/0!"),
    ("Calcoli tecnici", "B4", "40,33 €"),
];

#[test]
fn a_notebook_of_the_apple_app_is_the_same_here_and_goes_back() {
    let mut d = Desk::apple("apple");
    let before = files(&d.dir);
    for (table, cell, text) in APPLE {
        assert_eq!(d.shown(table, cell), text, "{table} {cell}");
    }
    let t = d.table("Materiali");
    assert_eq!((t.origin, t.header_rows(), t.footer_rows()), ((82.0, 100.0), 1, 3));
    assert_eq!(t.columns.iter().map(|c| c.size).collect::<Vec<_>>(), [142.0, 74.0, 82.0, 92.0]);
    // Only looked at, nothing is written.
    assert!(d.c.prepare_close(1.0));
    assert_eq!(files(&d.dir), before);
    // Changed here, what the Apple app wrote stays as it was, and it reads the rest.
    d.type_in("Materiali", "B2", "5");
    d.type_in("Calcoli tecnici", "B3", "10");
    d.open("Spese", "A5");
    d.c.insert_line(false, true, None);
    d.type_in("Spese", "A6", "Guaina");
    d.type_in("Spese", "B6", "4 €");
    d.type_in("Spese", "C6", "Elettronica");
    assert!(d.c.prepare_close(2.0));
    for (path, bytes) in &before {
        assert_eq!(&std::fs::read(path).unwrap(), bytes, "{path:?} changed");
    }
    let apple = Desk::on(Notebook::open(&d.dir, "ff21391b381c9f12").unwrap(), folder("apple-back"));
    assert_eq!(apple.shown("Materiali", "D2"), "36,75 €");
    assert_eq!(apple.shown("Calcoli tecnici", "B2"), apple.shown("Calcoli tecnici", "B2").replace("#DIV/0!", "?"));
    assert_eq!((apple.shown("Spese", "A6").as_str(), apple.shown("Spese", "A7").as_str()), ("Guaina", "Totale"));
    for t in &apple.c.sheet.all {
        assert_eq!(t.cells, d.table(&t.name).cells);
    }
}

#[test]
fn changes_of_two_devices_become_one() {
    let mut a = Desk::apple("merge-a");
    let dir = folder("merge-b");
    copy(&a.dir, &dir);
    let mut b = Desk::on(Notebook::open(&dir, "ipad").unwrap(), dir);
    a.type_in("Spese", "B2", "30 €");
    a.open("Spese", "A3");
    a.c.insert_line(false, true, None);
    a.type_in("Spese", "A4", "Colla");
    b.type_in("Spese", "B3", "9 €");
    let id = b.table("Per categoria").id.clone();
    b.c.rename_table(&id, "Riassunto");
    // The same cell in both: one of the two wins, the same everywhere.
    a.type_in("Materiali", "B3", "50");
    b.type_in("Materiali", "B3", "60");
    a.c.save();
    b.c.save();
    copy(&a.dir.join("ops"), &b.dir.join("ops"));
    // Only what `b` wrote: the rest is there.
    std::fs::copy(b.dir.join("ops/ipad.jsonl"), a.dir.join("ops/ipad.jsonl")).unwrap();
    a.c.reload();
    b.c.reload();
    assert_eq!((a.shown("Spese", "B2").as_str(), a.shown("Spese", "B3").as_str(), a.shown("Spese", "A4").as_str()), ("30,00 €", "9,00 €", "Colla"));
    assert_eq!(a.c.sheet.all.len(), b.c.sheet.all.len());
    for t in &a.c.sheet.all {
        let other = b.table(&t.name);
        assert_eq!((&t.id, &t.cells, t.origin, t.size()), (&other.id, &other.cells, other.origin, other.size()));
    }
    assert!(a.c.sheet.all.iter().any(|t| t.name == "Riassunto"));
}

#[test]
fn what_is_being_written_stays_when_another_device_changes_the_table() {
    let mut a = Desk::apple("while-a");
    let dir = folder("while-b");
    copy(&a.dir, &dir);
    let mut b = Desk::on(Notebook::open(&dir, "ipad").unwrap(), dir);
    a.open("Spese", "A3");
    a.c.type_text("Frese");
    b.open("Spese", "A2");
    b.c.insert_line(false, false, None);
    b.c.save();
    std::fs::copy(b.dir.join("ops/ipad.jsonl"), a.dir.join("ops/ipad.jsonl")).unwrap();
    a.c.reload();
    assert_eq!((a.draft(), a.c.table_address().as_str()), ("Frese", "A4"));
    a.c.commit_cell();
    assert_eq!(a.shown("Spese", "A4"), "Frese");
}

#[test]
fn secure_notes_keep_tables_to_themselves() {
    let d = Desk::apple("secure");
    let into = folder("secure-into");
    let vault = notation_core::vault::create("a password").unwrap();
    notation_core::vault::protect(&d.dir, &into, "s", &vault).unwrap();
    let mut s = Desk::on(Notebook::open(&into, "linux").unwrap(), into);
    assert!(s.c.is_secure());
    assert_eq!(s.shown("Materiali", "D7"), "40,33 €");
    s.open("Spese", "A2");
    s.c.type_text("Titanio");
    assert!(s.c.prepare_close(1.0));
    let written: Vec<u8> = files(&s.dir).into_iter().flat_map(|f| f.1).collect();
    let written = String::from_utf8_lossy(&written);
    assert!(["Titanio", "Profilato", "addTable", "Spese"].iter().all(|w| !written.contains(w)));
    let again = Desk::on(Notebook::open(&s.dir, "linux").unwrap(), folder("secure-again"));
    assert_eq!(again.shown("Spese", "A2"), "Titanio");
}

#[test]
fn notebooks_without_tables_stay_as_they_were() {
    let dir = folder("old");
    let mut notebook = Notebook::create(&dir, "test", "", "", notation_core::PageTemplate::Lined).unwrap();
    notebook.add_page_after(None, None);
    notebook.flush().unwrap();
    drop(notebook);
    let before = files(&dir);
    let mut d = Desk::on(Notebook::open(&dir, "linux").unwrap(), dir);
    let v = d.c.table_view(0);
    // Looked at with the tool of tables, and a click on the page.
    d.click(v.origin + vec2(200.0, 200.0) * v.k);
    assert!(d.c.sheet.all.is_empty() && d.c.prepare_close(1.0));
    assert_eq!(files(&d.dir), before);
}
