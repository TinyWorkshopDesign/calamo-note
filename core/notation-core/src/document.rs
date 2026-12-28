//! Document state: the result of applying operations in their total order.
//!
//! Every mutable property is a last-writer-wins register stamped with the id of
//! the operation that set it, so applying the same set of operations always gives
//! the same state, whatever order the device logs were read in.

use crate::cover::Cover;
use crate::model::{Background, PageTemplate, Paper, Stroke};
use crate::ops::{Change, Op, OpId};
use crate::placement::{turned_paper, Placement};
use crate::sheet::{Table, Tables};
use crate::table::TableChange;
use crate::text::{TextBox, TextContent, TextFrame};
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct Register<T> {
    pub value: T,
    pub stamp: OpId,
}

impl<T> Register<T> {
    pub(crate) fn new(value: T, stamp: OpId) -> Self {
        Register { value, stamp }
    }
    pub(crate) fn set(&mut self, value: T, stamp: &OpId) -> bool {
        if *stamp > self.stamp {
            self.value = value;
            self.stamp = stamp.clone();
            true
        } else {
            false
        }
    }
}

#[derive(Clone, Debug)]
pub struct Page {
    pub id: String,
    pub created: OpId,
    pub template: Register<PageTemplate>,
    pub visible: Register<bool>,
    /// Explicit sort key; None = creation rank.
    pub position: Register<Option<f64>>,
    /// Paper before turning the page (see `shown_paper`).
    pub paper: Register<Paper>,
    /// Clockwise quarter turns, 0...3.
    pub turns: Register<u8>,
    pub background: Option<Background>,
    /// Stroke ids in creation order.
    pub strokes: Vec<String>,
    /// Text box ids in creation order.
    pub texts: Vec<String>,
    /// Bumped whenever something on the page changes (for render caches).
    pub revision: u64,
    /// The same, only for how its tables look.
    pub tables_revision: u64,
}

impl Page {
    pub fn placement(&self) -> Placement {
        Placement::new(self.turns.value, &self.paper.value)
    }

    /// Paper as shown, with width and height swapped if the page is on its side.
    pub fn shown_paper(&self) -> Paper {
        turned_paper(self.paper.value, self.turns.value)
    }
}

fn turns(rotation: u32) -> u8 {
    (rotation / 90 % 4) as u8
}

#[derive(Clone, Debug)]
pub struct StrokeEntry {
    /// As shown on its page.
    pub stroke: Stroke,
    /// Placement of the page `stroke` was converted for.
    pub placement: Placement,
    pub created: OpId,
    pub visible: Register<bool>,
}

/// A text box, as stored (before turning its page).
#[derive(Clone, Debug)]
pub struct TextEntry {
    pub page: String,
    pub frame: Register<TextFrame>,
    pub content: Register<TextContent>,
    pub created: OpId,
    pub visible: Register<bool>,
}

#[derive(Clone, Debug)]
pub struct Document {
    pub title: Register<String>,
    /// Folder the notebook is listed in ("" = none).
    pub folder: Register<String>,
    /// When it was deleted (0 = it is not), see `Change::SetDeleted`.
    pub deleted: Register<u64>,
    pub favorite: Register<bool>,
    pub cover: Register<Cover>,
    /// All pages (including deleted ones) in creation order.
    pub pages: Vec<Page>,
    page_index: HashMap<String, usize>,
    pub strokes: HashMap<String, StrokeEntry>,
    pub texts: HashMap<String, TextEntry>,
    pub tables: Tables,
    revision_counter: u64,
}

impl Default for Document {
    fn default() -> Self {
        Document {
            title: Register::new(String::new(), OpId::zero()),
            folder: Register::new(String::new(), OpId::zero()),
            deleted: Register::new(0, OpId::zero()),
            favorite: Register::new(false, OpId::zero()),
            cover: Register::new(Cover::default(), OpId::zero()),
            pages: Vec::new(),
            page_index: HashMap::new(),
            strokes: HashMap::new(),
            texts: HashMap::new(),
            tables: Tables::default(),
            revision_counter: 0,
        }
    }
}

impl Document {
    /// Builds the state from operations already sorted by `Op::cmp_order`.
    pub fn from_sorted_ops(ops: &[Op], revision_start: u64) -> Document {
        let mut d = Document { revision_counter: revision_start, ..Default::default() };
        for op in ops {
            d.apply_changes(op);
        }
        d.settle();
        d
    }

    pub fn revision_counter(&self) -> u64 {
        self.revision_counter
    }

