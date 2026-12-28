//! The tables of an open notebook: the one in use with what is being written in it, and
//! what pointers and keys do. What is calculated, and every rule of a table, is in the core.

use super::{Canvas, Gesture, Source, Touch};
use crate::lang::{tr, tr_count};
use crate::tables::{At, Area, ROW, Seen, Table, View, needed_height, needed_width};
use crate::tools::{Kind, Tools};
use egui::{Key, Pos2, Rect, Vec2, pos2, vec2};
use notation_core::geometry::Affine;
use notation_core::sheet::look::CellLook;
use notation_core::table::{AxisKind, CellStyle, Format, MAX_COLUMNS, MAX_ROWS, Role};
use notation_core::{Locale, formula};
use std::collections::HashSet;
use std::sync::Arc;

/// Seconds between the two presses of a double click.
const DOUBLE: f64 = 0.4;
/// Screen points: moved less than this, it was a click.
const STILL: f32 = 4.0;
/// Page points, times the scale: lines do not get smaller by dragging.
const LEAST: f32 = 12.0;
/// Page points: what fitting a line to what is in it stops at.
const WIDEST: f32 = 400.0;
const HIGHEST: f32 = 600.0;

pub const NO_ROOM: &str = "There is no room on this page. Move something, or go on in a table on another page.";

/// Row and column of a cell.
pub type Id = (String, String);

fn ids(id: &Id) -> (&str, &str) {
    (&id.0, &id.1)
}

/// The table in use.
pub struct Open {
    pub table: String,
    /// The one written in, and the other corner of those selected.
    pub cell: Id,
    pub end: Option<Id>,
    /// All of it, as one thing.
    pub whole: bool,
    /// What is written, and what the notebook has.
    pub draft: String,
    input: String,
    /// In letters of `draft`: where the selection starts, and the cursor.
    pub caret: (usize, usize),
    /// Nothing was typed yet: that takes the place of what is there.
    pub fresh: bool,
    pub look: Option<CellLook>,
    /// The last reference a click wrote: another click takes its place.
    picked: Option<(usize, usize)>,
    /// Column where a series of Tab started: Enter goes back there.
    tab: Option<String>,
    /// `input` before it was saved without leaving the cell.
    original: Option<String>,
    /// The cells selected are being repeated in others, up to these.
    pub filling: bool,
    pub filled: Option<Area>,
    pub hides_error: bool,
}

/// Cells copied, with their formulas and formats for the same notebook.
#[derive(Clone, Debug)]
pub struct Clip {
    notebook: String,
    table: String,
    rows: Vec<String>,
    columns: Vec<String>,
    json: String,
    /// As they are shown, with tabs, a line for each row.
    pub text: String,
    /// They were cut: the first time they are pasted, they move.
    pub cut: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MenuKind {
    Cell,
    Rows,
    Columns,
    Table,
}

/// Where it was asked for, in points of the screen.
#[derive(Clone, Copy, Debug)]
pub struct Menu {
    pub kind: MenuKind,
    pub at: Pos2,
}

/// What is lost with the tables that formulas elsewhere read.
#[derive(Clone, Debug, PartialEq)]
pub enum Losing {
    Tables,
    Selection,
    Page(String),
}

/// Asked before that.
#[derive(Clone, Debug)]
pub struct Ask {
    pub tables: Vec<String>,
    pub what: Losing,
    pub readers: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dot {
    Right,
    Bottom,
    Corner,
}

/// A line where what is moved is in line with something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    pub down: bool,
    pub at: f32,
    pub from: f32,
    pub to: f32,
}

/// What a pointer took of a table.
pub(super) enum Take {
    /// Cells from one on; `pick`: for the formula being written.
    Cells { table: String, from: At, pick: bool, start: (f32, f32), moved: bool },
    New { page: usize, start: (f32, f32) },
    Move { start: (f32, f32) },
    /// `opens`: it was selected already, a click shows its menu.
    Line { columns: bool, from: usize, opens: bool, start: (f32, f32), moved: bool },
    Edge { columns: bool, line: usize, size: f32, start: (f32, f32) },
    Resize { dot: Dot, start: (f32, f32) },
    Fill,
    More { columns: bool, start: (f32, f32), moved: bool },
    /// Letters of what is being written.
    Letters,
    Name { start: (f32, f32), moved: bool },
    Corner,
}

struct Moving {
    table: Arc<Table>,
    outline: Rect,
    by: (f32, f32),
}

/// What can be touched around the table in use, in points of the screen.
#[derive(Clone, Debug, Default)]
pub struct Chrome {
    pub handle: Option<Pos2>,
    pub dots: Vec<(Dot, Pos2)>,
    pub fill: Option<Pos2>,
    pub name: Option<Rect>,
    /// With what it says, or only a sign where there is something under it.
    pub add_row: Option<(Rect, bool)>,
    pub add_column: Option<Rect>,
}

#[derive(Default)]
pub struct Sheet {
    pub locale: Locale,
    pub all: Vec<Arc<Table>>,
    /// What `all` was read from.
    state: Vec<(String, u64, u32, i32, i32)>,
    pub open: Option<Open>,
    /// Where a new one would go.
    pub ghost: Option<Table>,
    /// The table in use while it changes under the pointer.
    changing: Option<Arc<Table>>,
    moving: Option<Moving>,
    pub guides: Vec<Guide>,
    /// Where a line would go: columns or not, and before which one.
    pub drop: Option<(bool, usize)>,
    clicked: Option<(String, At, f64)>,
    pub menu: Option<Menu>,
    pub ask: Option<Ask>,
    /// The name being changed, of a table.
    pub rename: Option<(String, String)>,
    pub chrome: Chrome,
    /// Where what is written in the cell is: its frame, its letters and their corner.
    pub editor: Option<(Rect, Arc<egui::Galley>, Pos2)>,
    /// Of the interface, to measure texts; known after the first frame.
    pub fonts: Option<egui::Context>,
    /// The cell is to be brought in sight.
    pub reveal: bool,
    /// Pixels at the bottom covered by the options of the table.
    pub covered_bottom: f32,
    /// How wide what adds a row and the name are, points of the screen.
    pub add_row_width: f32,
    pub name_width: f32,
    /// The table tool was taken for something: the app chooses it.
    pub wants_tool: bool,
    /// Its key is down.
    pub shift: bool,
    pub time: f64,
}

impl Sheet {
    pub fn new(locale: Locale) -> Sheet {
        Sheet { locale, ..Default::default() }
    }

    /// The table in use is being dragged.
    pub fn moving_table(&self) -> bool {
        self.moving.is_some()
    }
}

impl Open {
    pub fn is_formula(&self) -> bool {
        self.draft.starts_with('=')
    }

    pub fn is_changed(&self) -> bool {
        self.draft != self.input
    }

    fn length(&self) -> usize {
        self.draft.chars().count()
    }

    fn byte(&self, letter: usize) -> usize {
        self.draft.char_indices().nth(letter).map_or(self.draft.len(), |c| c.0)
    }

    /// The letters selected, in order.
    pub fn range(&self) -> (usize, usize) {
        (self.caret.0.min(self.caret.1), self.caret.0.max(self.caret.1))
    }

    /// The formula waits for a cell where the cursor is.
    pub fn can_pick(&self, locale: &Locale) -> bool {
        if !self.is_formula() || self.fresh {
            return false;
        }
        let before = || self.draft.chars().take(self.range().0).filter(|c| !c.is_whitespace()).last();
        self.picked.is_some() || before().is_some_and(|c| "=(+-*/^<>&:".contains(c) || c == separator(locale))
    }

    /// References of the formula by letters, each with the number of its color: the same
    /// cells have the same one.
    pub fn references(&self) -> Vec<((usize, usize), usize, &str, Area)> {
        let Some(look) = self.look.as_ref().filter(|_| self.is_formula()) else { return Vec::new() };
        // From the units the core counts in.
        let mut letters = Vec::new();
        for (i, c) in self.draft.chars().enumerate() {
            letters.resize(letters.len() + c.len_utf16(), i);
        }
        letters.push(self.length());
        let at = |unit: usize| letters[unit.min(letters.len() - 1)];
        let mut known: Vec<(&str, Area)> = Vec::new();
        look.refs
            .iter()
            .map(|r| {
                let area = Area { rows: (r.rows[0], r.rows[1]), columns: (r.columns[0], r.columns[1]) };
                let key = (r.table.as_str(), area);
                let i = known.iter().position(|k| *k == key).unwrap_or(known.len());
                if i == known.len() {
                    known.push(key);
                }
                ((at(r.start), at(r.start + r.length)), i, key.0, area)
            })
            .collect()
    }
}

/// Between the arguments of a function.
pub fn separator(locale: &Locale) -> char {
    if locale.decimal == ',' { ';' } else { ',' }
}

/// Parentheses still open, outside of texts.
fn open_parentheses(s: &str) -> usize {
    let (mut open, mut quoted) = (0i32, false);
    for c in s.chars() {
        match c {
            '"' => quoted = !quoted,
            '(' if !quoted => open += 1,
            ')' if !quoted => open -= 1,
            _ => {}
        }
    }
    if quoted { 0 } else { open.max(0) as usize }
}

/// Two or more numbers at the same distance, with the same sign before or after them.
struct Series {
    first: i128,
    step: i128,
    /// Decimals of both.
    digits: usize,
    before: String,
    after: String,
}

impl Series {
    fn new(texts: &[String], decimal: char) -> Option<Series> {
        if texts.len() < 2 {
            return None;
        }
        let parts = |s: &String| {
            let from = s.find(|c: char| c.is_ascii_digit() || c == '-')?;
            let length = s[from..].find(|c: char| !(c.is_ascii_digit() || c == '-' || c == decimal)).unwrap_or(s.len() - from);
            let (before, number, after) = (&s[..from], &s[from..from + length], &s[from + length..]);
            if !before.chars().chain(after.chars()).all(|c| "€$£% \u{a0}\u{202f}".contains(c)) {
                return None;
            }
            let (whole, rest) = number.split_once(decimal).unwrap_or((number, ""));
            let digits = whole.strip_prefix('-').unwrap_or(whole);
            let is_number = !digits.is_empty() && digits.len() + rest.len() < 30 && digits.chars().chain(rest.chars()).all(|c| c.is_ascii_digit()) && (number.contains(decimal) != rest.is_empty());
            is_number.then(|| (before.to_owned(), format!("{whole}{rest}"), rest.len(), after.to_owned()))
        };
        let all: Vec<_> = texts.iter().map(parts).collect::<Option<_>>()?;
        if all.iter().any(|p| p.0 != all[0].0 || p.3 != all[0].3) {
            return None;
        }
        let digits = all.iter().map(|p| p.2).max()?;
        let values: Vec<i128> = all.iter().map(|p| p.1.parse::<i128>().ok()?.checked_mul(10i128.checked_pow((digits - p.2) as u32)?)).collect::<Option<_>>()?;
        let step = values[1] - values[0];
        let even = values.windows(2).all(|w| w[1] - w[0] == step);
        even.then(|| Series { first: values[0], step, digits, before: all[0].0.clone(), after: all[0].3.clone() })
    }

    fn text(&self, i: isize, decimal: char) -> String {
        let v = self.first + self.step * i as i128;
        let mut s = format!("{:0>width$}", v.unsigned_abs(), width = self.digits + 1);
        if self.digits > 0 {
            s.insert(s.len() - self.digits, decimal);
            s = s.trim_end_matches('0').trim_end_matches(decimal).to_owned();
        }
        format!("{}{}{s}{}", self.before, if v < 0 { "-" } else { "" }, self.after)
    }
}

/// `C7` as how far it is from a row: the same in formulas that were carried down.
fn relative(input: &str, row: usize) -> String {
    let mut out = String::new();
    let mut letters = input.chars().peekable();
    while let Some(c) = letters.next() {
        out.push(c);
        if c.is_ascii_uppercase() && letters.peek().is_some_and(char::is_ascii_digit) {
            let mut n = String::new();
            while let Some(d) = letters.next_if(char::is_ascii_digit) {
                n.push(d);
            }
            out.push_str(&format!("[{}]", n.parse::<i64>().unwrap_or(0) - row as i64));
        }
    }
    out
}

fn axis(columns: bool) -> AxisKind {
    if columns { AxisKind::Column } else { AxisKind::Row }
}

fn centi(v: f32) -> i32 {
    (v * 100.0).round() as i32
}

/// How far something goes on a page that has to stay on it.
fn kept(by: (f32, f32), r: Rect, page: Vec2) -> (f32, f32) {
    let one = |d: f32, from: f32, to: f32, most: f32| {
        let (a, b) = (-from, most - to);
        // Larger than the page, or out of it already: it does not get worse.
        d.clamp(a.min(b).min(0.0), a.max(b).max(0.0))
    };
    (one(by.0, r.left(), r.right(), page.x), one(by.1, r.top(), r.bottom(), page.y))
}

impl Canvas {
    // MARK: - What is shown

