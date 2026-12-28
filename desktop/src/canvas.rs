//! An open notebook on screen: its pages one below the other, and what pens,
//! mice and fingers do to them.

use crate::config::Drawing;
use crate::gfx::{Draw, Gfx, GpuMesh, Place};
use crate::tools::{Kind, TextStyle, Tools};
use notation_core::geometry::Affine;
use notation_core::notebook::{HANDLE_RADIUS, PageInfo, ROTATE_HANDLE_OFFSET, SELECTION_PADDING};
use notation_core::{Color, Eraser, Mesh, Notebook, RawSample, TextBox, TextFrame, mesh};
use crate::pdf::{self, PageKey};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::Sender;

pub mod tables;

/// Page points around and between pages.
const GAP: f32 = 24.0;
/// Times the size where the pages fill the window.
const ZOOM: std::ops::RangeInclusive<f32> = 0.2..=12.0;
/// A mouse has no pressure: this gives the nominal width of the pen.
const MOUSE_PRESSURE: f32 = 0.12;
/// Held still this long (seconds) within so many points, a stroke becomes a clean shape.
const HOLD: f64 = 0.55;
const HOLD_REACH: f32 = 3.0;
/// A second finger this soon after the first means scrolling, not writing (seconds).
const SECOND_FINGER: f64 = 0.3;
/// Fingers lifted this soon (seconds), and moved less than so many screen points, tapped.
const FINGER_TAP: f64 = 0.35;
const TAP_REACH: f32 = 12.0;
/// Screen points kept around the cursor of a text being written.
const CURSOR_ROOM: f32 = 24.0;
/// Changes are written to the file once there are none for this long.
const SAVE_AFTER: f64 = 0.6;
/// Text being written goes in the notebook when nothing was typed for this long.
const TEXT_SAVE_AFTER: f64 = 1.5;
/// Screen points: a lasso shorter than this is a tap, which takes what it touches.
const TAP: f32 = 4.0;
/// Screen points around a point that reach what is there.
const REACH: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    Pen,
    /// The other end of the pen, or the pen with its button held.
    Eraser,
    Mouse,
    Finger(usize),
}

/// Where a pointer is, in pixels of the window, and how it is held.
#[derive(Clone, Copy, Debug)]
pub struct Touch {
    pub source: Source,
    pub x: f32,
    pub y: f32,
    pub pressure: Option<f32>,
    /// Radians: from the screen, and around it.
    pub altitude: f32,
    pub azimuth: f32,
    /// Seconds.
    pub time: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

enum Gesture {
    Ink { page: usize, still: (f32, f32), since: f64, tried: bool },
    /// `changed`: it took something away already.
    Erase { page: usize, last: (f32, f32), radius: f32, partial: bool, changed: bool },
    /// Page points.
    Lasso { page: usize, points: Vec<(f32, f32)> },
    Drag { drag: Drag, start: (f32, f32) },
    Table(tables::Take),
}

/// What part of the selection is taken.
#[derive(Clone, Copy)]
enum Drag {
    Move,
    /// Around the opposite corner.
    Scale((f32, f32)),
    /// Around the middle.
    Rotate((f32, f32)),
}

/// Fingers that may be tapping: one writes a text, two undo, three redo.
struct Tap {
    since: f64,
    /// Where each came down (pixels), also those that lifted already.
    fingers: Vec<(usize, (f32, f32))>,
    /// Before they moved it.
    view: Place,
    /// How a text would look, with the tool for it.
    text: Option<TextStyle>,
    /// With the tool for tables: chooses a cell.
    table: bool,
}

/// A text box being written in.
pub struct Editing {
    pub text: TextBox,
    /// Made now: its width follows what is written, up to `room` (page points).
    pub fresh: bool,
    pub room: f32,
    /// When it was last changed and not put in the notebook yet.
    pub changed: Option<f64>,
    /// Letters selected in it (from, to); the same where the cursor is.
    pub range: (usize, usize),
    /// The cursor, the size of the window and what the bar covered when the cursor was last
    /// brought in sight.
    seen: Option<(usize, usize, (f32, f32), f32)>,
}

pub struct Canvas {
    /// Dialogs belong to one opening, even if the same notebook is reopened.
    pub session: String,
    pub notebook: Notebook,
    pub id: String,
    pub title: String,
    pub cover: notation_core::Cover,
    pub pages: Vec<PageInfo>,
    /// Where the pages are, in page points.
    pub frames: Vec<Frame>,
    /// From those to pixels.
    pub view: Place,
    size: (f32, f32),
    /// Pixels per point of the screen.
    pixels: f32,
    /// Pixels taken on each side by what is around the pages: left, top, right, bottom.
    around: [f32; 4],
    /// Pixels from the top covered by the bar and by what opens under it, over the pages.
    covered: f32,
    gesture: Option<(Source, Gesture)>,
    reload_pending: bool,
    /// When the gesture began, and where its pointer was last (pixels).
    started: f64,
    last_at: (f32, f32),
    pub drawing: Drawing,
    secure: bool,
    fingers: Vec<(usize, (f32, f32))>,
    /// Of the fingers, pixels per second; goes on when they lift.
    speed: (f32, f32),
    moved: f64,
    tap: Option<Tap>,
    hover: Option<Touch>,
    active: Option<Arc<GpuMesh>>,
    active_changed: bool,
    meshes: HashMap<String, (u64, Option<Arc<GpuMesh>>)>,
    papers: HashMap<String, Option<Arc<GpuMesh>>>,
    edited: Option<f64>,
    pub error: Option<String>,
    /// Applied to the selection while it is dragged.
    pub live: Affine,
    selected_page: Option<String>,
    selection_dirty: bool,
    selection_mesh: Option<Arc<GpuMesh>>,
    pub editing: Option<Editing>,
    /// With all pages shown small: where each is, and what of it is in sight, in pixels.
    pub thumbnails: Vec<(usize, [f32; 4], [f32; 4])>,
    /// Where pictures of imported pages are asked for.
    pub documents: Option<Sender<pdf::Job>>,
    /// Pictures of imported pages, by page.
    pictures: HashMap<String, Picture>,
    /// Pages whose small picture waits for that of the document.
    waited: HashSet<String>,
    /// The page to show once the window size is known.
    pub go_to: Option<usize>,
    /// The search bar is open.
    pub search: Option<crate::search::Search>,
    /// The tables, and the one in use.
    pub sheet: tables::Sheet,
    /// The table selected alone, while its ink is moved with it.
    inked: Option<String>,
}

/// The picture of an imported page, and the one asked for.
#[derive(Default)]
struct Picture {
    shown: Option<(PageKey, (f32, f32), (u32, u32), Arc<GpuMesh>)>,
    asked: Option<(PageKey, (f32, f32), (u32, u32))>,
}

impl Canvas {
    pub fn new(notebook: Notebook) -> Canvas {
        let mut c = Canvas {
            session: crate::config::uuid(),
            notebook,
            id: String::new(),
            title: String::new(),
            cover: Default::default(),
            pages: Vec::new(),
            frames: Vec::new(),
            view: Place { scale: 0.0, x: 0.0, y: 0.0 },
            size: (0.0, 0.0),
            pixels: 1.0,
            around: [0.0; 4],
            covered: 0.0,
            gesture: None,
            reload_pending: false,
            started: 0.0,
            last_at: (0.0, 0.0),
            drawing: Drawing::default(),
            secure: false,
            fingers: Vec::new(),
            speed: (0.0, 0.0),
            moved: 0.0,
            tap: None,
            hover: None,
            active: None,
            active_changed: false,
            meshes: HashMap::new(),
            papers: HashMap::new(),
            edited: None,
            error: None,
            live: Affine::IDENTITY,
            selected_page: None,
            selection_dirty: false,
            selection_mesh: None,
            editing: None,
            thumbnails: Vec::new(),
            documents: None,
            pictures: HashMap::new(),
            waited: HashSet::new(),
            search: None,
            go_to: None,
            sheet: tables::Sheet::new(crate::lang::locale()),
            inked: None,
        };
        c.secure = notation_core::store::read_manifest(c.notebook.dir()).is_ok_and(|m| m.secure);
        // The list reads it in clear while it is locked.
        if c.secure {
            c.notebook.update_listing();
        }
        c.refresh();
        c
    }

    /// Encrypted: it is closed when secure notes lock.
    pub fn is_secure(&self) -> bool {
        self.secure
    }

