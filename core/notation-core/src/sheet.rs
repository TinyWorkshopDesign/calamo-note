//! The tables of a notebook put together from their changes, and the values of their
//! formulas. Only what depends on a change is calculated again. See docs/tables.md.

mod calculation;
pub mod look;

use crate::document::Register;
use crate::formula::{column_name, table_prefix, Coordinate, Formula, Names, Reference, Span, Written, WrittenArea};
use crate::number::{self, Locale};
use crate::ops::OpId;
use crate::table::*;
use crate::text::{TextAlign, TextFrame};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use calculation::Calculation;
use std::ops::Range;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Value {
    #[default]
    Empty,
    Number(f64),
    Text(String),
    Bool(bool),
    Error(ErrorKind),
}

/// A cell in memory: numbers of its table, column and row, in the order they were made.
pub type Key = (u32, u32, u32);

#[derive(Clone, Debug)]
pub struct Line {
    pub id: String,
    created: (OpId, usize),
    at: Register<String>,
    pub size: Register<i32>,
    pub role: Register<Role>,
    pub style: Register<CellStyle>,
    pub visible: Register<bool>,
}

/// The rows of a table, or its columns.
#[derive(Clone, Debug, Default)]
pub struct Axis {
    lines: Vec<Line>,
    index: HashMap<String, u32>,
    /// Place of each line among all, also deleted ones.
    rank: Vec<u32>,
    /// The visible lines in order, and the place of each line there.
    order: Vec<u32>,
    place: Vec<Option<u32>>,
    /// Places that are neither headers nor footers.
    body: Range<usize>,
}

/// Lines a reference is about, by number.
#[derive(Clone, Copy, Debug)]
enum Lines {
    Body,
    One(u32),
    Two(u32, u32),
}

#[derive(Clone, Copy, Debug)]
struct Bound {
    table: u32,
    columns: Lines,
    rows: Lines,
}

/// The cells of a reference now, by place.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Area {
    table: u32,
    columns: Range<usize>,
    rows: Range<usize>,
}

const UNMARKED: u32 = u32::MAX;

#[derive(Clone, Debug)]
struct Cell {
    content: Register<CellContent>,
    style: Register<Option<CellStyle>>,
    formula: Option<Formula>,
    /// Where its references are; None if they are not known.
    bound: Vec<Option<Bound>>,
    value: Value,
    /// Of the value of a formula, from what it is calculated with.
    format: Format,
    /// Its number among those being calculated.
    mark: u32,
}

#[derive(Clone, Debug)]
pub struct Table {
    pub id: String,
    pub page: String,
    is_page_visible: bool,
    pub frame: Register<TableFrame>,
    pub name: Register<String>,
    pub size: Register<i32>,
    pub visible: Register<bool>,
    pub rows: Axis,
    pub columns: Axis,
    /// By column, then by row.
    cells: Vec<Vec<Option<Box<Cell>>>>,
}

/// The formulas that read the cells of a table.
#[derive(Clone, Debug, Default)]
struct Readers {
    cells: HashMap<(u32, u32), Vec<Key>>,
    areas: Vec<(Key, Bound, Option<Area>)>,
}

#[derive(Clone, Debug, Default)]
pub struct Tables {
    /// In the order they were created, also deleted ones.
    list: Vec<Table>,
    index: HashMap<String, u32>,
    readers: Vec<Readers>,
    /// To look at in `settle`: tables whose lines are not the same…
    moved: BTreeSet<u32>,
    /// …and cells with another content, or only another look.
    written: Vec<Key>,
    restyled: Vec<Key>,
    changed: BTreeSet<u32>,
}

impl Line {
    pub(crate) fn key(&self) -> &str {
        &self.at.value
    }
}

impl Axis {
    fn add(&mut self, record: &LineRecord, id: &OpId) {
        if self.index.contains_key(&record.id) {
            return;
        }
        let n = self.lines.len();
        self.index.insert(record.id.clone(), n as u32);
        self.lines.push(Line {
            id: record.id.clone(),
            created: (id.clone(), n),
            at: Register::new(record.at.clone(), id.clone()),
            size: Register::new(record.size, id.clone()),
            role: Register::new(record.role, id.clone()),
            style: Register::new(record.style, id.clone()),
            visible: Register::new(true, id.clone()),
        });
    }

    fn arrange(&mut self) {
        let mut all: Vec<u32> = (0..self.lines.len() as u32).collect();
        let key = |i: &u32| {
            let l = &self.lines[*i as usize];
            (l.at.value.as_bytes(), &l.created)
        };
        all.sort_by(|a, b| key(a).cmp(&key(b)));
        self.rank = vec![0; all.len()];
        for (rank, l) in all.iter().enumerate() {
            self.rank[*l as usize] = rank as u32;
        }
        self.order = all.into_iter().filter(|l| self.lines[*l as usize].visible.value).collect();
        self.place = vec![None; self.lines.len()];
        for (place, l) in self.order.iter().enumerate() {
            self.place[*l as usize] = Some(place as u32);
        }
        // Headers are at the start; whatever follows the first footer is one.
        let role = |l: &u32| self.lines[*l as usize].role.value;
        let start = self.order.iter().take_while(|l| role(l) == Role::Header).count();
        let end = self.order[start..].iter().position(|l| role(l) == Role::Footer).map_or(self.order.len(), |i| start + i);
        self.body = start..end;
    }

    /// The visible lines, in order.
    pub fn visible(&self) -> impl ExactSizeIterator<Item = &Line> + DoubleEndedIterator {
        self.order.iter().map(|l| &self.lines[*l as usize])
    }

    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// Places of the lines that are neither headers nor footers.
    pub fn body(&self) -> Range<usize> {
        self.body.clone()
    }

    pub fn role_at(&self, place: usize) -> Role {
        if place < self.body.start {
            Role::Header
        } else if place < self.body.end {
            Role::Body
        } else {
            Role::Footer
        }
    }

    pub fn place_of(&self, id: &str) -> Option<usize> {
        self.place[*self.index.get(id)? as usize].map(|p| p as usize)
    }

    pub(crate) fn line_at(&self, place: usize) -> Option<&Line> {
        self.order.get(place).map(|l| &self.lines[*l as usize])
    }

    pub(crate) fn line(&self, id: &str) -> Option<&Line> {
        self.index.get(id).map(|l| &self.lines[*l as usize])
    }

    /// A sort key for a new line at a place.
    pub(crate) fn key_at(&self, place: usize, salt: &str) -> String {
        let at = |p: Option<usize>| p.and_then(|p| self.line_at(p)).map(|l| &*l.at.value);
        // Next to the line before, not to a deleted one that could come back in between.
        key_between(at(place.checked_sub(1)), at(Some(place)), salt)
    }

    fn places(&self, lines: Lines) -> Option<Range<usize>> {
        match lines {
            Lines::Body => Some(self.body.clone()),
            Lines::One(l) => self.place[l as usize].map(|p| p as usize..p as usize + 1),
            Lines::Two(a, b) => {
                let (a, b) = (self.rank[a as usize], self.rank[b as usize]);
                let before = |rank: u32| self.order.partition_point(|l| self.rank[*l as usize] < rank);
                let places = before(a.min(b))..before(a.max(b) + 1);
                (!places.is_empty()).then_some(places)
            }
        }
    }

    fn bind(&self, span: &Span) -> Option<Lines> {
        let one = |c: &Coordinate| self.index.get(&c.line).copied();
        Some(match span {
            Span::Body => Lines::Body,
            Span::One(a) => Lines::One(one(a)?),
            Span::Two(a, b) => Lines::Two(one(a)?, one(b)?),
        })
    }

