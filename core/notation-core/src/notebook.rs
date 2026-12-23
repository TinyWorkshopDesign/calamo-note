//! An open notebook: merged state of all device logs, local edits, undo/redo,
//! the stroke being drawn and render meshes.

use crate::cover::Cover;
use crate::document::{redo_form, Document, Page, StrokeEntry};
use crate::erase::{self, Eraser};
use crate::ink::{RawSample, StrokeBuilder};
use crate::mesh::{self, Mesh, Vertex};
use crate::model::{Background, InkPoint, PageTemplate, Paper, Stroke, StrokeStyle};
use crate::geometry::{point_in_polygon, Affine, Rect, V2};
use crate::model::Color;
use crate::shapes;
use crate::ops::{Change, Op, OpId, StrokeRecord};
use crate::placement::{turned_paper, Placement};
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

/// Strokes picked with the lasso, with a pending transform shown live while
/// the user drags; committed as one undoable operation.
struct Selection {
    page: String,
    ids: Vec<String>,
    transform: Affine,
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
    /// Paper as shown (width and height swapped if the page is on its side).
    pub paper: Paper,
    /// Clockwise degrees the page is turned by: 0, 90, 180 or 270.
    pub rotation: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<Background>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotebookInfo {
    pub id: String,
    pub title: String,
    /// Folder the notebook is listed in ("" = none).
    pub folder: String,
    pub cover: Cover,
    pub created: u64,
    /// Last change to the notebook itself (folder, cover, favorite and deletion do not count).
    pub modified: u64,
    /// When it was deleted; 0 = it is not.
    pub deleted: u64,
    /// From when a deleted notebook can be removed for good; 0 = it is not deleted.
    pub expires: u64,
    pub favorite: bool,
    pub pages: Vec<PageInfo>,
    pub can_undo: bool,
    pub can_redo: bool,
    pub revision: u64,
}

/// How long deleted notebooks can be recovered.
pub const DELETED_KEPT_MS: u64 = 30 * 24 * 60 * 60 * 1000;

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
    selection: Option<Selection>,
    /// With the placement of the page they were made for.
    stroke_meshes: HashMap<String, (Placement, Mesh)>,
    revision: u64,
}

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The change adding a stroke given as shown on its page.
fn add_stroke(placement: Placement, s: Stroke) -> Change {
    Change::AddStroke { stroke: StrokeRecord::from(&placement.store(s)) }
}