    /// After any change to the notebook.
    fn refresh(&mut self) {
        if let Some(s) = &mut self.search {
            s.dirty = true;
        }
        let info = self.notebook.info();
        self.id = info.id;
        self.title = info.title;
        self.cover = info.cover;
        self.pages = info.pages;
        let widest = self.pages.iter().map(|p| p.paper.width).fold(0.0, f32::max);
        let mut y = GAP;
        self.frames = self
            .pages
            .iter()
            .map(|p| {
                let f = Frame { x: GAP + (widest - p.paper.width) / 2.0, y, width: p.paper.width, height: p.paper.height };
                y += f.height + GAP;
                f
            })
            .collect();
        let pages = &self.pages;
        self.meshes.retain(|id, _| pages.iter().any(|p| p.id == *id));
        self.refresh_tables();
    }

    pub fn edited(&mut self, time: f64) {
        self.edited = Some(time);
        self.refresh();
    }

    /// Puts the pages of a document after the page in sight, and goes to the first.
    pub fn insert_pdf(&mut self, source: &std::path::Path, time: f64) -> Result<(), String> {
        self.finish_text(time);
        self.close_table();
        self.clear_selection();
        let bytes = std::fs::read(source).map_err(|_| "The PDF could not be read.".to_string())?;
        let sizes = pdf::page_sizes(bytes)?;
        let asset = format!("assets/{}.pdf", crate::config::uuid());
        notation_core::vault::add_asset(self.notebook.dir(), &asset, source).map_err(|_| "The PDF could not be read.".to_string())?;
        let after = self.pages.get(self.shown_page()).map(|p| p.id.clone());
        let ids = self.notebook.insert_document_pages(after.as_deref(), &asset, &sizes);
        self.edited(time);
        self.save();
        if let Some(i) = ids.first().and_then(|first| self.pages.iter().position(|p| &p.id == first)) {
            self.show_page(i);
        }
        Ok(())
    }

    /// Keep the canvas alive if an ordinary close would discard unsaved edits.
    pub fn prepare_close(&mut self, time: f64) -> bool {
        self.finish_text(time);
        self.close_table();
        self.clear_selection();
        self.save();
        !self.notebook.has_pending()
    }

    pub fn save(&mut self) {
        self.edited = None;
        if self.notebook.has_pending() {
            self.error = self.notebook.flush().err().map(|e| e.to_string());
        }
    }