    /// Length of all the lines.
    fn length(&self) -> i64 {
        self.visible().map(|l| l.size.value as i64).sum()
    }
}

impl Table {
    /// Whether it is there, with its page.
    pub fn is_shown(&self) -> bool {
        self.visible.value && self.is_page_visible
    }

    pub fn axis(&self, axis: AxisKind) -> &Axis {
        match axis {
            AxisKind::Row => &self.rows,
            AxisKind::Column => &self.columns,
        }
    }

    /// The space it takes, before turning its page.
    pub fn outline(&self) -> TextFrame {
        let TableFrame { x, y, angle, scale } = self.frame.value;
        let side = |a: &Axis| (a.length() * scale as i64 / 1000).clamp(0, i32::MAX as i64) as i32;
        TextFrame { x, y, width: side(&self.columns), height: side(&self.rows), angle }
    }

    fn cell(&self, column: u32, row: u32) -> Option<&Cell> {
        self.cells.get(column as usize)?.get(row as usize)?.as_deref()
    }

    fn cell_at(&self, column: usize, row: usize) -> Option<&Cell> {
        self.cell(*self.columns.order.get(column)?, *self.rows.order.get(row)?)
    }

    fn cell_mut(&mut self, column: u32, row: u32) -> &mut Cell {
        let (c, r) = (column as usize, row as usize);
        if self.cells.len() <= c {
            self.cells.resize_with(c + 1, Vec::new);
        }
        if self.cells[c].len() <= r {
            self.cells[c].resize_with(r + 1, || None);
        }
        self.cells[c][r].get_or_insert_with(|| {
            Box::new(Cell {
                content: Register::new(CellContent::Empty, OpId::zero()),
                style: Register::new(None, OpId::zero()),
                formula: None,
                bound: Vec::new(),
                value: Value::Empty,
                format: Format::Auto,
                mark: UNMARKED,
            })
        })
    }

    fn style_of(&self, column: u32, row: u32) -> CellStyle {
        let own = self.cell(column, row).and_then(|c| c.style.value);
        own.unwrap_or_else(|| self.columns.lines[column as usize].style.value)
    }

    /// How the value of a cell looks, also when that comes from what it is made of.
    fn format_of(&self, column: u32, row: u32) -> Format {
        match self.style_of(column, row).format {
            Format::Auto => self.cell(column, row).map_or(Format::Auto, |c| c.format),
            f => f,
        }
    }

    fn formulas(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        let rows = |(c, rows): (usize, &'_ Vec<Option<Box<Cell>>>)| {
            let is_formula = |cell: &Option<Box<Cell>>| cell.as_ref().is_some_and(|c| c.formula.is_some());
            rows.iter().enumerate().filter(move |(_, cell)| is_formula(cell)).map(move |(r, _)| (c as u32, r as u32)).collect::<Vec<_>>()
        };
        self.cells.iter().enumerate().flat_map(rows)
    }
}

/// Cells on the clipboard, by their places among those copied.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct CopiedCells {
    pub table: String,
    pub rows: Vec<String>,
    pub columns: Vec<String>,
    pub cells: Vec<CopiedCell>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct CopiedCell {
    pub row: usize,
    pub column: usize,
    pub content: CellContent,
    pub style: CellStyle,
}

impl CopiedCells {
    /// A reference to nothing but these cells, once they are at `by` in a table. `is_own`: of one of them.
    fn new_reference(&self, r: &Reference, is_own: bool, table: &str, to: &Table, by: (isize, isize)) -> Option<Reference> {
        if is_own && r.table.as_ref().is_some_and(|t| *t != self.table) {
            return None;
        }
        let one = |ids: &[String], axis: &Axis, c: &Coordinate, by: isize| {
            let place = ids.iter().position(|id| *id == c.line)?.checked_add_signed(by)?;
            Some(Coordinate { line: axis.line_at(place)?.id.clone(), fixed: c.fixed })
        };
        if r.columns == Span::Body || r.rows == Span::Body {
            return None;
        }
        Some(Reference {
            table: (!is_own).then(|| table.to_owned()),
            columns: map_span(&to.columns, &r.columns, |a, c| one(&self.columns, a, c, by.1))?,
            rows: map_span(&to.rows, &r.rows, |a, c| one(&self.rows, a, c, by.0))?,
        })
    }
}

fn map_span(axis: &Axis, s: &Span, one: impl Fn(&Axis, &Coordinate) -> Option<Coordinate>) -> Option<Span> {
    Some(match s {
        Span::Body => Span::Body,
        Span::One(a) => Span::One(one(axis, a)?),
        Span::Two(a, b) => Span::Two(one(axis, a)?, one(axis, b)?),
    })
}

/// The value of what is not a formula, how it looks, and the formula.
fn understood(content: &CellContent) -> (Value, Format, Option<Formula>) {
    let number = |v: Option<f64>| v.map_or(Value::Error(ErrorKind::Syntax), Value::Number);
    match content {
        CellContent::Empty => (Value::Empty, Format::Auto, None),
        CellContent::Text(t) => (Value::Text(t.clone()), Format::Auto, None),
        CellContent::Number(n) => (number(number::value_of(n)), if n.ends_with('%') { Format::Percent } else { Format::Auto }, None),
        CellContent::Date(d) => (number(number::day_of(d)), Format::Date, None),
        CellContent::Draft(d) => (Value::Error(d.error), Format::Auto, None),
        CellContent::Formula(f) => match Formula::from_file(f) {
            Ok(f) => (Value::Empty, Format::Auto, Some(f)),
            Err(e) => (Value::Error(e), Format::Auto, None),
        },
    }
}

impl Tables {
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// A table that is there.
    pub fn get(&self, id: &str) -> Option<&Table> {
        self.known(id).filter(|t| t.is_shown())
    }

    /// Also if it was deleted.
    fn known(&self, id: &str) -> Option<&Table> {
        self.index.get(id).map(|t| &self.list[*t as usize])
    }

    /// Those that are there, in the order they were created.
    pub fn shown(&self) -> impl Iterator<Item = &Table> {
        self.list.iter().filter(|t| t.is_shown())
    }

    /// Their names, all different: two devices can have chosen the same one.
    pub fn names(&self) -> Vec<(&Table, String)> {
        let mut seen = HashSet::new();
        let mut out: Vec<(&Table, String)> = Vec::new();
        let used: HashSet<String> = self.shown().map(|t| t.name.value.to_lowercase()).collect();
        for t in self.shown() {
            let mut name = t.name.value.clone();
            let mut n = 2;
            while (n > 2 && used.contains(&name.to_lowercase())) || !seen.insert(name.to_lowercase()) {
                name = format!("{} ({n})", t.name.value);
                n += 1;
            }
            out.push((t, name));
        }
        out
    }

    pub fn name_of(&self, id: &str) -> Option<String> {
        self.names().into_iter().find(|(t, _)| t.id == id).map(|(_, n)| n)
    }

    // MARK: - Changes

