//! Tables as they are drawn: where their lines and cells are, and the pieces they are made
//! of, for the screen, small pictures and exported documents alike. What is in them, and all
//! that is calculated, comes from the core.

use crate::fonts;
use egui::epaint::{ClippedShape, CornerRadius, RectShape, TextShape};
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Color32, FontId, Galley, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2};
use notation_core::sheet::TableView;
use notation_core::table::{ErrorKind, Role};
use notation_core::{TextAlign, formula};
use std::sync::Arc;

/// Of new rows (`DEFAULT_HEIGHT` in the core).
pub const ROW: f32 = 24.0;
/// Between the name and the first row.
const NAME_GAP: f32 = 6.0;

/// A cell by its place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct At {
    pub row: usize,
    pub column: usize,
}

impl At {
    /// `B3`
    pub fn name(self) -> String {
        format!("{}{}", formula::column_name(self.column), self.row + 1)
    }
}

/// Rows and columns by their places: the first and the last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub rows: (usize, usize),
    pub columns: (usize, usize),
}

impl Area {
    pub fn new(a: At, b: At) -> Area {
        Area { rows: (a.row.min(b.row), a.row.max(b.row)), columns: (a.column.min(b.column), a.column.max(b.column)) }
    }

    pub fn first(self) -> At {
        At { row: self.rows.0, column: self.columns.0 }
    }

    pub fn last(self) -> At {
        At { row: self.rows.1, column: self.columns.1 }
    }

    pub fn height(self) -> usize {
        self.rows.1 - self.rows.0 + 1
    }

    pub fn width(self) -> usize {
        self.columns.1 - self.columns.0 + 1
    }

    pub fn count(self) -> usize {
        self.height() * self.width()
    }

    pub fn contains(self, p: At) -> bool {
        (self.rows.0..=self.rows.1).contains(&p.row) && (self.columns.0..=self.columns.1).contains(&p.column)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub id: String,
    /// Page points.
    pub size: f32,
    pub role: Role,
}

/// One that shows something.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub row: usize,
    pub column: usize,
    pub text: String,
    pub error: Option<ErrorKind>,
    pub formula: bool,
    pub align: TextAlign,
    pub bold: bool,
}

/// A table on its page as shown. Points of the table go from its corner, along its sides.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub id: String,
    pub page: String,
    pub name: String,
    /// Its corner, in page points.
    pub origin: (f32, f32),
    /// Clockwise, in radians.
    pub angle: f32,
    /// Lines and letters have been made larger by this much.
    pub scale: f32,
    /// Of the letters, in page points.
    pub letters: f32,
    pub rows: Vec<Line>,
    pub columns: Vec<Line>,
    /// Row by row.
    pub cells: Arc<Vec<Cell>>,
    /// Where each line starts, and the end of the last one.
    pub top: Vec<f32>,
    pub left: Vec<f32>,
}

fn starts(lines: &[Line]) -> Vec<f32> {
    let mut out = vec![0.0];
    for l in lines {
        out.push(out[out.len() - 1] + l.size);
    }
    out
}

/// The line at a distance from the corner, or the nearest one.
fn line_at(v: f32, starts: &[f32]) -> usize {
    starts.partition_point(|s| *s <= v).clamp(1, starts.len().max(2) - 1) - 1
}

impl Table {
    pub fn new(v: &TableView) -> Table {
        let scale = v.scale as f32 / 1000.0;
        let lines = |l: &[notation_core::sheet::LineView]| l.iter().map(|l| Line { id: l.id.clone(), size: l.size as f32 / 100.0 * scale, role: l.role }).collect::<Vec<_>>();
        let cells = v.cells.iter().map(|c| Cell { row: c.row, column: c.column, text: c.text.clone(), error: c.error, formula: c.formula, align: c.align, bold: c.bold }).collect();
        let (rows, columns) = (lines(&v.rows), lines(&v.columns));
        Table {
            id: v.id.clone(),
            page: v.page.clone(),
            name: v.name.clone(),
            origin: (v.frame.x as f32 / 100.0, v.frame.y as f32 / 100.0),
            angle: (v.frame.angle as f32 / 100.0).to_radians(),
            scale,
            letters: v.size as f32 / 100.0 * scale,
            top: starts(&rows),
            left: starts(&columns),
            rows,
            columns,
            cells: Arc::new(cells),
        }
    }