    /// Reads the tables again if they changed, and goes on in the one in use.
    pub(super) fn refresh_tables(&mut self) {
        let state: Vec<_> = self.pages.iter().map(|p| (p.id.clone(), p.tables_revision, p.rotation as u32, centi(p.paper.width), centi(p.paper.height))).collect();
        if state == self.sheet.state {
            return;
        }
        self.sheet.state = state;
        self.sheet.all = if self.pages.iter().any(|p| !p.tables.is_empty()) { self.notebook.tables(None, &self.sheet.locale).iter().map(|v| Arc::new(Table::new(v))).collect() } else { Vec::new() };
        self.refresh_open();
    }

    pub fn table(&self, id: &str) -> Option<&Arc<Table>> {
        self.sheet.all.iter().find(|t| t.id == id)
    }

    pub fn page_of(&self, t: &Table) -> Option<usize> {
        self.pages.iter().position(|p| p.id == t.page)
    }

    /// The one in use, as in the notebook.
    pub fn open_table(&self) -> Option<&Arc<Table>> {
        self.table(&self.sheet.open.as_ref()?.table)
    }

    /// As it is drawn, while something of it is dragged.
    pub fn shown_table(&self, t: &Arc<Table>) -> Arc<Table> {
        if let Some(c) = self.sheet.changing.as_ref().filter(|c| c.id == t.id) {
            return c.clone();
        }
        if !self.live.is_identity() && self.sheet.moving.is_none() && self.notebook.selection_table_ids().contains(&t.id) {
            return Arc::new(t.transformed(self.live));
        }
        t.clone()
    }

    /// Those of a page as they are drawn, in order.
    pub fn page_tables(&self, page: usize) -> impl Iterator<Item = Arc<Table>> + '_ {
        let id = &self.pages[page].id;
        self.sheet.all.iter().filter(move |t| &t.page == id).map(|t| self.shown_table(t))
    }

    /// With letters and numbers: the one in use, and all of them while a formula is written.
    pub fn has_heads(&self, table: &str) -> bool {
        self.sheet.open.as_ref().is_some_and(|o| o.table == table || o.is_formula() && !o.fresh)
    }

    pub fn seen(&self, t: &Table) -> Seen {
        let heads = self.has_heads(&t.id);
        let area = self.sheet.open.as_ref().filter(|o| o.table == t.id).and_then(|_| self.table_area());
        // What is being written is drawn by who shows its cursor.
        let writes = self.sheet.open.as_ref().filter(|o| o.table == t.id && !o.fresh && !o.whole);
        Seen { heads, area, without: writes.and_then(|_| self.table_place()) }
    }

    /// Where a page is on the screen, for the tables on it.
    pub fn table_view(&self, page: usize) -> View {
        let p = self.place(page);
        View { origin: pos2(p.x, p.y) / self.pixels, k: p.scale / self.pixels }
    }

    /// The cell in use.
    pub fn table_place(&self) -> Option<At> {
        let o = self.sheet.open.as_ref()?;
        self.open_table()?.place(&o.cell.0, &o.cell.1)
    }

    /// The cells selected.
    pub fn table_area(&self) -> Option<Area> {
        let o = self.sheet.open.as_ref()?;
        let t = self.open_table()?;
        let place = t.place(&o.cell.0, &o.cell.1)?;
        Some(Area::new(place, o.end.as_ref().and_then(|e| t.place(&e.0, &e.1)).unwrap_or(place)))
    }

    /// `D5`, or `D5:E7`.
    pub fn table_address(&self) -> String {
        let (Some(o), Some(a)) = (&self.sheet.open, self.table_area()) else { return String::new() };
        if o.whole {
            String::new()
        } else if a.count() > 1 {
            format!("{}:{}", a.first().name(), a.last().name())
        } else {
            a.first().name()
        }
    }

    /// Of the cell in use.
    pub fn table_style(&self) -> CellStyle {
        self.sheet.open.as_ref().and_then(|o| o.look.as_ref()).map(|l| l.style).unwrap_or_default()
    }

    pub fn can_pick(&self) -> bool {
        self.sheet.open.as_ref().is_some_and(|o| o.can_pick(&self.sheet.locale))
    }

    /// The page of the table in use, while another one is in sight and a formula is written.
    pub fn away_from(&self) -> Option<usize> {
        let o = self.sheet.open.as_ref().filter(|o| o.is_formula() && !o.fresh)?;
        let page = self.page_of(self.table(&o.table)?)?;
        (page != self.shown_page()).then_some(page)
    }

    /// The topmost table at a point of a page.
    pub fn table_at(&self, page: usize, p: (f32, f32)) -> Option<Arc<Table>> {
        let slack = 3.0 / self.points();
        self.page_tables(page).filter(|t| t.contains(p, slack)).last()
    }

    // MARK: - Choosing cells

    fn load_cell(&mut self) {
        let Some(o) = &mut self.sheet.open else { return };
        o.input = self.notebook.cell_input(&o.table, ids(&o.cell), &self.sheet.locale).unwrap_or_default();
        o.draft = o.input.clone();
        (o.fresh, o.picked, o.caret) = (true, None, (0, o.length()));
        o.look = self.notebook.cell_look(&o.table, ids(&o.cell), &o.draft, &self.sheet.locale);
    }

    fn end_modes(&mut self) {
        if let Some(o) = &mut self.sheet.open {
            (o.whole, o.filling, o.filled) = (false, false, None);
        }
    }

    pub fn open_cell(&mut self, table: &str, at: At) {
        self.commit_cell();
        self.finish_text(self.sheet.time);
        self.clear_selection();
        let Some(t) = self.table(table) else { return };
        let at = At { row: at.row.min(t.rows.len().saturating_sub(1)), column: at.column.min(t.columns.len().saturating_sub(1)) };
        let Some(cell) = t.id(at) else { return };
        self.sheet.open = Some(Open {
            table: table.into(),
            cell,
            end: None,
            whole: false,
            draft: String::new(),
            input: String::new(),
            caret: (0, 0),
            fresh: true,
            look: None,
            picked: None,
            tab: None,
            original: None,
            filling: false,
            filled: None,
            hides_error: false,
        });
        self.load_cell();
        self.sheet.reveal = true;
    }

    /// The table as one thing: to move, to resize, to copy or to delete.
    pub fn select_whole_table(&mut self) {
        let Some(t) = self.open_table() else { return };
        let all = t.whole();
        let id = t.id.clone();
        if self.table_area() != Some(all) || self.sheet.open.as_ref().is_some_and(|o| o.is_changed()) {
            self.select_cells(all);
        }
        if let Some(o) = self.sheet.open.as_mut().filter(|o| o.table == id) {
            (o.whole, o.filling, o.filled) = (true, false, None);
        }
    }

    pub fn select_cells(&mut self, a: Area) {
        self.commit_cell();
        self.end_modes();
        let Some((first, last)) = self.open_table().and_then(|t| Some((t.id(a.first())?, t.id(a.last())?))) else { return };
        if let Some(o) = &mut self.sheet.open {
            o.end = (last != first).then_some(last);
            (o.cell, o.tab) = (first, None);
        }
        self.load_cell();
    }

    pub fn extend_cells(&mut self, to: At) {
        let Some(id) = self.open_table().and_then(|t| t.id(to)) else { return };
        self.commit_cell();
        self.end_modes();
        if let Some(o) = &mut self.sheet.open {
            o.end = (id != o.cell).then_some(id);
        }
    }

    /// Puts what is written in its place, and leaves the table.
    pub fn close_table(&mut self) {
        self.commit_cell();
        self.forget_table();
    }

    fn forget_table(&mut self) {
        if self.sheet.moving.is_some() {
            self.end_moving(true);
        }
        let s = &mut self.sheet;
        (s.open, s.changing, s.drop, s.menu, s.clicked) = (None, None, None, None, None);
        s.guides.clear();
        s.chrome = Chrome::default();
    }

    /// The notebook changed, here or on another device.
    fn refresh_open(&mut self) {
        let Some(o) = &self.sheet.open else { return };
        let Some(t) = self.table(&o.table).cloned() else { return self.forget_table() };
        let was = o.caret;
        let is_there = t.place(&o.cell.0, &o.cell.1).is_some();
        let o = self.sheet.open.as_mut().unwrap();
        if o.whole {
            (o.cell, o.end) = (t.id(t.whole().first()).unwrap_or_default(), t.id(t.whole().last()));
        }
        if o.end.as_ref().is_some_and(|e| t.place(&e.0, &e.1).is_none()) {
            o.end = None;
        }
        if !is_there {
            // Its line was deleted: the one that took its place.
            let at = t.rows.iter().position(|l| l.id == o.cell.0).map(|row| At { row, column: t.columns.len() - 1 });
            let at = at.or_else(|| t.columns.iter().position(|l| l.id == o.cell.1).map(|column| At { row: t.rows.len() - 1, column })).unwrap_or_default();
            let Some(id) = t.id(at) else { return self.forget_table() };
            (o.cell, o.end) = (id, None);
            return self.load_cell();
        }
        let now = self.notebook.cell_input(&o.table, ids(&o.cell), &self.sheet.locale).unwrap_or_default();
        if o.is_changed() {
            // What is being written stays, and is written over.
            o.input = now;
        } else {
            (o.input, o.draft) = (now.clone(), now);
            o.caret = if o.fresh { (0, o.length()) } else { (was.0.min(o.length()), was.1.min(o.length())) };
        }
        o.look = self.notebook.cell_look(&o.table, ids(&o.cell), &o.draft, &self.sheet.locale);
    }

    // MARK: - Writing

    fn set_draft(&mut self, text: String, caret: usize) {
        self.end_modes();
        let Some(o) = &mut self.sheet.open else { return };
        (o.draft, o.caret, o.fresh, o.end) = (text, (caret, caret), false, None);
        o.look = self.notebook.cell_look(&o.table, ids(&o.cell), &o.draft, &self.sheet.locale);
        self.sheet.reveal |= self.away_from().is_none();
    }

    /// At the cursor, or instead of what is selected. `within`: letters before the cursor after it.
    fn insert(&mut self, text: &str, within: Option<usize>) {
        let Some(o) = &mut self.sheet.open else { return };
        let (from, to) = o.range();
        let draft = format!("{}{text}{}", &o.draft[..o.byte(from)], &o.draft[o.byte(to)..]);
        o.picked = None;
        self.set_draft(draft, from + within.unwrap_or(text.chars().count()));
    }

    pub fn type_text(&mut self, text: &str) {
        if self.sheet.open.as_ref().is_some_and(|o| !o.whole) && !text.is_empty() {
            self.insert(text, None);
        }
    }

    /// Writes in what is there, from its end: else what is typed takes its place.
    pub fn edit_cell(&mut self) {
        let whole = self.sheet.open.as_ref().is_some_and(|o| o.whole);
        self.end_modes();
        let Some(o) = &mut self.sheet.open else { return };
        if whole {
            o.end = None;
        } else if o.fresh {
            (o.fresh, o.end) = (false, None);
            o.caret = (o.length(), o.length());
        }
        self.sheet.reveal = true;
    }