    /// Applies a change; `settle` has to follow, after one or more.
    pub(crate) fn apply(&mut self, change: &TableChange, id: &OpId, is_page_visible: impl Fn(&str) -> bool) {
        match change {
            TableChange::AddTable { table } => self.add(table, id, is_page_visible(&table.page)),
            TableChange::SetTableFrame { table, frame } => self.set(table, |t| t.frame.set(*frame, id)),
            TableChange::SetTableName { table, name } => {
                self.set(table, |t| t.name.set(name.clone(), id));
                // It can be in the formulas of any.
                self.changed.extend(0..self.list.len() as u32);
            }
            TableChange::SetTableSize { table, size } => self.set(table, |t| t.size.set(*size, id)),
            TableChange::SetTableVisible { table, visible } => {
                self.set(table, |t| t.visible.set(*visible, id));
                self.moved.extend(self.index.get(table));
            }
            TableChange::AddLine { table, axis, line } => {
                let Some(&t) = self.index.get(table) else { return };
                self.list[t as usize].axis_mut(*axis).add(line, id);
                self.moved.insert(t);
            }
            TableChange::SetLinePosition { table, axis, line, at } => self.set_line(table, *axis, line, true, |l| l.at.set(at.clone(), id)),
            TableChange::SetLineSize { table, axis, line, size } => self.set_line(table, *axis, line, false, |l| l.size.set(*size, id)),
            TableChange::SetLineRole { table, axis, line, role } => self.set_line(table, *axis, line, true, |l| l.role.set(*role, id)),
            TableChange::SetLineStyle { table, axis, line, style } => self.set_line(table, *axis, line, true, |l| l.style.set(*style, id)),
            TableChange::SetLineVisible { table, axis, line, visible } => self.set_line(table, *axis, line, true, |l| l.visible.set(*visible, id)),
            TableChange::SetCell { table, row, column, content } => self.write(table, row, column, content, id),
            TableChange::SetCellStyle { table, row, column, style } => {
                let Some(key) = self.key(table, row, column) else { return };
                if self.list[key.0 as usize].cell_mut(key.1, key.2).style.set(*style, id) {
                    self.restyled.push(key);
                }
            }
            TableChange::Unknown(_) => {}
        }
    }

    fn add(&mut self, r: &TableRecord, id: &OpId, is_page_visible: bool) {
        if self.index.contains_key(&r.id) {
            return;
        }
        let mut table = Table {
            id: r.id.clone(),
            page: r.page.clone(),
            is_page_visible,
            frame: Register::new(r.frame, id.clone()),
            name: Register::new(r.name.clone(), id.clone()),
            size: Register::new(r.size, id.clone()),
            visible: Register::new(true, id.clone()),
            rows: Axis::default(),
            columns: Axis::default(),
            cells: Vec::new(),
        };
        r.rows.iter().for_each(|l| table.rows.add(l, id));
        r.columns.iter().for_each(|l| table.columns.add(l, id));
        let t = self.list.len() as u32;
        self.index.insert(r.id.clone(), t);
        self.list.push(table);
        self.readers.push(Readers::default());
        self.moved.insert(t);
        for c in &r.cells {
            self.write(&r.id, &c.row, &c.column, &c.content, id);
            if let (Some(style), Some(key)) = (c.style, self.key(&r.id, &c.row, &c.column)) {
                self.list[t as usize].cell_mut(key.1, key.2).style.set(Some(style), id);
            }
        }
    }

    fn key(&self, table: &str, row: &str, column: &str) -> Option<Key> {
        let &t = self.index.get(table)?;
        let table = &self.list[t as usize];
        Some((t, *table.columns.index.get(column)?, *table.rows.index.get(row)?))
    }

    fn write(&mut self, table: &str, row: &str, column: &str, content: &CellContent, id: &OpId) {
        let Some(key) = self.key(table, row, column) else { return };
        let cell = self.list[key.0 as usize].cell_mut(key.1, key.2);
        if !cell.content.set(content.clone(), id) {
            return;
        }
        (cell.value, cell.format, cell.formula) = understood(content);
        let bound = std::mem::take(&mut cell.bound);
        self.forget(key, &bound);
        self.written.push(key);
    }

    fn set(&mut self, table: &str, set: impl FnOnce(&mut Table) -> bool) {
        let Some(&t) = self.index.get(table) else { return };
        if set(&mut self.list[t as usize]) {
            self.changed.insert(t);
        }
    }

    fn set_line(&mut self, table: &str, axis: AxisKind, line: &str, moves: bool, set: impl FnOnce(&mut Line) -> bool) {
        let Some(&t) = self.index.get(table) else { return };
        let axis = self.list[t as usize].axis_mut(axis);
        let Some(&l) = axis.index.get(line) else { return };
        if set(&mut axis.lines[l as usize]) {
            if moves { &mut self.moved } else { &mut self.changed }.insert(t);
        }
    }

    pub(crate) fn set_page_visible(&mut self, page: &str, visible: bool) {
        for (t, table) in self.list.iter_mut().enumerate().filter(|(_, t)| t.page == page && t.is_page_visible != visible) {
            table.is_page_visible = visible;
            self.moved.insert(t as u32);
        }
    }

    // MARK: - Calculating

    fn cell(&self, k: Key) -> Option<&Cell> {
        self.list[k.0 as usize].cell(k.1, k.2)
    }

    fn cell_mut(&mut self, k: Key) -> &mut Cell {
        self.list[k.0 as usize].cell_mut(k.1, k.2)
    }

    fn forget(&mut self, key: Key, bound: &[Option<Bound>]) {
        for b in bound.iter().flatten() {
            let readers = &mut self.readers[b.table as usize];
            match (b.columns, b.rows) {
                (Lines::One(c), Lines::One(r)) => {
                    if let Some(keys) = readers.cells.get_mut(&(c, r)) {
                        keys.retain(|k| *k != key);
                    }
                }
                _ => readers.areas.retain(|(k, ..)| *k != key),
            }
        }
    }

    /// Finds what a formula refers to.
    fn bind(&mut self, key: Key) {
        let Some(refs) = self.cell(key).and_then(|c| c.formula.as_ref()).map(|f| f.refs.clone()) else { return };
        let old = std::mem::take(&mut self.cell_mut(key).bound);
        self.forget(key, &old);
        let bound: Vec<Option<Bound>> = refs.iter().map(|r| self.find(key.0, r)).collect();
        for b in bound.iter().flatten() {
            let area = self.area(b);
            let readers = &mut self.readers[b.table as usize];
            match (b.columns, b.rows) {
                (Lines::One(c), Lines::One(r)) => readers.cells.entry((c, r)).or_default().push(key),
                _ => readers.areas.push((key, *b, area)),
            }
        }
        self.cell_mut(key).bound = bound;
    }

    fn find(&self, from: u32, r: &Reference) -> Option<Bound> {
        let table = r.table.as_ref().map_or(Some(from), |id| self.index.get(id).copied())?;
        let t = &self.list[table as usize];
        Some(Bound { table, columns: t.columns.bind(&r.columns)?, rows: t.rows.bind(&r.rows)? })
    }

    /// Where a reference is now; None if that was deleted.
    fn area(&self, b: &Bound) -> Option<Area> {
        let t = self.list.get(b.table as usize).filter(|t| t.is_shown())?;
        Some(Area { table: b.table, columns: t.columns.places(b.columns)?, rows: t.rows.places(b.rows)? })
    }