    /// One that is not in any notebook yet.
    pub fn blank(rows: usize, columns: usize, width: f32, page: &str, origin: (f32, f32), name: &str) -> Table {
        let line = |i: usize, size: f32, role| Line { id: i.to_string(), size, role };
        let rows: Vec<Line> = (0..rows).map(|i| line(i, ROW, if i == 0 && rows > 1 { Role::Header } else { Role::Body })).collect();
        let columns: Vec<Line> = (0..columns).map(|i| line(i, width / columns as f32, Role::Body)).collect();
        Table {
            id: String::new(),
            page: page.into(),
            name: name.into(),
            origin,
            angle: 0.0,
            scale: 1.0,
            letters: 12.0,
            top: starts(&rows),
            left: starts(&columns),
            rows,
            columns,
            cells: Arc::default(),
        }
    }

    pub fn size(&self) -> Vec2 {
        vec2(*self.left.last().unwrap_or(&0.0), *self.top.last().unwrap_or(&0.0))
    }

    /// From page points to those of the table, and back.
    pub fn from_page(&self, p: (f32, f32)) -> Pos2 {
        let (sin, cos) = self.angle.sin_cos();
        let (x, y) = (p.0 - self.origin.0, p.1 - self.origin.1);
        pos2(x * cos + y * sin, y * cos - x * sin)
    }

    pub fn to_page(&self, p: Pos2) -> (f32, f32) {
        let (sin, cos) = self.angle.sin_cos();
        (self.origin.0 + p.x * cos - p.y * sin, self.origin.1 + p.x * sin + p.y * cos)
    }

