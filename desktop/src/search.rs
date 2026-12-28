//! Searching the text of a notebook: its text boxes, imported documents and, as far
//! as another device has read it, handwriting. Case and accents do not count.

use crate::pdf::{self, PageKey, PageText};
use crate::written;
use notation_core::Notebook;
use notation_core::notebook::PageInfo;
use notation_core::recognized::{self, Texts};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use unicode_normalization::UnicodeNormalization;

/// Results shown at most.
pub const LIMIT: usize = 500;
/// Letters shown around a result.
const AROUND: usize = 30;

/// Keep the source character index through case folding and decomposition.
fn folded(text: &str) -> impl Iterator<Item = (char, usize)> + '_ {
    text.chars().enumerate().flat_map(|(i, c)| {
        c.to_lowercase().nfd().filter(|f| !unicode_normalization::char::is_combining_mark(*f)).map(move |f| (f, i))
    })
}

/// Non-overlapping ranges. Stopping at the result limit also stops reading the text.
pub fn find<'a>(text: &'a str, query: &str) -> impl Iterator<Item = (usize, usize)> + use<'a> {
    let q: Vec<_> = folded(query.trim()).map(|(c, _)| c).collect();
    let mut window = std::collections::VecDeque::new();
    let mut letters = folded(text);
    std::iter::from_fn(move || {
        if q.is_empty() { return None; }
        loop {
            while window.len() < q.len() { window.push_back(letters.next()?); }
            if window.iter().map(|(c, _)| c).eq(q.iter()) {
                let range = (window[0].1, window[q.len() - 1].1 + 1);
                window.clear();
                return Some(range);
            }
            window.pop_front();
        }
    })
}

#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// In a text box: letters of its text.
    Text { id: String, range: (usize, usize) },
    /// In a cell of a table, by its place.
    Cell { table: String, row: usize, column: usize },
    /// In an imported page or in handwriting: rectangles in page points, one per line.
    Page { rects: Vec<[f32; 4]> },
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub page: String,
    pub place: Place,
    pub before: String,
    pub found: String,
    pub after: String,
}

#[derive(Default)]
pub struct Search {
    /// Focus the query once the floating bar is visible.
    pub focus_query: bool,
    pub query: String,
    pub hits: Vec<Hit>,
    pub current: Option<usize>,
    /// Pages of documents read, None if they could not be.
    texts: HashMap<PageKey, Option<Arc<PageText>>>,
    asked: HashSet<PageKey>,
    /// A file arrived while a previous read was still running.
    retry_if_missing: HashSet<PageKey>,
    /// What was read in handwriting and scans, and the state of its files then.
    recognized: Texts,
    stamp: Vec<(String, u64)>,
    /// Lines of handwriting by page, with the `ink` they are of.
    lines: HashMap<String, (u64, Vec<u64>)>,
    /// Pages with handwriting, or scanned, that no device has read yet.
    pub unread: usize,
    /// The results are to be found again.
    pub dirty: bool,
    /// The current result changed: it is to be shown.
    pub moved: bool,
    /// The current result was chosen: it stays while more are found.
    pub chosen: bool,
}

impl Search {
    pub fn new() -> Search {
        Search::default()
    }

    /// Pages of documents still being read.
    pub fn reading(&self) -> usize {
        self.asked.iter().filter(|k| !self.texts.contains_key(*k)).count()
    }

    pub fn package_changed(&mut self) {
        self.retry_if_missing.extend(self.asked.iter().filter(|k| !self.texts.contains_key(*k)).cloned());
        self.texts.retain(|key, text| {
            if text.is_none() { self.asked.remove(key); }
            text.is_some()
        });
        self.dirty = true;
    }

    pub fn text_done(&mut self, key: PageKey, text: Option<Arc<PageText>>) {
        if self.asked.contains(&key) {
            if self.retry_if_missing.remove(&key) && text.is_none() {
                self.asked.remove(&key);
            } else {
                self.texts.insert(key, text);
            }
            self.dirty = true;
        }
    }

