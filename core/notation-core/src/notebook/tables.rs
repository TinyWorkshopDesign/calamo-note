//! Editing the tables of a notebook. Rows, columns and cells are named by id: another
//! device can have moved them since they were drawn.

use super::Notebook;
use crate::formula::Formula;
use crate::geometry::Affine;
use crate::number::Locale;
use crate::ops::{Change, OpId};
use crate::placement::Placement;
use crate::sheet::look::CellLook;
use crate::sheet::{CopiedCells, TableView};
use crate::model::Stroke;
use crate::table::*;
use crate::text::{TextFrame, FULL_TURN};
use std::collections::{HashMap, HashSet};

/// Row and column of a cell.
pub type CellId<'a> = (&'a str, &'a str);

/// Of the name over a table, for the letters of its size: page points.
const TITLE: f32 = 22.0;
/// Between a table that grows and the one under it, unless they were closer: what adds a row fits there.
const ROOM: f32 = 30.0;

/// A table that others can push down, or that pushes them.
struct Block {
    id: String,
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
    /// What is drawn on it, and how low that goes with it.
    ink: Vec<String>,
    lowest: f32,
}

const SCALES: std::ops::RangeInclusive<i32> = 100..=20_000;

fn centi(v: f32) -> i32 {
    (v * 100.0).round() as i32
}

/// Where the corner of a table is, as the frame of a text.
fn corner(f: TableFrame) -> TextFrame {
    TextFrame { x: f.x, y: f.y, width: 0, height: 0, angle: f.angle }
}

fn at_corner(f: TextFrame, scale: i32) -> TableFrame {
    TableFrame { x: f.x, y: f.y, angle: f.angle.rem_euclid(FULL_TURN), scale }
}

/// A copied table moved by `by` as shown, for a page.
pub(super) fn moved(mut table: TableRecord, by: (f32, f32), placement: Placement) -> TableRecord {
    let f = corner(table.frame);
    let f = TextFrame { x: f.x + centi(by.0), y: f.y + centi(by.1), ..f };
    table.frame = at_corner(placement.store_text(f), table.frame.scale);
    table
}

/// The name, or with the first number after it that makes it different from those taken.
fn new_name(name: &str, taken: &mut HashSet<String>) -> String {
    let mut out = name.to_owned();
    // The one after `Costs 2` is `Costs 3`.
    let is_number = |s: &str| !s.is_empty() && s.len() < 5 && s.bytes().all(|b| b.is_ascii_digit());
    let base = name.rsplit_once(' ').filter(|(_, n)| is_number(n)).map_or(name, |(b, _)| b);
    let mut n = 2;
    while !taken.insert(out.to_lowercase()) {
        out = format!("{base} {n}");
        n += 1;
    }
    out
}

fn clean_name(name: &str) -> String {
    let words: Vec<&str> = name.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect();
    words.join(" ").chars().take(MAX_NAME).collect::<String>().trim_end().to_owned()
}

impl Notebook {
    /// The tables of a page to draw, as shown, or all of them.
    pub fn tables(&self, page: Option<&str>, locale: &Locale) -> Vec<TableView> {
        let names = self.doc.tables.names();
        let on_page = names.into_iter().filter(|(t, _)| page.is_none_or(|p| t.page == p));
        on_page.map(|(t, name)| self.doc.tables.view(t, name, self.placement(&t.page).show_text(t.outline()), locale)).collect()
    }

    /// Ids of the tables of a page and the space they take, as shown.
    pub(super) fn shown_tables<'a>(&'a self, page: &'a str) -> impl Iterator<Item = (String, TextFrame)> + 'a {
        let placement = self.placement(page);
        self.doc.tables.shown().filter(move |t| t.page == page).map(move |t| (t.id.clone(), placement.show_text(t.outline())))
    }

    fn perform_tables(&mut self, changes: Vec<TableChange>) -> bool {
        let is_change = !changes.is_empty();
        self.perform(changes.into_iter().map(Change::Table).collect());
        is_change
    }

    /// Does something that takes more than one operation as one step to undo.
    fn as_one<T>(&mut self, edit: impl FnOnce(&mut Self) -> T) -> T {
        let is_inside = self.group.is_some();
        if !is_inside {
            self.begin_group();
        }
        let out = edit(self);
        if !is_inside {
            self.end_group();
        }
        out
    }