    /// The cursor was put somewhere in what is written.
    pub fn set_caret(&mut self, letter: usize, extends: bool) {
        let Some(o) = &mut self.sheet.open else { return };
        let at = letter.min(o.length());
        let from = if o.fresh { at } else { o.caret.0 };
        (o.fresh, o.picked, o.end) = (false, None, None);
        o.caret = (if extends { from } else { at }, at);
    }

    /// A function, by its place in the list, with the cursor between the parentheses. In an
    /// empty cell under numbers it takes them.
    pub fn insert_function(&mut self, i: usize) {
        let Some(o) = &mut self.sheet.open else { return };
        let (_, english, italian, _, most) = formula::FUNCTIONS[i];
        let starts = o.fresh || !o.is_formula();
        if starts {
            o.caret = (0, o.length());
        }
        let name = if self.sheet.locale.is_italian() { italian } else { english };
        let head = format!("{}{name}(", if starts { "=" } else { "" });
        self.insert(&format!("{head})"), Some(head.chars().count() + usize::from(most == 0)));
        if !starts || !["SUM", "AVERAGE", "MIN", "MAX", "COUNT"].contains(&english) {
            return;
        }
        let above = self.open_table().zip(self.table_place()).and_then(|(t, p)| Some((t.id.clone(), p.column, numbers_above(t, p)?)));
        if let Some((id, column, (first, last))) = above {
            self.pick_cells(&id, At { row: first, column }, At { row: last, column });
        }
    }

    /// Writes the name of a cell, or of an area by two corners, instead of the last one taken.
    pub fn pick_cells(&mut self, table: &str, a: At, b: At) {
        let Some((from, to)) = self.table(table).and_then(|t| Some((t.id(a)?, t.id(b)?))) else { return };
        let Some(o) = &mut self.sheet.open else { return };
        let other = (from != to).then(|| ids(&to));
        let Some(name) = self.notebook.cell_reference(&o.table, table, ids(&from), other) else { return };
        let at = o.picked.unwrap_or(o.range());
        o.caret = at;
        self.insert(&name, None);
        if let Some(o) = &mut self.sheet.open {
            o.picked = Some((at.0, at.0 + name.chars().count()));
        }
    }

    // MARK: - Done

    /// Something in the tables changed.
    fn table_edited(&mut self) {
        self.edited(self.sheet.time);
    }

    fn write(&mut self, table: &str, cells: &[(&Id, &str)]) -> bool {
        let cells: Vec<_> = cells.iter().map(|(c, t)| (ids(c), *t)).collect();
        self.notebook.set_cells(table, &cells, &self.sheet.locale)
    }

    /// Puts what was typed in the notebook.
    pub fn commit_cell(&mut self) {
        let Some(o) = self.sheet.open.as_ref().filter(|o| o.is_changed()) else { return };
        let mut text = o.draft.clone();
        if o.is_formula() {
            text.push_str(&")".repeat(open_parentheses(&text)));
        }
        let (table, cell) = (o.table.clone(), o.cell.clone());
        self.notebook.begin_group();
        self.write(&table, &[(&cell, &text)]);
        self.grow(&table, &cell);
        self.notebook.end_group();
        if let Some(o) = &mut self.sheet.open {
            o.original = None;
        }
        self.load_cell();
        self.table_edited();
    }

    /// The app may not come back: keeps what is typed, which can still be cancelled.
    pub fn save_cell(&mut self) {
        let Some(o) = self.sheet.open.as_ref().filter(|o| o.is_changed()) else { return };
        let (table, cell, draft, caret) = (o.table.clone(), o.cell.clone(), o.draft.clone(), o.caret);
        let before = o.original.clone().unwrap_or_else(|| o.input.clone());
        if self.write(&table, &[(&cell, &draft)]) {
            self.table_edited();
            self.load_cell();
            if let Some(o) = &mut self.sheet.open {
                (o.caret, o.fresh, o.original) = (caret, false, Some(before));
            }
        }
    }

    /// Text on more lines makes its row higher, once.
    fn grow(&mut self, table: &str, cell: &Id) {
        let Some(ctx) = self.sheet.fonts.clone() else { return };
        let Some(t) = self.notebook.tables(None, &self.sheet.locale).iter().find(|t| t.id == table).map(Table::new) else { return };
        let Some(p) = t.place(&cell.0, &cell.1) else { return };
        let needed = t.cell(p).and_then(|c| ctx.fonts_mut(|f| needed_height(&t, c, &mut |job| f.layout_job(job))));
        if let Some(height) = needed {
            // Without room for all of it what is written is still there.
            let most = t.rows[p.row].size + (self.notebook.table_room(table) - 0.01).max(0.0);
            self.notebook.set_line_size(table, AxisKind::Row, &cell.0, centi(height.min(most) / t.scale));
        }
    }

    /// Takes back what was typed; false if there was nothing.
    pub fn revert_cell(&mut self) -> bool {
        let Some(o) = self.sheet.open.as_mut().filter(|o| o.is_changed() || o.original.is_some()) else { return false };
        if let Some(original) = o.original.take() {
            let (table, cell) = (o.table.clone(), o.cell.clone());
            o.draft = o.input.clone();
            self.write(&table, &[(&cell, &original)]);
            self.table_edited();
        }
        self.load_cell();
        true
    }

    /// Escape: first what is being done, then the table.
    pub fn cancel_cell(&mut self) {
        let Some(o) = &self.sheet.open else { return };
        if o.filling {
            self.end_modes();
        } else if !self.revert_cell() {
            if self.sheet.open.as_ref().is_some_and(|o| !o.fresh) { self.load_cell() } else { self.close_table() }
        }
    }

    // MARK: - Keys

    /// A key while a table is in use; false: it is not for it. Letters come as text.
    pub fn table_key(&mut self, key: Key, ctrl: bool, shift: bool) -> bool {
        let Some(o) = &self.sheet.open else { return false };
        let (fresh, formula, length) = (o.fresh, o.is_formula(), o.length());
        if o.whole {
            let step = if shift { 10.0 } else { 1.0 };
            match (ctrl, key) {
                (false, Key::ArrowLeft) => self.nudge_table((-step, 0.0)),
                (false, Key::ArrowRight) => self.nudge_table((step, 0.0)),
                (false, Key::ArrowUp) => self.nudge_table((0.0, -step)),
                (false, Key::ArrowDown) => self.nudge_table((0.0, step)),
                (false, Key::Delete | Key::Backspace) => {
                    let id = o.table.clone();
                    self.ask_to_lose(vec![id], Losing::Tables);
                }
                (true, Key::D) => self.duplicate_table(),
                (false, Key::Escape) => self.close_table(),
                (false, Key::Enter | Key::Tab | Key::F2) => self.edit_cell(),
                (true, _) | (false, Key::PageUp | Key::PageDown | Key::F9) => return false,
                _ => {}
            }
            return true;
        }
        let word = |back: bool| {
            let letters: Vec<char> = o.draft.chars().collect();
            let mut i = o.caret.1;
            let next = |i: usize| if back { i.checked_sub(1).map(|i| letters[i]) } else { letters.get(i).copied() };
            let mut inside = false;
            while let Some(c) = next(i) {
                if inside && !c.is_alphanumeric() {
                    break;
                }
                inside |= c.is_alphanumeric();
                i = if back { i - 1 } else { i + 1 };
            }
            i
        };
        let (from, to) = o.range();
        // With letters selected an arrow goes to their end.
        let left = if ctrl { word(true) } else if shift || from == to { o.caret.1.saturating_sub(1) } else { from };
        let right = if ctrl { word(false) } else if shift || from == to { o.caret.1 + 1 } else { to };
        match (ctrl, key) {
            (false, Key::Escape) => self.cancel_cell(),
            (false, Key::Enter) => self.step(if shift { Step::Back } else { Step::Enter }, false),
            (false, Key::Tab) => self.step(if shift { Step::BackTab } else { Step::Tab }, false),
            (false, Key::F2) => self.edit_cell(),
            (false, Key::ArrowUp) if fresh || !formula => self.step(Step::Up, shift && fresh),
            (false, Key::ArrowDown) if fresh || !formula => self.step(Step::Down, shift && fresh),
            (false, Key::ArrowLeft) if fresh => self.step(Step::Left, shift),
            (false, Key::ArrowRight) if fresh => self.step(Step::Right, shift),
            (false, Key::Home) if fresh => self.step(Step::First, shift),
            (false, Key::End) if fresh => self.step(Step::Last, shift),
            (_, Key::ArrowLeft) if !fresh => self.set_caret(left, shift),
            (_, Key::ArrowRight) if !fresh => self.set_caret(right, shift),
            (_, Key::ArrowUp | Key::Home) if !fresh => self.set_caret(0, shift),
            (_, Key::ArrowDown | Key::End) if !fresh => self.set_caret(length, shift),
            (false, Key::Delete | Key::Backspace) if fresh => self.clear_cells(),
            (_, Key::Backspace | Key::Delete) => {
                if from == to {
                    let to = if key == Key::Backspace { left.min(from) } else { right.min(length) };
                    if let Some(o) = &mut self.sheet.open {
                        o.caret.0 = to;
                    }
                }
                if from != to || self.sheet.open.as_ref().is_some_and(|o| o.caret.0 != o.caret.1) {
                    self.insert("", None);
                }
            }
            (true, Key::A) if fresh => self.select_whole_table(),
            (true, Key::A) => {
                if let Some(o) = &mut self.sheet.open {
                    (o.caret, o.picked) = ((0, length), None);
                }
            }
            (true, Key::B) => self.style_cells(|s| s.bold = !s.bold),
            (true, _) | (false, Key::PageUp | Key::PageDown | Key::F9) => return false,
            // The letter comes after its key.
            _ => {}
        }
        true
    }

    pub fn step(&mut self, step: Step, extends: bool) {
        let Some((o, t)) = self.sheet.open.as_ref().zip(self.open_table()) else { return };
        let end = o.end.as_ref().filter(|_| extends).and_then(|e| t.place(&e.0, &e.1));
        let Some(from) = end.or(self.table_place()) else { return };
        let column = o.cell.1.clone();
        self.commit_cell();
        let Some(now) = self.open_table().cloned() else { return };
        let mut tab = self.sheet.open.as_ref().and_then(|o| o.tab.clone());
        let mut p = from;
        let last = At { row: now.rows.len() - 1, column: now.columns.len() - 1 };
        match step {
            Step::Up => p.row = p.row.saturating_sub(1),
            Step::Down => p.row = last.row.min(p.row + 1),
            Step::Left => p.column = p.column.saturating_sub(1),
            Step::Right => p.column = last.column.min(p.column + 1),
            Step::First => p.column = 0,
            Step::Last => p.column = last.column,
            Step::Enter | Step::Back => {
                if step == Step::Enter && p.row == last.row && now.footer_rows() == 0 && self.is_used(&now, false, p.row) {
                    // The list goes on.
                    self.insert_line(false, true, Some(p.row));
                }
                let last = self.open_table().map_or(last.row, |t| t.rows.len() - 1);
                p.row = if step == Step::Enter { last.min(p.row + 1) } else { p.row.saturating_sub(1) };
                if let Some(c) = tab.as_ref().and_then(|tab| now.columns.iter().position(|l| &l.id == tab)) {
                    p.column = c;
                }
            }
            Step::Tab => {
                tab.get_or_insert(column);
                if p.column < last.column {
                    p.column += 1;
                } else if self.is_used(&now, true, p.column) {
                    self.insert_line(true, true, Some(p.column));
                    p.column = self.open_table().map_or(0, |t| t.columns.len() - 1);
                }
            }
            Step::BackTab => {
                if p.column > 0 {
                    p.column -= 1;
                } else if p.row > 0 {
                    p = At { row: p.row - 1, column: last.column };
                }
            }
        }
        if extends {
            return self.extend_cells(p);
        }
        self.go_to_cell(p);
        if let Some(o) = &mut self.sheet.open {
            o.tab = tab.filter(|_| matches!(step, Step::Tab | Step::BackTab));
        }
    }

    fn go_to_cell(&mut self, p: At) {
        let Some(id) = self.open_table().and_then(|t| t.id(p)) else { return };
        self.end_modes();
        if let Some(o) = &mut self.sheet.open {
            (o.cell, o.end, o.hides_error, o.tab) = (id, None, false, None);
        }
        self.load_cell();
        self.sheet.reveal = true;
    }