    /// Takes what other devices wrote; not in the middle of a stroke.
    pub fn reload(&mut self) {
        // The watcher already consumed this change. A second scan need not
        // produce another notification, so keep it until the gesture ends.
        self.reload_pending = self.gesture.is_some();
        if self.reload_pending { return; }
        if let Some(s) = &mut self.search {
            s.package_changed();
        }
        match self.notebook.reload() {
            Ok(true) => self.refresh(),
            Ok(false) => {}
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    pub fn undo(&mut self, back: bool, time: f64) {
        // What is being typed in a cell goes first, and nothing else.
        if self.gesture.is_some() || back && self.revert_cell() {
            return;
        }
        self.finish_text(time);
        self.clear_selection();
        if if back { self.notebook.undo() } else { self.notebook.redo() } {
            self.edited(time);
        }
    }

    // MARK: - View

    fn document(&self) -> (f32, f32) {
        let widest = self.frames.iter().map(|f| f.width).fold(0.0, f32::max);
        (widest + 2.0 * GAP, self.frames.last().map_or(0.0, |f| f.y + f.height + GAP))
    }

    /// Where the pages are seen: left, top, right and bottom, pixels.
    fn room(&self) -> [f32; 4] {
        let [left, top, right, bottom] = self.around;
        [left, top, (self.size.0 - right).max(left + 1.0), (self.size.1 - bottom).max(top + 1.0)]
    }

    /// Scale where the pages fill the width they have, within reason.
    fn fit(&self) -> f32 {
        let [left, _, right, _] = self.room();
        ((right - left) / self.document().0.max(1.0)).clamp(0.1, 1.8 * self.pixels)
    }

    pub fn zoom(&self) -> f32 {
        self.view.scale / self.fit()
    }

    /// What is around the pages changed: the same place stays at the top.
    pub fn set_around(&mut self, around: [f32; 4]) {
        self.lay(self.size, self.pixels, around);
    }

    /// What opens over the pages does not move them, but the cursor stays below it.
    pub fn set_covered(&mut self, covered: f32) {
        self.covered = covered;
    }

    pub fn resize(&mut self, size: (f32, f32), pixels: f32) {
        self.lay(size, pixels, self.around);
    }

    fn lay(&mut self, size: (f32, f32), pixels: f32, around: [f32; 4]) {
        if self.size == size && self.pixels == pixels && self.around == around {
            return;
        }
        let first = self.view.scale == 0.0;
        // The same place stays at the top, at the same size relative to the window.
        let scale = self.view.scale.max(1e-6);
        let [_, was_top, ..] = self.room();
        let (zoom, top, middle) = (if first { 1.0 } else { self.zoom() }, (was_top - self.view.y) / scale, (self.middle().0 - self.view.x) / scale);
        (self.size, self.pixels, self.around) = (size, pixels, around);
        // The window is not there yet.
        if size.0 <= 0.0 {
            return;
        }
        self.view.scale = self.fit() * zoom;
        if first {
            self.show_whole_width();
            if let Some(page) = self.go_to.take() {
                self.show_page(page);
            }
        } else {
            self.view.x = self.middle().0 - middle * self.view.scale;
            self.view.y = self.around[1] - top * self.view.scale;
        }
        self.keep_in_sight();
    }

    /// Back to where the pages fill the window.
    pub fn show_whole_width(&mut self) {
        let top = self.around[1];
        let y = (top - self.view.y) / self.view.scale;
        let first = !y.is_finite() || self.view.y == 0.0;
        self.view.scale = self.fit();
        self.view.x = self.middle().0 - self.document().0 * self.view.scale / 2.0;
        self.view.y = if first { top } else { top - y * self.view.scale };
        self.keep_in_sight();
    }

    /// Pages go anywhere, but some of them stays in the window.
    fn keep_in_sight(&mut self) {
        let (w, h) = self.document();
        let [left, top, right, bottom] = self.room();
        let keep = |at: f32, length: f32, from: f32, to: f32| {
            let rest = ((to - from) * 0.35).min(length);
            let least = from + rest - length;
            at.clamp(least, (to - rest).max(least))
        };
        self.view.x = keep(self.view.x, w * self.view.scale, left, right);
        self.view.y = keep(self.view.y, h * self.view.scale, top, bottom);
    }

    pub fn pan(&mut self, dx: f32, dy: f32) {
        self.view.x += dx;
        self.view.y += dy;
        self.keep_in_sight();
    }

    /// The point under `at` stays there.
    pub fn zoom_by(&mut self, factor: f32, at: (f32, f32)) {
        let fit = self.fit();
        let scale = (self.view.scale * factor).clamp(fit * ZOOM.start(), fit * ZOOM.end());
        let k = scale / self.view.scale;
        self.view = Place { scale, x: at.0 - (at.0 - self.view.x) * k, y: at.1 - (at.1 - self.view.y) * k };
        self.keep_in_sight();
    }

    pub fn middle(&self) -> (f32, f32) {
        let [left, top, right, bottom] = self.room();
        ((left + right) / 2.0, (top + bottom) / 2.0)
    }

    /// Page in the middle of the window.
    pub fn shown_page(&self) -> usize {
        let y = (self.middle().1 - self.view.y) / self.view.scale;
        self.frames.iter().position(|f| y < f.y + f.height + GAP / 2.0).unwrap_or(self.frames.len().saturating_sub(1))
    }

    pub fn show_page(&mut self, i: usize) {
        if let Some(f) = self.frames.get(i) {
            self.view.y = self.around[1] - (f.y - GAP) * self.view.scale;
            self.keep_in_sight();
        }
    }

    pub fn page_at(&self, x: f32, y: f32) -> Option<usize> {
        let (x, y) = ((x - self.view.x) / self.view.scale, (y - self.view.y) / self.view.scale);
        self.frames.iter().position(|f| x >= f.x && x <= f.x + f.width && y >= f.y && y <= f.y + f.height)
    }

    /// Screen points per page point.
    fn points(&self) -> f32 {
        self.view.scale / self.pixels
    }

    pub fn on_page(&self, i: usize, x: f32, y: f32) -> (f32, f32) {
        let f = &self.frames[i];
        ((x - self.view.x) / self.view.scale - f.x, (y - self.view.y) / self.view.scale - f.y)
    }

    fn sample(&self, page: usize, t: &Touch) -> RawSample {
        let (x, y) = self.on_page(page, t.x, t.y);
        let pressure = t.pressure.unwrap_or(MOUSE_PRESSURE);
        RawSample { x, y, pressure, altitude: t.altitude, azimuth: t.azimuth, timestamp: t.time }
    }

    // MARK: - Input

    pub fn is_busy(&self) -> bool {
        self.gesture.is_some()
    }

    pub fn press(&mut self, t: Touch, tools: &Tools) {
        self.sheet.time = t.time;
        self.speed = (0.0, 0.0);
        if let Source::Finger(id) = t.source {
            // Text is written where a finger taps: until it lifts it may be scrolling. Outside the
            // pages there is nothing to write on.
            // Cells too are chosen by a tap; what is taken of the table in use moves.
            let on = self.page_at(t.x, t.y);
            let writes = if tools.kind == Kind::Table { self.table_takes_finger(on.unwrap_or(self.shown_page()), &t) } else { self.drawing.finger_draws && tools.kind != Kind::Text && on.is_some() };
            if !writes || self.gesture.is_some() || !self.fingers.is_empty() {
                match self.gesture {
                    // Two fingers scroll: the first one was not writing.
                    Some((Source::Finger(first), _)) if t.time - self.started < SECOND_FINGER => {
                        self.cancel_gesture(t.time);
                        self.fingers = vec![(first, self.last_at), (id, (t.x, t.y))];
                        self.tap = Some(Tap { since: self.started, fingers: self.fingers.clone(), view: self.view, text: None, table: false });
                        self.moved = t.time;
                    }
                    // A hand resting on the screen while the pen writes.
                    None => {
                        if self.fingers.is_empty() {
                            let text = (tools.kind == Kind::Text).then(|| tools.text.clone());
                            self.tap = Some(Tap { since: t.time, fingers: Vec::new(), view: self.view, text, table: tools.kind == Kind::Table });
                        }
                        self.fingers.push((id, (t.x, t.y)));
                        self.tap.iter_mut().for_each(|tap| tap.fingers.push((id, (t.x, t.y))));
                        self.moved = t.time;
                    }
                    _ => {}
                }
                return;
            }
        }
        self.fingers.clear();
        self.tap = None;
        self.hover = None;
        if self.gesture.is_none() && Self::is_table_tool(tools, t.source) {
            self.finish_text(t.time);
            if let Some(g) = self.press_table(self.page_at(t.x, t.y), &t) {
                self.gesture = Some((t.source, g));
                (self.started, self.last_at) = (t.time, (t.x, t.y));
            }
            return;
        }
        let Some(page) = self.page_at(t.x, t.y).filter(|_| self.gesture.is_none()) else {
            if self.gesture.is_none() {
                self.finish_text(t.time);
            }
            return;
        };
        if t.source != Source::Eraser && tools.kind == Kind::Text {
            let p = self.on_page(page, t.x, t.y);
            return self.write_at(page, p, &tools.text, t.time);
        }
        self.finish_text(t.time);
        let style = if t.source == Source::Eraser { None } else { tools.ink() };
        let gesture = if t.source != Source::Eraser && tools.kind == Kind::Lasso {
            let p = self.on_page(page, t.x, t.y);
            match self.grab(page, p) {
                Some(drag) => {
                    // What is drawn on the only table selected goes with it.
                    self.inked = self.take_ink();
                    Gesture::Drag { drag, start: p }
                }
                None => Gesture::Lasso { page, points: vec![p] },
            }
        } else if let Some(style) = style {
            self.notebook.begin_stroke(&self.pages[page].id, style);
            self.notebook.add_samples(&[self.sample(page, &t)]);
            self.active_changed = true;
            Gesture::Ink { page, still: (t.x, t.y), since: t.time, tried: false }
        } else {
            self.notebook.begin_group();
            // On the point of a pen the eraser is the one chosen; its own end is a whole eraser too.
            Gesture::Erase { page, last: self.on_page(page, t.x, t.y), radius: tools.eraser() * self.pixels / self.view.scale, partial: tools.partial, changed: false }
        };
        self.gesture = Some((t.source, gesture));
        (self.started, self.last_at) = (t.time, (t.x, t.y));
        self.moved(t);
    }

    pub fn moved(&mut self, t: Touch) {
        self.sheet.time = t.time;
        if let Source::Finger(id) = t.source {
            if self.gesture.as_ref().is_none_or(|g| g.0 != t.source) {
                return self.finger_moved(id, &t);
            }
        }
        let Some((source, mut gesture)) = self.gesture.take() else {
            self.hover = Some(t);
            return;
        };
        if source == t.source {
            self.last_at = (t.x, t.y);
            match &mut gesture {
                Gesture::Ink { page, still, since, .. } => {
                    if (t.x - still.0).hypot(t.y - still.1) > HOLD_REACH * self.pixels {
                        (*still, *since) = ((t.x, t.y), t.time);
                    }
                    self.notebook.add_samples(&[self.sample(*page, &t)]);
                    self.active_changed = true;
                }
                Gesture::Erase { page, last, radius, partial, changed } => {
                    let p = self.on_page(*page, t.x, t.y);
                    if self.notebook.erase(&self.pages[*page].id, Eraser { a: *last, b: p, radius: *radius }, *partial) {
                        *changed = true;
                        self.edited(t.time);
                    }
                    *last = p;
                    self.hover = Some(t);
                }
                Gesture::Lasso { page, points } => {
                    let p = self.on_page(*page, t.x, t.y);
                    if points.last().is_none_or(|q| (q.0 - p.0).hypot(q.1 - p.1) * self.points() > 1.5) {
                        points.push(p);
                    }
                }
                Gesture::Drag { drag, start } => {
                    if let Some(page) = self.selection_index() {
                        let p = self.on_page(page, t.x, t.y);
                        self.live = transform(*drag, *start, p);
                        self.notebook.set_selection_transform(self.live);
                        self.selection_dirty = true;
                    }
                }
                Gesture::Table(take) => self.drag_table(take, &t),
            }
        }
        self.gesture = Some((source, gesture));
    }

    /// True if it was erasing.
    pub fn release(&mut self, t: Touch) -> bool {
        self.sheet.time = t.time;
        let is_gesture = self.gesture.as_ref().is_some_and(|g| g.0 == t.source);
        if let (Source::Finger(id), false) = (t.source, is_gesture) {
            self.fingers.retain(|f| f.0 != id);
            // Held still before lifting: nothing goes on.
            if t.time - self.moved > 0.08 || !self.fingers.is_empty() {
                self.speed = (0.0, 0.0);
            }
            if self.fingers.is_empty() {
                if let Some(tap) = self.tap.take().filter(|tap| t.time - tap.since < FINGER_TAP) {
                    self.tapped(tap, t.time);
                }
            }
            return false;
        }
        if !is_gesture {
            return false;
        }
        // Lifting is not a point of the stroke: its pressure is none.
        match self.gesture.take() {
            Some((_, Gesture::Ink { .. })) => {
                self.notebook.end_stroke();
                self.active = None;
                self.active_changed = false;
                self.edited(t.time);
            }
            Some((_, Gesture::Erase { .. })) => {
                self.notebook.end_group();
                self.edited(t.time);
                return true;
            }
            Some((_, Gesture::Lasso { page, points })) => {
                let id = self.pages[page].id.clone();
                let length: f32 = points.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum();
                if length * self.points() < TAP {
                    let reach = REACH / self.points();
                    if !self.notebook.select_at(&id, points[0], reach, false) {
                        self.notebook.clear_selection();
                    }
                } else {
                    self.notebook.select_lasso(&id, &points, false);
                }
                self.selection_changed();
            }
            Some((_, Gesture::Drag { .. })) => {
                self.live = Affine::IDENTITY;
                if self.notebook.commit_selection_transform() {
                    self.edited(t.time);
                }
                self.leave_ink();
                self.selection_changed();
            }
            Some((_, Gesture::Table(take))) => self.drop_table(take, &t),
            None => {}
        }
        false
    }

    fn tapped(&mut self, tap: Tap, time: f64) {
        (self.view, self.speed) = (tap.view, (0.0, 0.0));
        if let (true, &[(_, (x, y))]) = (tap.table, tap.fingers.as_slice()) {
            return self.tap_table(x, y, time);
        }
        match (tap.fingers.as_slice(), tap.text) {
            (&[(_, (x, y))], Some(style)) => match self.page_at(x, y) {
                Some(page) => self.write_at(page, self.on_page(page, x, y), &style, time),
                None => self.finish_text(time),
            },
            ([_, _], _) => self.undo(true, time),
            ([_, _, _], _) => self.undo(false, time),
            _ => {}
        }
    }

    /// What a finger began was the start of scrolling: it is taken back.
    fn cancel_gesture(&mut self, time: f64) {
        match self.gesture.take() {
            Some((_, Gesture::Ink { .. })) => {
                self.notebook.cancel_stroke();
                self.active = None;
                self.active_changed = false;
            }
            Some((_, Gesture::Erase { changed, .. })) => {
                self.notebook.end_group();
                if changed {
                    self.notebook.undo();
                    self.edited(time);
                }
            }
            Some((_, Gesture::Lasso { .. })) => {}
            Some((_, Gesture::Drag { .. })) => {
                self.live = Affine::IDENTITY;
                self.notebook.set_selection_transform(Affine::IDENTITY);
                self.leave_ink();
                self.selection_changed();
            }
            Some((_, Gesture::Table(_))) => self.cancel_take(),
            None => {}
        }
    }

    /// Only the table is selected again.
    fn leave_ink(&mut self) {
        if let Some(id) = self.inked.take() {
            self.notebook.select_table(&id);
        }
    }

    /// The system took the pointer away, or it went out of reach.
    pub fn leave(&mut self, source: Source, time: f64) {
        self.hover = None;
        match source {
            _ if matches!(&self.gesture, Some((s, Gesture::Table(_))) if *s == source) => self.cancel_gesture(time),
            _ if self.gesture.as_ref().is_some_and(|g| g.0 == source) => {
                self.release(Touch { source, x: 0.0, y: 0.0, pressure: None, altitude: 0.0, azimuth: 0.0, time });
            }
            Source::Finger(id) => {
                self.fingers.retain(|f| f.0 != id);
                self.tap = None;
            }
            _ => {}
        }
    }

    /// The pen is near: fingers on the screen are the hand that holds it.
    pub fn drop_fingers(&mut self) {
        self.fingers.clear();
        self.tap = None;
        self.speed = (0.0, 0.0);
    }

    fn finger_moved(&mut self, id: usize, t: &Touch) {
        let Some(i) = self.fingers.iter().position(|f| f.0 == id) else { return };
        let reach = TAP_REACH * self.pixels;
        let stays = |tap: &Tap| tap.fingers.iter().all(|f| f.0 != id || (t.x - f.1.0).hypot(t.y - f.1.1) < reach);
        self.tap = self.tap.take().filter(stays);
        let grip = |f: &[(usize, (f32, f32))]| {
            let n = f.len() as f32;
            let c = f.iter().fold((0.0, 0.0), |a, (_, p)| (a.0 + p.0 / n, a.1 + p.1 / n));
            (c, f.iter().map(|(_, p)| (p.0 - c.0).hypot(p.1 - c.1)).sum::<f32>() / n)
        };
        let (from, spread) = grip(&self.fingers);
        self.fingers[i].1 = (t.x, t.y);
        let (to, spread_now) = grip(&self.fingers);
        if self.fingers.len() > 1 && spread > 1.0 {
            self.zoom_by(spread_now / spread, from);
        }
        let d = (to.0 - from.0, to.1 - from.1);
        self.pan(d.0, d.1);
        let dt = (t.time - self.moved) as f32;
        if dt > 0.001 {
            let k = (dt / 0.05).min(1.0);
            self.speed = (self.speed.0 + (d.0 / dt - self.speed.0) * k, self.speed.1 + (d.1 / dt - self.speed.1) * k);
            self.moved = t.time;
        }
    }

    /// What goes on by itself. Returns in how many seconds to be called again, if at all.
    pub fn tick(&mut self, time: f64) -> Option<f64> {
        self.sheet.time = time;
        if self.reload_pending && self.gesture.is_none() { self.reload(); }
        let mut next: Option<f64> = None;
        let mut wait = |s: f64| next = Some(next.map_or(s, |n: f64| n.min(s)));
        if let Some((_, Gesture::Ink { since, tried, .. })) = &mut self.gesture {
            if !*tried && self.drawing.shapes {
                let left = *since + HOLD - time;
                if left <= 0.0 {
                    *tried = true;
                    self.active_changed |= self.notebook.snap_active_stroke();
                } else {
                    wait(left);
                }
            }
        }
        if self.fingers.is_empty() && self.speed.0.hypot(self.speed.1) > 20.0 * self.pixels {
            let dt = ((time - self.moved) as f32).clamp(0.0, 0.05);
            self.pan(self.speed.0 * dt, self.speed.1 * dt);
            let k = (-dt * 3.2).exp();
            self.speed = (self.speed.0 * k, self.speed.1 * k);
            self.moved = time;
            wait(0.0);
        }
        if let Some(changed) = self.editing.as_ref().and_then(|e| e.changed) {
            let left = changed + TEXT_SAVE_AFTER - time;
            if left <= 0.0 { self.save_text(time) } else { wait(left) }
        }
        if let Some(edited) = self.edited.filter(|_| self.gesture.is_none()) {
            let left = edited + SAVE_AFTER - time;
            if left <= 0.0 { self.save() } else { wait(left) }
        }
        next
    }

    // MARK: - Selection

    pub fn selection_index(&self) -> Option<usize> {
        let id = self.notebook.selection_page()?;
        self.pages.iter().position(|p| p.id == id)
    }

    pub fn has_selection(&self) -> bool {
        self.notebook.selection_count() > 0
    }

    /// After the selection changed: its strokes leave or join the page.
    pub fn selection_changed(&mut self) {
        let now = self.notebook.selection_page().map(str::to_owned);
        for id in [self.selected_page.take(), now.clone()].into_iter().flatten() {
            self.meshes.remove(&id);
        }
        self.selected_page = now;
        self.selection_dirty = true;
    }

    pub fn clear_selection(&mut self) {
        if self.notebook.selection_page().is_some() {
            self.notebook.clear_selection();
            self.selection_changed();
        }
    }

    /// Bounds of the selection as it is shown, in pixels.
    pub fn selection_frame(&self) -> Option<[f32; 4]> {
        let page = self.selection_index()?;
        let b = self.notebook.selection_bounds()?;
        let pad = SELECTION_PADDING / self.points();
        let corners = [(b.min_x - pad, b.min_y - pad), (b.max_x + pad, b.min_y - pad), (b.max_x + pad, b.max_y + pad), (b.min_x - pad, b.max_y + pad)];
        let place = self.place(page);
        let pts: Vec<(f32, f32)> = corners.iter().map(|&c| self.live.apply(c)).map(|(x, y)| (place.x + x * place.scale, place.y + y * place.scale)).collect();
        let (x0, x1) = pts.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)));
        let (y0, y1) = pts.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
        Some([x0, y0, x1 - x0, y1 - y0])
    }