    fn taken_names(&self) -> HashSet<String> {
        self.doc.tables.names().into_iter().map(|(_, n)| n.to_lowercase()).collect()
    }

    // MARK: - Tables

    /// Adds a table with its corner at a point of a page as shown, and a header row. Its
    /// name gets a number if there is one with the same. Returns its id.
    pub fn add_table(&mut self, page: &str, at: (f32, f32), width: f32, rows: usize, columns: usize, name: &str) -> Option<String> {
        let placement = self.doc.page(page).filter(|p| p.visible.value)?.placement();
        let name = clean_name(name);
        if !(1..=MAX_ROWS).contains(&rows) || !(1..=MAX_COLUMNS).contains(&columns) || name.is_empty() || self.doc.tables.shown().count() >= MAX_TABLES {
            return None;
        }
        let line = |i: usize, size: i32| LineRecord { id: i.to_string(), at: first_key(i), size, role: Role::Body, style: CellStyle::default() };
        let size = (centi(width) / columns as i32).clamp(*LINE_SIZES.start(), *LINE_SIZES.end());
        let mut rows: Vec<LineRecord> = (0..rows).map(|i| line(i, DEFAULT_HEIGHT)).collect();
        if rows.len() > 1 {
            rows[0].role = Role::Header;
        }
        let id = self.next_id().entity(0);
        let frame = TextFrame { x: centi(at.0), y: centi(at.1), width: 0, height: 0, angle: 0 };
        let table = TableRecord {
            id: id.clone(),
            page: page.into(),
            frame: at_corner(placement.store_text(frame), 1000),
            name: new_name(&name, &mut self.taken_names()),
            size: DEFAULT_SIZE,
            rows,
            columns: (0..columns).map(|i| line(i, size)).collect(),
            cells: Vec::new(),
        };
        self.perform_tables(vec![TableChange::AddTable { table }]);
        Some(id)
    }

    /// Formulas follow. Returns the name it got, with a number if there is another one with
    /// the same; None if it can not have it.
    pub fn rename_table(&mut self, table: &str, name: &str) -> Option<String> {
        let now = self.doc.tables.name_of(table)?;
        let name = clean_name(name);
        if name.is_empty() {
            return None;
        }
        let mut taken = self.taken_names();
        taken.remove(&now.to_lowercase());
        let name = new_name(&name, &mut taken);
        if self.doc.tables.get(table)?.name.value != name {
            self.perform_tables(vec![TableChange::SetTableName { table: table.into(), name: name.clone() }]);
        }
        Some(name)
    }

    /// Size of the letters, in 1/100 point.
    pub fn set_table_size(&mut self, table: &str, size: i32) -> bool {
        let size = size.clamp(400, 10_000);
        let is_new = self.doc.tables.get(table).is_some_and(|t| t.size.value != size);
        is_new && self.perform_tables(vec![TableChange::SetTableSize { table: table.into(), size }])
    }

    /// Formulas that read it show an error until it comes back: see `Tables::readers_of`.
    pub fn delete_table(&mut self, table: &str) -> bool {
        self.doc.tables.get(table).is_some() && self.perform_tables(vec![TableChange::SetTableVisible { table: table.into(), visible: false }])
    }

    // MARK: - What is around a table

    /// A page and the space a table takes on it with its name, as shown.
    fn table_area(&self, table: &str) -> Option<(&str, TextFrame)> {
        let t = self.doc.tables.get(table).filter(|t| t.is_shown())?;
        let mut f = self.placement(&t.page).show_text(t.outline());
        let title = TITLE * t.frame.value.scale as f32 / 1000.0;
        let (sin, cos) = (f.angle as f32 / 100.0).to_radians().sin_cos();
        (f.x, f.y, f.height) = (f.x + centi(title * sin), f.y - centi(title * cos), f.height + centi(title));
        Some((&t.page, f))
    }