    /// The space a part of it takes on the page.
    pub fn on_page(&self, r: Rect) -> Rect {
        let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].map(|p| self.to_page(p));
        Rect::from_points(&corners.map(|(x, y)| pos2(x, y)))
    }

    /// A part of a page in points of the table.
    fn from_page_rect(&self, r: Rect) -> Rect {
        Rect::from_points(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].map(|p| self.from_page((p.x, p.y))))
    }

    pub fn grid(&self) -> Rect {
        Rect::from_min_size(Pos2::ZERO, self.size())
    }

    pub fn contains(&self, p: (f32, f32), slack: f32) -> bool {
        self.grid().expand(slack).contains(self.from_page(p))
    }

    /// The cell at a point of the page, or the nearest one.
    pub fn place_at(&self, p: (f32, f32)) -> At {
        let q = self.from_page(p);
        At { row: line_at(q.y, &self.top), column: line_at(q.x, &self.left) }
    }

    /// The rows and columns that part of the table is on.
    fn lines_in(&self, r: Rect) -> Area {
        let at = |x, y| At { row: line_at(y, &self.top), column: line_at(x, &self.left) };
        Area::new(at(r.left(), r.top()), at(r.right(), r.bottom()))
    }

    /// In points of the table.
    pub fn rect(&self, a: Area) -> Rect {
        let last = |v: usize, count: usize| v.min(count.saturating_sub(1));
        let (r0, r1) = (last(a.rows.0, self.rows.len()), last(a.rows.1, self.rows.len()));
        let (c0, c1) = (last(a.columns.0, self.columns.len()), last(a.columns.1, self.columns.len()));
        Rect::from_min_max(pos2(self.left[c0], self.top[r0]), pos2(self.left[c1 + 1], self.top[r1 + 1]))
    }

    pub fn cell_rect(&self, p: At) -> Rect {
        self.rect(Area::new(p, p))
    }

    pub fn whole(&self) -> Area {
        Area { rows: (0, self.rows.len().saturating_sub(1)), columns: (0, self.columns.len().saturating_sub(1)) }
    }

    /// Those that show something in some rows, both included.
    pub fn cells_in(&self, rows: (usize, usize)) -> &[Cell] {
        let at = |row: usize| self.cells.partition_point(|c| c.row < row);
        &self.cells[at(rows.0)..at(rows.1 + 1)]
    }

    pub fn cell(&self, p: At) -> Option<&Cell> {
        self.cells_in((p.row, p.row)).iter().find(|c| c.column == p.column)
    }

    /// What is written in it, for the search: its cells without errors.
    pub fn texts(&self) -> impl Iterator<Item = (usize, usize, &str)> {
        self.cells.iter().filter(|c| c.error.is_none() && !c.text.is_empty()).map(|c| (c.row, c.column, c.text.as_str()))
    }

    /// Ids of the row and the column of a cell.
    pub fn id(&self, p: At) -> Option<(String, String)> {
        Some((self.rows.get(p.row)?.id.clone(), self.columns.get(p.column)?.id.clone()))
    }

    pub fn place(&self, row: &str, column: &str) -> Option<At> {
        Some(At { row: self.rows.iter().position(|l| l.id == row)?, column: self.columns.iter().position(|l| l.id == column)? })
    }

    pub fn header_rows(&self) -> usize {
        self.rows.iter().take_while(|l| l.role == Role::Header).count()
    }

    pub fn header_columns(&self) -> usize {
        self.columns.iter().take_while(|l| l.role == Role::Header).count()
    }

    pub fn footer_rows(&self) -> usize {
        self.rows.iter().rev().take_while(|l| l.role == Role::Footer).count()
    }

    pub fn lines(&self, columns: bool) -> &[Line] {
        if columns { &self.columns } else { &self.rows }
    }

    fn is_bold(&self, c: &Cell) -> bool {
        c.bold || self.is_strong(At { row: c.row, column: c.column })
    }

    /// In a header or in a total.
    pub fn is_strong(&self, p: At) -> bool {
        self.rows.get(p.row).is_some_and(|l| l.role != Role::Body) || self.columns.get(p.column).is_some_and(|l| l.role != Role::Body)
    }

    // MARK: Changes that are only shown

    fn measured(mut self) -> Table {
        (self.top, self.left) = (starts(&self.rows), starts(&self.columns));
        self
    }

    /// While a line is dragged.
    pub fn with_line(mut self, columns: bool, i: usize, size: f32) -> Table {
        if let Some(l) = (if columns { &mut self.columns } else { &mut self.rows }).get_mut(i) {
            l.size = size;
        }
        self.measured()
    }

    /// While all of it is made larger or smaller.
    pub fn stretched(mut self, x: f32, y: f32) -> Table {
        self.columns.iter_mut().for_each(|l| l.size *= x);
        self.rows.iter_mut().for_each(|l| l.size *= y);
        self.measured()
    }

    /// With `n` more lines like the last one that is not a total, or without the last `-n`.
    pub fn with_more(mut self, columns: bool, n: isize) -> Table {
        let end = if columns { self.columns.len() } else { self.rows.len() - self.footer_rows() };
        let kept = end as isize + n;
        if end == 0 || kept <= 0 {
            return self;
        }
        let lines = if columns { &mut self.columns } else { &mut self.rows };
        if n < 0 {
            lines.drain(kept as usize..end);
        } else {
            let last = lines[end - 1].clone();
            lines.splice(end..end, (0..n).map(|i| Line { id: format!("+{i}"), ..last.clone() }));
        }
        let moved = |c: &Cell| {
            let v = if columns { c.column } else { c.row };
            let mut c = c.clone();
            if v >= end {
                *(if columns { &mut c.column } else { &mut c.row }) = (v as isize + n) as usize;
            } else if v as isize >= kept {
                return None;
            }
            Some(c)
        };
        self.cells = Arc::new(self.cells.iter().filter_map(moved).collect());
        self.measured()
    }

    pub fn moved(&self, by: (f32, f32)) -> Table {
        Table { origin: (self.origin.0 + by.0, self.origin.1 + by.1), ..self.clone() }
    }

    /// While what is selected is moved, turned or scaled.
    pub fn transformed(&self, by: notation_core::geometry::Affine) -> Table {
        let k = by.scale();
        let mut t = self.clone().stretched(k, k);
        (t.origin, t.angle, t.scale, t.letters) = (by.apply(self.origin), self.angle + by.rotation(), self.scale * k, self.letters * k);
        t
    }

    // MARK: Measures

    pub fn padding(&self) -> f32 {
        (7.0 * self.scale).min(self.letters * 0.6)
    }

    /// Room for the numbers of the rows and the letters of the columns, while it is in use.
    pub fn heads(&self) -> Vec2 {
        vec2(if self.rows.len() > 99 { 28.0 } else { 22.0 }, 16.0) * self.scale
    }

    /// Of the name, `width` wide at a scale of one.
    pub fn name_rect(&self, width: f32, heads: bool) -> Rect {
        let room = if heads { self.heads() } else { Vec2::ZERO };
        let size = vec2(width, 16.0) * self.scale;
        Rect::from_min_size(pos2(-room.x, -size.y - NAME_GAP * self.scale - room.y), size)
    }

    /// All it takes, with its name, in points of the table.
    pub fn outline(&self, heads: bool) -> Rect {
        let room = if heads { self.heads() } else { Vec2::ZERO };
        let whole = Rect::from_min_max(pos2(-room.x, -room.y), self.size().to_pos2());
        // Names are seldom longer than what is under them.
        whole.union(self.name_rect(name_width(&self.name), heads)).expand(2.0 * self.scale)
    }
}

