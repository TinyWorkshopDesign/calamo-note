//! Text recognized in handwriting and scanned pages, shared by the device that can read
//! them with those that can not. See docs/file-format.md.
//!
//! One append-only log per device, like those of the notebook but apart from them: it can
//! always be made again, and only a search needs it. What was read is named after what it
//! was read from, which never changes, so nothing here can be out of date.

use crate::store::{append_lines, is_valid_device_id, log_files, read_log, read_manifest};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

pub const RECOGNIZED_DIR: &str = "recognized";

/// Text, and where its words are.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    /// Lines joined by spaces.
    pub text: String,
    /// Six numbers per word: offset and length in `text` (UTF-16), then x, y, width and
    /// height in tenths of a point from the top-left corner of the page as shown.
    pub words: Vec<i32>,
    /// Offset in `text` of each line (UTF-16).
    #[serde(default)]
    pub lines: Vec<i32>,
}

impl Reading {
    /// Rectangles covering characters `range` of the text, one per line: x, y, width, height.
    pub fn rects(&self, range: (usize, usize)) -> Vec<[f32; 4]> {
        let units = |chars: usize| self.text.chars().take(chars).map(|c| c.len_utf16() as i64).sum::<i64>();
        let (start, end) = (units(range.0), units(range.1));
        let mut by_line: Vec<(usize, [f32; 4])> = Vec::new();
        for w in self.words.chunks_exact(6) {
            let (at, length) = (w[0] as i64, w[1] as i64);
            let (from, to) = (start.max(at), end.min(at + length));
            if from >= to {
                continue;
            }
            let mut r = [w[2] as f32 / 10.0, w[3] as f32 / 10.0, w[4] as f32 / 10.0, w[5] as f32 / 10.0];
            if to - from < length && r[2] > r[3] {
                // Part of a word: characters are taken as equally wide.
                let one = r[2] / length as f32;
                r[0] += one * (from - at) as f32;
                r[2] = one * (to - from) as f32;
            }
            let line = self.lines.iter().rposition(|l| *l as i64 <= at).unwrap_or(0);
            match by_line.iter_mut().find(|(l, _)| *l == line) {
                Some((_, all)) => *all = union(*all, r),
                None => by_line.push((line, r)),
            }
        }
        by_line.sort_by_key(|(line, _)| *line);
        by_line.into_iter().map(|(_, r)| r).collect()
    }
}

fn union(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let (x, y) = (a[0].min(b[0]), a[1].min(b[1]));
    [x, y, (a[0] + a[2]).max(b[0] + b[2]) - x, (a[1] + a[3]).max(b[1] + b[3]) - y]
}

/// A line of a log.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Recognized {
    /// A line of handwriting.
    Line {
        /// `InkLine::key` of what was read.
        key: u64,
        /// Those looked for.
        languages: Vec<String>,
        /// Different guesses, the best first; none if nothing could be read.
        readings: Vec<Reading>,
    },
    /// A page of an imported document that is an image, shown with some quarter turns.
    Scan { asset: String, page: u32, turns: u32, reading: Reading },
}

type ScanKey = (String, u32, u32);

struct Line {
    device: String,
    languages: Vec<String>,
    readings: Vec<Reading>,
}

/// Everything that was read in a notebook.
#[derive(Default)]
pub struct Texts {
    /// By key, what each device read last.
    lines: HashMap<u64, Vec<Line>>,
    scans: HashMap<ScanKey, Reading>,
}

impl Texts {
    /// What the devices left in a package.
    pub fn load(package: &Path) -> io::Result<Texts> {
        let mut out = Texts::default();
        for (device, files) in log_files(&package.join(RECOGNIZED_DIR))? {
            // The device's own file has the last word over those that were set aside.
            for path in files.iter().rev() {
                let Some(log) = read_log(path)? else { continue };
                // After the last end: nothing, or a line cut short.
                let complete = &log[..log.rfind('\n').map_or(0, |i| i + 1)];
                for found in complete.lines().filter_map(|l| serde_json::from_str(l).ok()) {
                    out.insert(&device, found);
                }
            }
        }
        Ok(out)
    }

    fn insert(&mut self, device: &str, found: Recognized) {
        match found {
            Recognized::Line { key, languages, readings } => {
                let known = self.lines.entry(key).or_default();
                known.retain(|l| l.device != device);
                known.push(Line { device: device.to_owned(), languages, readings });
            }
            Recognized::Scan { asset, page, turns, reading } => {
                self.scans.insert((asset, page, turns), reading);
            }
        }
    }

    fn has(&self, found: &Recognized) -> bool {
        match found {
            Recognized::Line { key, languages, .. } => self.lines.get(key).is_some_and(|l| l.iter().any(|l| l.languages == *languages)),
            Recognized::Scan { asset, page, turns, .. } => self.scan(asset, *page, *turns).is_some(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.scans.is_empty()
    }

    /// What was read in the line of handwriting with this key; None if nobody did yet.
    pub fn line(&self, key: u64) -> Option<Vec<&Reading>> {
        self.lines.get(&key).map(|l| l.iter().flat_map(|l| &l.readings).collect())
    }

    /// What was read in a page of a document; None if nobody did yet.
    pub fn scan(&self, asset: &str, page: u32, turns: u32) -> Option<&Reading> {
        self.scans.get(&(asset.to_owned(), page, turns))
    }
}

/// Changes when there is something new to load.
pub fn stamp(package: &Path) -> Vec<(String, u64)> {
    let mut out: Vec<(String, u64)> = log_files(&package.join(RECOGNIZED_DIR))
        .unwrap_or_default()
        .into_values()
        .flatten()
        .filter_map(|p| Some((p.file_name()?.to_string_lossy().into_owned(), fs::metadata(&p).ok()?.len())))
        .collect();
    out.sort();
    out
}

/// Adds to the log of `device` what no device had read; returns how much that was. With
/// `only_look` it is not written. Secure notebooks get nothing: it would be in clear.
pub fn add(package: &Path, device: &str, found: Vec<Recognized>, only_look: bool) -> io::Result<usize> {
    if !is_valid_device_id(device) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid device id"));
    }
    // Also makes sure that the package is still there.
    if read_manifest(package)?.secure {
        return Ok(0);
    }
    let mut known = Texts::load(package)?;
    let (mut lines, mut count) = (String::new(), 0);
    for one in found {
        if known.has(&one) {
            continue;
        }
        lines += &serde_json::to_string(&one)?;
        lines.push('\n');
        count += 1;
        known.insert(device, one);
    }
    if count > 0 && !only_look {
        append_lines(&package.join(RECOGNIZED_DIR), device, &lines)?;
    }
    Ok(count)
}