/// Mesh of a stroke, made again if its page was turned since.
fn stroke_mesh<'a>(cache: &'a mut HashMap<String, (Placement, Mesh)>, e: &StrokeEntry) -> &'a Mesh {
    let make = || (e.placement, mesh::tessellate_stroke(&e.stroke.points, &e.stroke.style));
    let cached = cache.entry(e.stroke.id.clone()).or_insert_with(make);
    if cached.0 != e.placement {
        *cached = make();
    }
    &cached.1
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
        nb.commit(vec![Change::SetTitle { title: title.into() }, Change::AddPage { page, template, position: None, paper: None, background: None, rotation: 0 }]);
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
            selection: None,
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
        self.selection = None;
        let Some(e) = self.undo.pop() else { return false };
        self.commit(e.undo.clone());
        self.redo.push(e);
        true
    }

    pub fn redo(&mut self) -> bool {
        self.end_group();
        self.selection = None;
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

    /// Lists the notebook in a folder ("" = none). Not an undoable action.
    pub fn set_folder(&mut self, folder: &str) {
        if self.doc.folder.value != folder {
            self.commit(vec![Change::SetFolder { folder: folder.into() }]);
        }
    }

    /// Puts the notebook among the deleted ones since `deleted` (milliseconds since
    /// 1970), or takes it back (0). Nothing is removed. Not an undoable action.
    pub fn set_deleted(&mut self, deleted: u64) {
        if self.doc.deleted.value != deleted {
            self.commit(vec![Change::SetDeleted { deleted }]);
        }
    }

    /// Puts the notebook among the favorites, or takes it out. Not an undoable action.
    pub fn set_favorite(&mut self, favorite: bool) {
        if self.doc.favorite.value != favorite {
            self.commit(vec![Change::SetFavorite { favorite }]);
        }
    }

    /// Changes the cover. Not an undoable action.
    pub fn set_cover(&mut self, cover: Cover) {
        if self.doc.cover.value != cover {
            self.commit(vec![Change::SetCover { cover }]);
        }
    }

    /// Appends a page with the paper of the last page.
    pub fn add_page(&mut self, template: PageTemplate) -> String {
        let last = self.doc.visible_pages().last().map(|p| p.id.clone());
        self.add_page_after(last.as_deref(), Some(template))
    }

    /// Visible pages in display order with their sort keys.
    fn ordered_visible(&self) -> Vec<(String, f64)> {
        self.doc.visible_pages().map(|p| (p.id.clone(), self.doc.effective_position(p))).collect()
    }

    /// Position between the visible pages at `index - 1` and `index`.
    fn position_at(list: &[(String, f64)], index: usize) -> f64 {
        match (index.checked_sub(1).and_then(|i| list.get(i)), list.get(index)) {
            (Some(a), Some(b)) => (a.1 + b.1) * 0.5,
            (Some(a), None) => a.1 + 1.0,
            (None, Some(b)) => b.1 - 1.0,
            (None, None) => 0.0,
        }
    }

    /// Inserts a page after `after` (None: at the start) with that page's paper
    /// and, unless given, its template. Returns the new page id.
    pub fn add_page_after(&mut self, after: Option<&str>, template: Option<PageTemplate>) -> String {
        let list = self.ordered_visible();
        let index = after.and_then(|a| list.iter().position(|p| p.0 == a)).map(|i| i + 1).unwrap_or(0);
        let position = Self::position_at(&list, index);
        let source = after.and_then(|a| self.doc.page(a)).or_else(|| self.doc.visible_pages().next());
        let paper = source.map(|p| p.shown_paper());
        let template = template.or(source.map(|p| p.template.value)).unwrap_or_default();
        let page = self.next_id().entity(0);
        self.perform(vec![Change::AddPage { page: page.clone(), template, position: Some(position), paper, background: None, rotation: 0 }]);
        page
    }

    /// Moves a page to `index` among the visible pages.
    pub fn move_page(&mut self, page: &str, index: usize) -> bool {
        let mut list = self.ordered_visible();
        let Some(from) = list.iter().position(|p| p.0 == page) else { return false };
        list.remove(from);
        let index = index.min(list.len());
        if index == from {
            return false;
        }
        let position = Self::position_at(&list, index);
        self.perform(vec![Change::SetPagePosition { page: page.into(), position }]);
        true
    }

    /// Copies a page with its strokes right after it. Returns the new page id.
    pub fn duplicate_page(&mut self, page: &str) -> Option<String> {
        let p = self.doc.page(page)?;
        let (template, paper, background) = (p.template.value, p.paper.value, p.background.clone());
        let (rotation, placement) = (p.turns.value as u32 * 90, p.placement());
        let strokes: Vec<Stroke> = self.doc.page_strokes(p).cloned().collect();
        let list = self.ordered_visible();
        let index = list.iter().position(|q| q.0 == page)? + 1;
        let position = Self::position_at(&list, index);
        let next = self.next_id();
        let new_page = next.entity(0);
        let mut changes =
            vec![Change::AddPage { page: new_page.clone(), template, position: Some(position), paper: Some(paper), background, rotation }];
        for (n, s) in strokes.into_iter().enumerate() {
            let copy = Stroke { id: next.entity(n + 1), page: new_page.clone(), ..s };
            changes.push(add_stroke(placement, copy));
        }
        self.perform(changes);
        Some(new_page)
    }

    /// Inserts one page per document page after `after` (None: at the start),
    /// each sized `sizes[i]` (points) with page `i` of `asset` as background.
    /// One undo step. Returns the new page ids.
    pub fn insert_document_pages(&mut self, after: Option<&str>, asset: &str, sizes: &[(f32, f32)]) -> Vec<String> {
        if sizes.is_empty() {
            return Vec::new();
        }
        let list = self.ordered_visible();
        let index = after.and_then(|a| list.iter().position(|p| p.0 == a)).map(|i| i + 1).unwrap_or(0);
        let start = Self::position_at(&list, index);
        let end = list.get(index).map(|p| p.1);
        let next = self.next_id();
        let n = sizes.len();
        let mut ids = Vec::new();
        let changes: Vec<Change> = sizes
            .iter()
            .enumerate()
            .map(|(i, &(w, h))| {
                // Spread the new pages between the neighbours.
                let position = match end {
                    Some(e) => start + (e - start) * i as f64 / n as f64,
                    None => start + i as f64,
                };
                let id = next.entity(i);
                ids.push(id.clone());
                Change::AddPage {
                    page: id,
                    template: PageTemplate::Blank,
                    position: Some(position),
                    paper: Some(Paper { width: w, height: h, ..Paper::default() }.clamped()),
                    background: Some(Background { asset: asset.into(), page: i as u32 }),
                    rotation: 0,
                }
            })
            .collect();
        self.perform(changes);
        ids
    }

    /// Turns a page with everything on it by clockwise quarter turns (negative:
    /// counterclockwise); with `whole_document` all pages of the imported document
    /// it comes from. One undo step.
    pub fn rotate_page(&mut self, page: &str, quarter_turns: i32, whole_document: bool) -> bool {
        let by = quarter_turns.rem_euclid(4) as u32;
        let Some(asset) = self.doc.page(page).map(|p| p.background.as_ref().map(|b| &b.asset)) else { return false };
        if by == 0 {
            return false;
        }
        let whole_document = whole_document && asset.is_some();
        let changes: Vec<Change> = self
            .doc
            .visible_pages()
            .filter(|p| if whole_document { p.background.as_ref().map(|b| &b.asset) == asset } else { p.id == page })
            .map(|p| Change::SetPageRotation { page: p.id.clone(), rotation: (p.turns.value as u32 + by) % 4 * 90 })
            .collect();
        if changes.is_empty() {
            return false;
        }
        self.selection = None;
        self.perform(changes);
        true
    }

    fn placement(&self, page: &str) -> Placement {
        self.doc.page(page).map(Page::placement).unwrap_or_default()
    }

    /// Sets the paper (as shown) of one page, or of every page when `page` is None (one undo step).
    pub fn set_paper(&mut self, page: Option<&str>, paper: Paper) -> bool {
        let paper = paper.clamped();
        let targets: Vec<String> = match page {
            Some(p) => vec![p.to_string()],
            None => self.doc.visible_pages().map(|p| p.id.clone()).collect(),
        };
        let changes: Vec<Change> = targets
            .into_iter()
            .filter_map(|id| self.doc.page(&id))
            .filter(|p| p.shown_paper() != paper)
            .map(|p| Change::SetPagePaper { page: p.id.clone(), paper: turned_paper(paper, p.turns.value) })
            .collect();
        if changes.is_empty() {
            return false;
        }
        self.perform(changes);
        true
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
        self.perform(vec![add_stroke(self.placement(&stroke.page), stroke)]);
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
                        changes.push(add_stroke(p.placement(), piece));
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
        let hidden: &[String] = match &self.selection {
            Some(sel) if sel.page == page => &sel.ids,
            _ => &[],
        };
        let strokes: Vec<&Stroke> = self.doc.page_strokes(p).filter(|s| !hidden.contains(&s.id)).collect();
        for s in &strokes {
            if let Some(e) = self.doc.strokes.get(&s.id) {
                stroke_mesh(&mut self.stroke_meshes, e);
            }
        }
        let (mut hl, mut pen) = (mesh::LAYER_HIGHLIGHTER, mesh::LAYER_PEN);
        for highlighters in [true, false] {
            for s in strokes.iter().filter(|s| s.style.tool.is_highlighter() == highlighters) {
                let ordinal = if highlighters { &mut hl } else { &mut pen };
                out.append(&self.stroke_meshes[&s.id].1,mesh::layer_depth(*ordinal));
                *ordinal += 1;
            }
        }
        out
    }

    pub fn info(&self) -> NotebookInfo {
        let listing = |c: &Change| {
            matches!(c, Change::SetFolder { .. } | Change::SetCover { .. } | Change::SetDeleted { .. } | Change::SetFavorite { .. })
        };
        let modified = self
            .ops
            .iter()
            .filter(|o| !o.changes.iter().all(listing))
            .map(|o| o.time)
            .max()
            .unwrap_or(self.manifest.created);
        let deleted = self.doc.deleted.value;
        NotebookInfo {
            id: self.manifest.id.clone(),
            title: self.doc.title.value.clone(),
            created: self.manifest.created,
            folder: self.doc.folder.value.clone(),
            cover: self.doc.cover.value.clone(),
            modified,
            deleted,
            favorite: self.doc.favorite.value,
            // Written in meanwhile on another device, it is kept longer.
            expires: if deleted == 0 { 0 } else { deleted.max(modified).saturating_add(DELETED_KEPT_MS) },
            pages: self
                .doc
                .visible_pages()
                .map(|p| PageInfo {
                    id: p.id.clone(),
                    template: p.template.value,
                    paper: p.shown_paper(),
                    rotation: p.turns.value as u32 * 90,
                    background: p.background.clone(),
                    revision: p.revision,
                    stroke_count: self.doc.page_strokes(p).count(),
                })
                .collect(),
            can_undo: self.can_undo(),
            can_redo: self.can_redo(),
            revision: self.revision,
        }
    }

    // MARK: - Selection (lasso)

    /// Selects the strokes of a page that lie mostly inside the lasso polygon.
    /// Returns the number selected (0 clears the selection).
    pub fn select_lasso(&mut self, page: &str, polygon: &[V2]) -> usize {
        self.selection = None;
        let Some(p) = self.doc.page(page) else { return 0 };
        let ids: Vec<String> = self
            .doc
            .page_strokes(p)
            .filter(|s| {
                let inside = s.points.iter().filter(|q| point_in_polygon((q.x, q.y), polygon)).count();
                inside * 2 >= s.points.len().max(1)
            })
            .map(|s| s.id.clone())
            .collect();
        let n = ids.len();
        if n > 0 {
            self.selection = Some(Selection { page: page.into(), ids, transform: Affine::IDENTITY });
        }
        n
    }

    pub fn clear_selection(&mut self) {
        self.selection = None;
    }

    pub fn selection_page(&self) -> Option<&str> {
        self.selection.as_ref().map(|s| s.page.as_str())
    }

    pub fn selection_count(&self) -> usize {
        self.selection.as_ref().map(|s| s.ids.len()).unwrap_or(0)
    }

    /// Live transform applied to the selection until committed.
    pub fn set_selection_transform(&mut self, t: Affine) {
        if let Some(s) = &mut self.selection {
            s.transform = t;
        }
    }

    fn selected_strokes(&self) -> Vec<&Stroke> {
        let Some(sel) = &self.selection else { return Vec::new() };
        sel.ids.iter().filter_map(|id| self.doc.strokes.get(id)).map(|e| &e.stroke).collect()
    }

    /// Bounds of the selected strokes before the live transform.
    pub fn selection_bounds(&self) -> Option<Rect> {
        let mut r = Rect::empty();
        for s in self.selected_strokes() {
            let b = s.bounds();
            r.include(b.min_x, b.min_y);
            r.include(b.max_x, b.max_y);
        }
        (!r.is_empty()).then_some(r)
    }

    /// Selected strokes with the live transform, drawn above the page.
    pub fn selection_mesh(&mut self) -> Mesh {
        let mut out = Mesh::new();
        let Some(sel) = &self.selection else { return out };
        let t = sel.transform;
        let ids = sel.ids.clone();
        for id in &ids {
            let Some(e) = self.doc.strokes.get(id) else { continue };
            let m = stroke_mesh(&mut self.stroke_meshes, e);
            let base = out.vertices.len() as u32;
            let z = mesh::layer_depth(if e.stroke.style.tool.is_highlighter() { mesh::LAYER_ACTIVE_HIGHLIGHTER } else { mesh::LAYER_ACTIVE_PEN });
            out.vertices.extend(m.vertices.iter().map(|v| {
                let (x, y) = t.apply((v.x, v.y));
                Vertex { x, y, z, ..*v }
            }));
            out.indices.extend(m.indices.iter().map(|i| i + base));
        }
        out
    }

    /// Dashed frame around the transformed selection with scale handles at the
    /// corners and a rotation handle above the top edge. Sizes are in screen
    /// points divided by `zoom` (page points per screen point inverse).
    pub fn selection_outline_mesh(&self, zoom: f32) -> Mesh {
        let mut m = Mesh::new();
        let (Some(sel), Some(b)) = (&self.selection, self.selection_bounds()) else { return m };
        let t = sel.transform;
        let z = zoom.max(0.01);
        let pad = SELECTION_PADDING / z;
        let corners: Vec<V2> = [(b.min_x - pad, b.min_y - pad), (b.max_x + pad, b.min_y - pad), (b.max_x + pad, b.max_y + pad), (b.min_x - pad, b.max_y + pad)]
            .iter()
            .map(|&p| t.apply(p))
            .collect();
        let blue = Color(0x0A84FFFF).packed_le();
        let mut frame = corners.clone();
        frame.push(corners[0]);
        m.dashed_polyline(&frame, 1.5 / z, 6.0 / z, 4.0 / z, blue);
        // Rotation handle: above the middle of the top edge, away from the centre.
        let top = ((corners[0].0 + corners[1].0) * 0.5, (corners[0].1 + corners[1].1) * 0.5);
        let rot = t.rotation();
        let up = (rot.sin(), -rot.cos());
        let sign = if t.a * t.d - t.b * t.c < 0.0 { -1.0 } else { 1.0 };
        let handle = (top.0 + up.0 * sign * ROTATE_HANDLE_OFFSET / z, top.1 + up.1 * sign * ROTATE_HANDLE_OFFSET / z);
        m.dashed_polyline(&[top, handle], 1.5 / z, 0.0, 0.0, blue);
        let white = Color(0xFFFFFFFF).packed_le();
        for &c in corners.iter().chain(std::iter::once(&handle)) {
            m.disc(c.0, c.1, HANDLE_RADIUS / z, blue);
            m.disc(c.0, c.1, (HANDLE_RADIUS - 1.5) / z, white);
        }
        m.set_depth(0.0);
        m
    }

    /// Applies the live transform for real (new strokes replace the selected
    /// ones; one undo step). The selection follows the new strokes.
    pub fn commit_selection_transform(&mut self) -> bool {
        let Some(sel) = &self.selection else { return false };
        if sel.transform.is_identity() {
            return false;
        }
        let t = sel.transform;
        let page = sel.page.clone();
        let placement = self.placement(&page);
        let scale = t.scale();
        let next = self.next_id();
        let mut changes = Vec::new();
        let mut new_ids = Vec::new();
        for (n, s) in self.selected_strokes().into_iter().enumerate() {
            changes.push(Change::SetStrokeVisible { stroke: s.id.clone(), visible: false });
            let points = s
                .points
                .iter()
                .map(|p| {
                    let (x, y) = t.apply((p.x, p.y));
                    InkPoint { x, y, azimuth: p.azimuth + t.rotation(), ..*p }.quantized()
                })
                .collect();
            let mut style = s.style;
            style.width = (style.width * scale).clamp(0.1, 200.0);
            let id = next.entity(n);
            new_ids.push(id.clone());
            changes.push(add_stroke(placement, Stroke { id, page: page.clone(), style, points }));
        }
        self.perform(changes);
        self.selection = Some(Selection { page, ids: new_ids, transform: Affine::IDENTITY });
        true
    }

    pub fn delete_selection(&mut self) -> bool {
        let Some(sel) = self.selection.take() else { return false };
        let changes: Vec<Change> = sel.ids.into_iter().map(|id| Change::SetStrokeVisible { stroke: id, visible: false }).collect();
        self.perform(changes);
        true
    }

    /// Gives the selected strokes a new color (highlighters keep their alpha).
    pub fn recolor_selection(&mut self, color: Color) -> bool {
        self.commit_selection_transform();
        let Some(sel) = &self.selection else { return false };
        let page = sel.page.clone();
        let placement = self.placement(&page);
        let next = self.next_id();
        let mut changes = Vec::new();
        let mut new_ids = Vec::new();
        for (n, s) in self.selected_strokes().into_iter().enumerate() {
            let mut style = s.style;
            let alpha = if style.tool.is_highlighter() { style.color.0 & 0xFF } else { color.0 & 0xFF };
            style.color = Color((color.0 & 0xFFFF_FF00) | alpha);
            if style == s.style {
                continue;
            }
            changes.push(Change::SetStrokeVisible { stroke: s.id.clone(), visible: false });
            let id = next.entity(n);
            new_ids.push(id.clone());
            changes.push(add_stroke(placement, Stroke { id, page: page.clone(), style, points: s.points.clone() }));
        }
        if changes.is_empty() {
            return false;
        }
        // Unchanged strokes stay selected under their old ids.
        let kept: Vec<String> = self
            .selected_strokes()
            .iter()
            .filter(|s| !changes.iter().any(|c| matches!(c, Change::SetStrokeVisible { stroke, .. } if *stroke == s.id)))
            .map(|s| s.id.clone())
            .collect();
        self.perform(changes);
        self.selection = Some(Selection { page, ids: kept.into_iter().chain(new_ids).collect(), transform: Affine::IDENTITY });
        true
    }

    /// The selected strokes as JSON, positioned relative to their centre
    /// (for copy and paste, also between notebooks).
    pub fn selection_json(&mut self) -> Option<String> {
        self.commit_selection_transform();
        let b = self.selection_bounds()?;
        let (cx, cy) = ((b.min_x + b.max_x) * 0.5, (b.min_y + b.max_y) * 0.5);
        let records: Vec<StrokeRecord> = self
            .selected_strokes()
            .iter()
            .map(|s| {
                let moved = Stroke {
                    id: String::new(),
                    page: String::new(),
                    style: s.style,
                    points: s.points.iter().map(|p| InkPoint { x: p.x - cx, y: p.y - cy, ..*p }).collect(),
                };
                StrokeRecord::from(&moved)
            })
            .collect();
        serde_json::to_string(&records).ok()
    }

    /// Pastes strokes from `selection_json` centred at `at`; selects them.
    pub fn paste_json(&mut self, page: &str, json: &str, at: V2) -> usize {
        let Ok(records) = serde_json::from_str::<Vec<StrokeRecord>>(json) else { return 0 };
        if self.doc.page(page).is_none() || records.is_empty() {
            return 0;
        }
        let placement = self.placement(page);
        let next = self.next_id();
        let mut ids = Vec::new();
        let changes: Vec<Change> = records
            .iter()
            .enumerate()
            .map(|(n, r)| {
                let s = r.to_stroke();
                let id = next.entity(n);
                ids.push(id.clone());
                let points = s.points.iter().map(|p| InkPoint { x: p.x + at.0, y: p.y + at.1, ..*p }.quantized()).collect();
                add_stroke(placement, Stroke { id, page: page.into(), style: s.style, points })
            })
            .collect();
        self.perform(changes);
        let n = ids.len();
        self.selection = Some(Selection { page: page.into(), ids, transform: Affine::IDENTITY });
        n
    }
}

/// Selection frame geometry in screen points (the app hit-tests the same values).
pub const SELECTION_PADDING: f32 = 8.0;
pub const HANDLE_RADIUS: f32 = 7.0;
pub const ROTATE_HANDLE_OFFSET: f32 = 28.0;