    /// The strokes drawn on a table: those that are in it, or on its name, for more than half of their length.
    pub(super) fn ink_on_table(&self, table: &str) -> Vec<String> {
        let Some((page, area)) = self.table_area(table) else { return Vec::new() };
        let Some(page) = self.doc.page(page) else { return Vec::new() };
        let is_on = |s: &&Stroke| {
            if let [p] = s.points.as_slice() {
                return area.contains((p.x, p.y), 0.0);
            }
            let (mut whole, mut inside, mut touches) = (0.0, 0.0, false);
            for w in s.points.windows(2) {
                let length = (w[1].x - w[0].x).hypot(w[1].y - w[0].y);
                whole += length;
                if area.contains(((w[0].x + w[1].x) * 0.5, (w[0].y + w[1].y) * 0.5), 0.0) {
                    inside += length;
                    touches = true;
                }
            }
            touches && inside * 2.0 >= whole
        };
        self.doc.page_strokes(page).filter(is_on).map(|s| s.id.clone()).collect()
    }

    /// The table first, then those under it that it can push, from the top. None if it is turned.
    fn blocks(&self, table: &str) -> Option<(Vec<Block>, f32)> {
        let (page, area) = self.table_area(table).filter(|(_, f)| f.angle == 0)?;
        let height = self.doc.page(page)?.shown_paper().height;
        let block = |id: String, f: TextFrame, ink: Vec<String>| {
            let [(left, top), _, (right, bottom), _] = f.corners();
            let lowest = ink.iter().filter_map(|i| self.doc.strokes.get(i)).map(|e| e.stroke.bounds().max_y).fold(bottom, f32::max);
            Block { id, left, right, top, bottom, ink, lowest }
        };
        // What is on two tables goes with the one that grows, which stays.
        let mut taken: HashSet<String> = self.ink_on_table(table).into_iter().collect();
        let first = block(table.into(), area, Vec::new());
        let mut others: Vec<(String, TextFrame)> = self.doc.tables.shown().filter(|t| t.page == page && t.id != table).map(|t| t.id.clone()).filter_map(|id| Some((id.clone(), self.table_area(&id)?.1))).collect();
        others.retain(|(_, f)| f.angle == 0 && f.y as f32 / 100.0 >= first.bottom - 1.0);
        others.sort_by(|a, b| (a.1.y, &a.0).cmp(&(b.1.y, &b.0)));
        let mut out = vec![first];
        for (id, f) in others {
            let ink = self.ink_on_table(&id).into_iter().filter(|i| taken.insert(i.clone())).collect();
            out.push(block(id, f, ink));
        }
        Some((out, height))
    }

    /// How far each block goes down when the first gets higher by `by`; None if something would leave the page.
    /// What is out of it already does not count.
    fn pushes(blocks: &[Block], height: f32, by: f32) -> Option<Vec<f32>> {
        let leaves = |lowest: f32, by: f32| lowest <= height && lowest + by > height + 0.01;
        if leaves(blocks[0].bottom, by) {
            return None;
        }
        let mut out: Vec<f32> = vec![by];
        for (i, b) in blocks.iter().enumerate().skip(1) {
            let mut down = 0.0_f32;
            for (above, moved) in blocks[..i].iter().zip(&out) {
                let gap = b.top - above.bottom;
                if *moved > 0.0 && gap >= -1.0 && above.left < b.right && b.left < above.right {
                    down = down.max(moved - gap + gap.clamp(0.0, ROOM));
                }
            }
            if down > 0.0 && leaves(b.lowest, down) {
                return None;
            }
            out.push(down);
        }
        Some(out)
    }

    /// How much higher a table can get, in page points, with nothing leaving the page.
    pub fn table_room(&self, table: &str) -> f32 {
        const MOST: i32 = 10_000_000;
        let Some((blocks, height)) = self.blocks(table) else { return MOST as f32 / 100.0 };
        let fits = |by: i32| Self::pushes(&blocks, height, by as f32 / 100.0).is_some();
        if fits(MOST) {
            return MOST as f32 / 100.0;
        }
        let (mut low, mut high) = (0, MOST);
        while high - low > 1 {
            let middle = (low + high) / 2;
            if fits(middle) { low = middle } else { high = middle }
        }
        low as f32 / 100.0
    }