    fn cells_in<'a>(&'a self, area: &'a Area) -> impl Iterator<Item = Option<&'a Cell>> + 'a {
        let t = &self.list[area.table as usize];
        area.rows.clone().flat_map(move |r| area.columns.clone().map(move |c| t.cell_at(c, r)))
    }

    /// Calculates what depends on the changes since the last time. Returns the pages with
    /// a table that looks different.
    pub(crate) fn settle(&mut self) -> BTreeSet<String> {
        let moved = std::mem::take(&mut self.moved);
        for t in &moved {
            let table = &mut self.list[*t as usize];
            table.rows.arrange();
            table.columns.arrange();
        }
        for t in &moved {
            let mut areas = std::mem::take(&mut self.readers[*t as usize].areas);
            areas.iter_mut().for_each(|(_, bound, area)| *area = self.area(bound));
            self.readers[*t as usize].areas = areas;
        }
        let written: HashSet<Key> = std::mem::take(&mut self.written).into_iter().collect();
        let restyled = std::mem::take(&mut self.restyled);
        // In the same order every time, for the lists of readers to be the same.
        let to_bind: BTreeSet<Key> = written.iter().copied().collect();
        to_bind.iter().for_each(|k| self.bind(*k));

        // The formulas to calculate, each marked with its place in the list.
        let mut list: Vec<Key> = Vec::new();
        let is_all = moved.len() == self.list.len();
        for t in &moved {
            let own = self.list[*t as usize].formulas().map(|(c, r)| (*t, c, r)).collect::<Vec<_>>();
            let readers = &self.readers[*t as usize];
            let others: Vec<Key> = readers.cells.values().flatten().copied().chain(readers.areas.iter().map(|a| a.0)).collect();
            own.into_iter().chain(others).for_each(|k| self.mark(k, &mut list));
        }
        to_bind.iter().for_each(|k| self.mark(*k, &mut list));
        if !is_all {
            // Of every table, the areas of formulas that are not in the list yet.
            let mut left: HashMap<u32, Vec<usize>> = HashMap::new();
            for k in written.iter().chain(&restyled) {
                self.mark_readers(*k, &mut left, &mut list);
            }
            let mut i = 0;
            while i < list.len() {
                self.mark_readers(list[i], &mut left, &mut list);
                i += 1;
            }
        }

        self.changed.extend(moved.iter().chain(written.iter().chain(&restyled).map(|k| &k.0)));
        for group in groups(&self.needs(&list)) {
            let is_cycle = group.len() > 1 || group.first().is_some_and(|i| self.reads_itself(list[*i as usize], *i));
            for i in group {
                let key = list[i as usize];
                let (value, format) = if is_cycle { (Value::Error(ErrorKind::Cycle), Format::Auto) } else { self.calculate(key) };
                let cell = self.cell_mut(key);
                if cell.value != value || cell.format != format {
                    (cell.value, cell.format) = (value, format);
                    self.changed.insert(key.0);
                }
            }
        }
        for key in list {
            self.cell_mut(key).mark = UNMARKED;
        }
        std::mem::take(&mut self.changed).into_iter().map(|t| self.list[t as usize].page.clone()).collect()
    }

    fn mark(&mut self, key: Key, list: &mut Vec<Key>) {
        let cell = self.cell_mut(key);
        if cell.formula.is_some() && cell.mark == UNMARKED {
            cell.mark = list.len() as u32;
            list.push(key);
        }
    }

    /// Adds to the list the formulas that read a cell.
    fn mark_readers(&mut self, key: Key, left: &mut HashMap<u32, Vec<usize>>, list: &mut Vec<Key>) {
        let table = &self.list[key.0 as usize];
        let place = table.columns.place[key.1 as usize].zip(table.rows.place[key.2 as usize]);
        let readers = &self.readers[key.0 as usize];
        let mut found = readers.cells.get(&(key.1, key.2)).cloned().unwrap_or_default();
        if let Some((c, r)) = place {
            let left = left.entry(key.0).or_insert_with(|| (0..readers.areas.len()).collect());
            left.retain(|i| {
                let (reader, _, area) = &readers.areas[*i];
                if self.cell(*reader).is_none_or(|c| c.mark != UNMARKED) {
                    return false;
                }
                let reads = area.as_ref().is_some_and(|a| a.columns.contains(&(c as usize)) && a.rows.contains(&(r as usize)));
                if reads {
                    found.push(*reader);
                }
                !reads
            });
        }
        found.into_iter().for_each(|k| self.mark(k, list));
    }

    /// For each formula in the list, those in it that have to be calculated before.
    fn needs(&self, list: &[Key]) -> Vec<Vec<u32>> {
        let of = |k: &Key| {
            let areas = self.cell(*k).into_iter().flat_map(|c| &c.bound).flatten().filter_map(|b| self.area(b));
            let mut out = Vec::new();
            for a in areas {
                out.extend(self.cells_in(&a).flatten().map(|c| c.mark).filter(|m| *m != UNMARKED));
            }
            out
        };
        list.iter().map(of).collect()
    }

    fn reads_itself(&self, key: Key, mark: u32) -> bool {
        let mut areas = self.cell(key).into_iter().flat_map(|c| &c.bound).flatten().filter_map(|b| self.area(b));
        areas.any(|a| self.cells_in(&a).flatten().any(|c| c.mark == mark))
    }

    fn calculate(&self, key: Key) -> (Value, Format) {
        self.cell(key).map_or((Value::Empty, Format::Auto), |c| self.result(c))
    }

    /// Of a formula, also one that is not in a table.
    fn result(&self, cell: &Cell) -> (Value, Format) {
        let Some(formula) = &cell.formula else { return (Value::Empty, Format::Auto) };
        let c = Calculation { tables: self, cell };
        match c.value(&formula.expr) {
            // What is empty is shown as zero, as anywhere it is calculated with.
            Ok(Value::Empty) => (Value::Number(0.0), c.format(&formula.expr)),
            Ok(v) => (v, c.format(&formula.expr)),
            Err(e) => (Value::Error(e), Format::Auto),
        }
    }

    // MARK: - Looking

    /// The value of a cell; None if it is not there.
    pub fn value(&self, table: &str, row: &str, column: &str) -> Option<&Value> {
        let key = self.shown_key(table, row, column)?;
        Some(self.cell(key).map_or(&Value::Empty, |c| &c.value))
    }

    fn shown_key(&self, table: &str, row: &str, column: &str) -> Option<Key> {
        let key = self.key(table, row, column)?;
        let t = &self.list[key.0 as usize];
        (t.is_shown() && t.columns.place[key.1 as usize].is_some() && t.rows.place[key.2 as usize].is_some()).then_some(key)
    }

    pub(crate) fn content(&self, table: &str, row: &str, column: &str) -> CellContent {
        self.key(table, row, column).and_then(|k| self.cell(k)).map_or(CellContent::Empty, |c| c.content.value.clone())
    }

    /// The style a cell has of its own.
    pub(crate) fn own_style(&self, table: &str, row: &str, column: &str) -> Option<CellStyle> {
        self.key(table, row, column).and_then(|k| self.cell(k)).and_then(|c| c.style.value)
    }

    pub(crate) fn style(&self, table: &str, row: &str, column: &str) -> Option<CellStyle> {
        self.key(table, row, column).map(|k| self.list[k.0 as usize].style_of(k.1, k.2))
    }

    /// How many formulas in other tables read some tables.
    pub fn readers_of<S: AsRef<str>>(&self, tables: &[S]) -> usize {
        let ours: HashSet<u32> = tables.iter().filter_map(|t| self.index.get(t.as_ref()).copied()).collect();
        let is_shown = |k: &&Key| {
            let t = &self.list[k.0 as usize];
            t.is_shown() && t.columns.place[k.1 as usize].is_some() && t.rows.place[k.2 as usize].is_some()
        };
        ours.iter()
            .map(|t| &self.readers[*t as usize])
            .flat_map(|r| r.cells.values().flatten().chain(r.areas.iter().map(|a| &a.0)))
            .filter(|k| !ours.contains(&k.0))
            .filter(is_shown)
            .collect::<HashSet<_>>()
            .len()
    }

    /// What a cell shows.
    fn shown_text(&self, key: Key, locale: &Locale) -> String {
        let table = &self.list[key.0 as usize];
        let Some(cell) = table.cell(key.1, key.2) else { return String::new() };
        self.show(cell, table.style_of(key.1, key.2), table.format_of(key.1, key.2), locale)
    }

    /// The value of a cell in a style. `format`: the one in use, that can come from what it
    /// is calculated with.
    fn show(&self, cell: &Cell, style: CellStyle, format: Format, locale: &Locale) -> String {
        let x = match &cell.value {
            Value::Empty => return String::new(),
            Value::Text(t) => return t.clone(),
            Value::Error(e) => return e.label(locale).into(),
            Value::Bool(b) => return bool_name(*b, locale).into(),
            Value::Number(x) => *x,
        };
        let as_written = match &cell.content.value {
            CellContent::Number(n) => Some(locale.show_number(n)),
            CellContent::Date(d) => Some(locale.show_date(d)),
            _ => None,
        };
        let plain = || locale.show_number(&number::general(x));
        match (style.format, style.decimals) {
            (Format::Auto, None) | (Format::Text, _) if as_written.is_some() => return as_written.unwrap_or_default(),
            (Format::Text, _) => return plain(),
            _ => {}
        }
        match (format, style.decimals) {
            (Format::Currency, d) => locale.euros(x, d),
            // A share is seldom a round number.
            (Format::Percent, None) if matches!(cell.content.value, CellContent::Formula(_)) => format!("{}%", locale.decimals(number::round(x * 100.0, 2), None)),
            (Format::Percent, d) => format!("{}%", locale.decimals(number::tidy(x * 100.0), d)),
            (Format::Date, _) => number::date_of(x).map_or_else(plain, |d| locale.show_date(&d)),
            (Format::Number, d) | (_, d @ Some(_)) => locale.decimals(x, d),
            _ => plain(),
        }
    }

    /// What is written in a cell, to edit it.
    pub fn input(&self, table: &str, row: &str, column: &str, locale: &Locale) -> Option<String> {
        let key = self.shown_key(table, row, column)?;
        let Some(cell) = self.cell(key) else { return Some(String::new()) };
        Some(match &cell.content.value {
            CellContent::Empty => String::new(),
            CellContent::Number(n) => locale.show_number(n),
            CellContent::Date(d) => locale.show_date(d),
            CellContent::Draft(d) => d.text.clone(),
            CellContent::Text(t) => {
                let is_same = self.read_input(key, t, locale).0 == cell.content.value;
                if is_same { t.clone() } else { format!("'{t}") }
            }
            CellContent::Formula(f) => match &cell.formula {
                Some(f) => format!("={}", f.write(locale, &Seen { tables: self, key })),
                None => format!("={f}"),
            },
        })
    }

    /// The content for what a person writes in a cell; with it the format it asks for, and
    /// whether the row or the column becomes one of totals.
    pub(crate) fn read(&self, table: &str, row: &str, column: &str, text: &str, locale: &Locale) -> Option<(CellContent, Option<AskedFormat>, Option<AxisKind>)> {
        let key = self.shown_key(table, row, column)?;
        let (content, format, mut formula) = self.read_input(key, text, locale);
        let mut total = None;
        if let Some(f) = &mut formula {
            total = self.make_total(key, f);
        }
        let content = formula.filter(|_| total.is_some()).map_or(content, |f| CellContent::Formula(f.to_file()));
        Some((content, format, total))
    }

    fn read_input(&self, key: Key, text: &str, locale: &Locale) -> (CellContent, Option<AskedFormat>, Option<Formula>) {
        let trimmed = text.trim();
        let format = self.list[key.0 as usize].style_of(key.1, key.2).format;
        if trimmed.is_empty() {
            return (CellContent::Empty, None, None);
        }
        if let Some(t) = trimmed.strip_prefix('\'') {
            return (CellContent::Text(t.into()), None, None);
        }
        if let Some(f) = trimmed.strip_prefix('=') {
            return match Formula::read(f, locale, &Seen { tables: self, key }) {
                Ok(f) => (CellContent::Formula(f.to_file()), None, Some(f)),
                Err(error) => (CellContent::Draft(Draft { text: trimmed.into(), error }), None, None),
            };
        }
        if format != Format::Text {
            if let Some(n) = locale.read_number(trimmed) {
                return (CellContent::Number(n), None, None);
            }
            if let Some(d) = locale.read_date(trimmed) {
                return (CellContent::Date(d), None, None);
            }
            let euros = trimmed.strip_prefix('€').or(trimmed.strip_suffix('€')).and_then(|n| locale.read_number(n));
            if let Some(n) = euros {
                // A price typed as 0.012 is not 0.01.
                let decimals = n.split_once('.').map(|(_, f)| f.len().min(15) as u8).filter(|d| *d > 2);
                return (CellContent::Number(n), (format == Format::Auto).then_some((Format::Currency, decimals)), None);
            }
        }
        (CellContent::Text(text.into()), None, None)
    }

    /// Whether the cells of a table at these places of an axis are empty, but for one.
    fn are_empty(&self, table: u32, axis: AxisKind, places: Range<usize>, but: Key) -> bool {
        let t = &self.list[table as usize];
        let empty = |c: u32, r: u32| (table, c, r) == but || t.cell(c, r).is_none_or(|c| c.content.value == CellContent::Empty);
        t.axis(axis).order[places].iter().all(|l| match axis {
            AxisKind::Row => t.columns.order.iter().all(|c| empty(*c, *l)),
            AxisKind::Column => t.rows.order.iter().all(|r| empty(*l, *r)),
        })
    }

    /// A formula written under all the rows it adds up is a total: its row becomes a
    /// footer, and the rows are all those above it, also the ones added later.
    fn make_total(&self, key: Key, formula: &mut Formula) -> Option<AxisKind> {
        let t = &self.list[key.0 as usize];
        for kind in [AxisKind::Row, AxisKind::Column] {
            let axis = t.axis(kind);
            let own = axis.place[if kind == AxisKind::Row { key.2 } else { key.1 } as usize]? as usize;
            if !axis.body.contains(&own) || !self.are_empty(key.0, kind, own + 1..axis.body.end, key) {
                continue;
            }
            let is_all_above = |r: &Reference| {
                let span = if kind == AxisKind::Row { &r.rows } else { &r.columns };
                let places = matches!(span, Span::Two(..)).then(|| axis.bind(span)).flatten().and_then(|l| axis.places(l));
                r.table.is_none() && places.is_some_and(|p| p.start == axis.body.start && p.end <= own && self.are_empty(key.0, kind, p.end..own, key))
            };
            if !formula.refs.iter().any(is_all_above) {
                continue;
            }
            *formula = formula.with_refs(|r| {
                let mut r = r.clone();
                if is_all_above(&r) {
                    *(if kind == AxisKind::Row { &mut r.rows } else { &mut r.columns }) = Span::Body;
                }
                Some(r)
            });
            return Some(kind);
        }
        None
    }

    /// How a cell, or an area with another corner, is written in a formula of a table.
    pub fn reference(&self, from: &str, table: &str, corner: (&str, &str), other: Option<(&str, &str)>) -> Option<String> {
        let (r, c) = corner;
        let first = self.shown_key(table, r, c)?;
        let last = other.map_or(Some(first), |(r, c)| self.shown_key(table, r, c))?;
        let t = &self.list[first.0 as usize];
        let place = |k: Key| Some((t.columns.place[k.1 as usize]? as usize, t.rows.place[k.2 as usize]? as usize));
        let ((a, b), (c, d)) = (place(first)?, place(last)?);
        let prefix = if from == table { String::new() } else { table_prefix(&self.name_of(table)?) };
        let cell = |c, r| format!("{}{}", column_name(c), r + 1);
        Some(if other.is_none() || first == last {
            format!("{prefix}{}", cell(a, b))
        } else {
            format!("{prefix}{}:{}", cell(a.min(c), b.min(d)), cell(a.max(c), b.max(d)))
        })
    }

    /// The content of a cell for another one of the same table: its references move by as
    /// much, but for the fixed ones.
    pub(crate) fn content_for(&self, table: &str, from: (&str, &str), to: (&str, &str)) -> Option<CellContent> {
        let (a, b) = (self.shown_key(table, from.0, from.1)?, self.shown_key(table, to.0, to.1)?);
        let cell = match self.cell(a) {
            Some(c) => c,
            None => return Some(CellContent::Empty),
        };
        let Some(formula) = &cell.formula else { return Some(cell.content.value.clone()) };
        let t = &self.list[a.0 as usize];
        let by = |axis: &Axis, a: u32, b: u32| Some(axis.place[b as usize]? as isize - axis.place[a as usize]? as isize);
        let (right, down) = (by(&t.columns, a.1, b.1)?, by(&t.rows, a.2, b.2)?);
        let moved = formula.with_refs(|r| {
            let t = self.list.get(self.find(a.0, r)?.table as usize)?;
            let one = |axis: &Axis, c: &Coordinate, by: isize| {
                if c.fixed {
                    return Some(c.clone());
                }
                let place = axis.place_of(&c.line)?.checked_add_signed(by)?;
                Some(Coordinate { line: axis.line_at(place)?.id.clone(), fixed: false })
            };
            let span = |axis: &Axis, s: &Span, by| {
                Some(match s {
                    Span::Body => Span::Body,
                    Span::One(a) => Span::One(one(axis, a, by)?),
                    Span::Two(a, b) => Span::Two(one(axis, a, by)?, one(axis, b, by)?),
                })
            };
            Some(Reference { table: r.table.clone(), columns: span(&t.columns, &r.columns, right)?, rows: span(&t.rows, &r.rows, down)? })
        });
        Some(CellContent::Formula(moved.to_file()))
    }

    /// Formulas with another text in some cells: `change` gives the new one of a reference, or
    /// None where it stays as it is.
    fn rewritten(&self, mut change: impl FnMut(&Table, &Reference) -> Option<Reference>) -> Vec<TableChange> {
        let mut out = Vec::new();
        for t in self.shown() {
            for row in t.rows.visible() {
                for column in t.columns.visible() {
                    let Some(formula) = self.key(&t.id, &row.id, &column.id).and_then(|k| self.cell(k)).and_then(|c| c.formula.as_ref()) else { continue };
                    let new = formula.with_refs(|r| Some(change(t, r).unwrap_or_else(|| r.clone())));
                    if new != *formula {
                        let content = CellContent::Formula(new.to_file());
                        out.push(TableChange::SetCell { table: t.id.clone(), row: row.id.clone(), column: column.id.clone(), content });
                    }
                }
            }
        }
        out
    }

    /// After tables that were cut are pasted, what makes the formulas that read them read the new
    /// ones. `ids`: of the old and of the new one; the lines of a copy have their places as ids.
    pub(crate) fn relinked(&self, ids: &HashMap<String, String>) -> Vec<TableChange> {
        let cut: HashMap<&str, (&Table, &str)> =
            ids.iter().filter_map(|(old, new)| self.known(old).filter(|t| !t.is_shown()).map(|t| (&*t.id, (t, &**new)))).collect();
        if cut.is_empty() {
            return Vec::new();
        }
        self.rewritten(|_, r| {
            let (t, new) = cut.get(r.table.as_deref()?)?;
            let one = |axis: &Axis, c: &Coordinate| Some(Coordinate { line: axis.place_of(&c.line)?.to_string(), fixed: c.fixed });
            Some(Reference { table: Some(new.to_string()), columns: map_span(&t.columns, &r.columns, one)?, rows: map_span(&t.rows, &r.rows, one)? })
        })
    }

    /// Cells to paste elsewhere, in this notebook. The formulas are those of the file.
    pub(crate) fn copied_cells(&self, table: &str, rows: &[&str], columns: &[&str]) -> Option<CopiedCells> {
        let t = self.get(table)?;
        let mut cells = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            for (j, column) in columns.iter().enumerate() {
                let key = self.shown_key(table, row, column)?;
                let content = self.cell(key).map_or(CellContent::Empty, |c| c.content.value.clone());
                cells.push(CopiedCell { row: i, column: j, content, style: t.style_of(key.1, key.2) });
            }
        }
        let owned = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect();
        Some(CopiedCells { table: table.into(), rows: owned(rows), columns: owned(columns), cells })
    }

    /// What a copied cell gives in another one, `to`. As when a cell is filled its references move
    /// along; of a cell that `is_cut` they stay, but for those to what was cut with it.
    pub(crate) fn pasted_content(&self, copied: &CopiedCells, cell: &CopiedCell, table: &str, to: (usize, usize), is_cut: bool) -> CellContent {
        let CellContent::Formula(text) = &cell.content else { return cell.content.clone() };
        let (Ok(formula), Some(to_table)) = (Formula::from_file(text), self.known(table)) else { return cell.content.clone() };
        let from_table = self.known(&copied.table);
        let own = |id: &str| (id != table).then(|| id.to_owned());
        let start = |axis: &Axis, ids: &[String], i: usize| axis.place_of(ids.get(i)?);
        let from = from_table.and_then(|t| Some((start(&t.rows, &copied.rows, cell.row)?, start(&t.columns, &copied.columns, cell.column)?)));
        let moved = formula.with_refs(|r| {
            if is_cut {
                let here = copied.new_reference(r, true, table, to_table, (to.0 as isize - cell.row as isize, to.1 as isize - cell.column as isize));
                return here.or_else(|| Some(Reference { table: own(r.table.as_ref().unwrap_or(&copied.table)), ..r.clone() }));
            }
            let from = from?;
            let read = r.table.as_ref().map_or(from_table, |id| self.known(id))?;
            // A cell of its own table is one of the new table, at the same distance.
            let target = if r.table.is_none() { to_table } else { read };
            let one = |old: &Axis, new: &Axis, c: &Coordinate, by: isize| {
                let place = old.place_of(&c.line)?.checked_add_signed(if c.fixed { 0 } else { by })?;
                Some(Coordinate { line: new.line_at(place)?.id.clone(), fixed: c.fixed })
            };
            let (down, right) = (to.0 as isize - from.0 as isize, to.1 as isize - from.1 as isize);
            Some(Reference {
                table: r.table.as_ref().and_then(|id| own(id)),
                columns: map_span(&read.columns, &r.columns, |a, c| one(a, &target.columns, c, right))?,
                rows: map_span(&read.rows, &r.rows, |a, c| one(a, &target.rows, c, down))?,
            })
        });
        CellContent::Formula(moved.to_file())
    }

    /// After cells that were cut are pasted at a place, what makes the formulas that read them
    /// read the new ones.
    pub(crate) fn relinked_cells(&self, copied: &CopiedCells, table: &str, at: (usize, usize)) -> Vec<TableChange> {
        let Some(to) = self.known(table) else { return Vec::new() };
        self.rewritten(|t, r| {
            let is_theirs = r.table.as_deref().unwrap_or(&t.id) == copied.table;
            let new = is_theirs.then(|| copied.new_reference(r, false, table, to, (at.0 as isize, at.1 as isize)))??;
            Some(Reference { table: (t.id != table).then(|| table.to_owned()), ..new })
        })
    }

    /// Formulas whose area starts or ends with a line that moves away, with the area they
    /// have to keep: that of the lines that stay, and of the moved one if it is next to them.
    pub(crate) fn keep_areas(&self, table: &str, axis: AxisKind, from: usize, to: usize) -> Vec<TableChange> {
        let Some(&t) = self.index.get(table) else { return Vec::new() };
        let lines = self.list[t as usize].axis(axis);
        let mut order = lines.order.clone();
        let line = order.remove(from);
        order.insert(to, line);
        let readers: BTreeSet<Key> = self.readers[t as usize].areas.iter().map(|a| a.0).collect();
        let mut out = Vec::new();
        for key in readers {
            let Some(formula) = self.cell(key).and_then(|c| c.formula.as_ref()) else { continue };
            let kept = formula.with_refs(|r| {
                let mut r = r.clone();
                let is_here = self.find(key.0, &r).is_some_and(|b| b.table == t);
                let span = if axis == AxisKind::Row { &mut r.rows } else { &mut r.columns };
                let Span::Two(a, b) = span else { return Some(r) };
                let places = lines.bind(&Span::Two(a.clone(), b.clone())).and_then(|l| lines.places(l));
                let Some(places) = places.filter(|p| is_here && p.len() > 1 && (from == p.start || from + 1 == p.end)) else { return Some(r) };
                let stay: Vec<u32> = lines.order[places].iter().copied().filter(|l| *l != line).collect();
                let at = |l: &u32| order.iter().position(|o| o == l).unwrap_or(0);
                let (mut first, mut last) = (at(&stay[0]), at(&stay[stay.len() - 1]));
                if to + 1 == first {
                    first = to;
                } else if to == last + 1 {
                    last = to;
                }
                a.line = lines.lines[order[first] as usize].id.clone();
                b.line = lines.lines[order[last] as usize].id.clone();
                Some(r)
            });
            if kept != *formula {
                let t = &self.list[key.0 as usize];
                let (column, row) = (t.columns.lines[key.1 as usize].id.clone(), t.rows.lines[key.2 as usize].id.clone());
                out.push(TableChange::SetCell { table: t.id.clone(), row, column, content: CellContent::Formula(kept.to_file()) });
            }
        }
        out
    }

    /// Tables as they are now, to add them again. Lines have short names that no operation
    /// gives, and references among these tables follow them.
    pub(crate) fn records(&self, ids: &[String]) -> Vec<TableRecord> {
        let tables: Vec<&Table> = ids.iter().filter_map(|id| self.get(id)).collect();
        let is_copied = |t: &Table| tables.iter().any(|c| c.id == t.id);
        let span = |axis: &Axis, s: &Span| {
            let places = axis.places(axis.bind(s)?)?;
            let one = |p: usize, c: &Coordinate| Coordinate { line: p.to_string(), fixed: c.fixed };
            Some(match s {
                Span::Body => Span::Body,
                Span::One(a) => Span::One(one(places.start, a)),
                Span::Two(a, b) => Span::Two(one(places.start, a), one(places.end - 1, b)),
            })
        };
        let content = |from: u32, cell: &Cell| match &cell.formula {
            None => cell.content.value.clone(),
            Some(f) => {
                let moved = f.with_refs(|r| {
                    let Some(b) = self.find(from, r) else { return Some(r.clone()) };
                    let t = &self.list[b.table as usize];
                    if !is_copied(t) {
                        return Some(r.clone());
                    }
                    Some(Reference { table: r.table.clone(), columns: span(&t.columns, &r.columns)?, rows: span(&t.rows, &r.rows)? })
                });
                CellContent::Formula(moved.to_file())
            }
        };
        let lines = |axis: &Axis| {
            let line = |(i, l): (usize, &Line)| LineRecord { id: i.to_string(), at: first_key(i), size: l.size.value, role: l.role.value, style: l.style.value };
            axis.visible().enumerate().map(line).collect()
        };
        let record = |t: &&Table| {
            let n = self.index[&t.id];
            let mut cells = Vec::new();
            for (r, row) in t.rows.order.iter().enumerate() {
                for (c, column) in t.columns.order.iter().enumerate() {
                    let Some(cell) = t.cell(*column, *row).filter(|c| c.content.value != CellContent::Empty || c.style.value.is_some()) else { continue };
                    cells.push(CellRecord { row: r.to_string(), column: c.to_string(), content: content(n, cell), style: cell.style.value });
                }
            }
            TableRecord {
                id: t.id.clone(),
                page: t.page.clone(),
                frame: t.frame.value,
                name: t.name.value.clone(),
                size: t.size.value,
                rows: lines(&t.rows),
                columns: lines(&t.columns),
                cells,
            }
        };
        tables.iter().map(record).collect()
    }

    /// A table to draw, without its place on the page as shown.
    pub(crate) fn view(&self, table: &Table, name: String, frame: TextFrame, locale: &Locale) -> TableView {
        let t = self.index[&table.id];
        let lines = |axis: &Axis| axis.visible().enumerate().map(|(i, l)| LineView { id: l.id.clone(), size: l.size.value, role: axis.role_at(i) }).collect();
        let mut cells = Vec::new();
        for (r, row) in table.rows.order.iter().enumerate() {
            for (c, column) in table.columns.order.iter().enumerate() {
                let Some(cell) = table.cell(*column, *row).filter(|c| c.value != Value::Empty) else { continue };
                let style = table.style_of(*column, *row);
                // An error stands where the number would.
                let is_number = matches!(cell.value, Value::Number(_) | Value::Error(_)) && style.format != Format::Text;
                cells.push(CellView {
                    row: r,
                    column: c,
                    text: self.shown_text((t, *column, *row), locale),
                    error: if let Value::Error(e) = cell.value { Some(e) } else { None },
                    formula: matches!(cell.content.value, CellContent::Formula(_) | CellContent::Draft(_)),
                    align: style.align.unwrap_or(if is_number { TextAlign::Right } else { TextAlign::Left }),
                    bold: style.bold,
                });
            }
        }
        TableView {
            id: table.id.clone(),
            page: table.page.clone(),
            name,
            frame,
            scale: table.frame.value.scale,
            size: table.size.value,
            rows: lines(&table.rows),
            columns: lines(&table.columns),
            cells,
        }
    }

    /// The change that undoes another if applied now.
    pub(crate) fn inverse(&self, change: &TableChange) -> Option<TableChange> {
        let of = |table: &String| self.known(table).map(|t| (table.clone(), t));
        let line_of = |table: &String, axis: &AxisKind, line: &String| Some((table.clone(), *axis, line.clone(), self.known(table)?.axis(*axis).line(line)?));
        Some(match change {
            TableChange::AddTable { table } => TableChange::SetTableVisible { table: table.id.clone(), visible: false },
            TableChange::SetTableFrame { table, .. } => of(table).map(|(table, t)| TableChange::SetTableFrame { table, frame: t.frame.value })?,
            TableChange::SetTableName { table, .. } => of(table).map(|(table, t)| TableChange::SetTableName { table, name: t.name.value.clone() })?,
            TableChange::SetTableSize { table, .. } => of(table).map(|(table, t)| TableChange::SetTableSize { table, size: t.size.value })?,
            TableChange::SetTableVisible { table, .. } => of(table).map(|(table, t)| TableChange::SetTableVisible { table, visible: t.visible.value })?,
            TableChange::AddLine { table, axis, line } => TableChange::SetLineVisible { table: table.clone(), axis: *axis, line: line.id.clone(), visible: false },
            TableChange::SetLinePosition { table, axis, line, .. } => {
                line_of(table, axis, line).map(|(table, axis, line, l)| TableChange::SetLinePosition { table, axis, line, at: l.at.value.clone() })?
            }
            TableChange::SetLineSize { table, axis, line, .. } => {
                line_of(table, axis, line).map(|(table, axis, line, l)| TableChange::SetLineSize { table, axis, line, size: l.size.value })?
            }
            TableChange::SetLineRole { table, axis, line, .. } => {
                line_of(table, axis, line).map(|(table, axis, line, l)| TableChange::SetLineRole { table, axis, line, role: l.role.value })?
            }
            TableChange::SetLineStyle { table, axis, line, .. } => {
                line_of(table, axis, line).map(|(table, axis, line, l)| TableChange::SetLineStyle { table, axis, line, style: l.style.value })?
            }
            TableChange::SetLineVisible { table, axis, line, .. } => {
                line_of(table, axis, line).map(|(table, axis, line, l)| TableChange::SetLineVisible { table, axis, line, visible: l.visible.value })?
            }
            TableChange::SetCell { table, row, column, .. } => {
                TableChange::SetCell { table: table.clone(), row: row.clone(), column: column.clone(), content: self.content(table, row, column) }
            }
            TableChange::SetCellStyle { table, row, column, .. } => {
                TableChange::SetCellStyle { table: table.clone(), row: row.clone(), column: column.clone(), style: self.own_style(table, row, column) }
            }
            TableChange::Unknown(_) => return None,
        })
    }
}

