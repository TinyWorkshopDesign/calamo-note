//! An open notebook on screen: its pages one below the other, and what pens,
//! mice and fingers do to them.

use crate::config::Drawing;
use crate::gfx::{Draw, Gfx, GpuMesh, Place};
use crate::tools::Tools;
use notation_core::notebook::PageInfo;
use notation_core::{Eraser, Mesh, Notebook, RawSample, StrokeStyle, mesh};
use std::collections::HashMap;
use std::sync::Arc;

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
const SECOND_FINGER: f64 = 0.25;
/// Changes are written to the file once there are none for this long.
const SAVE_AFTER: f64 = 0.6;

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
    Erase { page: usize, last: (f32, f32), radius: f32, partial: bool },
}

pub struct Canvas {
    pub notebook: Notebook,
    pub title: String,
    pub pages: Vec<PageInfo>,
    /// Where the pages are, in page points.
    pub frames: Vec<Frame>,
    /// From those to pixels.
    pub view: Place,
    size: (f32, f32),
    /// Pixels per point of the screen.
    pixels: f32,
    /// Pixels covered by the bar.
    pub top: f32,
    gesture: Option<(Source, Gesture)>,
    /// When the gesture began, and where its pointer was last (pixels).
    started: f64,
    last_at: (f32, f32),
    pub drawing: Drawing,
    secure: bool,
    fingers: Vec<(usize, (f32, f32))>,
    /// Of the fingers, pixels per second; goes on when they lift.
    speed: (f32, f32),
    moved: f64,
    hover: Option<Touch>,
    active: Option<Arc<GpuMesh>>,
    active_changed: bool,
    meshes: HashMap<String, (u64, Option<Arc<GpuMesh>>)>,
    papers: HashMap<String, Option<Arc<GpuMesh>>>,
    edited: Option<f64>,
    pub error: Option<String>,
}

impl Canvas {
    pub fn new(notebook: Notebook) -> Canvas {
        let mut c = Canvas {
            notebook,
            title: String::new(),
            pages: Vec::new(),
            frames: Vec::new(),
            view: Place { scale: 0.0, x: 0.0, y: 0.0 },
            size: (0.0, 0.0),
            pixels: 1.0,
            top: 0.0,
            gesture: None,
            started: 0.0,
            last_at: (0.0, 0.0),
            drawing: Drawing::default(),
            secure: false,
            fingers: Vec::new(),
            speed: (0.0, 0.0),
            moved: 0.0,
            hover: None,
            active: None,
            active_changed: false,
            meshes: HashMap::new(),
            papers: HashMap::new(),
            edited: None,
            error: None,
        };
        c.secure = notation_core::store::read_manifest(c.notebook.dir()).is_ok_and(|m| m.secure);
        c.refresh();
        c
    }

    /// Encrypted: it is closed when secure notes lock.
    pub fn is_secure(&self) -> bool {
        self.secure
    }

    /// After any change to the notebook.
    fn refresh(&mut self) {
        let info = self.notebook.info();
        self.title = info.title;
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
    }

    pub fn edited(&mut self, time: f64) {
        self.edited = Some(time);
        self.refresh();
    }

    pub fn save(&mut self) {
        self.edited = None;
        if self.notebook.has_pending() {
            self.error = self.notebook.flush().err().map(|e| e.to_string());
        }
    }

    /// Takes what other devices wrote; not in the middle of a stroke.
    pub fn reload(&mut self) -> bool {
        if self.gesture.is_some() {
            return false;
        }
        match self.notebook.reload() {
            Ok(true) => self.refresh(),
            Ok(false) => {}
            Err(e) => self.error = Some(e.to_string()),
        }
        true
    }

    pub fn undo(&mut self, back: bool, time: f64) {
        if self.gesture.is_none() && if back { self.notebook.undo() } else { self.notebook.redo() } {
            self.edited(time);
        }
    }

    // MARK: - View

    fn document(&self) -> (f32, f32) {
        let widest = self.frames.iter().map(|f| f.width).fold(0.0, f32::max);
        (widest + 2.0 * GAP, self.frames.last().map_or(0.0, |f| f.y + f.height + GAP))
    }

    /// Scale where the pages fill the width of the window, within reason.
    fn fit(&self) -> f32 {
        (self.size.0 / self.document().0.max(1.0)).clamp(0.1, 1.8 * self.pixels)
    }

    pub fn zoom(&self) -> f32 {
        self.view.scale / self.fit()
    }

    pub fn resize(&mut self, size: (f32, f32), pixels: f32) {
        if self.size == size && self.pixels == pixels {
            return;
        }
        let first = self.view.scale == 0.0;
        // The same place stays at the top, at the same size relative to the window.
        let (zoom, top) = (if first { 1.0 } else { self.zoom() }, (self.top - self.view.y) / self.view.scale.max(1e-6));
        let middle = (self.size.0 / 2.0 - self.view.x) / self.view.scale.max(1e-6);
        (self.size, self.pixels) = (size, pixels);
        self.view.scale = self.fit() * zoom;
        if first {
            self.show_whole_width();
        } else {
            self.view.x = size.0 / 2.0 - middle * self.view.scale;
            self.view.y = self.top - top * self.view.scale;
        }
        self.keep_in_sight();
    }