    /// Before a table gets higher by `by`: those under it go down as needed, one after the other, with
    /// what is drawn on them. False, with nothing changed, if there is no room on the page.
    fn make_room(&mut self, table: &str, by: f32) -> bool {
        if by <= 0.0 {
            return true;
        }
        let Some((blocks, height)) = self.blocks(table) else { return true };
        let Some(pushes) = Self::pushes(&blocks, height, by) else { return false };
        let page = self.doc.tables.get(table).map(|t| t.page.clone()).unwrap_or_default();
        let placement = self.placement(&page);
        let next = self.next_id();
        let (mut changes, mut n) = (Vec::new(), 0);
        for (b, down) in blocks.iter().zip(pushes).skip(1).filter(|(_, d)| *d > 0.0) {
            let by = Affine::translation(0.0, down);
            let (moved, new) = self.transformed_strokes(&b.ink, by, placement, &next, n);
            n += new.len();
            changes.extend(moved);
            let Some(t) = self.doc.tables.get(&b.id) else { continue };
            let f = placement.show_text(corner(t.frame.value));
            let frame = at_corner(placement.store_text(TextFrame { y: f.y + centi(down), ..f }), t.frame.value.scale);
            changes.push(Change::Table(TableChange::SetTableFrame { table: b.id.clone(), frame }));
        }
        if n > 0 {
            // They have other ids now.
            self.selection = None;
        }
        self.perform(changes);
        true
    }

    /// Lengths of a table on its page.
    fn on_page(&self, table: &str, size: i64) -> f32 {
        let scale = self.doc.tables.get(table).map_or(1000, |t| t.frame.value.scale);
        size as f32 / 100.0 * scale as f32 / 1000.0
    }

    // MARK: - Rows and columns

    /// Adds rows or columns beside another one, or (None) after the last that is not a
    /// footer. A row gets the formulas of its neighbours, if they are the same in both.
    /// Tables under it make room for rows; without room on the page there are no new ones.
    pub fn insert_lines(&mut self, table: &str, axis: AxisKind, beside: Option<(&str, bool)>, count: usize) -> Vec<String> {
        self.as_one(|nb| nb.new_lines(table, axis, beside, count))
    }

    fn new_lines(&mut self, table: &str, axis: AxisKind, beside: Option<(&str, bool)>, count: usize) -> Vec<String> {
        let Some(t) = self.doc.tables.get(table) else { return Vec::new() };
        let lines = t.axis(axis);
        let body = lines.body();
        let place = match beside {
            None => body.end,
            Some((line, is_after)) => match lines.place_of(line) {
                Some(p) => p + is_after as usize,
                None => return Vec::new(),
            },
        };
        let most = if axis == AxisKind::Row { MAX_ROWS } else { MAX_COLUMNS };
        if count == 0 || lines.len() + count > most {
            return Vec::new();
        }
        let like = place.checked_sub(1).filter(|p| body.contains(p)).or(Some(place)).and_then(|p| lines.line_at(p));
        let size = like.map_or(if axis == AxisKind::Row { DEFAULT_HEIGHT } else { DEFAULT_WIDTH }, |l| l.size.value);
        // Totals are for what is before them, headers for what is after.
        let role = if place < body.start {
            Role::Header
        } else if place > body.end {
            Role::Footer
        } else {
            Role::Body
        };
        if axis == AxisKind::Row && !self.make_room(table, self.on_page(table, size as i64 * count as i64)) {
            return Vec::new();
        }
        let Some(lines) = self.doc.tables.get(table).map(|t| t.axis(axis)) else { return Vec::new() };
        let formulas = if axis == AxisKind::Row { self.row_formulas(table, place) } else { Vec::new() };
        let next = self.next_id();
        let ids: Vec<String> = (0..count).map(|n| next.entity(n)).collect();
        let mut changes = Vec::new();
        let (mut before, after): (Option<String>, _) = (None, lines.line_at(place));
        for id in &ids {
            let at = match &before {
                None => lines.key_at(place, id),
                Some(b) => key_between(Some(b), after.map(|l| l.key()), id),
            };
            before = Some(at.clone());
            let line = LineRecord { id: id.clone(), at, size, role, style: CellStyle::default() };
            changes.push(TableChange::AddLine { table: table.into(), axis, line });
        }
        self.perform_tables(changes);
        let mut cells = Vec::new();
        for row in &ids {
            for (from, column) in &formulas {
                if let Some(content) = self.doc.tables.content_for(table, (from, column), (row, column)) {
                    cells.push(TableChange::SetCell { table: table.into(), row: row.clone(), column: column.clone(), content });
                }
            }
        }
        self.perform_tables(cells);
        ids
    }