/// About how wide a name is, without fonts at hand.
pub fn name_width(name: &str) -> f32 {
    name.chars().map(|c| if c as u32 >= 0x2E80 { 13.0 } else { 7.6 }).sum()
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    crate::theme::mix(a, b, t)
}

/// The colors of a table on some paper: the same on every device.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    pub paper: Color32,
    pub ink: Color32,
    pub header: Color32,
    pub footer: Color32,
    pub heads: Color32,
    pub line: Color32,
    pub strong_line: Color32,
    pub faint: Color32,
    pub error: Color32,
    /// For what can be touched on it.
    pub accent: Color32,
}

pub const fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

impl Colors {
    pub fn on(paper: notation_core::Color) -> Colors {
        let paper = rgb(paper.0 >> 8);
        let dark = is_dark(paper);
        let slate = if dark { Color32::WHITE } else { rgb(0x3A5A62) };
        let accents = [crate::theme::accent(), rgb(0x00675E), rgb(0x94C5FF)];
        let ink = if dark { rgb(0xF2F2F4) } else { rgb(0x1C1C1E) };
        Colors {
            paper,
            ink,
            header: mix(paper, slate, 0.1),
            footer: mix(paper, slate, 0.045),
            heads: mix(paper, slate, 0.06),
            line: mix(paper, slate, 0.26),
            strong_line: mix(paper, slate, 0.56),
            faint: mix(paper, if dark { Color32::WHITE } else { rgb(0x1E2833) }, 0.66),
            error: if dark { rgb(0xFF8A80) } else { rgb(0xB3261E) },
            accent: accents.into_iter().find(|a| crate::theme::contrast(*a, paper) >= 3.0).unwrap_or(ink),
        }
    }
}

pub fn is_dark(c: Color32) -> bool {
    (c.r() as u32 + c.g() as u32 + c.b() as u32) < 360
}

/// Of the cells in a formula: on light and on dark.
const LIGHT: [u32; 6] = [0x1D5FD0, 0xB4460F, 0x7A35A8, 0x00675E, 0xA32B52, 0x6B5B00];
const DARK: [u32; 6] = [0x94C5FF, 0xFFB38A, 0xD9B3FF, 0x7FD9C8, 0xFFA3BC, 0xE6D36F];

pub fn reference_color(i: usize, back: Color32) -> Color32 {
    rgb(if is_dark(back) { DARK } else { LIGHT }[i % LIGHT.len()])
}

// MARK: - Pieces

/// What a table is made of, in points of the table, in the order it is drawn.
pub enum Piece {
    /// With the radii of its corners: top left, top right, bottom right, bottom left.
    Fill(Rect, Color32, [f32; 4]),
    /// Along an axis, with its width.
    Line(Pos2, Pos2, f32, Color32),
    Border(Rect, f32, f32, Color32),
    /// Laid out `k` times as large; its anchor is where its lines are aligned.
    Text { at: Pos2, galley: Arc<Galley>, bold: bool, size: f32, color: Color32, clip: Option<Rect> },
}

/// Lays out text in the fonts of the pages.
pub type Lay<'a> = dyn FnMut(LayoutJob) -> Arc<Galley> + 'a;

pub fn font(size: f32, bold: bool) -> FontId {
    FontId::new(size.max(0.5), if bold { fonts::sans_bold() } else { fonts::sans() })
}

/// How a table is seen besides what is in it.
#[derive(Clone, Copy, Default)]
pub struct Seen {
    /// With the letters of columns and the numbers of rows, those of `area` stronger.
    pub heads: bool,
    pub area: Option<Area>,
    /// This cell is being written in, and drawn by who does it.
    pub without: Option<At>,
}