    /// Whether something was written in a line. The formulas a new row takes from the one above are not.
    fn is_used(&self, t: &Table, columns: bool, i: usize) -> bool {
        if columns {
            return t.cells.iter().any(|c| c.column == i && !c.text.is_empty());
        }
        t.cells_in((i, i)).iter().any(|c| {
            if !c.formula || i == 0 {
                return !c.text.is_empty();
            }
            let of = |row: usize| {
                let id = t.id(At { row, column: c.column })?;
                Some(relative(&self.notebook.cell_input(&t.id, ids(&id), &self.sheet.locale)?, row))
            };
            of(i) != of(i - 1)
        })
    }

    /// How many lines at the end, before the totals, have nothing in them. One always stays.
    fn spare(&self, t: &Table, columns: bool) -> usize {
        let end = if columns { t.columns.len() } else { t.rows.len() - t.footer_rows() };
        let least = if columns { t.header_columns() } else { t.header_rows() }.max(1);
        (least..end).rev().take_while(|i| !self.is_used(t, columns, *i)).count()
    }

    // MARK: - Cells

    fn selected_ids(&self) -> Vec<Id> {
        let (Some(t), Some(a)) = (self.open_table(), self.table_area()) else { return Vec::new() };
        (a.rows.0..=a.rows.1).flat_map(|row| (a.columns.0..=a.columns.1).filter_map(move |column| t.id(At { row, column }))).collect()
    }

    pub fn clear_cells(&mut self) {
        let cells = self.selected_ids();
        let Some(id) = self.sheet.open.as_ref().map(|o| o.table.clone()) else { return };
        if self.write(&id, &cells.iter().map(|c| (c, "")).collect::<Vec<_>>()) {
            self.table_edited();
        }
    }

    /// The first cell of each column selected in the others: formulas move along. To the
    /// right if there is only one row.
    pub fn fill_with_first(&mut self) {
        self.commit_cell();
        let (Some(t), Some(a)) = (self.open_table().cloned(), self.table_area()) else { return };
        self.notebook.begin_group();
        let id = |row, column| t.id(At { row, column });
        let runs: Vec<(Option<Id>, Vec<Id>)> = if a.height() > 1 {
            (a.columns.0..=a.columns.1).map(|c| (id(a.rows.0, c), (a.rows.0 + 1..=a.rows.1).filter_map(|r| id(r, c)).collect())).collect()
        } else {
            vec![(id(a.rows.0, a.columns.0), (a.columns.0 + 1..=a.columns.1).filter_map(|c| id(a.rows.0, c)).collect())]
        };
        for (from, to) in runs {
            let Some(from) = from else { continue };
            self.notebook.fill_cells(&t.id, ids(&from), &to.iter().map(ids).collect::<Vec<_>>());
        }
        self.notebook.end_group();
        self.table_edited();
    }

    pub fn start_filling(&mut self) {
        self.commit_cell();
        if let Some(o) = self.sheet.open.as_mut().filter(|o| !o.whole) {
            o.filling = true;
        }
    }

    /// The cells selected and those up to `p`, in one direction.
    fn fill_area(&self, p: At) -> Option<Area> {
        let a = self.table_area()?;
        let out = |v: usize, (first, last): (usize, usize)| (v as isize - last as isize).max(first as isize - v as isize);
        let (down, right) = (out(p.row, a.rows), out(p.column, a.columns));
        let wider = |v: usize, (first, last): (usize, usize)| (first.min(v), last.max(v));
        Some(match down.max(right) {
            ..=0 => a,
            _ if down >= right => Area { rows: wider(p.row, a.rows), ..a },
            _ => Area { columns: wider(p.column, a.columns), ..a },
        })
    }

    /// Repeats the cells selected in all of `to`; numbers at the same distance go on.
    pub fn fill_cells(&mut self, to: Area) {
        self.commit_cell();
        let (Some(t), Some(a)) = (self.open_table().cloned(), self.table_area()) else { return };
        let decimal = self.sheet.locale.decimal;
        let down = to.rows != a.rows;
        let (from, all, across) = if down { (a.rows, to.rows, a.columns) } else { (a.columns, to.columns, a.rows) };
        let count = from.1 - from.0 + 1;
        self.notebook.begin_group();
        for i in across.0..=across.1 {
            let id = |v: usize| t.id(if down { At { row: v, column: i } } else { At { row: i, column: v } });
            let sources: Vec<Id> = (from.0..=from.1).filter_map(id).collect();
            if sources.len() != count {
                continue;
            }
            let inputs: Vec<String> = sources.iter().map(|s| self.notebook.cell_input(&t.id, ids(s), &self.sheet.locale).unwrap_or_default()).collect();
            let series = Series::new(&inputs, decimal);
            let mut targets: Vec<Vec<Id>> = vec![Vec::new(); count];
            let mut numbers: Vec<(Id, String)> = Vec::new();
            for v in (all.0..=all.1).filter(|v| *v < from.0 || *v > from.1) {
                let Some(cell) = id(v) else { continue };
                let n = v as isize - from.0 as isize;
                numbers.extend(series.as_ref().map(|s| (cell.clone(), s.text(n, decimal))));
                targets[n.rem_euclid(count as isize) as usize].push(cell);
            }
            for (source, cells) in sources.iter().zip(&targets) {
                self.notebook.fill_cells(&t.id, ids(source), &cells.iter().map(ids).collect::<Vec<_>>());
            }
            // What repeats gave them the look.
            self.write(&t.id, &numbers.iter().map(|(c, s)| (c, s.as_str())).collect::<Vec<_>>());
        }
        self.notebook.end_group();
        self.table_edited();
        self.select_cells(to);
    }

    // MARK: - Copies

    /// The cells selected as they are shown, with tabs, a line for each row.
    fn copied_text(&self) -> String {
        let (Some(t), Some(a)) = (self.open_table(), self.table_area()) else { return String::new() };
        let cell = |row, column| t.cell(At { row, column }).map_or(String::new(), |c| c.text.replace('\u{a0}', " "));
        let row = |row| (a.columns.0..=a.columns.1).map(|c| cell(row, c)).collect::<Vec<_>>().join("\t");
        (a.rows.0..=a.rows.1).map(row).collect::<Vec<_>>().join("\n")
    }

    /// The letters selected while a cell is written.
    pub fn copy_letters(&mut self, cut: bool) -> Option<String> {
        let o = self.sheet.open.as_ref().filter(|o| !o.fresh)?;
        let (from, to) = o.range();
        let text = o.draft[o.byte(from)..o.byte(to)].to_owned();
        if text.is_empty() {
            return None;
        }
        if cut {
            self.insert("", None);
        }
        Some(text)
    }

    pub fn copy_cells(&mut self, cut: bool) -> Option<Clip> {
        self.commit_cell();
        let (t, a) = (self.open_table().cloned()?, self.table_area()?);
        let rows: Vec<String> = t.rows[a.rows.0..=a.rows.1].iter().map(|l| l.id.clone()).collect();
        let columns: Vec<String> = t.columns[a.columns.0..=a.columns.1].iter().map(|l| l.id.clone()).collect();
        let json = self.notebook.copy_cells(&t.id, &rows.iter().map(String::as_str).collect::<Vec<_>>(), &columns.iter().map(String::as_str).collect::<Vec<_>>())?;
        // A formula alone is given as it is written.
        let o = self.sheet.open.as_ref()?;
        let text = if a.count() == 1 && o.is_formula() { o.draft.clone() } else { self.copied_text() };
        let clip = Clip { notebook: self.id.clone(), table: t.id.clone(), rows, columns, json, text, cut };
        if cut {
            self.clear_cells();
        }
        Some(clip)
    }

    /// With their formulas and formats in the same notebook, else as text. True if they were
    /// cut and have now moved.
    pub fn paste_cells(&mut self, clip: &Clip, values: bool) -> bool {
        self.commit_cell();
        if values || clip.notebook != self.id {
            self.paste_text(&clip.text);
            return false;
        }
        let (Some(o), Some(from)) = (&self.sheet.open, self.table_place()) else { return false };
        let (table, cell) = (o.table.clone(), o.cell.clone());
        // Undone, the cut left them where they were.
        let is_empty = |row: &String, column: &String| self.notebook.cell_input(&clip.table, (row, column), &self.sheet.locale).unwrap_or_default().is_empty();
        let cut = clip.cut && clip.rows.iter().all(|r| clip.columns.iter().all(|c| is_empty(r, c)));
        let needs_rows = self.open_table().is_some_and(|t| from.row + clip.rows.len() > t.rows.len());
        let pasted = self.notebook.paste_cells(&table, ids(&cell), &clip.json, cut);
        if !pasted && needs_rows {
            self.error = Some(tr(NO_ROOM));
        } else if pasted || cut {
            self.table_edited();
            if let Some(all) = self.open_table().map(|t| t.whole()) {
                let last = |from: usize, count: usize, most: usize| (from + count - 1).min(most);
                self.select_cells(Area { rows: (from.row, last(from.row, clip.rows.len(), all.rows.1)), columns: (from.column, last(from.column, clip.columns.len(), all.columns.1)) });
            }
            return cut;
        }
        false
    }

    /// Text with tabs or lines goes in as many cells; else where the cursor is.
    pub fn paste_text(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n");
        let rows: Vec<Vec<&str>> = text.trim_matches('\n').split('\n').map(|r| r.split('\t').collect()).collect();
        let fresh = self.sheet.open.as_ref().is_some_and(|o| o.fresh);
        if !fresh || rows.len() == 1 && rows[0].len() == 1 {
            self.type_text(&text.trim_matches('\n').replace(['\n', '\t'], " "));
            if fresh {
                self.commit_cell();
            }
            return;
        }
        let (Some(t), Some(place)) = (self.open_table().cloned(), self.table_place()) else { return };
        let width = rows.iter().map(Vec::len).max().unwrap_or(1);
        self.notebook.begin_group();
        let more = (place.row + rows.len()).saturating_sub(t.rows.len());
        let last = |lines: &[crate::tables::Line]| lines.last().map(|l| l.id.clone()).unwrap_or_default();
        if more > 0 && self.notebook.insert_lines(&t.id, AxisKind::Row, Some((&last(&t.rows), true)), more).is_empty() {
            self.error = Some(tr(NO_ROOM));
            self.notebook.end_group();
            return;
        }
        let more = (place.column + width).saturating_sub(t.columns.len());
        if more > 0 {
            self.notebook.insert_lines(&t.id, AxisKind::Column, Some((&last(&t.columns), true)), more);
        }
        let now = self.notebook.tables(None, &self.sheet.locale).iter().find(|v| v.id == t.id).map(Table::new);
        if let Some(now) = now {
            let id = |r: usize, c: usize| now.id(At { row: place.row + r, column: place.column + c });
            let cells: Vec<(Id, &str)> = rows.iter().enumerate().flat_map(|(r, row)| row.iter().enumerate().filter_map(move |(c, text)| Some((id(r, c)?, *text)))).collect();
            self.write(&t.id, &cells.iter().map(|(c, s)| (c, *s)).collect::<Vec<_>>());
        }
        self.notebook.end_group();
        self.table_edited();
    }

    /// Cells outside a table become one, in the middle of a place of a page (or of the page).
    pub fn paste_as_table(&mut self, clip: &Clip, at: Option<(f32, f32)>) -> bool {
        let page = at.and_then(|(x, y)| self.page_at(x, y)).unwrap_or(self.shown_page());
        let Some(paper) = self.pages.get(page).map(|p| vec2(p.paper.width, p.paper.height)) else { return false };
        let p = at.filter(|(x, y)| self.page_at(*x, *y).is_some()).map_or((paper.x / 2.0, paper.y / 2.0), |(x, y)| self.on_page(page, x, y));
        let (width, height) = ((clip.columns.len() as f32 * 120.0).min(paper.x), clip.rows.len() as f32 * ROW);
        let corner = ((p.0 - width / 2.0).min(paper.x - width).max(0.0), (p.1 - height / 2.0).min((paper.y - height).max(24.0)).max(24.0));
        let like = Table::blank(clip.rows.len(), clip.columns.len(), width, &self.pages[page].id, corner, &self.new_table_name());
        self.finish_text(self.sheet.time);
        self.close_table();
        self.notebook.begin_group();
        let Some(id) = self.add_table(&like) else {
            self.notebook.end_group();
            return false;
        };
        // Cells have no headers of their own.
        self.notebook.set_sections(&id, AxisKind::Row, 0, 0);
        self.table_edited();
        self.open_cell(&id, At::default());
        let moved = self.paste_cells(clip, false);
        self.notebook.end_group();
        self.select_whole_table();
        self.sheet.wants_tool = true;
        moved
    }