    /// The formulas a new row at a place takes, as cells to copy: those that are the same in
    /// the row before and in the one after, or in the two before at the end.
    fn row_formulas(&self, table: &str, place: usize) -> Vec<(String, String)> {
        let Some(t) = self.doc.tables.get(table) else { return Vec::new() };
        let body = t.rows.body();
        let id = |p: Option<usize>| p.filter(|p| body.contains(p)).and_then(|p| t.rows.line_at(p)).map(|l| l.id.clone());
        let Some(from) = id(place.checked_sub(1)) else { return Vec::new() };
        let other = id(Some(place)).or_else(|| id(place.checked_sub(2)));
        let columns = t.columns.visible().map(|c| c.id.clone());
        let is_shared = |column: &String| {
            let here = self.doc.tables.content(table, &from, column);
            matches!(here, CellContent::Formula(_))
                && match &other {
                    None => body.len() == 1,
                    Some(o) => self.doc.tables.content_for(table, (o, column), (&from, column)) == Some(here),
                }
        };
        columns.filter(is_shared).map(|c| (from.clone(), c)).collect()
    }

    /// Deletes rows or columns; one has to stay.
    pub fn delete_lines(&mut self, table: &str, axis: AxisKind, lines: &[&str]) -> bool {
        let Some(t) = self.doc.tables.get(table) else { return false };
        let there: HashSet<&&str> = lines.iter().filter(|l| t.axis(axis).place_of(l).is_some()).collect();
        if there.is_empty() || there.len() >= t.axis(axis).len() {
            return false;
        }
        let hide = |line: &&&str| TableChange::SetLineVisible { table: table.into(), axis, line: line.to_string(), visible: false };
        let mut changes: Vec<TableChange> = there.iter().map(hide).collect();
        changes.sort_by_key(|c| c.register().map(|(_, id)| id.into_owned()));
        self.perform_tables(changes)
    }

    /// Moves a row or a column to a place, among headers, footers or the others as it is now.
    pub fn move_line(&mut self, table: &str, axis: AxisKind, line: &str, to: usize) -> bool {
        let Some(t) = self.doc.tables.get(table) else { return false };
        let lines = t.axis(axis);
        let Some(from) = lines.place_of(line) else { return false };
        let body = lines.body();
        let (first, last) = match lines.role_at(from) {
            Role::Header => (0, body.start - 1),
            Role::Body => (body.start, body.end - 1),
            Role::Footer => (body.end, lines.len() - 1),
        };
        let to = to.clamp(first, last);
        if to == from {
            return false;
        }
        // The neighbours once it is not where it was.
        let (before, after) = if to > from { (Some(to), to + 1) } else { (to.checked_sub(1), to) };
        let key = |p: Option<usize>| p.and_then(|p| lines.line_at(p)).map(|l| l.key());
        let salt = self.next_id().entity(0);
        let at = key_between(key(before), key(Some(after)), &salt);
        let mut changes = self.doc.tables.keep_areas(table, axis, from, to);
        changes.push(TableChange::SetLinePosition { table: table.into(), axis, line: line.into(), at });
        self.perform_tables(changes)
    }

    /// Height of a row or width of a column, in 1/100 point.
    pub fn set_line_size(&mut self, table: &str, axis: AxisKind, line: &str, size: i32) -> bool {
        self.set_line_sizes(table, axis, &[(line, size)])
    }