/// `clip`: the part that matters, in page points; `k`: how much larger the letters are laid out.
pub fn pieces(t: &Table, c: &Colors, seen: Seen, clip: Rect, k: f32, lay: &mut Lay) -> Vec<Piece> {
    let mut out = Vec::new();
    let clip = t.from_page_rect(clip);
    let (grid, room) = (t.grid(), if seen.heads { t.heads() } else { Vec2::ZERO });
    let whole = Rect::from_min_max((-room).to_pos2(), grid.max);
    let simple = |text: &str, size: f32, bold: bool, color: Color32| LayoutJob::simple_singleline(text.into(), font(size * k, bold), color);
    let name = t.name_rect(name_width(&t.name) * 1.4 + 40.0, seen.heads);
    if clip.intersects(name) {
        let galley = lay(simple(&t.name, 13.0 * t.scale, true, c.ink));
        let at = pos2(name.left(), name.bottom() - galley.size().y / k);
        out.push(Piece::Text { at, galley, bold: true, size: 13.0 * t.scale, color: c.ink, clip: None });
    }
    if !clip.intersects(whole) || t.rows.is_empty() || t.columns.is_empty() {
        return out;
    }
    let part = t.lines_in(clip.intersect(whole));
    let round = (5.0 * t.scale).min(whole.width() / 2.0).min(whole.height() / 2.0);
    let (headed, foot, sides) = (t.header_rows(), t.rows.len() - t.footer_rows(), t.header_columns());
    let mut fill = |r: Rect, color: Color32| {
        if r.width() <= 0.0 || r.height() <= 0.0 {
            return;
        }
        let near = |a: f32, b: f32| (a - b).abs() < 0.01;
        let (l, r_, u, d) = (near(r.left(), whole.left()), near(r.right(), whole.right()), near(r.top(), whole.top()), near(r.bottom(), whole.bottom()));
        let radius = |is: bool| if is { round } else { 0.0 };
        out.push(Piece::Fill(r, color, [radius(l && u), radius(r_ && u), radius(r_ && d), radius(l && d)]));
    };
    let span = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
    fill(whole, c.paper);
    fill(span(0.0, t.top[headed], t.left[sides], grid.bottom()), c.header);
    fill(span(0.0, t.top[foot], grid.right(), grid.bottom()), c.footer);
    fill(span(0.0, 0.0, grid.right(), t.top[headed]), c.header);
    if seen.heads {
        fill(span(whole.left(), whole.top(), whole.right(), 0.0), c.heads);
        fill(span(whole.left(), whole.top(), 0.0, whole.bottom()), c.heads);
        // Where they cross it is not darker.
        let is_in = |v: usize, range: Option<(usize, usize)>| range.is_some_and(|(a, b)| (a..=b).contains(&v));
        let mut label = |text: String, r: Rect, strong: bool| {
            let (size, color) = ((10.5 * t.scale).min(r.height() * 0.8), if strong { c.accent } else { c.faint });
            let galley = lay(simple(&text, size, strong, color));
            out.push(Piece::Text { at: r.center() - galley.size() / k / 2.0, galley, bold: strong, size, color, clip: None });
        };
        for i in part.columns.0..=part.columns.1 {
            label(formula::column_name(i), span(t.left[i], -room.y, t.left[i + 1], 0.0), is_in(i, seen.area.map(|a| a.columns)));
        }
        for i in part.rows.0..=part.rows.1 {
            label((i + 1).to_string(), span(-room.x, t.top[i], 0.0, t.top[i + 1]), is_in(i, seen.area.map(|a| a.rows)));
        }
    }
    for cell in t.cells_in(part.rows).iter().filter(|c| (part.columns.0..=part.columns.1).contains(&c.column)) {
        if seen.without != Some(At { row: cell.row, column: cell.column }) {
            out.extend(cell_piece(t, cell, c, k, lay));
        }
    }
    // Only as long as what is in sight.
    let (x0, x1) = (whole.left().max(clip.left() - 1.0), whole.right().min(clip.right() + 1.0));
    let (y0, y1) = (whole.top().max(clip.top() - 1.0), whole.bottom().min(clip.bottom() + 1.0));
    let mut across = |y: f32, w: f32, color| out.push(Piece::Line(pos2(x0, y), pos2(x1, y), w * t.scale, color));
    for i in (part.rows.0..=part.rows.1).filter(|i| (*i > 0 || seen.heads) && *i != headed && *i != foot) {
        across(t.top[i], 0.5, c.line);
    }
    let strong = |i: &usize, count: usize| *i > 0 && *i < count;
    for i in [headed, foot].into_iter().filter(|i| strong(i, t.rows.len())) {
        across(t.top[i], 1.0, c.strong_line);
    }
    let mut down = |x: f32, w: f32, color| out.push(Piece::Line(pos2(x, y0), pos2(x, y1), w * t.scale, color));
    for i in (part.columns.0..=part.columns.1).filter(|i| (*i > 0 || seen.heads) && *i != sides) {
        down(t.left[i], 0.5, c.line);
    }
    if strong(&sides, t.columns.len()) {
        down(t.left[sides], 1.0, c.strong_line);
    }
    out.push(Piece::Border(whole, round, t.scale, c.strong_line));
    out
}