    // MARK: - Formats

    pub fn style_cells(&mut self, change: impl Fn(&mut CellStyle)) {
        self.commit_cell();
        let (Some(t), Some(a)) = (self.open_table().cloned(), self.table_area()) else { return };
        let mut styles: Vec<(CellStyle, Vec<Id>)> = Vec::new();
        // All get what the cell in use gets.
        let mut wanted = self.table_style();
        change(&mut wanted);
        let is_toggle = wanted.bold != self.table_style().bold;
        for id in self.selected_ids() {
            let input = self.notebook.cell_input(&t.id, ids(&id), &self.sheet.locale).unwrap_or_default();
            let Some(mut s) = self.notebook.cell_look(&t.id, ids(&id), &input, &self.sheet.locale).map(|l| l.style) else { continue };
            let bold = s.bold;
            change(&mut s);
            s.bold = if is_toggle { wanted.bold } else { bold };
            match styles.iter_mut().find(|x| x.0 == s) {
                Some(x) => x.1.push(id),
                None => styles.push((s, vec![id])),
            }
        }
        self.notebook.begin_group();
        for (s, cells) in &styles {
            self.notebook.set_cell_style(&t.id, &cells.iter().map(ids).collect::<Vec<_>>(), Some(*s));
        }
        // All of a column: also the rows that will be added.
        if a.rows == t.whole().rows && t.rows.len() > 1 {
            for c in a.columns.0..=a.columns.1 {
                let Some(id) = t.id(At { row: t.header_rows().min(t.rows.len() - 1), column: c }) else { continue };
                if let Some((s, _)) = styles.iter().find(|x| x.1.contains(&id)) {
                    self.notebook.set_column_style(&t.id, &id.1, *s);
                }
            }
        }
        self.notebook.end_group();
        self.table_edited();
    }

    /// A format in use goes back to the usual one.
    pub fn toggle_format(&mut self, format: Format) {
        let is_on = self.table_style().format == format;
        self.style_cells(|s| (s.format, s.decimals) = (if is_on { Format::Auto } else { format }, None));
    }

    // MARK: - Rows and columns

    /// Beside a line, or the ones selected.
    pub fn insert_line(&mut self, columns: bool, after: bool, at: Option<usize>) {
        self.commit_cell();
        let (Some(t), Some(a)) = (self.open_table().cloned(), self.table_area()) else { return };
        let (first, last) = if columns { a.columns } else { a.rows };
        let at = at.unwrap_or(if after { last } else { first });
        let Some(line) = t.lines(columns).get(at) else { return };
        if !self.notebook.insert_lines(&t.id, axis(columns), Some((&line.id, after)), 1).is_empty() {
            self.table_edited();
        } else if !columns {
            self.error = Some(tr(NO_ROOM));
        }
    }

    /// After the last one that is not a total.
    pub fn add_line(&mut self, columns: bool) {
        self.commit_cell();
        let Some(id) = self.sheet.open.as_ref().map(|o| o.table.clone()) else { return };
        let Some(line) = self.notebook.insert_lines(&id, axis(columns), None, 1).pop() else {
            if !columns {
                self.error = Some(tr(NO_ROOM));
            }
            return;
        };
        self.table_edited();
        let at = self.open_table().and_then(|t| t.lines(columns).iter().position(|l| l.id == line));
        if let Some(i) = at {
            self.go_to_cell(if columns { At { row: 0, column: i } } else { At { row: i, column: 0 } });
        }
    }

    /// Adds lines at the end, before the totals, or takes away those with nothing in them.
    /// Without `ends` it is only shown.
    pub fn change_lines(&mut self, columns: bool, by: isize, ends: bool) {
        self.commit_cell();
        let Some(t) = self.open_table().cloned() else { return };
        let most = if columns { MAX_COLUMNS } else { MAX_ROWS } as isize - t.lines(columns).len() as isize;
        let mut n = by.max(-(self.spare(&t, columns) as isize)).min(most);
        if !columns && n > 0 {
            let row = t.rows.iter().rev().find(|l| l.role != Role::Footer).or(t.rows.last()).map_or(ROW, |l| l.size);
            n = n.min(((self.notebook.table_room(&t.id) + 0.01) / row.max(1.0)) as isize);
            if ends && n == 0 {
                self.error = Some(tr(NO_ROOM));
            }
        }
        self.sheet.changing = (!ends && n != 0).then(|| Arc::new(Table::clone(&t).with_more(columns, n)));
        if !ends || n == 0 {
            return;
        }
        if n > 0 {
            self.notebook.insert_lines(&t.id, axis(columns), None, n as usize);
        } else {
            let lines = t.lines(columns);
            let end = lines.len() - if columns { 0 } else { t.footer_rows() };
            let gone: Vec<&str> = lines[(end as isize + n) as usize..end].iter().map(|l| l.id.as_str()).collect();
            self.notebook.delete_lines(&t.id, axis(columns), &gone);
        }
        self.table_edited();
    }

    /// Those selected; with all of them the table goes.
    pub fn remove_lines(&mut self, columns: bool) {
        self.revert_cell();
        let (Some(t), Some(a)) = (self.open_table().cloned(), self.table_area()) else { return };
        let (first, last) = if columns { a.columns } else { a.rows };
        let gone: Vec<&str> = t.lines(columns)[first..=last].iter().map(|l| l.id.as_str()).collect();
        if gone.len() == t.lines(columns).len() {
            return self.ask_to_lose(vec![t.id.clone()], Losing::Tables);
        }
        if self.notebook.delete_lines(&t.id, axis(columns), &gone) {
            // What takes their place, at the same corner.
            let at = if columns { At { column: first, ..a.first() } } else { At { row: first, ..a.first() } };
            self.table_edited();
            if let Some(all) = self.open_table().map(|t| t.whole()) {
                self.go_to_cell(At { row: at.row.min(all.rows.1), column: at.column.min(all.columns.1) });
            }
        }
    }

    pub fn move_line(&mut self, columns: bool, from: usize, to: usize) {
        self.commit_cell();
        let Some(t) = self.open_table().cloned() else { return };
        let lines = t.lines(columns);
        if from != to && from < lines.len() && to < lines.len() && self.notebook.move_line(&t.id, axis(columns), &lines[from].id, to) {
            self.table_edited();
        }
    }

    /// How large a line can be made, with nothing leaving the page.
    fn most(&self, t: &Table, columns: bool, i: usize) -> f32 {
        if columns { f32::MAX } else { t.rows[i].size + (self.notebook.table_room(&t.id) - 0.01).max(0.0) }
    }

    fn set_size(&mut self, columns: bool, i: usize, size: f32) {
        let Some(t) = self.open_table().cloned() else { return };
        let Some(line) = t.lines(columns).get(i) else { return };
        let size = size.min(self.most(&t, columns, i));
        if self.notebook.set_line_size(&t.id, axis(columns), &line.id, centi(size / t.scale)) {
            self.table_edited();
        }
    }

    /// As wide as what is written in a column, or as high as in a row, for each line selected.
    pub fn fit_lines(&mut self, columns: bool, only: Option<usize>) {
        self.commit_cell();
        let Some(ctx) = self.sheet.fonts.clone() else { return };
        let Some(a) = self.table_area() else { return };
        let (first, last) = only.map(|i| (i, i)).unwrap_or(if columns { a.columns } else { a.rows });
        self.notebook.begin_group();
        for i in first..=last {
            let Some(t) = self.open_table().cloned() else { break };
            let mut size = if columns { 40.0 } else { ROW } * t.scale;
            let low = if columns { None } else { Some(Table::clone(&t).with_line(false, i, 1.0)) };
            for c in t.cells.iter().filter(|c| if columns { c.column == i } else { c.row == i }) {
                let needed = ctx.fonts_mut(|f| match &low {
                    None => Some(needed_width(&t, c, &mut |job| f.layout_job(job))),
                    Some(low) => needed_height(low, c, &mut |job| f.layout_job(job)),
                });
                size = needed.map_or(size, |n| size.max(n));
            }
            self.set_size(columns, i, size.min(if columns { WIDEST } else { HIGHEST }));
        }
        self.notebook.end_group();
        self.table_edited();
    }

    pub fn toggle_headers(&mut self, columns: bool) {
        self.commit_cell();
        let Some(t) = self.open_table().cloned() else { return };
        let (headers, footers) = if columns { (t.header_columns(), 0) } else { (t.header_rows(), t.footer_rows()) };
        if self.notebook.set_sections(&t.id, axis(columns), usize::from(headers == 0), footers) {
            self.table_edited();
        }
    }

    /// The rows from the one in use to the end are totals, or no longer.
    pub fn toggle_totals(&mut self) {
        self.commit_cell();
        let (Some(t), Some(a)) = (self.open_table().cloned(), self.table_area()) else { return };
        let is_total = t.rows[a.rows.0].role == Role::Footer;
        let footers = t.rows.len() - if is_total { a.rows.1 + 1 } else { a.rows.0 };
        if (is_total || footers < t.rows.len() - t.header_rows()) && self.notebook.set_sections(&t.id, AxisKind::Row, t.header_rows(), footers) {
            self.table_edited();
        }
    }

    // MARK: - Tables

    /// The first name that no table has.
    fn new_table_name(&self) -> String {
        let taken: HashSet<String> = self.sheet.all.iter().map(|t| t.name.to_lowercase()).collect();
        (1..).map(|n| tr_count("Table %lld", n)).find(|n| !taken.contains(&n.to_lowercase())).unwrap_or_default()
    }

    /// From corner to corner, with lines of the usual size.
    fn table_between(&self, page: usize, a: (f32, f32), b: (f32, f32)) -> Option<Table> {
        let info = &self.pages[page];
        let paper = Rect::from_min_size(Pos2::ZERO, vec2(info.paper.width, info.paper.height));
        let r = Rect::from_two_pos(a.into(), b.into()).intersect(paper);
        if r.width() < 40.0 || r.height() < 16.0 {
            return None;
        }
        let lines = |v: f32, most: usize| (v.round() as usize).clamp(1, most);
        Some(Table::blank(lines(r.height() / ROW, 100), lines(r.width() / 90.0, 20), r.width(), &info.id, (r.left(), r.top()), &self.new_table_name()))
    }

    /// Where one of this size goes in the page in sight: near the top of what is seen,
    /// without covering other tables.
    pub fn place_for_table(&self, rows: usize, columns: usize) -> Option<Table> {
        let page = self.shown_page();
        let info = self.pages.get(page)?;
        let (w, h) = (info.paper.width, info.paper.height);
        let (width, height) = ((columns as f32 * 120.0).min(w - 96.0), rows as f32 * ROW);
        let [left, top, right, bottom] = self.room();
        let top = self.covered.max(top);
        let (seen_top, seen_bottom) = (self.on_page(page, left, top).1.max(0.0), self.on_page(page, left, bottom).1.min(h));
        let middle = self.on_page(page, (left + right) / 2.0, top).0;
        let mut y = seen_top + (((seen_bottom - seen_top).max(0.0) - height) * 0.4).max(40.0);
        let x = if middle - width / 2.0 < 24.0 { 48.0 } else { (w - width) / 2.0 }.min((w - width) / 2.0).max(24.0);
        let mut used: Vec<Rect> = self.page_tables(page).map(|t| t.on_page(t.outline(false)).expand2(vec2(0.0, 12.0))).collect();
        used.sort_by(|a, b| a.top().total_cmp(&b.top()));
        for other in used {
            if other.intersects(Rect::from_min_size(pos2(x, y - 24.0), vec2(width, height + 24.0))) {
                y = other.bottom() + 30.0;
            }
        }
        y = y.min((h - height - 24.0).max(30.0));
        Some(Table::blank(rows, columns, width, &info.id, (x, y), &self.new_table_name()))
    }