    /// The same for more of them, in one undo step. Tables under this one make room; false if there is none.
    pub fn set_line_sizes(&mut self, table: &str, axis: AxisKind, sizes: &[(&str, i32)]) -> bool {
        let Some(t) = self.doc.tables.get(table) else { return false };
        let (mut changes, mut more) = (Vec::new(), 0);
        for (line, size) in sizes {
            let size = (*size).clamp(*LINE_SIZES.start(), *LINE_SIZES.end());
            let Some(old) = t.axis(axis).line(line).map(|l| l.size.value).filter(|old| *old != size) else { continue };
            more += (size - old) as i64;
            changes.push(TableChange::SetLineSize { table: table.into(), axis, line: line.to_string(), size });
        }
        self.as_one(|nb| (axis == AxisKind::Column || nb.make_room(table, nb.on_page(table, more))) && nb.perform_tables(changes))
    }

    /// How many rows or columns are headers, and how many totals.
    pub fn set_sections(&mut self, table: &str, axis: AxisKind, headers: usize, footers: usize) -> bool {
        let Some(t) = self.doc.tables.get(table) else { return false };
        let lines = t.axis(axis);
        if headers + footers >= lines.len() {
            return false;
        }
        let role = |i: usize| match i {
            i if i < headers => Role::Header,
            i if i >= lines.len() - footers => Role::Footer,
            _ => Role::Body,
        };
        let changed = lines.visible().enumerate().filter(|(i, l)| l.role.value != role(*i));
        let changes = changed.map(|(i, l)| TableChange::SetLineRole { table: table.into(), axis, line: l.id.clone(), role: role(i) }).collect();
        self.perform_tables(changes)
    }

    // MARK: - Cells

    /// Writes in a cell what a person typed or wrote by hand: a number, a date, a text, or
    /// a formula after `=`. What is not understood stays as it is, with an error.
    pub fn set_cell(&mut self, table: &str, cell: CellId, text: &str, locale: &Locale) -> bool {
        self.set_cells(table, &[(cell, text)], locale)
    }

    /// The same for more cells, as those read in a picture. One undo step.
    pub fn set_cells(&mut self, table: &str, cells: &[(CellId, &str)], locale: &Locale) -> bool {
        let fits = |t: &str| t.chars().count() <= MAX_TEXT;
        // Formulas after the others: whether one is a total depends on them.
        let (formulas, plain): (Vec<_>, Vec<_>) = cells.iter().filter(|(_, t)| fits(t)).partition(|(_, t)| t.trim_start().starts_with('='));
        let mut steps: Vec<Vec<&(CellId, &str)>> = formulas.into_iter().map(|c| vec![c]).collect();
        steps.insert(0, plain);
        self.as_one(|nb| {
            let mut is_change = false;
            for step in steps {
                let mut changes = Vec::new();
                for ((row, column), text) in step {
                    let Some((content, format, total)) = nb.doc.tables.read(table, row, column, text, locale) else { continue };
                    let is_new = nb.doc.tables.content(table, row, column) != content;
                    if let Some(axis) = total.filter(|_| is_new) {
                        let line = if axis == AxisKind::Row { row } else { column };
                        changes.push(TableChange::SetLineRole { table: table.into(), axis, line: line.to_string(), role: Role::Footer });
                    }
                    if let Some((format, decimals)) = format {
                        let own = nb.doc.tables.style(table, row, column).unwrap_or_default();
                        let style = CellStyle { format, decimals: own.decimals.or(decimals), ..own };
                        changes.push(TableChange::SetCellStyle { table: table.into(), row: row.to_string(), column: column.to_string(), style: Some(style) });
                    }
                    if is_new {
                        changes.push(TableChange::SetCell { table: table.into(), row: row.to_string(), column: column.to_string(), content });
                    }
                }
                is_change |= nb.perform_tables(changes);
            }
            is_change
        })
    }

    /// What is written in a cell, to edit it: its formula, not the result.
    pub fn cell_input(&self, table: &str, cell: CellId, locale: &Locale) -> Option<String> {
        self.doc.tables.input(table, cell.0, cell.1, locale)
    }

    /// How a cell would look with a text in it that is being written; with what is written
    /// there already, what it refers to and why it has an error.
    pub fn cell_look(&self, table: &str, cell: CellId, text: &str, locale: &Locale) -> Option<CellLook> {
        self.doc.tables.look(table, cell.0, cell.1, text, locale)
    }

