//! Searching the text of a notebook: its text boxes and imported documents. Case
//! and accents do not count.

use crate::pdf::{self, PageKey, PageText};
use notation_core::notebook::PageInfo;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use unicode_normalization::UnicodeNormalization;

/// Results shown at most.
pub const LIMIT: usize = 500;
/// Letters shown around a result.
const AROUND: usize = 30;

/// The text as compared, and for each of its letters the letter it comes from.
pub fn folded(text: &str) -> (Vec<char>, Vec<usize>) {
    let mut out = Vec::new();
    let mut from = Vec::new();
    for (i, c) in text.chars().enumerate() {
        for f in c.to_lowercase().collect::<String>().nfd().filter(|c| !unicode_normalization::char::is_combining_mark(*c)) {
            out.push(f);
            from.push(i);
        }
    }
    (out, from)
}

/// Where `query` is in `text`: ranges of letters of `text`.
pub fn find(text: &str, query: &str) -> Vec<(usize, usize)> {
    let (q, _) = folded(query.trim());
    if q.is_empty() {
        return Vec::new();
    }
    let (t, from) = folded(text);
    let mut out = Vec::new();
    let mut i = 0;
    while i + q.len() <= t.len() {
        if t[i..i + q.len()] == q[..] {
            out.push((from[i], from[i + q.len() - 1] + 1));
            i += q.len();
        } else {
            i += 1;
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// In a text box: letters of its text.
    Text { id: String, range: (usize, usize) },
    /// In an imported page: rectangles in page points, one per line.
    Document { rects: Vec<[f32; 4]> },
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
    pub query: String,
    pub hits: Vec<Hit>,
    pub current: Option<usize>,
    /// Pages of documents read, None if they could not be.
    texts: HashMap<PageKey, Option<Arc<PageText>>>,
    asked: HashSet<PageKey>,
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

    pub fn text_done(&mut self, key: PageKey, text: Option<Arc<PageText>>) {
        if self.asked.contains(&key) {
            self.texts.insert(key, text);
            self.dirty = true;
        }
    }

    /// Finds the results again; `shown`: the page in sight, where the first one is looked for.
    pub fn update(&mut self, pages: &[PageInfo], package: &Path, documents: Option<&Sender<pdf::Job>>, shown: usize) {
        self.dirty = false;
        let before = self.current.and_then(|i| self.hits.get(i)).map(|h| (h.page.clone(), h.place.clone()));
        self.hits.clear();
        if self.query.trim().is_empty() {
            self.current = None;
            return;
        }
        for page in pages {
            if self.hits.len() >= LIMIT {
                break;
            }
            if let Some(bg) = &page.background {
                let key = PageKey { package: package.to_path_buf(), asset: bg.asset.clone(), page: bg.page, turns: 0 };
                match self.texts.get(&key) {
                    Some(Some(text)) => {
                        let text = text.clone();
                        self.find_in_document(page, &text);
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
            for t in &page.texts {
                let text = &t.content.text;
                for range in find(text, &self.query) {
                    let (before, found, after) = around(text, range);
                    self.hits.push(Hit { page: page.id.clone(), place: Place::Text { id: t.id.clone(), range }, before, found, after });
                }
            }
        }
        self.hits.truncate(LIMIT);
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

    fn find_in_document(&mut self, page: &PageInfo, text: &PageText) {
        let all = text.text();
        let turns = page.rotation / 90 % 4;
        let paper = (page.paper.width, page.paper.height);
        for range in find(&all, &self.query) {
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
            self.hits.push(Hit { page: page.id.clone(), place: Place::Document { rects }, before, found, after });
        }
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
    let chars: Vec<char> = text.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).collect();
    let start = range.0.saturating_sub(AROUND);
    let end = (range.1 + AROUND).min(chars.len());
    let mut before: String = chars[start..range.0].iter().collect();
    if start > 0 {
        before.insert(0, '…');
    }
    let mut after: String = chars[range.1..end].iter().collect();
    if end < chars.len() {
        after.push('…');
    }
    (before, chars[range.0..range.1].iter().collect(), after)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_without_case_or_accents() {
        assert_eq!(find("Caffè e CAFFE", "caffe"), vec![(0, 5), (8, 13)]);
        assert_eq!(find("perché", "PERCHE"), vec![(0, 6)]);
        assert_eq!(find("abc", " "), vec![]);
        assert_eq!(find("aaaa", "aa"), vec![(0, 2), (2, 4)]);
    }

    #[test]
    fn shows_text_around() {
        let (b, f, a) = around("one two three", (4, 7));
        assert_eq!((b.as_str(), f.as_str(), a.as_str()), ("one ", "two", " three"));
    }
}