impl Table {
    fn axis_mut(&mut self, axis: AxisKind) -> &mut Axis {
        match axis {
            AxisKind::Row => &mut self.rows,
            AxisKind::Column => &mut self.columns,
        }
    }
}

fn bool_name(b: bool, locale: &Locale) -> &'static str {
    match (locale.is_italian(), b) {
        (true, true) => "VERO",
        (true, false) => "FALSO",
        (false, true) => "TRUE",
        (false, false) => "FALSE",
    }
}

/// Groups of formulas that need each other (nearly always of one), each after those it
/// needs. Tarjan's algorithm, without recursion: a chain can be as long as a table.
fn groups(needs: &[Vec<u32>]) -> Vec<Vec<u32>> {
    const NEW: u32 = u32::MAX;
    const DONE: u32 = u32::MAX - 1;
    let mut number = vec![NEW; needs.len()];
    let mut low = vec![0; needs.len()];
    let (mut open, mut out) = (Vec::new(), Vec::new());
    let mut count = 0;
    for start in 0..needs.len() {
        if number[start] != NEW {
            continue;
        }
        let mut visit = vec![(start, 0)];
        while let Some((i, next)) = visit.pop() {
            if next == 0 {
                (number[i], low[i]) = (count, count);
                count += 1;
                open.push(i as u32);
            }
            match needs[i].get(next) {
                Some(&n) => {
                    let n = n as usize;
                    visit.push((i, next + 1));
                    if number[n] == NEW {
                        visit.push((n, 0));
                    } else if number[n] != DONE {
                        low[i] = low[i].min(number[n]);
                    }
                }
                None => {
                    if low[i] == number[i] {
                        let at = open.iter().rposition(|o| *o == i as u32).unwrap_or(0);
                        let group = open.split_off(at);
                        group.iter().for_each(|g| number[*g as usize] = DONE);
                        out.push(group);
                    }
                    if let Some((parent, _)) = visit.last() {
                        low[*parent] = low[*parent].min(low[i]);
                    }
                }
            }
        }
    }
    out
}