    /// How a cell, or an area by two corners, is written in a formula of the table `from`.
    pub fn cell_reference(&self, from: &str, table: &str, corner: CellId, other: Option<CellId>) -> Option<String> {
        self.doc.tables.reference(from, table, corner, other)
    }

    /// Copies a cell with its look to others of its table: references move along, but for
    /// those with `$`.
    pub fn fill_cells(&mut self, table: &str, from: CellId, to: &[CellId]) -> bool {
        let tables = &self.doc.tables;
        let style = tables.own_style(table, from.0, from.1);
        let mut changes = Vec::new();
        for (row, column) in to.iter().filter(|c| **c != from) {
            let Some(content) = tables.content_for(table, from, (row, column)) else { continue };
            if tables.content(table, row, column) != content {
                changes.push(TableChange::SetCell { table: table.into(), row: row.to_string(), column: column.to_string(), content });
            }
            if tables.own_style(table, row, column) != style {
                changes.push(TableChange::SetCellStyle { table: table.into(), row: row.to_string(), column: column.to_string(), style });
            }
        }
        self.perform_tables(changes)
    }

    /// Some cells of a table for `paste_cells`: those where these rows and columns cross.
    pub fn copy_cells(&self, table: &str, rows: &[&str], columns: &[&str]) -> Option<String> {
        serde_json::to_string(&self.doc.tables.copied_cells(table, rows, columns)?).ok()
    }

    /// Puts copied cells in a table, the first of them in `at`, with more rows and columns if
    /// they are needed (without room on the page for them nothing is pasted). References move along as in `fill_cells`; `is_cut`: they stay, and what
    /// reads the cells that were cut reads the new ones. One undo step.
    pub fn paste_cells(&mut self, table: &str, at: CellId, json: &str, is_cut: bool) -> bool {
        let Ok(copied) = serde_json::from_str::<CopiedCells>(json) else { return false };
        let place = |nb: &Notebook| {
            let t = nb.doc.tables.get(table)?;
            Some((t.rows.place_of(at.0)?, t.columns.place_of(at.1)?, t.rows.len(), t.columns.len()))
        };
        let Some((row, column, height, width)) = place(self) else { return false };
        let (rows, columns) = (row + copied.rows.len(), column + copied.columns.len());
        if rows > MAX_ROWS || columns > MAX_COLUMNS || copied.cells.iter().any(|c| c.row >= copied.rows.len() || c.column >= copied.columns.len()) {
            return false;
        }
        self.as_one(|nb| {
            for (axis, more) in [(AxisKind::Row, rows.saturating_sub(height)), (AxisKind::Column, columns.saturating_sub(width))] {
                let last = nb.doc.tables.get(table).and_then(|t| t.axis(axis).visible().last().map(|l| l.id.clone()));
                if nb.insert_lines(table, axis, last.as_deref().map(|l| (l, true)), more).len() < more {
                    return false;
                }
            }
            let tables = &nb.doc.tables;
            let Some(t) = tables.get(table) else { return false };
            let mut changes = Vec::new();
            for c in &copied.cells {
                let to = (row + c.row, column + c.column);
                let (Some(r), Some(l)) = (t.rows.line_at(to.0), t.columns.line_at(to.1)) else { continue };
                let (r, l) = (r.id.clone(), l.id.clone());
                let content = tables.pasted_content(&copied, c, table, to, is_cut);
                if tables.style(table, &r, &l) != Some(c.style) {
                    changes.push(TableChange::SetCellStyle { table: table.into(), row: r.clone(), column: l.clone(), style: Some(c.style) });
                }
                if tables.content(table, &r, &l) != content {
                    changes.push(TableChange::SetCell { table: table.into(), row: r, column: l, content });
                }
            }
            let is_change = nb.perform_tables(changes);
            is_cut && nb.perform_tables(nb.doc.tables.relinked_cells(&copied, table, (row, column))) || is_change
        })
    }

    /// How cells look; None: as their column.
    pub fn set_cell_style(&mut self, table: &str, cells: &[CellId], style: Option<CellStyle>) -> bool {
        let tables = &self.doc.tables;
        let is_new = |c: &&CellId| tables.style(table, c.0, c.1).is_some() && tables.own_style(table, c.0, c.1) != style;
        let set = |(row, column): &CellId| TableChange::SetCellStyle { table: table.into(), row: row.to_string(), column: column.to_string(), style };
        let changes = cells.iter().filter(is_new).map(set).collect();
        self.perform_tables(changes)
    }