fn wrapped(text: &str, size: f32, bold: bool, color: Color32, align: TextAlign, width: f32, rows: usize) -> LayoutJob {
    let mut job = LayoutJob { wrap: TextWrapping { max_width: width, max_rows: rows, ..Default::default() }, ..Default::default() };
    job.halign = match align {
        TextAlign::Left => egui::Align::Min,
        TextAlign::Center => egui::Align::Center,
        TextAlign::Right => egui::Align::Max,
    };
    job.append(text, 0.0, TextFormat::simple(font(size, bold), color));
    job
}

fn cell_piece(t: &Table, cell: &Cell, c: &Colors, k: f32, lay: &mut Lay) -> Option<Piece> {
    let r = t.cell_rect(At { row: cell.row, column: cell.column });
    let room = r.shrink2(vec2(t.padding(), 0.0));
    if room.width() <= 1.0 || r.height() <= 1.0 {
        return None;
    }
    let bold = t.is_bold(cell) || cell.error.is_some();
    let (mut size, mut color) = (t.letters, if cell.error.is_some() { c.error } else { c.ink });
    let one = |text: &str, size: f32, color: Color32, lay: &mut Lay| lay(LayoutJob::simple_singleline(text.into(), font(size * k, bold), color));
    let is_one = !cell.text.contains('\n');
    let mut galley = one(&cell.text, size, color, lay);
    let wide = galley.size().x / k;
    let mut lines = !is_one;
    if is_one && wide > room.width() {
        if cell.text.contains(char::is_whitespace) && !cell.text.contains('\u{a0}') {
            lines = cell.align != TextAlign::Right || !cell.formula && cell.error.is_none();
        }
        let is_text = cell.text.chars().any(char::is_alphabetic) && cell.error.is_none();
        if !lines && room.width() / wide >= 0.7 {
            // A number with a part missing would be read as another one.
            size *= room.width() / wide * 0.99;
            galley = one(&cell.text, size, color, lay);
        } else if !lines && is_text {
            lines = true;
        } else if !lines {
            color = c.faint;
            let mark = one("#", size, color, lay).size().x / k;
            galley = one(&"#".repeat(((room.width() / mark) as usize).max(1)), size, color, lay);
        }
    }
    let x = |w: f32| match cell.align {
        TextAlign::Left => room.left(),
        TextAlign::Center => room.center().x - w / 2.0,
        TextAlign::Right => room.right() - w,
    };
    if !lines {
        let s = galley.size() / k;
        return Some(Piece::Text { at: pos2(x(s.x), r.center().y - s.y / 2.0), galley, bold, size, color, clip: None });
    }
    let line = one("0", size, color, lay).size().y / k;
    let rows = ((r.height() - 2.0) / line).floor().max(1.0) as usize;
    let galley = lay(wrapped(&cell.text, size * k, bold, color, cell.align, room.width() * k, rows));
    // Lines are laid out around where they are aligned.
    Some(Piece::Text { at: pos2(x(0.0), r.center().y - galley.size().y / k / 2.0), galley, bold, size, color, clip: Some(r) })
}