    fn add_table(&mut self, like: &Table) -> Option<String> {
        self.close_table();
        let id = self.notebook.add_table(&like.page, like.origin, like.size().x, like.rows.len(), like.columns.len(), &like.name);
        if id.is_none() {
            self.error = Some(tr("This notebook can not have more tables."));
        } else {
            self.table_edited();
        }
        id
    }

    /// Adds one with its first cell ready to be written.
    pub fn new_table(&mut self, like: Option<Table>) {
        self.sheet.ghost = None;
        let Some(id) = like.and_then(|t| self.add_table(&t)) else { return };
        self.open_cell(&id, At::default());
        self.sheet.wants_tool = true;
    }

    pub fn rename_table(&mut self, table: &str, name: &str) {
        self.commit_cell();
        if self.notebook.rename_table(table, name).is_some() {
            self.table_edited();
        }
    }

    /// With what is drawn on it.
    pub fn copy_table(&mut self, table: &str, cut: bool) -> Option<String> {
        self.commit_cell();
        if !self.notebook.select_table_with_ink(table) {
            return None;
        }
        let json = self.notebook.selection_json();
        if cut {
            // The formulas that read it wait for it: they read it again once it is pasted.
            self.forget_table();
            self.notebook.delete_selection();
            self.table_edited();
        }
        self.notebook.clear_selection();
        self.selection_changed();
        json
    }

    fn duplicate_table(&mut self) {
        let Some(id) = self.sheet.open.as_ref().map(|o| o.table.clone()) else { return };
        self.close_table();
        if self.notebook.select_table_with_ink(&id) {
            self.selection_changed();
            self.duplicate(self.sheet.time);
            // Now the copy is what is selected.
            let copy = self.notebook.selection_table_ids().first().cloned();
            self.clear_selection();
            if let Some(copy) = copy {
                self.open_cell(&copy, At::default());
                self.select_whole_table();
            }
        }
    }

    pub fn duplicate_open_table(&mut self) {
        self.duplicate_table();
    }

    /// With the lasso, the tables selected and nothing else.
    pub fn selected_table(&self) -> Option<&Arc<Table>> {
        let [id] = self.notebook.selection_table_ids() else { return None };
        self.table(id).filter(|_| self.notebook.selection_count() == 1)
    }

    /// Deletes tables, or what they are part of; asks before, if formulas in others read them.
    pub fn ask_to_lose(&mut self, tables: Vec<String>, what: Losing) {
        let readers = self.notebook.document().tables.readers_of(&tables);
        let ask = Ask { tables, what, readers };
        if readers == 0 { self.lose(&ask) } else { self.sheet.ask = Some(ask) }
    }

    pub fn lose(&mut self, ask: &Ask) {
        let time = self.sheet.time;
        match &ask.what {
            Losing::Selection => {
                self.take_ink();
                if self.notebook.delete_selection() {
                    self.selection_changed();
                    self.edited(time);
                }
            }
            Losing::Page(id) => {
                self.close_table();
                if self.notebook.delete_page(id) {
                    self.edited(time);
                }
            }
            Losing::Tables => {
                self.revert_cell();
                self.notebook.begin_group();
                let mut changed = false;
                for t in &ask.tables {
                    changed |= self.notebook.delete_table(t);
                }
                self.notebook.end_group();
                if changed {
                    self.edited(time);
                }
            }
        }
    }

    /// A page with what is on it.
    pub fn delete_page(&mut self, id: &str) {
        let tables = self.sheet.all.iter().filter(|t| t.page == id).map(|t| t.id.clone()).collect();
        self.ask_to_lose(tables, Losing::Page(id.into()));
    }

    // MARK: - Moving a table

    fn begin_moving(&mut self) -> bool {
        self.commit_cell();
        let Some(t) = self.open_table().cloned() else { return false };
        // Its ink is shown where the table goes.
        if !self.notebook.select_ink_of_table(&t.id) {
            self.notebook.clear_selection();
        }
        self.selection_changed();
        let Some(page) = self.page_of(&t).map(|i| &self.pages[i]) else { return false };
        let paper = Rect::from_min_size(Pos2::ZERO, vec2(page.paper.width, page.paper.height));
        let mut outline = t.on_page(t.outline(false));
        if let Some(b) = self.notebook.selection_bounds() {
            let ink = Rect::from_min_max(pos2(b.min_x, b.min_y), pos2(b.max_x, b.max_y)).intersect(paper);
            if ink.is_positive() {
                outline = outline.union(ink);
            }
        }
        self.sheet.moving = Some(Moving { table: t, outline, by: (0.0, 0.0) });
        true
    }

    /// `d`: from where it was, in page points.
    fn move_table(&mut self, d: (f32, f32), snaps: bool) {
        let Some(m) = &self.sheet.moving else { return };
        let (t, outline) = (m.table.clone(), m.outline);
        // Deleted meanwhile on another device.
        let Some(page) = self.table(&t.id).and_then(|t| self.page_of(t)) else { return self.end_moving(true) };
        let paper = vec2(self.pages[page].paper.width, self.pages[page].paper.height);
        let mut by = kept(d, outline, paper);
        self.sheet.guides.clear();
        if snaps {
            by = kept(self.in_line(by, &t, paper), outline, paper);
        }
        self.live = Affine::translation(by.0, by.1);
        self.notebook.set_selection_transform(self.live);
        self.selection_dirty = true;
        self.sheet.changing = Some(Arc::new(t.moved(by)));
        if let Some(m) = &mut self.sheet.moving {
            m.by = by;
        }
    }

    /// In line with the middle of the page or with other tables, if it almost is.
    fn in_line(&mut self, d: (f32, f32), t: &Table, paper: Vec2) -> (f32, f32) {
        if t.angle.abs() > 0.001 {
            return d;
        }
        let near = 6.0 / self.points();
        let at = |t: &Table| Rect::from_min_size(t.origin.into(), t.size());
        let r = at(t).translate(d.into());
        let others: Vec<Rect> = self.sheet.all.iter().filter(|o| o.page == t.page && o.id != t.id && o.angle.abs() < 0.001).map(|o| at(o)).collect();
        let mut out = d;
        for down in [true, false] {
            let three = |r: Rect| if down { [r.left(), r.center().x, r.right()] } else { [r.top(), r.center().y, r.bottom()] };
            let along = |r: Rect| if down { (r.top(), r.bottom()) } else { (r.left(), r.right()) };
            let (middle, length) = if down { (paper.x / 2.0, paper.y) } else { (paper.y / 2.0, paper.x) };
            let mut best = (middle, middle - three(r)[1], (0.0, length));
            for o in &others {
                for (a, b) in three(*o).into_iter().zip(three(r)) {
                    if (a - b).abs() < best.1.abs() {
                        best = (a, a - b, along(*o));
                    }
                }
            }
            if best.1.abs() >= near {
                continue;
            }
            if down { out.0 += best.1 } else { out.1 += best.1 }
            let mine = along(r);
            self.sheet.guides.push(Guide { down, at: best.0, from: mine.0.min(best.2.0), to: mine.1.max(best.2.1) });
        }
        out
    }

    /// One step to undo; cancelled, the table and what is drawn on it are where they were.
    fn end_moving(&mut self, cancelled: bool) {
        let Some(m) = self.sheet.moving.take() else { return };
        self.sheet.changing = None;
        self.sheet.guides.clear();
        self.live = Affine::IDENTITY;
        self.notebook.set_selection_transform(Affine::IDENTITY);
        let moved = !cancelled && m.by.0.hypot(m.by.1) > 0.01;
        if moved && self.notebook.select_table_with_ink(&m.table.id) {
            self.notebook.set_selection_transform(Affine::translation(m.by.0, m.by.1));
            self.notebook.commit_selection_transform();
        }
        self.notebook.clear_selection();
        self.selection_changed();
        if moved {
            self.table_edited();
        }
    }

    pub fn nudge_table(&mut self, by: (f32, f32)) {
        if self.begin_moving() {
            self.move_table(by, false);
            self.end_moving(false);
        }
    }

    /// By one of the dots around the table. One step to undo; the letters stay as they are.
    fn resize_table(&mut self, dot: Dot, d: Vec2, keeps_shape: bool, ends: bool) {
        let Some(t) = self.open_table().cloned() else { return };
        let Some(page) = self.page_of(&t).map(|i| vec2(self.pages[i].paper.width, self.pages[i].paper.height)) else { return };
        let size = t.size();
        let mut x = if dot == Dot::Bottom { 1.0 } else { (size.x + d.x) / size.x };
        let mut y = if dot == Dot::Right { 1.0 } else { (size.y + d.y) / size.y };
        if dot == Dot::Corner && keeps_shape {
            (x, y) = (x.max(y), x.max(y));
        }
        // On the page, with lines that can be touched.
        if t.angle.abs() < 0.001 {
            x = x.min(((page.x - t.origin.0) / size.x).max(1.0));
            y = y.min(((page.y - t.origin.1) / size.y).max(1.0));
        }
        if y > 1.0 {
            // Each row can be a hundredth of a point more.
            let room = self.notebook.table_room(&t.id) - 0.01 * t.rows.len() as f32;
            y = y.min((1.0 + room / size.y).max(1.0));
        }
        let least = |lines: &[crate::tables::Line]| (LEAST * t.scale / lines.iter().map(|l| l.size).fold(f32::MAX, f32::min)).min(1.0);
        (x, y) = (x.max(least(&t.columns)), y.max(least(&t.rows)));
        let shown = Table::clone(&t).stretched(x, y);
        if !ends {
            self.sheet.changing = Some(Arc::new(shown));
            return;
        }
        self.sheet.changing = None;
        self.notebook.begin_group();
        for columns in [true, false] {
            let new: Vec<(&str, i32)> = t.lines(columns).iter().zip(shown.lines(columns)).filter(|(a, b)| a.size != b.size).map(|(a, b)| (a.id.as_str(), centi(b.size / t.scale))).collect();
            if !new.is_empty() {
                self.notebook.set_line_sizes(&t.id, axis(columns), &new);
            }
        }
        self.notebook.end_group();
        self.table_edited();
    }

    // MARK: - Pointers

    fn near(&self, at: Pos2, p: Pos2, reach: f32) -> bool {
        (at - p).length() <= reach
    }

    /// What of the table in use is at a point of the screen, besides its cells.
    fn chrome_at(&self, at: Pos2, finger: bool) -> Option<Take> {
        let more = if finger { 10.0 } else { 0.0 };
        let t = self.shown_table(self.open_table()?);
        let page = self.page_of(&t)?;
        let o = self.sheet.open.as_ref()?;
        let start = (at.x * self.pixels, at.y * self.pixels);
        let c = &self.sheet.chrome;
        if let Some((dot, _)) = c.dots.iter().find(|(_, p)| self.near(at, *p, 11.0 + more)) {
            return Some(Take::Resize { dot: *dot, start });
        }
        if c.fill.is_some_and(|p| self.near(at, p, 8.0 + more)) {
            return Some(Take::Fill);
        }
        if c.handle.is_some_and(|p| self.near(at, p, 17.0 + more / 2.0)) {
            return Some(Take::Move { start });
        }
        for (r, columns) in [(c.add_row.map(|r| r.0), false), (c.add_column, true)] {
            if r.is_some_and(|r| r.expand(more / 2.0).contains(at)) {
                return Some(Take::More { columns, start, moved: false });
            }
        }
        if c.name.is_some_and(|r| r.contains(at)) {
            return Some(Take::Name { start, moved: false });
        }
        // Letters and numbers.
        let v = self.table_view(page);
        let q = t.from_page(((at.x - v.origin.x) / v.k, (at.y - v.origin.y) / v.k));
        let (heads, size, slack) = (t.heads(), t.size(), 5.0 / v.k);
        let columns = q.y < 0.0 && q.y >= -heads.y && q.x >= -slack && q.x <= size.x + slack;
        let rows = q.x < 0.0 && q.x >= -heads.x && q.y >= -slack && q.y <= size.y + slack;
        if (-heads.x..0.0).contains(&q.x) && (-heads.y..0.0).contains(&q.y) {
            return Some(Take::Corner);
        }
        if !columns && !rows {
            return None;
        }
        let (along, starts) = if columns { (q.x, &t.left) } else { (q.y, &t.top) };
        if !o.can_pick(&self.sheet.locale) {
            if let Some(i) = (1..starts.len()).min_by(|a, b| (starts[*a] - along).abs().total_cmp(&(starts[*b] - along).abs())).filter(|i| (starts[*i] - along).abs() < slack) {
                return Some(Take::Edge { columns, line: i - 1, size: t.lines(columns)[i - 1].size, start });
            }
        }
        let p = t.place_at(t.to_page(q));
        let line = if columns { p.column } else { p.row };
        let area = self.table_area()?;
        let all = t.whole();
        let opens = if columns { area.rows == all.rows && area.columns == (line, line) } else { area.columns == all.columns && area.rows == (line, line) } && !o.whole;
        Some(Take::Line { columns, from: line, opens, start, moved: false })
    }