    /// The handle, corner or inside of the selection at a point of a page.
    fn grab(&self, page: usize, p: (f32, f32)) -> Option<Drag> {
        if self.selection_index() != Some(page) {
            return None;
        }
        let b = self.notebook.selection_bounds()?;
        let z = self.points();
        let pad = SELECTION_PADDING / z;
        let (x0, y0, x1, y1) = (b.min_x - pad, b.min_y - pad, b.max_x + pad, b.max_y + pad);
        let reach = HANDLE_RADIUS * 2.2 / z;
        let near = |q: (f32, f32)| (p.0 - q.0).hypot(p.1 - q.1) < reach;
        let middle = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        if near((middle.0, y0 - ROTATE_HANDLE_OFFSET / z)) {
            return Some(Drag::Rotate(middle));
        }
        let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
        if let Some(i) = corners.iter().position(|c| near(*c)) {
            return Some(Drag::Scale(corners[(i + 2) % 4]));
        }
        (p.0 >= x0 && p.0 <= x1 && p.1 >= y0 && p.1 <= y1).then_some(Drag::Move)
    }

    /// Selects what is at a point (pixels), unless it is selected already. False if nothing is there.
    pub fn take_at(&mut self, x: f32, y: f32) -> bool {
        let Some(page) = self.page_at(x, y) else { return false };
        let p = self.on_page(page, x, y);
        if matches!(self.grab(page, p), Some(Drag::Move)) {
            return true;
        }
        let id = self.pages[page].id.clone();
        self.notebook.clear_selection();
        let found = self.notebook.select_at(&id, p, REACH / self.points(), false);
        self.selection_changed();
        found
    }