    /// Back to where the pages fill the window.
    pub fn show_whole_width(&mut self) {
        let y = (self.top - self.view.y) / self.view.scale;
        let first = !y.is_finite() || self.view.y == 0.0;
        self.view.scale = self.fit();
        self.view.x = (self.size.0 - self.document().0 * self.view.scale) / 2.0;
        self.view.y = if first { self.top } else { self.top - y * self.view.scale };
        self.keep_in_sight();
    }

    /// Pages go anywhere, but some of them stays in the window.
    fn keep_in_sight(&mut self) {
        let (w, h) = self.document();
        let keep = |at: f32, length: f32, window: f32| {
            let rest = (window * 0.35).min(length);
            at.clamp(rest - length, (window - rest).max(rest - length))
        };
        self.view.x = keep(self.view.x, w * self.view.scale, self.size.0);
        self.view.y = keep(self.view.y, h * self.view.scale, self.size.1);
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
        (self.size.0 / 2.0, self.size.1 / 2.0)
    }

    /// Page in the middle of the window.
    pub fn shown_page(&self) -> usize {
        let y = (self.size.1 / 2.0 - self.view.y) / self.view.scale;
        self.frames.iter().position(|f| y < f.y + f.height + GAP / 2.0).unwrap_or(self.frames.len().saturating_sub(1))
    }

    pub fn show_page(&mut self, i: usize) {
        if let Some(f) = self.frames.get(i) {
            self.view.y = self.top - (f.y - GAP) * self.view.scale;
            self.keep_in_sight();
        }
    }

    pub fn page_at(&self, x: f32, y: f32) -> Option<usize> {
        let (x, y) = ((x - self.view.x) / self.view.scale, (y - self.view.y) / self.view.scale);
        self.frames.iter().position(|f| x >= f.x && x <= f.x + f.width && y >= f.y && y <= f.y + f.height)
    }

    fn on_page(&self, i: usize, x: f32, y: f32) -> (f32, f32) {
        let f = &self.frames[i];
        ((x - self.view.x) / self.view.scale - f.x, (y - self.view.y) / self.view.scale - f.y)
    }

    /// Sizes are those on screen: zoomed in, strokes are finer on the page.
    fn style(&self, tools: &Tools) -> Option<StrokeStyle> {
        let mut style = tools.ink()?;
        style.width /= self.zoom();
        Some(style)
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
        self.speed = (0.0, 0.0);
        if let Source::Finger(id) = t.source {
            let writes = self.drawing.finger_draws && self.gesture.is_none() && self.fingers.is_empty();
            if !writes {
                match self.gesture {
                    // Two fingers scroll: the first one was not writing.
                    Some((Source::Finger(first), _)) if t.time - self.started < SECOND_FINGER => {
                        self.cancel_gesture(t.time);
                        self.fingers = vec![(first, self.last_at), (id, (t.x, t.y))];
                        self.moved = t.time;
                    }
                    // A hand resting on the screen while the pen writes.
                    None => {
                        self.fingers.push((id, (t.x, t.y)));
                        self.moved = t.time;
                    }
                    _ => {}
                }
                return;
            }
        }
        self.fingers.clear();
        self.hover = None;
        let Some(page) = self.page_at(t.x, t.y).filter(|_| self.gesture.is_none()) else { return };
        let style = if t.source == Source::Eraser { None } else { self.style(tools) };
        let gesture = if let Some(style) = style {
            self.notebook.begin_stroke(&self.pages[page].id, style);
            self.notebook.add_samples(&[self.sample(page, &t)]);
            self.active_changed = true;
            Gesture::Ink { page, still: (t.x, t.y), since: t.time, tried: false }
        } else {
            self.notebook.begin_group();
            // On the point of a pen the eraser is the one chosen; its own end is a whole eraser too.
            Gesture::Erase { page, last: self.on_page(page, t.x, t.y), radius: tools.eraser() * self.pixels / self.view.scale, partial: tools.partial }
        };
        self.gesture = Some((t.source, gesture));
        (self.started, self.last_at) = (t.time, (t.x, t.y));
        self.moved(t);
    }

