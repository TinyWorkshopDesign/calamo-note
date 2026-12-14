//! An open notebook: merged state of all device logs, local edits, undo/redo,
//! the stroke being drawn and render meshes.

use crate::document::{redo_form, Document};
use crate::erase::{self, Eraser};
use crate::ink::{RawSample, StrokeBuilder};
use crate::mesh::{self, Mesh};
use crate::model::{InkPoint, PageTemplate, Stroke, StrokeStyle};
use crate::shapes;
use crate::ops::{Change, Op, OpId, StrokeRecord};
use crate::store::{self, Manifest};
use serde::Serialize;
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default)]
struct UndoEntry {
    undo: Vec<Change>,
    redo: Vec<Change>,
}

struct ActiveStroke {
    page: String,
    style: StrokeStyle,
    builder: StrokeBuilder,
    predicted: Vec<RawSample>,
    /// Clean shape replacing the hand-drawn points (after a hold).
    snapped: Option<Vec<InkPoint>>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageInfo {
    pub id: String,
    pub template: PageTemplate,
    pub revision: u64,
    pub stroke_count: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotebookInfo {
    pub id: String,
    pub title: String,
    pub created: u64,
    pub modified: u64,
    pub pages: Vec<PageInfo>,
    pub can_undo: bool,
    pub can_redo: bool,
    pub revision: u64,
}

pub struct Notebook {
    dir: PathBuf,
    device: String,
    manifest: Manifest,
    /// Every known op, sorted by (lamport, device).
    ops: Vec<Op>,
    /// Number of ops read so far from each device log (logs are append-only).
    known: HashMap<String, usize>,
    doc: Document,
    clock: u64,
    pending: Vec<Op>,
    undo: Vec<UndoEntry>,
    redo: Vec<UndoEntry>,
    group: Option<UndoEntry>,
    active: Option<ActiveStroke>,
    stroke_meshes: HashMap<String, Mesh>,
    revision: u64,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg.to_owned())
}

impl Notebook {
    /// Creates a new notebook package at `dir` (which must not exist yet) with one page.
    pub fn create(dir: &Path, device: &str, id: &str, title: &str, template: PageTemplate) -> io::Result<Notebook> {
        if !store::is_valid_device_id(device) {
            return Err(invalid("invalid device id"));
        }
        if dir.exists() {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, "notebook already exists"));
        }
        let manifest = Manifest {
            format: store::FORMAT_NAME.into(),
            version: store::FORMAT_VERSION,
            id: id.into(),
            created: now_ms(),
        };
        store::write_manifest(dir, &manifest)?;
        let mut nb = Notebook::empty(dir, device, manifest);
        let page = nb.next_id().entity(0);
        nb.commit(vec![Change::SetTitle { title: title.into() }, Change::AddPage { page, template }]);
        nb.flush()?;
        Ok(nb)
    }

    pub fn open(dir: &Path, device: &str) -> io::Result<Notebook> {
        if !store::is_valid_device_id(device) {
            return Err(invalid("invalid device id"));
        }
        let manifest = store::read_manifest(dir)?;
        let mut nb = Notebook::empty(dir, device, manifest);
        nb.reload_inner(true)?;
        Ok(nb)
    }

    fn empty(dir: &Path, device: &str, manifest: Manifest) -> Notebook {
        Notebook {
            dir: dir.to_path_buf(),
            device: device.into(),
            manifest,
            ops: Vec::new(),
            known: HashMap::new(),
            doc: Document::default(),
            clock: 0,
            pending: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            group: None,
            active: None,
            stroke_meshes: HashMap::new(),
            revision: 1,
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn document(&self) -> &Document {
        &self.doc
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Reads the other devices' logs and merges new operations.
    /// Returns true if anything changed.
    pub fn reload(&mut self) -> io::Result<bool> {
        self.reload_inner(false)
    }

    fn reload_inner(&mut self, include_own: bool) -> io::Result<bool> {
        let logs = store::read_logs(&self.dir)?;
        let mut added = false;
        for (device, ops) in logs {
            if device == self.device && !include_own {
                continue;
            }
            let known = self.known.get(&device).copied().unwrap_or(0);
            if ops.len() > known {
                self.ops.extend_from_slice(&ops[known..]);
                self.known.insert(device, ops.len());
                added = true;
            }
        }
        if added {
            self.ops.sort_by(|a, b| a.cmp_order(b));
            self.ops.dedup_by(|a, b| a.lamport == b.lamport && a.device == b.device);
            self.clock = self.clock.max(self.ops.iter().map(|o| o.lamport).max().unwrap_or(0));
            self.doc = Document::from_sorted_ops(&self.ops, self.doc.revision_counter() + 1);
            self.revision += 1;
        }
        Ok(added)
    }

    /// Appends local operations not yet written to this device's log.
    pub fn flush(&mut self) -> io::Result<()> {
        store::append_ops(&self.dir, &self.device, &self.pending)?;
        self.pending.clear();
        Ok(())
    }

    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    fn next_id(&self) -> OpId {
        OpId { lamport: self.clock + 1, device: self.device.clone() }
    }

    fn commit(&mut self, changes: Vec<Change>) {
        self.clock += 1;
        let op = Op { lamport: self.clock, device: self.device.clone(), time: now_ms(), changes };
        self.doc.apply(&op);
        self.ops.push(op.clone());
        *self.known.entry(self.device.clone()).or_insert(0) += 1;
        self.pending.push(op);
        self.revision += 1;
    }

    /// Applies an undoable user action.
    fn perform(&mut self, changes: Vec<Change>) {
        if changes.is_empty() {
            return;
        }
        let entry = UndoEntry { undo: self.doc.inverse(&changes), redo: redo_form(&changes) };
        self.commit(changes);
        self.redo.clear();
        match &mut self.group {
            Some(g) => {
                let mut undo = entry.undo;
                undo.extend(std::mem::take(&mut g.undo));
                g.undo = undo;
                g.redo.extend(entry.redo);
            }
            None => self.undo.push(entry),
        }
    }

    /// Groups the following actions into one undo step (e.g. one eraser gesture).
    pub fn begin_group(&mut self) {
        self.end_group();
        self.group = Some(UndoEntry::default());
    }

    pub fn end_group(&mut self) {
        if let Some(g) = self.group.take() {
            if !g.undo.is_empty() {
                self.undo.push(g);
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty() || self.group.as_ref().is_some_and(|g| !g.undo.is_empty())
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        self.end_group();
        let Some(e) = self.undo.pop() else { return false };
        self.commit(e.undo.clone());
        self.redo.push(e);
        true
    }

    pub fn redo(&mut self) -> bool {
        self.end_group();
        let Some(e) = self.redo.pop() else { return false };
        self.commit(e.redo.clone());
        self.undo.push(e);
        true
    }

    // MARK: - Edits

    pub fn set_title(&mut self, title: &str) {
        if self.doc.title.value != title {
            self.commit(vec![Change::SetTitle { title: title.into() }]);
        }
    }

    pub fn add_page(&mut self, template: PageTemplate) -> String {
        let page = self.next_id().entity(0);
        self.perform(vec![Change::AddPage { page: page.clone(), template }]);
        page
    }

    pub fn set_page_template(&mut self, page: &str, template: PageTemplate) -> bool {
        match self.doc.page(page) {
            Some(p) if p.template.value != template => {
                self.perform(vec![Change::SetPageTemplate { page: page.into(), template }]);
                true
            }
            _ => false,
        }
    }

    pub fn delete_page(&mut self, page: &str) -> bool {
        let visible = self.doc.visible_pages().count();
        match self.doc.page(page) {
            Some(p) if p.visible.value && visible > 1 => {
                self.perform(vec![Change::SetPageVisible { page: page.into(), visible: false }]);
                true
            }
            _ => false,
        }
    }

    /// Visible page ids in order.
    pub fn page_ids(&self) -> Vec<String> {
        self.doc.visible_pages().map(|p| p.id.clone()).collect()
    }

    // MARK: - Drawing

    pub fn begin_stroke(&mut self, page: &str, style: StrokeStyle) -> bool {
        if self.doc.page(page).is_none() {
            return false;
        }
        self.active = Some(ActiveStroke {
            page: page.into(),
            style,
            builder: StrokeBuilder::new(),
            predicted: Vec::new(),
            snapped: None,
        });
        true
    }

    pub fn add_samples(&mut self, samples: &[RawSample]) {
        if let Some(a) = &mut self.active {
            if a.snapped.is_some() {
                return; // the shape stays as recognized until the Pencil lifts
            }
            for s in samples {
                a.builder.add(s);
            }
        }
    }

    pub fn set_predicted(&mut self, samples: &[RawSample]) {
        if let Some(a) = &mut self.active {
            a.predicted = samples.to_vec();
        }
    }

    pub fn active_page(&self) -> Option<&str> {
        self.active.as_ref().map(|a| a.page.as_str())
    }

    /// Mesh of the stroke being drawn (with its prediction), drawn above the page.
    pub fn active_mesh(&self) -> Mesh {
        let Some(a) = &self.active else { return Mesh::new() };
        let pts = match &a.snapped {
            Some(p) => p.clone(),
            None => a.builder.preview(&a.predicted),
        };
        let mut m = mesh::tessellate_stroke(&pts, &a.style);
        let layer = if a.style.tool.is_highlighter() { mesh::LAYER_ACTIVE_HIGHLIGHTER } else { mesh::LAYER_ACTIVE_PEN };
        m.set_depth(mesh::layer_depth(layer));
        m
    }

    /// Commits the stroke being drawn. Returns its id.
    pub fn end_stroke(&mut self) -> Option<String> {
        let a = self.active.take()?;
        let points = match a.snapped {
            Some(p) => p,
            None => a.builder.finish(),
        };
        if points.is_empty() {
            return None;
        }
        let id = self.next_id().entity(0);
        let stroke = Stroke { id: id.clone(), page: a.page, style: a.style, points };
        self.perform(vec![Change::AddStroke { stroke: StrokeRecord::from(&stroke) }]);
        Some(id)
    }

    /// Replaces the stroke being drawn with the clean shape it resembles
    /// (line, ellipse, polygon). Returns false if it is not a shape.
    pub fn snap_active_stroke(&mut self) -> bool {
        let Some(a) = &mut self.active else { return false };
        if a.snapped.is_some() {
            return false;
        }
        let drawn = a.builder.preview(&[]);
        match shapes::recognize(&drawn) {
            Some(shape) => {
                a.snapped = Some(shapes::shape_points(&shape, &drawn));
                true
            }
            None => false,
        }
    }

    pub fn cancel_stroke(&mut self) {
        self.active = None;
    }

    /// Erases along the eraser capsule on a page. Returns true if anything changed.
    pub fn erase(&mut self, page: &str, eraser: Eraser, partial: bool) -> bool {
        let Some(p) = self.doc.page(page) else { return false };
        let next = self.next_id();
        let mut n = 0;
        let mut changes = Vec::new();
        for stroke in self.doc.page_strokes(p) {
            if partial {
                if let Some(pieces) = erase::split(stroke, &eraser) {
                    changes.push(Change::SetStrokeVisible { stroke: stroke.id.clone(), visible: false });
                    for points in pieces {
                        let piece = Stroke { id: next.entity(n), page: page.into(), style: stroke.style, points };
                        n += 1;
                        changes.push(Change::AddStroke { stroke: StrokeRecord::from(&piece) });
                    }
                }
            } else if erase::hits(stroke, &eraser) {
                changes.push(Change::SetStrokeVisible { stroke: stroke.id.clone(), visible: false });
            }
        }
        if changes.is_empty() {
            return false;
        }
        self.perform(changes);
        true
    }

    // MARK: - Meshes

    /// All visible strokes of a page: highlighters first (under the ink), then
    /// pens, each stroke at its own depth.
    pub fn page_mesh(&mut self, page: &str) -> Mesh {
        let mut out = Mesh::new();
        let Some(p) = self.doc.page(page) else { return out };
        let strokes: Vec<&Stroke> = self.doc.page_strokes(p).collect();
        for s in &strokes {
            if !self.stroke_meshes.contains_key(&s.id) {
                self.stroke_meshes.insert(s.id.clone(), mesh::tessellate_stroke(&s.points, &s.style));
            }
        }
        let (mut hl, mut pen) = (mesh::LAYER_HIGHLIGHTER, mesh::LAYER_PEN);
        for highlighters in [true, false] {
            for s in strokes.iter().filter(|s| s.style.tool.is_highlighter() == highlighters) {
                let ordinal = if highlighters { &mut hl } else { &mut pen };
                out.append(&self.stroke_meshes[&s.id], mesh::layer_depth(*ordinal));
                *ordinal += 1;
            }
        }
        out
    }

    pub fn info(&self) -> NotebookInfo {
        NotebookInfo {
            id: self.manifest.id.clone(),
            title: self.doc.title.value.clone(),
            created: self.manifest.created,
            modified: self.ops.iter().map(|o| o.time).max().unwrap_or(self.manifest.created),
            pages: self
                .doc
                .visible_pages()
                .map(|p| PageInfo {
                    id: p.id.clone(),
                    template: p.template.value,
                    revision: p.revision,
                    stroke_count: self.doc.page_strokes(p).count(),
                })
                .collect(),
            can_undo: self.can_undo(),
            can_redo: self.can_redo(),
            revision: self.revision,
        }
    }
}
