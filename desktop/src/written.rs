//! Searching handwriting and scanned pages. This computer does not recognize text: it
//! looks in what a Mac with Always Ready on left in the notebooks (`recognized.rs` in
//! the core).

use crate::search::{around, find};
use notation_core::Notebook;
use notation_core::notebook::PageInfo;
use notation_core::recognized::{Reading, Texts};
use std::path::Path;

/// Pages with less text than this (page numbers, stamps) are taken for scans.
const SCAN_BELOW: usize = 16;

/// Whether an imported page with this text is an image that wants recognition.
pub fn is_scan(own: &str) -> bool {
    own.trim().chars().count() < SCAN_BELOW
}

/// What was read in the pages of a notebook; secure ones have nothing.
pub fn load(package: &Path) -> Texts {
    Texts::load(package).unwrap_or_default()
}

/// Keys of the lines of handwriting of a page, from the top.
pub fn keys(notebook: &Notebook, page: &PageInfo) -> Vec<u64> {
    if page.ink == 0 { Vec::new() } else { notebook.writing(&page.id).into_iter().map(|(line, _)| line.key).collect() }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    /// On the page as shown, one per line.
    pub rects: Vec<[f32; 4]>,
    pub before: String,
    pub found: String,
    pub after: String,
}

/// Where `query` is in lines of handwriting, each with its different readings. A word
/// that one gets wrong is often right in another; a place found in several counts once.
pub fn find_written(lines: &[Vec<&Reading>], query: &str, limit: usize) -> Vec<Written> {
    if limit == 0 { return Vec::new(); }
    // The best readings one after the other: for the text around, and what goes on in the next line.
    let (mut starts, mut whole, mut length) = (Vec::new(), String::new(), 0);
    for line in lines {
        starts.push(length);
        if let Some(best) = line.first() {
            whole += &best.text;
            whole.push(' ');
            length += best.text.chars().count() + 1;
        }
    }
    let mut out = Vec::new();
    let mut add = |text: &str, range: (usize, usize), rects: Vec<[f32; 4]>| {
        let (before, found, after) = around(text, range);
        out.push(Written { rects, before, found, after });
        out.len() == limit
    };
    for (line, start) in lines.iter().zip(&starts) {
        let mut places: Vec<[f32; 4]> = Vec::new();
        for (n, reading) in line.iter().enumerate() {
            for range in find(&reading.text, query) {
                let rects = reading.rects(range);
                let Some(&place) = rects.first() else { continue };
                if places.iter().any(|p| is_same(p, &place)) {
                    continue;
                }
                places.push(place);
                let full = if n == 0 {
                    add(&whole, (start + range.0, start + range.1), rects)
                } else {
                    add(&reading.text, range, rects)
                };
                if full { return out; }
            }
        }
    }
    if query.trim().contains(char::is_whitespace) {
        for range in find(&whole, query) {
            let mut rects = Vec::new();
            for (line, start) in lines.iter().zip(&starts) {
                let Some(best) = line.first() else { continue };
                let (from, to) = (range.0.max(*start), range.1.min(start + best.text.chars().count()));
                if from < to {
                    rects.extend(best.rects((from - start, to - start)));
                }
            }
            // Those in one line were found above.
            if rects.len() > 1 && add(&whole, range, rects) {
                return out;
            }
        }
    }
    out
}

fn is_same(a: &[f32; 4], b: &[f32; 4]) -> bool {
    (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]) > a[2].min(b[2]) * 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Letters 10 points wide in words of a line at `y`.
    fn reading(text: &str, y: i32) -> Reading {
        let mut words = Vec::new();
        let mut at = 0;
        for word in text.split(' ') {
            let n = word.encode_utf16().count() as i32;
            words.extend([at, n, at * 100, y * 10, n * 100, 200]);
            at += n + 1;
        }
        Reading { text: text.into(), words, lines: vec![0] }
    }

    #[test]
    fn looks_in_every_reading_and_counts_a_place_once() {
        let (best, other, next) = (reading("the lens equatlon", 50), reading("the lens equation", 50), reading("of light", 90));
        let lines = vec![vec![&best, &other], vec![], vec![&next]];
        let hits = find_written(&lines, "LENS", 500);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].rects, vec![[40.0, 50.0, 40.0, 20.0]]);
        assert_eq!((hits[0].before.as_str(), hits[0].after.as_str()), ("the ", " equatlon of light "));
        let hits = find_written(&lines, "equation", 500);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].before, "the lens ");
        // Part of a word.
        assert_eq!(find_written(&lines, "igh", 500)[0].rects, vec![[40.0, 90.0, 30.0, 20.0]]);
        assert!(find_written(&lines, "prism", 500).is_empty());
    }

    #[test]
    fn stops_after_the_remaining_number_of_places() {
        let a = reading("lens lens lens", 50);
        let lines = [vec![&a]];
        assert_eq!(find_written(&lines, "lens", 2).len(), 2);
        assert!(find_written(&lines, "lens", 0).is_empty());
    }

    #[test]
    fn what_goes_on_in_the_next_line_is_found() {
        let (a, b) = (reading("speed", 50), reading("of light", 90));
        let hits = find_written(&[vec![&a], vec![&b]], "speed of light", 500);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].rects, vec![[0.0, 50.0, 50.0, 20.0], [0.0, 90.0, 80.0, 20.0]]);
        // In one line it is not found twice.
        assert_eq!(find_written(&[vec![&b]], "of light", 500).len(), 1);
    }

    #[test]
    fn a_page_with_little_text_is_a_scan() {
        assert!(is_scan("  12 \n") && is_scan(""));
        assert!(!is_scan("A page with some text"));
    }
}