    /// Converts the strokes of page `i` after its rotation or paper changed.
    fn place_strokes(&mut self, i: usize) {
        let to = self.pages[i].placement();
        for id in &self.pages[i].strokes {
            let Some(e) = self.strokes.get_mut(id) else { continue };
            if e.placement != to {
                e.stroke = to.show(e.placement.store(e.stroke.clone()));
                e.placement = to;
            }
        }
    }

    fn touch_page(&mut self, page: &str) {
        if let Some(&i) = self.page_index.get(page) {
            self.revision_counter += 1;
            self.pages[i].revision = self.revision_counter;
        }
    }

    pub fn page(&self, id: &str) -> Option<&Page> {
        self.page_index.get(id).map(|&i| &self.pages[i])
    }

    /// Sort key of a page: its explicit position, or its creation rank.
    pub fn effective_position(&self, page: &Page) -> f64 {
        page.position.value.unwrap_or_else(|| self.page_index.get(&page.id).copied().unwrap_or(0) as f64)
    }

    /// All pages (including deleted ones) in display order.
    pub fn ordered_pages(&self) -> Vec<&Page> {
        let mut v: Vec<&Page> = self.pages.iter().collect();
        v.sort_by(|a, b| {
            self.effective_position(a)
                .partial_cmp(&self.effective_position(b))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.created.cmp(&b.created))
        });
        v
    }

    /// Visible pages in display order.
    pub fn visible_pages(&self) -> impl Iterator<Item = &Page> {
        self.ordered_pages().into_iter().filter(|p| p.visible.value)
    }

    pub fn is_stroke_visible(&self, id: &str) -> bool {
        self.strokes.get(id).map(|e| e.visible.value).unwrap_or(false)
    }

    /// Visible strokes of a page in creation order.
    pub fn page_strokes<'a>(&'a self, page: &'a Page) -> impl Iterator<Item = &'a Stroke> + 'a {
        page.strokes.iter().filter_map(move |id| {
            let e = self.strokes.get(id)?;
            e.visible.value.then_some(&e.stroke)
        })
    }

    /// A visible text box, as shown on its page.
    pub fn text(&self, id: &str) -> Option<TextBox> {
        let e = self.texts.get(id).filter(|e| e.visible.value)?;
        let placement = self.page(&e.page).map(Page::placement).unwrap_or_default();
        let (frame, content) = (placement.show_text(e.frame.value), e.content.value.clone());
        Some(TextBox { id: id.into(), page: e.page.clone(), frame, content })
    }

    /// Visible text boxes of a page in creation order.
    pub fn page_texts<'a>(&'a self, page: &'a Page) -> impl Iterator<Item = TextBox> + 'a {
        page.texts.iter().filter_map(|id| self.text(id))
    }

    /// Visible tables of a page in creation order, under its text boxes.
    pub fn page_tables<'a>(&'a self, page: &'a Page) -> impl Iterator<Item = &'a Table> + 'a {
        self.tables.shown().filter(|t| t.page == page.id)
    }

    pub fn apply(&mut self, op: &Op) {
        self.apply_changes(op);
        self.settle();
    }

    /// Calculates the tables again, where they changed.
    fn settle(&mut self) {
        for page in self.tables.settle() {
            self.touch_page(&page);
            if let Some(&i) = self.page_index.get(&page) {
                self.pages[i].tables_revision = self.pages[i].revision;
            }
        }
    }

    fn apply_changes(&mut self, op: &Op) {
        let id = op.id();
        let mut hidden = None;
        for change in &op.changes {
            self.apply_change(change, &id);
            if let Change::SetPageVisible { page, visible: false } = change {
                hidden = self.page_index.get(page).copied().or(hidden);
            }
        }
        // Concurrent deletions can each be valid locally but hide every page
        // together. In total log order keep the last page, including its ink.
        // Check the whole operation so a grouped replacement stays atomic.
        if let Some(i) = hidden {
            if self.pages[i].visible.stamp == id && !self.pages.iter().any(|p| p.visible.value) {
                self.pages[i].visible.value = true;
                self.tables.set_page_visible(&self.pages[i].id, true);
            }
        }
        for change in &op.tables {
            self.apply_table(change, &id);
        }
    }

    fn apply_table(&mut self, change: &TableChange, id: &OpId) {
        let (pages, index) = (&self.pages, &self.page_index);
        self.tables.apply(change, id, |page| index.get(page).is_some_and(|i| pages[*i].visible.value));
    }

    fn apply_change(&mut self, change: &Change, id: &OpId) {
        match change {
            Change::SetTitle { title } => {
                self.title.set(title.clone(), id);
            }
            Change::SetFolder { folder } => {
                self.folder.set(folder.clone(), id);
            }
            Change::SetDeleted { deleted } => {
                self.deleted.set(*deleted, id);
            }
            Change::SetFavorite { favorite } => {
                self.favorite.set(*favorite, id);
            }
            Change::SetCover { cover } => {
                self.cover.set(cover.clone(), id);
            }
            Change::AddPage { page, template, position, paper, background, rotation } => {
                if self.page_index.contains_key(page) {
                    return;
                }
                let p = Page {
                    id: page.clone(),
                    created: id.clone(),
                    template: Register::new(*template, id.clone()),
                    visible: Register::new(true, id.clone()),
                    position: Register::new(*position, id.clone()),
                    paper: Register::new(paper.map(Paper::clamped).unwrap_or_default(), id.clone()),
                    turns: Register::new(turns(*rotation), id.clone()),
                    background: background.clone(),
                    strokes: Vec::new(),
                    texts: Vec::new(),
                    revision: 0,
                    tables_revision: 0,
                };
                // Pages are ordered by the id of the operation that created them.
                // Nearly always the last one: importing or loading a long document
                // must not rebuild the index for every page.
                let pos = self.pages.partition_point(|q| q.created <= p.created);
                if pos == self.pages.len() {
                    self.page_index.insert(page.clone(), pos);
                    self.pages.push(p);
                } else {
                    self.pages.insert(pos, p);
                    self.reindex_pages();
                }
                self.touch_page(page);
            }
            Change::SetPageTemplate { page, template } => {
                if let Some(&i) = self.page_index.get(page) {
                    if self.pages[i].template.set(*template, id) {
                        self.touch_page(page);
                    }
                }
            }
            Change::SetPagePosition { page, position } => {
                if let Some(&i) = self.page_index.get(page) {
                    if self.pages[i].position.set(Some(*position), id) {
                        self.touch_page(page);
                    }
                }
            }
            Change::SetPagePaper { page, paper } => {
                if let Some(&i) = self.page_index.get(page) {
                    if self.pages[i].paper.set(paper.clamped(), id) {
                        self.place_strokes(i);
                        self.touch_page(page);
                    }
                }
            }
            Change::SetPageRotation { page, rotation } => {
                if let Some(&i) = self.page_index.get(page) {
                    if self.pages[i].turns.set(turns(*rotation), id) {
                        self.place_strokes(i);
                        self.touch_page(page);
                    }
                }
            }
            Change::SetPageVisible { page, visible } => {
                if let Some(&i) = self.page_index.get(page) {
                    if self.pages[i].visible.set(*visible, id) {
                        self.tables.set_page_visible(page, *visible);
                        self.touch_page(page);
                    }
                }
            }
            Change::AddStroke { stroke } => {
                if self.strokes.contains_key(&stroke.id) {
                    return;
                }
                let placement = self.page(&stroke.page).map(Page::placement).unwrap_or_default();
                let s = placement.show(stroke.to_stroke());
                let page = s.page.clone();
                let sid = s.id.clone();
                self.strokes.insert(
                    sid.clone(),
                    StrokeEntry { stroke: s, placement, created: id.clone(), visible: Register::new(true, id.clone()) },
                );
                if let Some(&i) = self.page_index.get(&page) {
                    let strokes = &self.pages[i].strokes;
                    // After the strokes of the same operation: they keep its order.
                    let pos = strokes.partition_point(|other| {
                        self.strokes.get(other).map(|e| e.created <= *id).unwrap_or(true)
                    });
                    self.pages[i].strokes.insert(pos, sid);
                    self.touch_page(&page);
                }
            }
            Change::SetStrokeVisible { stroke, visible } => {
                let Some(e) = self.strokes.get_mut(stroke) else { return };
                if e.visible.set(*visible, id) {
                    let page = e.stroke.page.clone();
                    self.touch_page(&page);
                }
            }
            Change::AddText { text } => {
                if self.texts.contains_key(&text.id) {
                    return;
                }
                let entry = TextEntry {
                    page: text.page.clone(),
                    frame: Register::new(text.frame, id.clone()),
                    content: Register::new(text.content.clone(), id.clone()),
                    created: id.clone(),
                    visible: Register::new(true, id.clone()),
                };
                self.texts.insert(text.id.clone(), entry);
                if let Some(&i) = self.page_index.get(&text.page) {
                    let pos = self.pages[i].texts.partition_point(|t| self.texts.get(t).is_none_or(|e| e.created <= *id));
                    self.pages[i].texts.insert(pos, text.id.clone());
                    self.touch_page(&text.page);
                }
            }
            Change::SetTextFrame { text, frame } => self.set_text(text, |e| e.frame.set(*frame, id)),
            Change::SetTextContent { text, content } => self.set_text(text, |e| e.content.set(content.clone(), id)),
            Change::SetTextVisible { text, visible } => self.set_text(text, |e| e.visible.set(*visible, id)),
            Change::Table(change) => self.apply_table(change, id),
        }
    }

    fn set_text(&mut self, text: &str, set: impl FnOnce(&mut TextEntry) -> bool) {
        let Some(e) = self.texts.get_mut(text) else { return };
        if set(e) {
            let page = e.page.clone();
            self.touch_page(&page);
        }
    }

    fn reindex_pages(&mut self) {
        self.page_index = self.pages.iter().enumerate().map(|(i, p)| (p.id.clone(), i)).collect();
    }

    /// Changes that undo `changes` if applied now (computed before applying them).
    pub fn inverse(&self, changes: &[Change]) -> Vec<Change> {
        let mut out: Vec<Change> = changes
            .iter()
            .filter_map(|c| match c {
                Change::Table(t) => self.tables.inverse(t).map(Change::Table),
                Change::SetTitle { .. } => Some(Change::SetTitle { title: self.title.value.clone() }),
                Change::SetFolder { .. } => Some(Change::SetFolder { folder: self.folder.value.clone() }),
                Change::SetDeleted { .. } => Some(Change::SetDeleted { deleted: self.deleted.value }),
                Change::SetFavorite { .. } => Some(Change::SetFavorite { favorite: self.favorite.value }),
                Change::SetCover { .. } => Some(Change::SetCover { cover: self.cover.value.clone() }),
                Change::AddPage { page, .. } => Some(Change::SetPageVisible { page: page.clone(), visible: false }),
                Change::SetPageTemplate { page, .. } => self
                    .page(page)
                    .map(|p| Change::SetPageTemplate { page: page.clone(), template: p.template.value }),
                Change::SetPageVisible { page, .. } => self
                    .page(page)
                    .map(|p| Change::SetPageVisible { page: page.clone(), visible: p.visible.value }),
                Change::SetPagePosition { page, .. } => self
                    .page(page)
                    .map(|p| Change::SetPagePosition { page: page.clone(), position: self.effective_position(p) }),
                Change::SetPagePaper { page, .. } => self
                    .page(page)
                    .map(|p| Change::SetPagePaper { page: page.clone(), paper: p.paper.value }),
                Change::SetPageRotation { page, .. } => self
                    .page(page)
                    .map(|p| Change::SetPageRotation { page: page.clone(), rotation: p.turns.value as u32 * 90 }),
                Change::AddStroke { stroke } => {
                    Some(Change::SetStrokeVisible { stroke: stroke.id.clone(), visible: false })
                }
                Change::SetStrokeVisible { stroke, .. } => Some(Change::SetStrokeVisible {
                    stroke: stroke.clone(),
                    visible: self.is_stroke_visible(stroke),
                }),
                Change::AddText { text } => Some(Change::SetTextVisible { text: text.id.clone(), visible: false }),
                Change::SetTextFrame { text, .. } => {
                    self.texts.get(text).map(|e| Change::SetTextFrame { text: text.clone(), frame: e.frame.value })
                }
                Change::SetTextContent { text, .. } => {
                    self.texts.get(text).map(|e| Change::SetTextContent { text: text.clone(), content: e.content.value.clone() })
                }
                Change::SetTextVisible { text, .. } => {
                    self.texts.get(text).map(|e| Change::SetTextVisible { text: text.clone(), visible: e.visible.value })
                }
            })
            .collect();
        out.reverse();
        out
    }
}

/// The form of `changes` used to redo them: creations become "make visible again".
pub fn redo_form(changes: &[Change]) -> Vec<Change> {
    changes
        .iter()
        .map(|c| match c {
            Change::Table(t) => Change::Table(t.redo_form()),
            Change::AddPage { page, .. } => Change::SetPageVisible { page: page.clone(), visible: true },
            Change::AddStroke { stroke } => Change::SetStrokeVisible { stroke: stroke.id.clone(), visible: true },
            Change::AddText { text } => Change::SetTextVisible { text: text.id.clone(), visible: true },
            other => other.clone(),
        })
        .collect()
}