    /// Everything on the page in the middle of the window.
    pub fn select_all(&mut self) {
        let Some(page) = self.pages.get(self.shown_page()) else { return };
        let (w, h) = (page.paper.width, page.paper.height);
        let id = page.id.clone();
        self.notebook.select_lasso(&id, &[(-1.0, -1.0), (w + 1.0, -1.0), (w + 1.0, h + 1.0), (-1.0, h + 1.0)], false);
        self.selection_changed();
    }

    pub fn copy(&mut self) -> Option<String> {
        self.inked = self.take_ink();
        let json = self.notebook.selection_json();
        self.leave_ink();
        self.selection_changed();
        json
    }

    /// Asks before, if formulas elsewhere read a table selected; `cut`: they wait for it.
    pub fn delete_selection(&mut self, time: f64, cut: bool) {
        self.sheet.time = time;
        let tables = if cut { Vec::new() } else { self.notebook.selection_table_ids().to_vec() };
        if self.has_selection() {
            self.ask_to_lose(tables, tables::Losing::Selection);
        }
    }

    /// What is drawn on the only table selected goes with it.
    fn take_ink(&mut self) -> Option<String> {
        let id = self.selected_table()?.id.clone();
        self.notebook.select_table_with_ink(&id);
        self.selection_changed();
        Some(id)
    }

    pub fn recolor(&mut self, color: u32, time: f64) {
        if self.notebook.recolor_selection(Color(color)) {
            self.selection_changed();
            self.edited(time);
        }
    }

    /// What was copied, centred at a point (pixels) or else in the middle of the page shown.
    pub fn paste(&mut self, json: &str, at: Option<(f32, f32)>, time: f64) {
        let (page, p) = match at.and_then(|(x, y)| Some((self.page_at(x, y)?, x, y))) {
            Some((page, x, y)) => (page, self.on_page(page, x, y)),
            None => {
                let page = self.shown_page().min(self.pages.len().saturating_sub(1));
                let Some(info) = self.pages.get(page) else { return };
                (page, (info.paper.width / 2.0, info.paper.height / 2.0))
            }
        };
        self.finish_text(time);
        self.close_table();
        self.notebook.clear_selection();
        let id = self.pages[page].id.clone();
        if self.notebook.paste_json(&id, json, p) > 0 {
            self.edited(time);
        }
        self.selection_changed();
    }

    pub fn duplicate(&mut self, time: f64) {
        self.take_ink();
        let (Some(page), Some(json), Some(b)) = (self.selection_index(), self.notebook.selection_json(), self.notebook.selection_bounds()) else { return };
        let id = self.pages[page].id.clone();
        self.notebook.paste_json(&id, &json, ((b.min_x + b.max_x) / 2.0 + 20.0, (b.min_y + b.max_y) / 2.0 + 20.0));
        self.selection_changed();
        self.edited(time);
    }

    /// The selected text boxes, as they are shown.
    pub fn selected_texts(&self) -> Vec<TextBox> {
        let ids = self.notebook.selection_text_ids();
        self.pages.iter().flat_map(|p| &p.texts).filter(|t| ids.contains(&t.id)).cloned().collect()
    }

    /// Changes the selected text boxes, in one step to undo.
    pub fn update_texts(&mut self, change: impl Fn(&TextBox) -> TextBox, time: f64) {
        let texts = self.selected_texts();
        self.notebook.begin_group();
        let mut changed = false;
        for t in &texts {
            changed |= self.notebook.update_text(change(t));
        }
        self.notebook.end_group();
        if changed {
            self.selection_changed();
            self.edited(time);
        }
    }

    // MARK: - Text

    /// The topmost text box at a point of a page.
    pub fn text_at(&self, page: usize, p: (f32, f32)) -> Option<TextBox> {
        let slack = 6.0 / self.points();
        self.pages[page].texts.iter().rev().find(|t| t.frame.contains(p, slack)).cloned()
    }

    /// With the text tool: writes in the box there, or in a new one. While writing, a
    /// tap elsewhere only ends it.
    pub fn write_at(&mut self, page: usize, p: (f32, f32), style: &TextStyle, time: f64) {
        let was = self.editing.is_some();
        self.finish_text(time);
        if let Some(text) = self.text_at(page, p) {
            return self.open_text(text);
        }
        if was {
            return;
        }
        let line = style.size * 1.25;
        let room = (self.pages[page].paper.width - p.0 - 12.0).max(40.0);
        let content = style.content();
        let frame = TextFrame { x: (p.0 * 100.0) as i32, y: ((p.1 - line / 2.0) * 100.0) as i32, width: (room * 100.0) as i32, height: (line * 100.0) as i32, angle: 0 };
        let text = TextBox { id: String::new(), page: self.pages[page].id.clone(), frame, content };
        self.clear_selection();
        self.notebook.begin_group();
        self.editing = Some(Editing { text, fresh: true, room, changed: None, range: (0, 0), seen: None });
    }

    pub fn open_text(&mut self, text: TextBox) {
        self.clear_selection();
        self.notebook.begin_group();
        let room = self.pages.iter().find(|p| p.id == text.page).map_or(200.0, |p| p.paper.width - text.frame.x as f32 / 100.0 - 12.0);
        let end = text.content.text.chars().count();
        self.editing = Some(Editing { text, fresh: false, room, changed: None, range: (end, end), seen: None });
    }

    /// Scrolls as little as needed to have the cursor in sight (x, y, width and height in
    /// pixels), when it moved, or when the room for the pages changed. `at`: the letter it is
    /// before, and how many there are. True if it scrolled.
    pub fn show_cursor(&mut self, cursor: [f32; 4], at: (usize, usize)) -> bool {
        let covered = self.covered.max(self.around[1]);
        let now = Some((at.0, at.1, self.size, covered));
        let Some(e) = self.editing.as_mut().filter(|e| e.seen != now) else { return false };
        e.seen = now;
        let room = CURSOR_ROOM * self.pixels;
        // The start comes first where not all of it fits.
        let by = |from: f32, length: f32, first: f32, last: f32| (last - from - length).min(0.0).max(first - from);
        let [x, y, w, h] = cursor;
        let [left, _, right, bottom] = self.room();
        let (left, right, top, bottom) = (left + room, right - room, covered + room / 2.0, bottom - room);
        let before = (self.view.x, self.view.y);
        self.pan(by(x, w, left, right), by(y, h, top, bottom));
        before != (self.view.x, self.view.y)
    }

    /// Puts what is typed so far in the notebook.
    pub fn save_text(&mut self, time: f64) {
        let Some(e) = &mut self.editing else { return };
        e.changed = None;
        let blank = e.text.content.text.trim().is_empty();
        if e.text.id.is_empty() {
            if blank {
                return;
            }
            match self.notebook.add_text(e.text.clone()) {
                Some(id) => e.text.id = id,
                None => return,
            }
        } else if blank || !self.notebook.update_text(e.text.clone()) {
            return;
        }
        self.edited(time);
    }

    /// Closes the editor; a box left empty is deleted.
    pub fn finish_text(&mut self, time: f64) {
        if self.editing.is_none() {
            return;
        }
        self.save_text(time);
        let Some(e) = self.editing.take() else { return };
        if !e.text.id.is_empty() && e.text.content.text.trim().is_empty() {
            self.notebook.delete_text(&e.text.id);
        }
        self.notebook.end_group();
        self.edited(time);
    }

    /// A tool was chosen: what belongs to another one ends.
    pub fn tool_changed(&mut self, kind: Kind, time: f64) {
        if kind != Kind::Text {
            self.finish_text(time);
        }
        if kind != Kind::Lasso {
            self.clear_selection();
        }
        self.tables_changed_tool(kind);
    }

    // MARK: - Drawing