    /// Finds the results again; `shown`: the page in sight, where the first one is looked for.
    pub fn update(&mut self, pages: &[PageInfo], tables: &[Arc<crate::tables::Table>], notebook: &Notebook, documents: Option<&Sender<pdf::Job>>, shown: usize) {
        self.dirty = false;
        let before = self.current.and_then(|i| self.hits.get(i)).map(|h| (h.page.clone(), h.place.clone()));
        self.hits.clear();
        self.unread = 0;
        if self.query.trim().is_empty() {
            self.current = None;
            return;
        }
        let package = notebook.dir();
        let is_secure = notebook.is_secure();
        if !is_secure {
            let now = recognized::stamp(package);
            if now != self.stamp {
                (self.recognized, self.stamp) = (written::load(package), now);
            }
        }
        for page in pages {
            if self.hits.len() >= LIMIT {
                break;
            }
            let mut is_unread = !is_secure && !self.find_in_writing(page, notebook);
            if self.hits.len() >= LIMIT { break; }
            if let Some(bg) = &page.background {
                let key = PageKey { package: package.to_path_buf(), asset: bg.asset.clone(), page: bg.page, turns: 0 };
                match self.texts.get(&key) {
                    Some(Some(text)) => {
                        let text = text.clone();
                        is_unread |= !self.find_in_document(page, &text) && !is_secure;
                    }
                    Some(None) => {}
                    None => {
                        if self.asked.insert(key.clone()) {
                            if let Some(d) = documents {
                                let _ = d.send(pdf::Job::Text { key });
                            }
                        }
                    }
                }
            }
            self.unread += is_unread as usize;
            for t in &page.texts {
                let text = &t.content.text;
                if self.hits.len() >= LIMIT { break; }
                for range in find(text, &self.query).take(LIMIT - self.hits.len()) {
                    let (before, found, after) = around(text, range);
                    self.hits.push(Hit { page: page.id.clone(), place: Place::Text { id: t.id.clone(), range }, before, found, after });
                }
            }
            for t in tables.iter().filter(|t| t.page == page.id) {
                for (row, column, text) in t.texts() {
                    if self.hits.len() >= LIMIT { break; }
                    // Once for each cell: all of it is marked.
                    if let Some(range) = find(text, &self.query).next() {
                        let (before, found, after) = around(text, range);
                        self.hits.push(Hit { page: page.id.clone(), place: Place::Cell { table: t.id.clone(), row, column }, before, found, after });
                    }
                }
            }
        }
        debug_assert!(self.hits.len() <= LIMIT);
        // The same result stays the current one; else the first from the page in sight.
        let same = before.as_ref().filter(|_| self.chosen).and_then(|b| self.hits.iter().position(|h| h.page == b.0 && h.place == b.1));
        // While pages are still read, the first from the page in sight may be among them.
        let reading = self.reading() > 0;
        let first = || {
            let at = |id: &str| pages.iter().position(|p| p.id == id).unwrap_or(0);
            self.hits.iter().position(|h| at(&h.page) >= shown).or((!self.hits.is_empty() && !reading).then_some(0))
        };
        let current = same.or_else(first);
        let now = current.and_then(|i| self.hits.get(i)).map(|h| (h.page.clone(), h.place.clone()));
        self.moved |= now.is_some() && now != before;
        self.current = current;
    }

    /// False if its handwriting has still to be read.
    fn find_in_writing(&mut self, page: &PageInfo, notebook: &Notebook) -> bool {
        if page.ink == 0 {
            return true;
        }
        let known = self.lines.entry(page.id.clone()).or_default();
        if known.0 != page.ink {
            *known = (page.ink, written::keys(notebook, page));
        }
        let read: Vec<_> = known.1.iter().map(|key| self.recognized.line(*key)).collect();
        let is_read = read.iter().all(Option::is_some);
        // Lines read are searched also while others are not.
        let lines: Vec<_> = read.into_iter().flatten().collect();
        for w in written::find_written(&lines, &self.query, LIMIT - self.hits.len()) {
            self.hits.push(Hit { page: page.id.clone(), place: Place::Page { rects: w.rects }, before: w.before, found: w.found, after: w.after });
        }
        is_read
    }

    /// False if it is a scan that has still to be read.
    fn find_in_document(&mut self, page: &PageInfo, text: &PageText) -> bool {
        let all = text.text();
        let turns = page.rotation / 90 % 4;
        let paper = (page.paper.width, page.paper.height);
        let mut is_read = true;
        if let Some(bg) = page.background.as_ref().filter(|_| written::is_scan(&all)) {
            match self.recognized.scan(&bg.asset, bg.page, turns) {
                // Nothing recognized: there is the little text the document has.
                Some(reading) if !reading.text.is_empty() => {
                    // Places are on the document page as shown.
                    let size = if turns % 2 == 1 { (text.size.1, text.size.0) } else { text.size };
                    for range in find(&reading.text, &self.query).take(LIMIT - self.hits.len()) {
                        let rects = reading.rects(range).into_iter().map(|r| pdf::on_paper(size, 0, paper, r)).collect();
                        let (before, found, after) = around(&reading.text, range);
                        self.hits.push(Hit { page: page.id.clone(), place: Place::Page { rects }, before, found, after });
                    }
                    return true;
                }
                known => is_read = known.is_some(),
            }
        }
        for range in find(&all, &self.query).take(LIMIT - self.hits.len()) {
            // One rectangle per line.
            let mut rects: Vec<[f32; 4]> = Vec::new();
            for l in &text.letters[range.0..range.1.min(text.letters.len())] {
                if l.text == '\n' {
                    continue;
                }
                let r = l.rect;
                match rects.last_mut() {
                    Some(last) if (last[1] - r[1]).abs() < r[3] * 0.5 => {
                        let right = (last[0] + last[2]).max(r[0] + r[2]);
                        last[0] = last[0].min(r[0]);
                        last[2] = right - last[0];
                        let bottom = (last[1] + last[3]).max(r[1] + r[3]);
                        last[1] = last[1].min(r[1]);
                        last[3] = bottom - last[1];
                    }
                    _ => rects.push(r),
                }
            }
            let rects = rects.into_iter().map(|r| pdf::on_paper(text.size, turns, paper, r)).collect();
            let (before, found, after) = around(&all, range);
            self.hits.push(Hit { page: page.id.clone(), place: Place::Page { rects }, before, found, after });
        }
        is_read
    }