    /// How all the cells of a column look, also those added later.
    pub fn set_column_style(&mut self, table: &str, column: &str, style: CellStyle) -> bool {
        let Some(t) = self.doc.tables.get(table) else { return false };
        let Some(line) = t.columns.line(column) else { return false };
        let mut changes = Vec::new();
        if line.style.value != style {
            changes.push(TableChange::SetLineStyle { table: table.into(), axis: AxisKind::Column, line: column.into(), style });
        }
        let own = t.rows.visible().filter(|r| self.doc.tables.own_style(table, &r.id, column).is_some());
        changes.extend(own.map(|r| TableChange::SetCellStyle { table: table.into(), row: r.id.clone(), column: column.into(), style: None }));
        self.perform_tables(changes)
    }

    // MARK: - Selection and copies

    /// Ids of the selected tables: the app draws them with the live transform.
    pub fn selection_table_ids(&self) -> &[String] {
        self.selection.as_ref().map_or(&[], |s| &s.tables)
    }

    /// Selected tables with the space they take, as shown.
    pub(super) fn selected_tables(&self) -> Vec<(String, TextFrame)> {
        let Some(sel) = &self.selection else { return Vec::new() };
        self.shown_tables(&sel.page).filter(|(id, _)| sel.tables.contains(id)).collect()
    }

    pub(super) fn transformed_tables(&self, by: Affine) -> Vec<Change> {
        let placement = self.selection.as_ref().map(|s| self.placement(&s.page)).unwrap_or_default();
        let set = |(table, frame): (String, TextFrame)| {
            let scale = self.doc.tables.get(&table).map_or(1000, |t| t.frame.value.scale);
            let scale = ((scale as f32 * by.scale()).round() as i32).clamp(*SCALES.start(), *SCALES.end());
            let frame = at_corner(placement.store_text(frame.transformed(by)), scale);
            Change::Table(TableChange::SetTableFrame { table, frame })
        };
        self.selected_tables().into_iter().map(set).collect()
    }

    /// The selected tables to paste, moved as shown.
    pub(super) fn copied_tables(&self, x: f32, y: f32) -> Vec<TableRecord> {
        let Some(sel) = &self.selection else { return Vec::new() };
        let placement = self.placement(&sel.page);
        let shown = |mut t: TableRecord| {
            t.frame = at_corner(placement.show_text(corner(t.frame)), t.frame.scale);
            moved(t, (x, y), Placement::default())
        };
        self.doc.tables.records(&sel.tables).into_iter().map(shown).collect()
    }

    /// Adds copies of tables to a page: references among them are to the copies, others stay
    /// as they are. Ids are numbered from `n`. Returns them too.
    pub(super) fn new_tables(&self, tables: Vec<TableRecord>, page: &str, next: &OpId, n: usize) -> (Vec<Change>, Vec<String>) {
        let ids: HashMap<String, String> = tables.iter().enumerate().map(|(i, t)| (t.id.clone(), next.entity(n + i))).collect();
        let mut taken = self.taken_names();
        let mut added = Vec::new();
        let mut changes = Vec::new();
        for mut t in tables {
            for cell in &mut t.cells {
                let CellContent::Formula(text) = &mut cell.content else { continue };
                let Ok(formula) = Formula::from_file(text) else { continue };
                *text = formula
                    .with_refs(|r| {
                        let mut r = r.clone();
                        r.table = r.table.map(|t| ids.get(&t).cloned().unwrap_or(t));
                        Some(r)
                    })
                    .to_file();
            }
            t.id = ids[&t.id].clone();
            t.page = page.into();
            t.name = new_name(&t.name, &mut taken);
            added.push(t.id.clone());
            changes.push(Change::Table(TableChange::AddTable { table: t }));
        }
        // Those that were cut keep what reads them.
        changes.extend(self.doc.tables.relinked(&ids).into_iter().map(Change::Table));
        (changes, added)
    }
}