    /// How the pointer looks there, if it is not to write.
    pub fn table_cursor(&self, x: f32, y: f32) -> egui::CursorIcon {
        use egui::CursorIcon as C;
        if let Some((_, Gesture::Table(take))) = &self.gesture {
            return match take {
                Take::Move { .. } | Take::Name { .. } => C::Grabbing,
                Take::Edge { columns: true, .. } => C::ResizeColumn,
                Take::Edge { .. } => C::ResizeRow,
                _ => C::Default,
            };
        }
        let at = pos2(x, y) / self.pixels;
        if self.letter_at(at, false).is_some() {
            return C::Text;
        }
        match self.chrome_at(at, false) {
            Some(Take::Move { .. }) => C::Grab,
            Some(Take::Edge { columns: true, .. }) => C::ResizeColumn,
            Some(Take::Edge { .. }) => C::ResizeRow,
            Some(Take::Resize { dot, .. }) => match dot {
                Dot::Right => C::ResizeHorizontal,
                Dot::Bottom => C::ResizeVertical,
                Dot::Corner => C::ResizeNwSe,
            },
            Some(Take::Fill) => C::Crosshair,
            Some(_) => C::PointingHand,
            None => C::Default,
        }
    }

    /// A finger there does something in the table, instead of scrolling.
    pub(super) fn table_takes_finger(&self, page: usize, t: &Touch) -> bool {
        let Some(o) = &self.sheet.open else { return false };
        let at = pos2(t.x, t.y) / self.pixels;
        if matches!(self.chrome_at(at, true), Some(take) if !matches!(take, Take::Line { .. } | Take::Corner)) {
            return true;
        }
        let p = self.on_page(page, t.x, t.y);
        let Some(found) = self.table_at(page, p) else { return false };
        self.can_pick() || !o.whole && found.id == o.table && self.table_area().is_some_and(|a| a.contains(found.place_at(p)))
    }

    /// With the table tool: what a press begins.
    pub(super) fn press_table(&mut self, page: Option<usize>, t: &Touch) -> Option<Gesture> {
        let at = pos2(t.x, t.y) / self.pixels;
        if let Some(letter) = self.letter_at(at, false) {
            if self.is_second_click("letters", At::default()) {
                self.set_caret(0, false);
                self.set_caret(usize::MAX, true);
                return None;
            }
            self.set_caret(letter, self.sheet.shift);
            return Some(Gesture::Table(Take::Letters));
        }
        if let Some(take) = self.chrome_at(at, matches!(t.source, Source::Finger(_))) {
            let picks = self.can_pick();
            match &take {
                Take::Line { columns, from, .. } if picks => {
                    self.pick_line(*columns, *from);
                    return None;
                }
                Take::Line { columns, from, opens: false, .. } => self.select_line(*columns, *from, self.sheet.shift),
                Take::Move { .. } => {
                    if !self.begin_moving() {
                        return None;
                    }
                }
                Take::Corner => {
                    self.select_whole_table();
                    return None;
                }
                Take::Edge { columns, line, .. } => {
                    let place = At { row: if *columns { usize::MAX } else { *line }, column: if *columns { *line } else { usize::MAX } };
                    if self.is_second_click("edge", place) {
                        self.fit_lines(*columns, Some(*line));
                        return None;
                    }
                    self.commit_cell();
                }
                Take::Resize { .. } | Take::Fill | Take::More { .. } => self.commit_cell(),
                _ => {}
            }
            return Some(Gesture::Table(take));
        }
        let Some(page) = page else {
            self.close_table();
            return None;
        };
        let p = self.on_page(page, t.x, t.y);
        let Some(found) = self.table_at(page, p) else {
            // On the page: a click closes the table in use, a drag draws another.
            self.close_table();
            return Some(Gesture::Table(Take::New { page, start: p }));
        };
        let cell = found.place_at(p);
        let pick = self.can_pick();
        if pick {
            self.pick_cells(&found.id, cell, cell);
        } else {
            let o = self.sheet.open.as_ref().filter(|o| o.table == found.id && !o.whole);
            let filling = o.is_some_and(|o| o.filling);
            let same = o.is_some() && self.table_area() == Some(Area::new(cell, cell));
            let second = self.is_second_click(&found.id, cell);
            if second && same {
                if self.sheet.open.as_ref().is_some_and(|o| o.fresh) {
                    self.edit_cell();
                }
                return None;
            }
            let fills = filling && self.table_area().is_some_and(|a| a.contains(cell));
            if fills {
                return Some(Gesture::Table(Take::Fill));
            }
            if self.sheet.shift && self.sheet.open.as_ref().is_some_and(|o| o.table == found.id && !o.whole) {
                self.extend_cells(cell);
                let from = self.table_place().unwrap_or(cell);
                return Some(Gesture::Table(Take::Cells { table: found.id.clone(), from, pick, start: (t.x, t.y), moved: true }));
            }
            if !same || self.sheet.open.as_ref().is_some_and(|o| !o.fresh) {
                self.open_cell(&found.id, cell);
            }
        }
        Some(Gesture::Table(Take::Cells { table: found.id.clone(), from: cell, pick, start: (t.x, t.y), moved: false }))
    }

    fn is_second_click(&mut self, what: &str, at: At) -> bool {
        let time = self.sheet.time;
        let second = self.sheet.clicked.take().is_some_and(|(w, p, then)| w == what && p == at && time - then < DOUBLE);
        if !second {
            self.sheet.clicked = Some((what.into(), at, time));
        }
        second
    }

    fn select_line(&mut self, columns: bool, i: usize, extends: bool) {
        let (Some(t), Some(place)) = (self.open_table().map(|t| t.whole()), self.table_place()) else { return };
        let (from, to) = if extends { (if columns { place.column } else { place.row }, i) } else { (i, i) };
        let span = (from.min(to), from.max(to));
        self.select_cells(if columns { Area { columns: span, ..t } } else { Area { rows: span, ..t } });
    }

    /// All of a line in the formula being written: of a column, without what has another role.
    fn pick_line(&mut self, columns: bool, i: usize) {
        let Some(t) = self.open_table().cloned() else { return };
        let (first, last) = if columns { (t.header_rows(), (t.rows.len() - t.footer_rows()).saturating_sub(1)) } else { (t.header_columns(), t.columns.len() - 1) };
        let last = last.max(first).min(t.lines(!columns).len() - 1);
        let at = |v| if columns { At { row: v, column: i } } else { At { row: i, column: v } };
        self.pick_cells(&t.id, at(first.min(last)), at(last));
    }

    /// How far a pointer went, in points of the table in use.
    fn went(&self, start: (f32, f32), t: &Touch) -> Vec2 {
        let d = vec2(t.x - start.0, t.y - start.1) / self.view.scale;
        let angle = self.open_table().map_or(0.0, |t| t.angle);
        let (sin, cos) = angle.sin_cos();
        vec2(d.x * cos + d.y * sin, d.y * cos - d.x * sin)
    }

    fn is_still(&self, start: (f32, f32), t: &Touch) -> bool {
        (t.x - start.0).hypot(t.y - start.1) < STILL * self.pixels
    }

    /// The place before which a line dragged to a point goes.
    fn drop_at(&self, columns: bool, t: &Touch) -> Option<usize> {
        let table = self.open_table()?;
        let page = self.page_of(table)?;
        let q = table.from_page(self.on_page(page, t.x, t.y));
        let (v, starts) = if columns { (q.x, &table.left) } else { (q.y, &table.top) };
        (0..starts.len()).min_by(|a, b| (starts[*a] - v).abs().total_cmp(&(starts[*b] - v).abs()))
    }

    fn lines_dragged(&self, columns: bool, start: (f32, f32), t: &Touch) -> isize {
        let Some(table) = self.open_table() else { return 0 };
        let d = self.went(start, t);
        let line = if columns { table.columns.last() } else { table.rows.iter().rev().find(|l| l.role != Role::Footer).or(table.rows.last()) };
        (if columns { d.x } else { d.y } / line.map_or(ROW, |l| l.size).max(1.0)).round() as isize
    }

    pub(super) fn drag_table(&mut self, take: &mut Take, t: &Touch) {
        // What was taken can be gone, deleted on another device.
        if !matches!(take, Take::New { .. }) && self.open_table().is_none() {
            return;
        }
        match take {
            Take::Cells { table, from, pick, start, moved } => {
                if !*moved && self.is_still(*start, t) {
                    return;
                }
                *moved = true;
                let Some(found) = self.table(table).cloned() else { return };
                let Some(page) = self.page_of(&found) else { return };
                let to = self.shown_table(&found).place_at(self.on_page(page, t.x, t.y));
                if *pick { self.pick_cells(table, *from, to) } else { self.extend_cells(to) }
            }
            Take::New { page, start } => self.sheet.ghost = self.table_between(*page, *start, self.on_page(*page, t.x, t.y)),
            Take::Move { start } => {
                let d = vec2(t.x - start.0, t.y - start.1) / self.view.scale;
                self.move_table((d.x, d.y), true);
            }
            Take::Name { start, moved } => {
                if !*moved && (self.is_still(*start, t) || !self.begin_moving()) {
                    return;
                }
                *moved = true;
                let d = vec2(t.x - start.0, t.y - start.1) / self.view.scale;
                self.move_table((d.x, d.y), true);
            }
            Take::Line { columns, start, moved, .. } => {
                *moved |= !self.is_still(*start, t);
                if *moved {
                    self.sheet.drop = self.drop_at(*columns, t).map(|i| (*columns, i));
                }
            }
            Take::Edge { columns, line, size, start } => {
                let d = self.went(*start, t);
                let Some(table) = self.open_table().cloned() else { return };
                let wanted = (*size + if *columns { d.x } else { d.y }).max(LEAST * table.scale).min(self.most(&table, *columns, *line));
                self.sheet.changing = Some(Arc::new(Table::clone(&table).with_line(*columns, *line, wanted)));
            }
            Take::Resize { dot, start } => self.resize_table(*dot, self.went(*start, t), self.sheet.shift, false),
            Take::Fill => {
                let to = self.fill_to(t);
                if let Some(o) = &mut self.sheet.open {
                    o.filled = to;
                }
            }
            Take::More { columns, start, moved } => {
                *moved |= !self.is_still(*start, t);
                if *moved {
                    self.change_lines(*columns, self.lines_dragged(*columns, *start, t), false);
                }
            }
            Take::Letters => {
                if let Some(letter) = self.letter_at(pos2(t.x, t.y) / self.pixels, true) {
                    self.set_caret(letter, true);
                }
            }
            Take::Corner => {}
        }
    }

    /// Of what is being written, at a point of the screen; `near`: also around it.
    fn letter_at(&self, at: Pos2, near: bool) -> Option<usize> {
        let (r, galley, corner) = self.sheet.editor.as_ref().filter(|_| self.sheet.open.as_ref().is_some_and(|o| !o.fresh))?;
        (near || r.contains(at)).then(|| galley.cursor_from_pos(at - *corner).index.0)
    }