    fn place(&self, i: usize) -> Place {
        let f = &self.frames[i];
        Place { scale: self.view.scale, x: self.view.x + f.x * self.view.scale, y: self.view.y + f.y * self.view.scale }
    }

    fn paper(&mut self, i: usize, gfx: &Gfx) -> Option<Arc<GpuMesh>> {
        let page = &self.pages[i];
        let p = &crate::page_ui::screen_paper(page, crate::theme::now().sepia);
        let key = format!("{:?} {} {} {:?} {}", page.template, p.width, p.height, p.color, p.spacing);
        self.papers.entry(key).or_insert_with(|| gfx.upload(&mesh::paper_mesh(page.template, p))).clone()
    }

    fn ink(&mut self, i: usize, gfx: &Gfx) -> Option<Arc<GpuMesh>> {
        let page = &self.pages[i];
        if self.meshes.get(&page.id).is_none_or(|m| m.0 != page.revision) {
            let ink = gfx.upload(&self.notebook.page_mesh(&page.id));
            self.meshes.insert(page.id.clone(), (page.revision, ink));
        }
        self.meshes[&page.id].1.clone()
    }

    /// Page `i` alone, `scale` pixels per point, and whether all of it is there. The picture
    /// of a document the window has is used at any size: it is asked for only if there is none.
    /// The ink is apart: tables go between.
    pub fn small(&mut self, i: usize, gfx: &Gfx, scale: f32) -> ([Vec<Draw>; 2], bool) {
        let place = Place { scale, x: 0.0, y: 0.0 };
        let key = self.page_key(i);
        let has = |e: Option<&Picture>| e.and_then(|e| e.shown.as_ref()).filter(|s| Some(&s.0) == key.as_ref()).map(|s| s.3.clone());
        let id = self.pages[i].id.clone();
        let entry = self.pictures.get(&id);
        let mut document = has(entry);
        if key.is_some() && document.is_none() {
            if entry.is_none_or(|e| e.asked.is_none()) {
                document = self.picture(i, scale);
            }
            self.waited.insert(id.clone());
        } else {
            self.waited.remove(&id);
        }
        let is_complete = key.is_none() || document.is_some();
        let draw = |mesh, ink| Draw { mesh, place, ink, clip: None };
        let below = [self.paper(i, gfx), document].into_iter().flatten().map(|m| draw(m, false)).collect();
        ([below, self.ink(i, gfx).map(|m| draw(m, true)).into_iter().collect()], is_complete)
    }

    /// The meshes of a frame, and how many of them are under the tables.
    pub fn draws(&mut self, gfx: &Gfx, tools: &Tools) -> (Vec<Draw>, usize) {
        let (mut under, mut out) = (Vec::new(), Vec::new());
        let (scale, window) = (self.view.scale, self.size);
        let shown: Vec<(usize, Place, [f32; 4])> = if self.thumbnails.is_empty() {
            (0..self.pages.len()).map(|i| (i, self.place(i), [self.place(i).x, self.place(i).y, self.frames[i].width * scale, self.frames[i].height * scale])).collect()
        } else {
            self.thumbnails.iter().filter(|t| t.0 < self.pages.len()).map(|&(i, r, c)| (i, Place { scale: r[2] / self.frames[i].width, x: r[0], y: r[1] }, c)).collect()
        };
        let small = !self.thumbnails.is_empty();
        for (i, place, clip) in shown {
            if clip[1] > window.1 || clip[1] + clip[3] < 0.0 || clip[0] > window.0 || clip[0] + clip[2] < 0.0 {
                continue;
            }
            under.extend(self.paper(i, gfx).map(|mesh| Draw { mesh, place, ink: false, clip: small.then_some(clip) }));
            let picture = self.picture(i, place.scale);
            if let Some(mesh) = picture {
                under.push(Draw { mesh, place, ink: false, clip: Some(clip) });
            }
            out.extend(self.ink(i, gfx).map(|mesh| Draw { mesh, place, ink: true, clip: Some(clip) }));
            if small {
                continue;
            }
            let page = &self.pages[i];
            if self.selected_page.as_deref() == Some(&page.id) {
                if std::mem::take(&mut self.selection_dirty) {
                    self.selection_mesh = gfx.upload(&self.notebook.selection_mesh());
                }
                out.extend(self.selection_mesh.clone().map(|mesh| Draw { mesh, place, ink: true, clip: Some(clip) }));
                // That of a table being moved is not a selection for who looks.
                if self.sheet.open.is_none() {
                    let outline = self.notebook.selection_outline_mesh(self.points());
                    out.extend(gfx.upload(&outline).map(|mesh| Draw { mesh, place, ink: false, clip: None }));
                }
            }
            if let Some((_, Gesture::Lasso { page, points })) = &self.gesture {
                if *page == i && points.len() > 1 {
                    let z = self.points();
                    let mut m = Mesh::new();
                    let mut path = points.clone();
                    path.push(points[0]);
                    m.dashed_polyline(&path, 1.5 / z, 6.0 / z, 4.0 / z, Color(0x5A5A5EFF).packed_le());
                    m.set_depth(0.0);
                    out.extend(gfx.upload(&m).map(|mesh| Draw { mesh, place, ink: false, clip: Some(clip) }));
                }
            }
            if matches!(self.gesture, Some((_, Gesture::Ink { page, .. })) if page == i) {
                if std::mem::take(&mut self.active_changed) {
                    self.active = gfx.upload(&self.notebook.active_mesh());
                }
                out.extend(self.active.clone().map(|mesh| Draw { mesh, place, ink: true, clip: Some(clip) }));
            }
        }
        if let Some((page, mesh)) = self.tip(tools).filter(|_| !small) {
            out.extend(gfx.upload(&mesh).map(|mesh| Draw { mesh, place: self.place(page), ink: false, clip: None }));
        }
        let count = under.len();
        under.extend(out);
        (under, count)
    }

    /// What a page of an imported document looks like on page `i`, as a key.
    fn page_key(&self, i: usize) -> Option<PageKey> {
        let page = self.pages.get(i)?;
        let bg = page.background.as_ref()?;
        Some(PageKey { package: self.notebook.dir().to_path_buf(), asset: bg.asset.clone(), page: bg.page, turns: page.rotation / 90 % 4 })
    }

    /// The picture of the imported page `i` shown `scale` pixels per point; a
    /// sharper one is asked for when it is needed, and shown once it is there.
    fn picture(&mut self, i: usize, scale: f32) -> Option<Arc<GpuMesh>> {
        let key = self.page_key(i)?;
        let page = &self.pages[i];
        let paper = (page.paper.width, page.paper.height);
        // Steps of a half power of two, so that zooming asks for few pictures.
        let wanted = paper.0 * scale;
        let step = 2f32.powf((wanted.max(64.0).log2() * 2.0).ceil() / 2.0);
        let fit = (pdf::MOST as f32 / step).min(pdf::MOST as f32 / (step * paper.1 / paper.0)).min(1.0);
        let size = ((step * fit).round() as u32, (step * paper.1 / paper.0 * fit).round() as u32);
        let entry = self.pictures.entry(page.id.clone()).or_default();
        let same = entry.shown.as_ref().is_some_and(|s| s.0 == key && s.1 == paper && s.2 == size);
        let asked = entry.asked.as_ref().is_some_and(|a| a.0 == key && a.1 == paper && a.2 == size);
        if !same && !asked {
            if let Some(documents) = &self.documents {
                let _ = documents.send(pdf::Job::Picture { key: key.clone(), paper, size });
                entry.asked = Some((key.clone(), paper, size));
            }
        }
        // Another document page or turn is not shown until its picture is there.
        entry.shown.as_ref().filter(|s| s.0 == key).map(|s| s.3.clone())
    }

    pub fn text_done(&mut self, key: PageKey, text: Option<Arc<pdf::PageText>>) {
        if let Some(s) = &mut self.search {
            s.text_done(key, text);
        }
    }

    /// Something there is to search: text boxes, imported pages or handwriting, which in
    /// secure notebooks nobody reads.
    pub fn has_text(&self) -> bool {
        self.pages.iter().any(|p| p.background.is_some() || !p.texts.is_empty() || !p.tables.is_empty() || (p.ink != 0 && !self.secure))
    }