/// The names of tables and cells as seen from a cell.
struct Seen<'a> {
    tables: &'a Tables,
    key: Key,
}

impl Names for Seen<'_> {
    fn find(&self, table: Option<&str>, area: WrittenArea) -> Result<Reference, ErrorKind> {
        let own = &self.tables.list[self.key.0 as usize];
        let t = match table {
            None => own,
            Some(name) => {
                let name = name.trim().to_lowercase();
                self.tables.names().into_iter().find(|(_, n)| n.trim().to_lowercase() == name).map(|(t, _)| t).ok_or(ErrorKind::Name)?
            }
        };
        let is_own = t.id == own.id;
        let index = self.tables.index[&t.id];
        let span = |kind: AxisKind, written: Option<(Written, Written)>| {
            let axis = t.axis(kind);
            let Some((mut a, mut b)) = written else { return Ok(Span::Body) };
            if a.0 > b.0 {
                (a, b) = (b, a);
            }
            let one = |w: Written| axis.line_at(w.0).map(|l| Coordinate { line: l.id.clone(), fixed: w.1 }).ok_or(ErrorKind::Reference);
            let (first, last) = (one(a)?, one(b)?);
            if !area.is_range || (kind == AxisKind::Column && a.0 == b.0) {
                return Ok(Span::One(first));
            }
            // All there is, but for empty lines at the end: also what will be added.
            let own_place = axis.place[if kind == AxisKind::Row { self.key.2 } else { self.key.1 } as usize].filter(|_| is_own).map(|p| p as usize);
            let is_after = own_place.is_some_and(|p| axis.body.contains(&p) && p > b.0);
            // A formula that adds up to its own line goes on to do so.
            let is_running = own_place == Some(b.0) && !b.1;
            let is_all = a.0 == axis.body.start && b.0 < axis.body.end && !is_after && !is_running;
            if is_all && self.tables.are_empty(index, kind, b.0 + 1..axis.body.end, self.key) {
                return Ok(Span::Body);
            }
            Ok(Span::Two(first, last))
        };
        Ok(Reference { table: (!is_own).then(|| t.id.clone()), columns: span(AxisKind::Column, area.columns)?, rows: span(AxisKind::Row, area.rows)? })
    }

    fn write(&self, r: &Reference) -> Option<String> {
        let area = self.tables.area(&self.tables.find(self.key.0, r)?)?;
        let t = &self.tables.list[area.table as usize];
        let is_own = area.table == self.key.0;
        let prefix = if is_own { String::new() } else { table_prefix(&self.tables.name_of(&t.id)?) };
        // Written as `B:B` where `B2:B6` would be read as those rows only.
        let is_open = |s: &Span, axis: &Axis, places: &Range<usize>, own: u32| {
            *s == Span::Body && (places.is_empty() || (is_own && axis.place[own as usize].is_some_and(|p| p as usize + 1 == places.end)))
        };
        let open_rows = is_open(&r.rows, &t.rows, &area.rows, self.key.2);
        let open_columns = !open_rows && is_open(&r.columns, &t.columns, &area.columns, self.key.1);
        let fixed = |s: &Span| match s {
            Span::Body => (false, false),
            Span::One(a) => (a.fixed, a.fixed),
            Span::Two(a, b) => (a.fixed, b.fixed),
        };
        let dollar = |fixed: bool| if fixed { "$" } else { "" };
        let ((c, d), (e, f)) = (fixed(&r.columns), fixed(&r.rows));
        let corner = |column: usize, c: bool, row: usize, r: bool| {
            let column = if open_columns { String::new() } else { format!("{}{}", dollar(c), column_name(column)) };
            let row = if open_rows { String::new() } else { format!("{}{}", dollar(r), row + 1) };
            column + &row
        };
        let first = corner(area.columns.start, c, area.rows.start, e);
        if r.is_cell() {
            return Some(prefix + &first);
        }
        let last = corner(area.columns.end.saturating_sub(1), d, area.rows.end.saturating_sub(1), f);
        Some(format!("{prefix}{first}:{last}"))
    }
}

/// The format that what is typed asks for, with its decimals if they are not the usual ones.
pub(crate) type AskedFormat = (Format, Option<u8>);

/// A table as an app draws it, on its page as shown.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TableView {
    pub id: String,
    pub page: String,
    /// Different from those of the others.
    pub name: String,
    #[serde(flatten)]
    pub frame: TextFrame,
    /// Of the sizes of lines and letters, in thousandths.
    pub scale: i32,
    /// Of the letters.
    pub size: i32,
    pub rows: Vec<LineView>,
    pub columns: Vec<LineView>,
    /// Those that show something.
    pub cells: Vec<CellView>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LineView {
    pub id: String,
    pub size: i32,
    pub role: Role,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CellView {
    /// Places in `rows` and `columns`.
    pub row: usize,
    pub column: usize,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorKind>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub formula: bool,
    pub align: TextAlign,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
}