    pub fn moved(&mut self, t: Touch) {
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
                Gesture::Erase { page, last, radius, partial } => {
                    let p = self.on_page(*page, t.x, t.y);
                    if self.notebook.erase(&self.pages[*page].id, Eraser { a: *last, b: p, radius: *radius }, *partial) {
                        self.edited(t.time);
                    }
                    *last = p;
                    self.hover = Some(t);
                }
            }
        }
        self.gesture = Some((source, gesture));
    }

    /// True if it was erasing.
    pub fn release(&mut self, t: Touch) -> bool {
        let is_gesture = self.gesture.as_ref().is_some_and(|g| g.0 == t.source);
        if let (Source::Finger(id), false) = (t.source, is_gesture) {
            self.fingers.retain(|f| f.0 != id);
            // Held still before lifting: nothing goes on.
            if t.time - self.moved > 0.08 || !self.fingers.is_empty() {
                self.speed = (0.0, 0.0);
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
            None => {}
        }
        false
    }

    /// What a finger began was the start of scrolling.
    fn cancel_gesture(&mut self, time: f64) {
        match self.gesture.take() {
            Some((_, Gesture::Ink { .. })) => {
                self.notebook.cancel_stroke();
                self.active = None;
                self.active_changed = false;
            }
            Some((_, Gesture::Erase { .. })) => {
                self.notebook.end_group();
                self.edited(time);
            }
            None => {}
        }
    }

    /// The system took the pointer away, or it went out of reach.
    pub fn leave(&mut self, source: Source, time: f64) {
        self.hover = None;
        match source {
            _ if self.gesture.as_ref().is_some_and(|g| g.0 == source) => {
                self.release(Touch { source, x: 0.0, y: 0.0, pressure: None, altitude: 0.0, azimuth: 0.0, time });
            }
            Source::Finger(id) => self.fingers.retain(|f| f.0 != id),
            _ => {}
        }
    }

    /// The pen is near: fingers on the screen are the hand that holds it.
    pub fn drop_fingers(&mut self) {
        self.fingers.clear();
        self.speed = (0.0, 0.0);
    }

    fn finger_moved(&mut self, id: usize, t: &Touch) {
        let Some(i) = self.fingers.iter().position(|f| f.0 == id) else { return };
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
        if let Some(edited) = self.edited.filter(|_| self.gesture.is_none()) {
            let left = edited + SAVE_AFTER - time;
            if left <= 0.0 { self.save() } else { wait(left) }
        }
        next
    }

    // MARK: - Drawing

    fn place(&self, i: usize) -> Place {
        let f = &self.frames[i];
        Place { scale: self.view.scale, x: self.view.x + f.x * self.view.scale, y: self.view.y + f.y * self.view.scale }
    }

    pub fn draws(&mut self, gfx: &Gfx, tools: &Tools) -> Vec<Draw> {
        let mut out = Vec::new();
        let (scale, window) = (self.view.scale, self.size);
        for i in 0..self.pages.len() {
            let place = self.place(i);
            let clip = [place.x, place.y, self.frames[i].width * scale, self.frames[i].height * scale];
            if clip[1] > window.1 || clip[1] + clip[3] < 0.0 || clip[0] > window.0 || clip[0] + clip[2] < 0.0 {
                continue;
            }
            let page = &self.pages[i];
            let p = &page.paper;
            let key = format!("{:?} {} {} {:?} {}", page.template, p.width, p.height, p.color, p.spacing);
            let paper = self.papers.entry(key).or_insert_with(|| gfx.upload(&mesh::paper_mesh(page.template, p)));
            out.extend(paper.clone().map(|mesh| Draw { mesh, place, ink: false, clip: None }));
            if self.meshes.get(&page.id).is_none_or(|m| m.0 != page.revision) {
                let ink = gfx.upload(&self.notebook.page_mesh(&page.id));
                self.meshes.insert(page.id.clone(), (page.revision, ink));
            }
            out.extend(self.meshes[&page.id].1.clone().map(|mesh| Draw { mesh, place, ink: true, clip: Some(clip) }));
            if matches!(self.gesture, Some((_, Gesture::Ink { page, .. })) if page == i) {
                if std::mem::take(&mut self.active_changed) {
                    self.active = gfx.upload(&self.notebook.active_mesh());
                }
                out.extend(self.active.clone().map(|mesh| Draw { mesh, place, ink: true, clip: Some(clip) }));
            }
        }
        if let Some((page, mesh)) = self.tip(tools) {
            out.extend(gfx.upload(&mesh).map(|mesh| Draw { mesh, place: self.place(page), ink: false, clip: None }));
        }
        out
    }

    /// Where the pen or the mouse would write: a dot like its ink, or the outline of the eraser.
    fn tip(&self, tools: &Tools) -> Option<(usize, Mesh)> {
        let t = self.hover.filter(|_| self.drawing.hover || self.gesture.is_some())?;
        let page = self.page_at(t.x, t.y)?;
        let (x, y) = self.on_page(page, t.x, t.y);
        let mut m = Mesh::new();
        let point = self.pixels / self.view.scale;
        match self.style(tools).filter(|_| t.source != Source::Eraser) {
            Some(style) => m.disc(x, y, (style.width * 0.5).max(point), notation_core::Color(style.color.0 & 0xFFFFFF00 | 0x99).packed_le()),
            None => m.ring(x, y, tools.eraser() * point, 1.5 * point, notation_core::Color(0x5A5A5EFF).packed_le()),
        }
        Some((page, m))
    }
}