    pub fn step(&mut self, forward: bool) {
        if self.hits.is_empty() {
            return;
        }
        let n = self.hits.len();
        self.current = Some(match self.current {
            Some(i) if forward => (i + 1) % n,
            Some(i) => (i + n - 1) % n,
            None => 0,
        });
        (self.moved, self.chosen) = (true, true);
    }
}

/// The text before a result, the result, and the text after it, on one line.
pub fn around(text: &str, range: (usize, usize)) -> (String, String, String) {
    let start = range.0.saturating_sub(AROUND);
    let mut chars = text.chars().skip(start).map(|c| if c.is_whitespace() { ' ' } else { c });
    let mut before: String = chars.by_ref().take(range.0 - start).collect();
    if start > 0 { before.insert(0, '…'); }
    let found = chars.by_ref().take(range.1 - range.0).collect();
    let mut after: String = chars.by_ref().take(AROUND).collect();
    if chars.next().is_some() { after.push('…'); }
    (before, found, after)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_without_case_or_accents() {
        assert_eq!(find("Caffè e CAFFE", "caffe").collect::<Vec<_>>(), vec![(0, 5), (8, 13)]);
        assert_eq!(find("perché", "PERCHE").collect::<Vec<_>>(), vec![(0, 6)]);
        assert_eq!(find("abc", " ").collect::<Vec<_>>(), vec![]);
        assert_eq!(find("aaaa", "aa").collect::<Vec<_>>(), vec![(0, 2), (2, 4)]);
    }

    #[test]
    fn caps_results_inside_a_single_long_text_box() {
        let dir = std::env::temp_dir().join(format!("notation-many-hits-{}.notation", std::process::id()));
        let mut book = Notebook::create(&dir, "test", "book", "", notation_core::PageTemplate::Blank).unwrap();
        let text = serde_json::json!({ "page": book.page_ids()[0], "x": 5000, "y": 5000, "width": 20000,
            "height": 2000, "text": "é".repeat(10000), "size": 1700, "color": "#1c1c1eff" });
        book.add_text(serde_json::from_value(text).unwrap()).unwrap();
        let mut search = Search::new();
        search.query = "E".into();
        search.update(&book.info().pages, &[], &book, None, 0);
        assert_eq!(search.hits.len(), LIMIT);
        assert_eq!(search.hits.last().unwrap().found, "é");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn retries_missing_documents_once_per_change_even_during_a_read() {
        let dir = std::env::temp_dir().join(format!("notation-late-pdf-{}", crate::config::uuid()));
        let mut book = Notebook::create(&dir, "test", "book", "", notation_core::PageTemplate::Blank).unwrap();
        book.insert_document_pages(None, "assets/page.pdf", &[(500.0, 600.0)]);
        let pages = book.info().pages;
        let (tx, rx) = std::sync::mpsc::channel();
        let mut s = Search::new();
        s.query = "test".into();
        s.update(&pages, &[], &book, Some(&tx), 0);
        let pdf::Job::Text { key } = rx.try_recv().unwrap() else { panic!() };
        s.text_done(key.clone(), None);
        s.update(&pages, &[], &book, Some(&tx), 0);
        assert!(rx.try_recv().is_err());
        s.package_changed();
        s.update(&pages, &[], &book, Some(&tx), 0);
        assert!(rx.try_recv().is_ok());
        s.package_changed();
        s.text_done(key.clone(), None);
        s.update(&pages, &[], &book, Some(&tx), 0);
        assert!(rx.try_recv().is_ok());
        s.text_done(key, Some(Arc::new(PageText::default())));
        s.package_changed();
        s.update(&pages, &[], &book, Some(&tx), 0);
        assert!(rx.try_recv().is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn shows_text_around() {
        let (b, f, a) = around("one two three", (4, 7));
        assert_eq!((b.as_str(), f.as_str(), a.as_str()), ("one ", "two", " three"));
    }
}