/// How high a row has to be to show a cell on more lines; None if it is one line, or it fits.
pub fn needed_height(t: &Table, cell: &Cell, lay: &mut Lay) -> Option<f32> {
    if cell.error.is_some() || !cell.text.contains(char::is_whitespace) {
        return None;
    }
    // Large enough for the widths of letters not to be rounded much.
    let k = 4.0;
    let (r, bold) = (t.cell_rect(At { row: cell.row, column: cell.column }), t.is_bold(cell));
    let line = lay(LayoutJob::simple_singleline("0".into(), font(t.letters * k, bold), c_any())).size().y / k;
    let all = lay(wrapped(&cell.text, t.letters * k, bold, c_any(), cell.align, (r.width() - 2.0 * t.padding()).max(1.0) * k, usize::MAX));
    let needed = all.size().y / k;
    (needed > line * 1.5 && needed + 6.0 * t.scale > r.height()).then_some(needed + 8.0 * t.scale)
}

/// How wide a cell is on one line, with the space around it.
pub fn needed_width(t: &Table, cell: &Cell, lay: &mut Lay) -> f32 {
    let widest = cell.text.lines().map(|l| lay(LayoutJob::simple_singleline(l.into(), font(t.letters * 4.0, t.is_bold(cell)), c_any())).size().x / 4.0);
    widest.fold(0.0, f32::max) + 2.0 * t.padding() + 2.0
}

fn c_any() -> Color32 {
    Color32::PLACEHOLDER
}

// MARK: - On screen

/// Where points of a page are on the screen: the corner of the page, and points of the
/// screen for one of the page.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub origin: Pos2,
    pub k: f32,
}

impl View {
    pub fn point(&self, t: &Table, p: Pos2) -> Pos2 {
        let (x, y) = t.to_page(p);
        self.origin + vec2(x, y) * self.k
    }

    /// The space a part of a table takes on the screen.
    pub fn rect(&self, t: &Table, r: Rect) -> Rect {
        let r = t.on_page(r);
        Rect::from_min_max(self.origin + r.min.to_vec2() * self.k, self.origin + r.max.to_vec2() * self.k)
    }

    /// A part of the screen in page points.
    pub fn part(&self, screen: Rect) -> Rect {
        Rect::from_min_max(((screen.min - self.origin) / self.k).to_pos2(), ((screen.max - self.origin) / self.k).to_pos2())
    }
}

/// A rectangle with sharp edges where the table is straight, else a turned one.
pub fn filled(t: &Table, v: &View, r: Rect, color: Color32, radii: [f32; 4]) -> Shape {
    if t.angle.abs() < 1e-4 {
        let radius = |i: usize| (radii[i] * v.k).round().min(255.0) as u8;
        let round = CornerRadius { nw: radius(0), ne: radius(1), se: radius(2), sw: radius(3) };
        return RectShape::filled(v.rect(t, r), round, color).into();
    }
    let mut points = Vec::new();
    for (i, (corner, from)) in [(r.left_top(), 180.0_f32), (r.right_top(), 270.0), (r.right_bottom(), 0.0), (r.left_bottom(), 90.0)].into_iter().enumerate() {
        let q = radii[i];
        if q <= 0.0 {
            points.push(v.point(t, corner));
            continue;
        }
        let middle = corner + (r.center() - corner) / (r.center() - corner).abs() * q;
        points.extend((0..=4).map(|s| (from + 22.5 * s as f32).to_radians()).map(|a| v.point(t, middle + Vec2::angled(a) * q)));
    }
    Shape::convex_polygon(points, color, Stroke::NONE)
}

/// A frame inside a rectangle of the table, `width` points of the screen wide.
pub fn framed(t: &Table, v: &View, r: Rect, width: f32, color: Color32) -> Shape {
    if t.angle.abs() < 1e-4 {
        return RectShape::stroke(v.rect(t, r), 1.0, Stroke::new(width, color), egui::StrokeKind::Inside).into();
    }
    let r = r.shrink(width / v.k / 2.0);
    Shape::closed_line([r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].map(|p| v.point(t, p)).to_vec(), Stroke::new(width, color))
}