    /// Finds the results again if needed, and brings the current one in sight.
    pub fn update_search(&mut self) {
        let shown = self.shown_page();
        let Some(s) = &mut self.search else { return };
        if s.dirty {
            s.update(&self.pages, &self.sheet.all, &self.notebook, self.documents.as_ref(), shown);
        }
        if !std::mem::take(&mut s.moved) {
            return;
        }
        let Some(hit) = s.current.and_then(|i| s.hits.get(i)).cloned() else { return };
        let Some(i) = self.pages.iter().position(|p| p.id == hit.page) else { return };
        let rect = match &hit.place {
            crate::search::Place::Page { rects } => rects.first().copied(),
            crate::search::Place::Cell { table, row, column } => self.sheet.all.iter().find(|t| &t.id == table).map(|t| {
                let r = t.on_page(t.cell_rect(crate::tables::At { row: *row, column: *column }));
                [r.left(), r.top(), r.width(), r.height()]
            }),
            crate::search::Place::Text { id, .. } => self.pages[i].texts.iter().find(|t| &t.id == id).map(|t| {
                let f = t.frame;
                [f.x as f32 / 100.0, f.y as f32 / 100.0, f.width as f32 / 100.0, f.height as f32 / 100.0]
            }),
        };
        let Some(r) = rect else { return };
        // In the middle of the window, unless it is in sight already.
        let f = self.frames[i];
        let (x, y) = (self.view.x + (f.x + r[0]) * self.view.scale, self.view.y + (f.y + r[1]) * self.view.scale);
        let (w, h) = (r[2] * self.view.scale, r[3] * self.view.scale);
        let [left, _, right, bottom] = self.room();
        let top = self.covered.max(self.around[1]);
        if y < top + 20.0 || y + h > bottom - 20.0 {
            self.view.y = (top + bottom) / 2.0 - (f.y + r[1] + r[3] / 2.0) * self.view.scale;
        }
        if x < left || x + w > right {
            self.view.x = (left + right) / 2.0 - (f.x + r[0] + r[2] / 2.0) * self.view.scale;
        }
        self.keep_in_sight();
    }

    /// Pictures of pages or their text are being read.
    pub fn is_loading(&self) -> bool {
        self.pictures.values().any(|p| p.asked.is_some()) || self.search.as_ref().is_some_and(|s| s.reading() > 0 || s.dirty)
    }

    /// The ink of a page, for the card.
    pub fn page_mesh(&mut self, id: &str, gfx: &Gfx) -> Option<Arc<GpuMesh>> {
        gfx.upload(&self.notebook.page_mesh(id))
    }

    /// A picture asked for is there.
    pub fn picture_done(&mut self, p: pdf::Picture, gfx: &Gfx) {
        for i in 0..self.pages.len() {
            if self.page_key(i).as_ref() != Some(&p.key) {
                continue;
            }
            let Some(entry) = self.pictures.get_mut(&self.pages[i].id) else { continue };
            let Some((_, paper, size)) = entry.asked.clone().filter(|a| a.0 == p.key && a.2 == p.size) else { continue };
            entry.asked = None;
            if let Some(mesh) = p.pixels.as_ref().and_then(|px| gfx.upload_image(px, p.size, [0.0, 0.0, paper.0, paper.1])) {
                entry.shown = Some((p.key.clone(), paper, size, mesh));
            }
        }
        // Those far from what is shown are let go.
        let shown = self.shown_page();
        let near: Vec<String> = self.pages.iter().enumerate().filter(|(i, _)| i.abs_diff(shown) <= 3 || !self.thumbnails.is_empty()).map(|(_, p)| p.id.clone()).collect();
        self.pictures.retain(|id, _| near.contains(id) || self.waited.contains(id));
    }

    /// Where the pen or the mouse would write: a dot like its ink, or the outline of the eraser.
    fn tip(&self, tools: &Tools) -> Option<(usize, Mesh)> {
        if matches!(tools.kind, Kind::Lasso | Kind::Text | Kind::Table) && self.hover.is_some_and(|t| t.source != Source::Eraser) {
            return None;
        }
        let t = self.hover.filter(|_| self.drawing.hover || self.gesture.is_some())?;
        let page = self.page_at(t.x, t.y)?;
        let (x, y) = self.on_page(page, t.x, t.y);
        let mut m = Mesh::new();
        let point = self.pixels / self.view.scale;
        match tools.ink().filter(|_| t.source != Source::Eraser) {
            Some(style) => m.disc(x, y, (style.width * 0.5).max(point), notation_core::Color(style.color.0 & 0xFFFFFF00 | 0x99).packed_le()),
            None => m.ring(x, y, tools.eraser() * point, 1.5 * point, notation_core::Color(0x5A5A5EFF).packed_le()),
        }
        Some((page, m))
    }
}

/// Of a selection dragged from `start` to `p` (page points).
fn transform(drag: Drag, start: (f32, f32), p: (f32, f32)) -> Affine {
    match drag {
        Drag::Move => Affine::translation(p.0 - start.0, p.1 - start.1),
        Drag::Scale(a) => {
            let d0 = (start.0 - a.0).hypot(start.1 - a.1).max(0.01);
            let s = ((p.0 - a.0).hypot(p.1 - a.1) / d0).max(0.05);
            Affine { a: s, b: 0.0, c: 0.0, d: s, tx: a.0 * (1.0 - s), ty: a.1 * (1.0 - s) }
        }
        Drag::Rotate(c) => {
            let mut angle = (p.1 - c.1).atan2(p.0 - c.0) - (start.1 - c.1).atan2(start.0 - c.0);
            // Steps of 15° when close to one.
            let step = std::f32::consts::PI / 12.0;
            if (angle - (angle / step).round() * step).abs() < 0.05 {
                angle = (angle / step).round() * step;
            }
            let (sin, cos) = angle.sin_cos();
            Affine { a: cos, b: sin, c: -sin, d: cos, tx: c.0 - cos * c.0 + sin * c.1, ty: c.1 - sin * c.0 - cos * c.1 }
        }
    }
}