    fn fill_to(&self, t: &Touch) -> Option<Area> {
        let table = self.open_table()?;
        self.fill_area(table.place_at(self.on_page(self.page_of(table)?, t.x, t.y)))
    }

    pub(super) fn drop_table(&mut self, take: Take, t: &Touch) {
        if !matches!(take, Take::New { .. }) && self.open_table().is_none() {
            return;
        }
        let at = pos2(t.x, t.y) / self.pixels;
        match take {
            Take::Cells { .. } | Take::Corner | Take::Letters => {}
            Take::New { .. } => {
                if let Some(ghost) = self.sheet.ghost.take() {
                    self.new_table(Some(ghost));
                }
            }
            Take::Move { start } => {
                let moved = !self.is_still(start, t);
                self.end_moving(!moved);
                if !moved {
                    self.select_whole_table();
                }
            }
            Take::Name { moved, .. } => {
                if moved { self.end_moving(false) } else { self.sheet.menu = Some(Menu { kind: MenuKind::Table, at }) }
            }
            Take::Line { columns, from, opens, moved, .. } => {
                let drop = self.sheet.drop.take();
                if !moved {
                    if opens {
                        self.sheet.menu = Some(Menu { kind: if columns { MenuKind::Columns } else { MenuKind::Rows }, at });
                    }
                } else if let Some((_, to)) = drop {
                    let to = if to > from { to - 1 } else { to };
                    self.move_line(columns, from, to);
                    self.select_line(columns, to, false);
                }
            }
            Take::Edge { columns, line, .. } => {
                if let Some(shown) = self.sheet.changing.take() {
                    self.set_size(columns, line, shown.lines(columns)[line].size);
                }
            }
            Take::Resize { dot, start } => {
                if self.is_still(start, t) { self.sheet.changing = None } else { self.resize_table(dot, self.went(start, t), self.sheet.shift, true) }
            }
            Take::Fill => {
                let to = self.fill_to(t);
                self.end_modes();
                if let Some(to) = to.filter(|to| Some(*to) != self.table_area()) {
                    self.fill_cells(to);
                }
            }
            Take::More { columns, start, moved } => {
                self.sheet.changing = None;
                if !moved {
                    self.add_line(columns);
                } else {
                    let n = self.lines_dragged(columns, start, t);
                    if n != 0 {
                        self.change_lines(columns, n, true);
                    }
                }
            }
        }
    }

    /// Escape while something is dragged.
    pub fn cancel_table_gesture(&mut self) {
        if matches!(self.gesture, Some((_, Gesture::Table(_)))) {
            self.cancel_gesture(self.sheet.time);
        }
    }

    /// The pointer was taken away: nothing changes.
    pub(super) fn cancel_take(&mut self) {
        self.end_moving(true);
        (self.sheet.changing, self.sheet.ghost, self.sheet.drop) = (None, None, None);
        if let Some(o) = &mut self.sheet.open {
            o.filled = None;
        }
    }

    /// A tap of a finger with the table tool.
    pub(super) fn tap_table(&mut self, x: f32, y: f32, time: f64) {
        let t = Touch { source: Source::Finger(0), x, y, pressure: None, altitude: 0.0, azimuth: 0.0, time };
        let page = self.page_at(x, y);
        if let Some(Gesture::Table(take)) = self.press_table(page, &t) {
            self.drop_table(take, &t);
        }
    }

    /// The right button on a table: a cell, or a line by its letter or number. False if there is none.
    pub fn table_menu_at(&mut self, x: f32, y: f32) -> bool {
        let at = pos2(x, y) / self.pixels;
        let kind = match self.chrome_at(at, false) {
            Some(Take::Line { columns, from, .. }) => {
                let inside = self.table_area().zip(self.open_table()).is_some_and(|(a, t)| {
                    let all = t.whole();
                    if columns { a.rows == all.rows && (a.columns.0..=a.columns.1).contains(&from) } else { a.columns == all.columns && (a.rows.0..=a.rows.1).contains(&from) }
                });
                if !inside {
                    self.select_line(columns, from, false);
                }
                if columns { MenuKind::Columns } else { MenuKind::Rows }
            }
            Some(Take::Name { .. } | Take::Corner | Take::Move { .. }) => MenuKind::Table,
            _ => {
                let Some(page) = self.page_at(x, y) else { return false };
                let p = self.on_page(page, x, y);
                let Some(found) = self.table_at(page, p) else { return false };
                let cell = found.place_at(p);
                if self.sheet.open.as_ref().is_none_or(|o| o.table != found.id) || self.table_area().is_none_or(|a| !a.contains(cell)) {
                    self.open_cell(&found.id, cell);
                }
                MenuKind::Cell
            }
        };
        self.commit_cell();
        self.sheet.menu = Some(Menu { kind, at });
        true
    }

    /// Opens the table at a point (pixels), whatever the tool in use.
    pub fn open_table_at(&mut self, x: f32, y: f32) -> bool {
        let Some(page) = self.page_at(x, y) else { return false };
        let p = self.on_page(page, x, y);
        let Some(found) = self.table_at(page, p) else { return false };
        self.open_cell(&found.id, found.place_at(p));
        self.sheet.wants_tool = true;
        true
    }

    // MARK: - In sight

    /// The cell in use, or its page after cells were looked for on another.
    pub fn go_home(&mut self) {
        if let Some(page) = self.away_from() {
            self.show_page(page);
        }
        self.sheet.reveal = true;
    }

    /// Scrolls as little as needed to have the cell in use in sight. True if it scrolled.
    pub fn reveal_cell(&mut self) -> bool {
        if !std::mem::take(&mut self.sheet.reveal) || self.gesture.is_some() {
            return false;
        }
        let Some((t, p)) = self.open_table().cloned().zip(self.table_place()) else { return false };
        let Some(page) = self.page_of(&t) else { return false };
        let place = self.place(page);
        let r = t.on_page(t.cell_rect(p));
        let r = Rect::from_min_max(pos2(place.x, place.y) + r.min.to_vec2() * place.scale, pos2(place.x, place.y) + r.max.to_vec2() * place.scale);
        let margin = 30.0 * self.pixels;
        let [left, top, right, bottom] = self.room();
        let (top, bottom) = (self.covered.max(top) + margin, bottom - self.sheet.covered_bottom - margin);
        let by = |from: f32, to: f32, first: f32, last: f32| (last - to).min(0.0).max(first - from);
        let before = (self.view.x, self.view.y);
        self.pan(by(r.left(), r.right(), left + margin, right - margin), by(r.top(), r.bottom(), top, bottom));
        before != (self.view.x, self.view.y)
    }

    /// What is beside a table: another one with its name, or a text. `r`: page points.
    fn is_covered(&self, r: Rect, t: &Table) -> bool {
        let Some(page) = self.page_of(t) else { return false };
        // Beside a name there may be room.
        self.page_tables(page).any(|o| o.id != t.id && [o.grid(), o.name_rect(crate::tables::name_width(&o.name), false)].iter().any(|part| o.on_page(*part).intersects(r)))
            || self.pages[page].texts.iter().any(|x| Rect::from_points(&x.frame.corners().map(|(x, y)| pos2(x, y))).intersects(r))
    }

    /// Puts what can be touched around the table in use.
    pub fn place_chrome(&mut self) {
        let mut c = Chrome::default();
        let open = self.open_table().and_then(|t| Some((self.shown_table(t), self.page_of(t)?)));
        if let (Some((t, page)), Some(o)) = (open, &self.sheet.open) {
            let v = self.table_view(page);
            let (size, heads) = (t.size(), t.heads());
            let picks = o.can_pick(&self.sheet.locale);
            let room = {
                let [l, top, r, b] = self.room();
                Rect::from_min_max(pos2(l, self.covered.max(top)) / self.pixels, pos2(r, b - self.sheet.covered_bottom) / self.pixels)
            };
            // The name as it is drawn, with room for the sign of its menu.
            let name = t.name_rect(0.0, true);
            c.name = Some(Rect::from_min_size(v.point(&t, name.left_top()), vec2(self.sheet.name_width.max(20.0) + 20.0, name.height() * v.k)).expand2(vec2(3.0, 2.0)));
            let moving = self.sheet.moving.is_some();
            if !picks && !moving {
                let gap = 4.0 / v.k;
                let wide = Rect::from_min_size(pos2(-heads.x, size.y + gap), vec2(self.sheet.add_row_width.max(24.0), 24.0) / v.k);
                let small = vec2(24.0, 24.0) / v.k;
                let paper = vec2(self.pages[page].paper.width, self.pages[page].paper.height);
                let places = [(wide, true), (Rect::from_min_size(wide.min, small), false), (Rect::from_min_size(pos2(size.x - small.x, wide.top()), small), false), (Rect::from_min_size(pos2(size.x + gap, size.y - small.y), small), false)];
                let free = |r: &Rect| {
                    let on = t.on_page(*r);
                    !self.is_covered(on, &t) && on.right() <= paper.x + 60.0
                };
                let (r, says) = places.into_iter().find(|(r, _)| free(r)).unwrap_or(places[1]);
                let size_seen = r.size() * v.k;
                c.add_row = Some((Rect::from_min_size(v.point(&t, r.left_top()), size_seen), says));
                let side = 20.0 / v.k;
                c.add_column = Some(Rect::from_center_size(v.point(&t, pos2(size.x + side * 0.7, -heads.y / 2.0)), Vec2::splat(20.0)));
            }
            if o.whole && !moving {
                c.dots = [(Dot::Right, pos2(size.x, size.y / 2.0)), (Dot::Bottom, pos2(size.x / 2.0, size.y)), (Dot::Corner, size.to_pos2())].map(|(d, p)| (d, v.point(&t, p))).to_vec();
            } else if let Some(a) = o.filled.or(self.table_area()).filter(|_| (o.fresh || o.filling) && !picks && !moving) {
                let r = t.rect(a);
                c.fill = Some(v.point(&t, pos2(r.center().x, r.bottom())));
            }
            let around = v.rect(&t, t.outline(true));
            let first = v.rect(&t, t.cell_rect(At::default()));
            let half = 17.0;
            let places = [
                pos2(around.left() - half - 2.0, first.top() + half),
                pos2(around.left() + half, around.top() - half - 2.0),
                pos2(around.right() + half + 2.0, first.top() + half + 12.0),
                pos2(around.right() - half, around.bottom() + half + 4.0),
            ];
            c.handle = places.into_iter().find(|p| room.contains_rect(Rect::from_center_size(*p, Vec2::splat(2.0 * half)))).or(Some(pos2(room.left() + half + 4.0, first.top().clamp(room.top(), (room.bottom() - 2.0 * half).max(room.top())) + half)));
            if picks || !room.intersects(around) {
                c.handle = None;
            }
        }
        self.sheet.chrome = c;
    }

    /// Whether the handle of tables does something with the tool in use.
    pub fn tables_changed_tool(&mut self, kind: Kind) {
        if kind != Kind::Table {
            self.close_table();
            self.sheet.ghost = None;
        }
    }

    pub(super) fn is_table_tool(tools: &Tools, source: Source) -> bool {
        tools.kind == Kind::Table && source != Source::Eraser
    }
}

/// Where the keys go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Up,
    Down,
    Left,
    Right,
    First,
    Last,
    Enter,
    Back,
    Tab,
    BackTab,
}

/// The rows of numbers above a cell, as far as they go on.
fn numbers_above(t: &Table, p: At) -> Option<(usize, usize)> {
    let cell = |row| t.cell(At { row, column: p.column });
    let is_body = |row: usize| t.rows[row].role == Role::Body;
    let is_number = |row: usize| is_body(row) && cell(row).is_some_and(|c| c.align == notation_core::TextAlign::Right && c.error.is_none());
    let last = (0..p.row).rev().find(|r| is_number(*r))?;
    let mut first = last;
    while first > 0 && is_body(first - 1) && (is_number(first - 1) || cell(first - 1).is_none()) {
        first -= 1;
    }
    while !is_number(first) {
        first += 1;
    }
    Some((first, last))
}