/// Adds the shapes of a table on a page seen in `clip` (points of the screen).
#[allow(clippy::too_many_arguments)]
pub fn draw(t: &Table, colors: &Colors, seen: Seen, v: &View, clip: Rect, opacity: f32, ctx: &egui::Context, out: &mut Vec<ClippedShape>) {
    if !v.rect(t, t.outline(seen.heads).expand(60.0 * t.scale)).intersects(clip) {
        return;
    }
    let pixel = 1.0 / ctx.pixels_per_point();
    let straight = t.angle.abs() < 1e-4;
    let snap = |x: f32| (x / pixel).round() * pixel;
    let all = pieces(t, colors, seen, v.part(clip), v.k, &mut |job| ctx.fonts_mut(|f| f.layout_job(job)));
    for piece in all {
        let mut part = clip;
        let mut shape: Shape = match piece {
            Piece::Fill(r, color, radii) => filled(t, v, r, color, radii),
            Piece::Line(a, b, w, color) => {
                let (a, b, w) = (v.point(t, a), v.point(t, b), (w * v.k).max(pixel * 0.75));
                if !straight {
                    Shape::line_segment([a, b], Stroke::new(w, color))
                } else {
                    // On whole pixels, all of the same width.
                    let (w, color) = if w < pixel { (pixel, color.gamma_multiply(w / pixel)) } else { (snap(w), color) };
                    let r = if (a.y - b.y).abs() < (a.x - b.x).abs() {
                        Rect::from_min_size(pos2(a.x, snap(a.y - w / 2.0)), vec2(b.x - a.x, w))
                    } else {
                        Rect::from_min_size(pos2(snap(a.x - w / 2.0), a.y), vec2(w, b.y - a.y))
                    };
                    RectShape::filled(r, 0.0, color).into()
                }
            }
            Piece::Border(r, round, w, color) => {
                let stroke = Stroke::new((w * v.k).max(pixel), color);
                if straight {
                    RectShape::stroke(v.rect(t, r), round * v.k, stroke, egui::StrokeKind::Middle).into()
                } else {
                    match filled(t, v, r, Color32::TRANSPARENT, [round; 4]) {
                        Shape::Path(p) => Shape::closed_line(p.points, stroke),
                        other => other,
                    }
                }
            }
            Piece::Text { at, galley, clip: inside, .. } => {
                if let Some(r) = inside.filter(|_| straight) {
                    part = part.intersect(v.rect(t, r));
                }
                TextShape::new(v.point(t, at), galley, Color32::BLACK).with_angle(t.angle).into()
            }
        };
        if opacity < 1.0 {
            egui::epaint::shape_transform::adjust_colors(&mut shape, move |c| *c = c.gamma_multiply(opacity));
        }
        out.push(ClippedShape { clip_rect: part, shape, transform_after_tessellation: Default::default() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_are_found_where_they_are() {
        let mut t = Table::blank(4, 3, 300.0, "p", (50.0, 60.0), "T");
        assert_eq!(t.place_at((50.0 + 150.0, 60.0 + 30.0)), At { row: 1, column: 1 });
        // Outside, the nearest one.
        assert_eq!(t.place_at((0.0, 0.0)), At { row: 0, column: 0 });
        assert_eq!(t.place_at((900.0, 900.0)), At { row: 3, column: 2 });
        assert!(t.contains((51.0, 61.0), 0.0) && !t.contains((49.0, 61.0), 0.0) && t.contains((49.0, 61.0), 2.0));
        assert_eq!(At { row: 2, column: 27 }.name(), "AB3");
        // Turned, points go there and back.
        t.angle = 0.7;
        let p = t.to_page(pos2(150.0, 30.0));
        assert_eq!(t.place_at(p), At { row: 1, column: 1 });
        assert!((t.from_page(p) - pos2(150.0, 30.0)).length() < 0.01);
    }

    #[test]
    fn lines_shown_before_they_are_there_push_the_totals() {
        let mut t = Table::blank(4, 2, 200.0, "p", (0.0, 0.0), "T");
        t.rows[3].role = Role::Footer;
        let cell = |row: usize| Cell { row, column: 0, text: row.to_string(), error: None, formula: false, align: TextAlign::Left, bold: false };
        t.cells = Arc::new((0..4).map(cell).collect());
        let more = t.clone().with_more(false, 2);
        assert_eq!((more.rows.len(), more.footer_rows()), (6, 1));
        assert_eq!(more.cell(At { row: 5, column: 0 }).unwrap().text, "3");
        let less = t.clone().with_more(false, -1);
        assert_eq!(less.cells.iter().map(|c| (c.row, c.text.as_str())).collect::<Vec<_>>(), [(0, "0"), (1, "1"), (2, "3")]);
        assert_eq!(less.size().y, 3.0 * ROW);
        // One always stays.
        assert_eq!(t.clone().with_more(false, -9).rows.len(), 4);
    }
}