#[cfg(test)]
mod table_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// A notebook of three pages in a window of 800 by 600.
    fn canvas(name: &str) -> (std::path::PathBuf, Canvas) {
        let dir = std::env::temp_dir().join(format!("notation-canvas-{name}-{}.notation", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut notebook = Notebook::create(&dir, "test", "", "", notation_core::PageTemplate::Blank).unwrap();
        notebook.add_page_after(None, None);
        notebook.add_page_after(None, None);
        let mut c = Canvas::new(notebook);
        c.drawing.finger_draws = true;
        c.set_around([0.0, 60.0, 0.0, 0.0]);
        c.resize((800.0, 600.0), 1.0);
        (dir, c)
    }

    #[test]
    fn closing_waits_for_the_notebook_to_be_writable() {
        let (dir, mut c) = canvas("close");
        let away = dir.with_extension("away");
        std::fs::rename(&dir, &away).unwrap();
        assert!(!c.prepare_close(0.0));
        assert!(c.error.is_some() && c.notebook.has_pending());
        std::fs::rename(away, &dir).unwrap();
        assert!(c.prepare_close(1.0));
        assert!(c.error.is_none());
        assert_eq!(Notebook::open(&dir, "test").unwrap().page_ids().len(), 3);
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn at(source: Source, x: f32, y: f32, time: f64) -> Touch {
        Touch { source, x, y, pressure: None, altitude: 1.5, azimuth: 0.0, time }
    }

    fn line(c: &mut Canvas, source: Source, tools: &Tools, from: (f32, f32), to: (f32, f32), time: f64) {
        c.press(at(source, from.0, from.1, time), tools);
        for i in 1..=10 {
            let k = i as f32 / 10.0;
            c.moved(at(source, from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k, time + 0.01 * i as f64));
        }
    }

    /// The ink of the first page.
    fn strokes(c: &mut Canvas) -> Vec<[f32; 2]> {
        let id = c.pages[0].id.clone();
        c.notebook.page_mesh(&id).vertices.iter().map(|v| [v.x, v.y]).collect()
    }

    fn tap(c: &mut Canvas, tools: &Tools, fingers: usize, time: f64) {
        for i in 0..fingers {
            c.press(at(Source::Finger(i), 300.0 + 60.0 * i as f32, 300.0, time + 0.02 * i as f64), tools);
        }
        // Never quite still.
        c.moved(at(Source::Finger(0), 303.0, 302.0, time + 0.08));
        for i in 0..fingers {
            c.release(at(Source::Finger(i), 300.0, 300.0, time + 0.1));
        }
    }

    #[test]
    fn ink_has_the_same_page_width_at_different_zooms() {
        let measure = |zoom| {
            let (dir, mut c) = canvas("ink-zoom");
            c.zoom_by(zoom, (350.0, 300.0));
            line(&mut c, Source::Mouse, &Tools::default(), (200.0, 300.0), (500.0, 300.0), 1.0);
            c.release(at(Source::Mouse, 500.0, 300.0, 1.2));
            let ink = strokes(&mut c);
            assert!(!ink.is_empty());
            let ys = || ink.iter().map(|v| v[1]);
            std::fs::remove_dir_all(dir).unwrap();
            ys().fold(f32::NEG_INFINITY, f32::max) - ys().fold(f32::INFINITY, f32::min)
        };
        let (a, b) = (measure(1.0), measure(3.0));
        assert!(a > 0.0 && (a - b).abs() < 0.01, "{a} vs {b}");
    }

    #[test]
    fn a_change_during_a_stroke_needs_no_second_notification() {
        let (dir, mut c) = canvas("during-stroke");
        c.save();
        line(&mut c, Source::Mouse, &Tools::default(), (200.0, 300.0), (500.0, 300.0), 1.0);
        let mut remote = Notebook::open(&dir, "other").unwrap();
        remote.set_title("Remote");
        remote.flush().unwrap();
        c.reload();
        c.tick(1.15);
        assert_ne!(c.title, "Remote");
        c.release(at(Source::Mouse, 500.0, 300.0, 1.2));
        c.tick(1.3);
        assert_eq!(c.title, "Remote");
        assert!(!strokes(&mut c).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_second_finger_takes_back_what_the_first_did() {
        let (dir, mut c) = canvas("fingers");
        let mut tools = Tools::default();
        line(&mut c, Source::Mouse, &tools, (200.0, 300.0), (500.0, 300.0), 1.0);
        c.release(at(Source::Mouse, 500.0, 300.0, 1.2));
        let (ink, view) = (strokes(&mut c), c.view);
        assert!(!ink.is_empty());
        for (kind, start) in [(Kind::Pen, 2.0), (Kind::Eraser, 4.0)] {
            tools.kind = kind;
            c.view = view;
            line(&mut c, Source::Finger(0), &tools, (300.0, 280.0), (320.0, 320.0), start);
            assert!(c.is_busy());
            if kind == Kind::Eraser {
                assert_ne!(strokes(&mut c), ink);
            }
            c.press(at(Source::Finger(1), 400.0, 320.0, start + 0.2), &tools);
            assert!(!c.is_busy());
            assert_eq!(strokes(&mut c), ink, "{kind:?}");
            // Together they scroll.
            let y = c.view.y;
            c.moved(at(Source::Finger(0), 320.0, 220.0, start + 0.25));
            c.moved(at(Source::Finger(1), 400.0, 220.0, start + 0.3));
            assert!((c.view.y - (y - 100.0)).abs() < 1.0);
            c.release(at(Source::Finger(0), 320.0, 220.0, start + 0.5));
            c.release(at(Source::Finger(1), 400.0, 220.0, start + 0.5));
            assert_eq!(strokes(&mut c), ink);
        }
        // Later, it is a hand that rests.
        tools.kind = Kind::Pen;
        line(&mut c, Source::Finger(0), &tools, (300.0, 280.0), (320.0, 320.0), 6.0);
        c.press(at(Source::Finger(1), 400.0, 320.0, 6.5), &tools);
        assert!(c.is_busy());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn two_fingers_undo_and_three_redo() {
        let (dir, mut c) = canvas("taps");
        let tools = Tools::default();
        line(&mut c, Source::Mouse, &tools, (200.0, 300.0), (500.0, 300.0), 1.0);
        c.release(at(Source::Mouse, 500.0, 300.0, 1.2));
        let (ink, view) = (strokes(&mut c), c.view);
        // Whether fingers write or not.
        for (i, writes) in [true, false].into_iter().enumerate() {
            c.drawing.finger_draws = writes;
            let time = 2.0 + 4.0 * i as f64;
            tap(&mut c, &tools, 2, time);
            assert!(strokes(&mut c).is_empty());
            tap(&mut c, &tools, 3, time + 1.0);
            assert_eq!(strokes(&mut c), ink);
            // The page stays where it was.
            assert_eq!((c.view.x, c.view.y, c.view.scale), (view.x, view.y, view.scale));
        }
        // Held, or moved, they do not.
        c.press(at(Source::Finger(0), 300.0, 300.0, 20.0), &tools);
        c.press(at(Source::Finger(1), 400.0, 300.0, 20.0), &tools);
        c.release(at(Source::Finger(0), 300.0, 300.0, 21.0));
        c.release(at(Source::Finger(1), 400.0, 300.0, 21.0));
        assert_eq!(strokes(&mut c), ink);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_finger_writes_text_where_it_taps_and_scrolls_where_it_moves() {
        let (dir, mut c) = canvas("text");
        let mut tools = Tools::default();
        tools.kind = Kind::Text;
        line(&mut c, Source::Finger(0), &tools, (300.0, 300.0), (300.0, 200.0), 1.0);
        c.release(at(Source::Finger(0), 300.0, 200.0, 1.2));
        assert!(c.editing.is_none());
        tap(&mut c, &tools, 1, 2.0);
        assert!(c.editing.is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn what_is_around_the_pages_moves_them_and_nothing_else() {
        let (dir, mut c) = canvas("around");
        c.resize((900.0, 700.0), 1.0);
        c.show_page(1);
        c.pan(0.0, -120.0);
        let place = |c: &Canvas| (c.around[1] - c.view.y) / c.view.scale;
        let pending = c.notebook.has_pending();
        let (before, page, paper) = (place(&c), c.shown_page(), (c.pages[0].paper.width, c.pages[0].paper.height));
        for around in [[166.0, 52.0, 0.0, 30.0], [230.0, 52.0, 0.0, 30.0], [166.0, 52.0, 64.0, 0.0], [166.0, 110.0, 0.0, 0.0], [0.0, 60.0, 0.0, 0.0]] {
            c.set_around(around);
            assert!((place(&c) - before).abs() < 0.5, "{around:?}");
            assert!((c.zoom() - 1.0).abs() < 1e-3);
            // As wide as the room between the sides.
            let left = c.place(0).x;
            let right = left + c.frames[0].width * c.view.scale;
            assert!(left >= around[0] && right <= 900.0 - around[2] + 0.5, "{around:?}: {left} {right}");
        }
        assert_eq!((page, paper), (c.shown_page(), (c.pages[0].paper.width, c.pages[0].paper.height)));
        assert_eq!(c.notebook.has_pending(), pending);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_cursor_and_the_page_stay_in_sight_when_the_window_changes() {
        let (dir, mut c) = canvas("window");
        c.show_page(1);
        c.pan(0.0, -200.0);
        let place = |c: &Canvas| (c.around[1] - c.view.y) / c.view.scale;
        let before = place(&c);
        for size in [(420.0, 900.0), (900.0, 420.0), (800.0, 600.0)] {
            c.resize(size, 1.0);
            assert!((place(&c) - before).abs() < 0.5, "{size:?}");
        }
        let p = c.on_page(1, 300.0, 560.0);
        c.write_at(1, p, &TextStyle::default(), 1.0);
        let cursor = |c: &Canvas| {
            let place = c.place(1);
            [place.x + p.0 * place.scale, place.y + p.1 * place.scale, 1.0, 20.0]
        };
        assert!(c.show_cursor(cursor(&c), (0, 0)));
        assert!((cursor(&c)[1] + 20.0 - (600.0 - CURSOR_ROOM)).abs() < 1.0);
        // Then it can be scrolled away from.
        c.pan(0.0, 300.0);
        assert!(!c.show_cursor(cursor(&c), (0, 0)));
        c.resize((800.0, 300.0), 1.0);
        assert!(c.show_cursor(cursor(&c), (0, 0)));
        let y = cursor(&c)[1];
        assert!(y >= c.around[1] && y + 20.0 <= 300.0);
        // Where there is no room at all, it still ends somewhere.
        c.resize((60.0, 40.0), 1.0);
        c.show_cursor([10.0, 10.0, 1.0, 90.0], (0, 0));
        let _ = std::fs::remove_dir_all(dir);
    }
}
