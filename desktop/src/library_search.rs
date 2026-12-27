//! Searching all notebooks at once: their titles, text boxes, imported documents and
//! handwriting that was read by another device. Runs in a thread of its own; what was read is kept for the next
//! search, and the text of documents in the cache folder of this computer, as
//! imported files never change.

use crate::search::{around, find};
use crate::written;
use notation_core::recognized::{self, Reading};
use notation_core::{Notebook, vault};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

/// Results shown at most, in all notebooks.
pub const LIMIT: usize = 100;

pub struct Job {
    pub generation: u64,
    pub query: String,
    pub notebooks: Vec<Searched>,
}

/// A notebook to search.
pub struct Searched {
    pub dir: PathBuf,
    pub title: String,
    pub modified: u64,
    /// Of a secure one, only the title is searched.
    pub secure: bool,
}

#[derive(Clone, Debug)]
pub struct Match {
    /// Index of the page.
    pub page: usize,
    pub before: String,
    pub found: String,
    pub after: String,
}

#[derive(Clone, Debug)]
pub struct Found {
    pub dir: PathBuf,
    pub title: String,
    pub matches: Vec<Match>,
}

pub enum News {
    Found { generation: u64, found: Found },
    /// Notebooks read so far, of how many.
    Progress { generation: u64, done: usize, total: usize },
    Done { generation: u64 },
}

/// What can be searched in a page.
struct Contents {
    texts: Vec<String>,
    /// Lines of handwriting, each with its different readings.
    written: Vec<Vec<Reading>>,
}

/// When a notebook was last changed, and the state of what was read in it.
type Stamp = (u64, Vec<(String, u64)>);

pub fn start(device: String, wake: impl Fn() + Send + 'static) -> (Sender<Job>, Receiver<News>) {
    let (jobs, inbox) = channel::<Job>();
    let (outbox, news) = channel();
    std::thread::spawn(move || {
        let mut known: HashMap<PathBuf, (Stamp, Vec<Contents>)> = HashMap::new();
        let mut documents: HashMap<String, Vec<String>> = HashMap::new();
        let mut next: Option<Job> = None;
        loop {
            let job = match next.take() {
                Some(j) => j,
                None => match inbox.recv() {
                    Ok(j) => j,
                    Err(_) => return,
                },
            };
            // Only the last search matters.
            let job = inbox.try_iter().last().unwrap_or(job);
            let total = job.notebooks.len();
            let mut shown = 0;
            for (n, Searched { dir, title, modified, secure }) in job.notebooks.iter().enumerate() {
                if let Ok(newer) = inbox.try_recv() {
                    next = Some(newer);
                    break;
                }
                if n % 8 == 0 {
                    let _ = outbox.send(News::Progress { generation: job.generation, done: n, total });
                    wake();
                }
                if shown >= LIMIT {
                    continue;
                }
                let stamp = (*modified, recognized::stamp(dir));
                let fresh = known.get(dir).is_some_and(|k| k.0 == stamp);
                if *secure {
                    known.insert(dir.clone(), (stamp, Vec::new()));
                } else if !fresh {
                    let Some(contents) = read(dir, &device, &mut documents) else { continue };
                    known.insert(dir.clone(), (stamp, contents));
                }
                let contents = &known[dir].1;
                let in_title = find(title, &job.query).next().is_some();
                let mut matches = Vec::new();
                'pages: for (page, on_page) in contents.iter().enumerate() {
                    for text in &on_page.texts {
                        if shown + matches.len() >= LIMIT { break 'pages; }
                        for range in find(text, &job.query).take(LIMIT - shown - matches.len()) {
                            let (before, found, after) = around(text, range);
                            matches.push(Match { page, before, found, after });
                        }
                    }
                    if shown + matches.len() >= LIMIT { break 'pages; }
                    let lines: Vec<Vec<&Reading>> = on_page.written.iter().map(|l| l.iter().collect()).collect();
                    for w in written::find_written(&lines, &job.query, LIMIT - shown - matches.len()) {
                        if shown + matches.len() >= LIMIT {
                            break 'pages;
                        }
                        matches.push(Match { page, before: w.before, found: w.found, after: w.after });
                    }
                }
                if in_title || !matches.is_empty() {
                    shown += matches.len().max(1);
                    let _ = outbox.send(News::Found { generation: job.generation, found: Found { dir: dir.clone(), title: title.clone(), matches } });
                    wake();
                }
            }
            if next.is_none() {
                let _ = outbox.send(News::Done { generation: job.generation });
                wake();
            }
        }
    });
    (jobs, news)
}

/// The texts of a notebook, page by page.
fn read(dir: &Path, device: &str, documents: &mut HashMap<String, Vec<String>>) -> Option<Vec<Contents>> {
    let notebook = Notebook::open(dir, device).ok()?;
    let info = notebook.info();
    let read = if notebook.is_secure() { Default::default() } else { written::load(dir) };
    Some(
        info.pages
            .iter()
            .map(|p| {
                let mut texts: Vec<String> = Vec::new();
                if let Some(bg) = &p.background {
                    if let Some(pages) = document_text(dir, &bg.asset, documents) {
                        let own = pages.get(bg.page as usize).cloned().unwrap_or_default();
                        let scan = read.scan(&bg.asset, bg.page, p.rotation / 90 % 4).filter(|r| written::is_scan(&own) && !r.text.is_empty());
                        texts.push(scan.map_or(own, |r| r.text.clone()));
                    }
                }
                texts.extend(p.texts.iter().map(|t| t.content.text.clone()));
                let lines = if read.is_empty() { Vec::new() } else { written::keys(&notebook, p) };
                let written = lines.into_iter().filter_map(|key| read.line(key)).map(|l| l.into_iter().cloned().collect()).collect();
                Contents { texts, written }
            })
            .collect(),
    )
}

/// The text of each page of a document, read once.
fn document_text<'a>(dir: &Path, asset: &str, known: &'a mut HashMap<String, Vec<String>>) -> Option<&'a Vec<String>> {
    let name = Path::new(asset).file_stem()?.to_string_lossy().into_owned();
    if !known.contains_key(&name) {
        let file = cache_dir().map(|d| d.join(format!("{name}.json")));
        let cached = file.as_ref().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice::<Vec<String>>(&b).ok());
        let texts = match cached {
            Some(t) => t,
            None => {
                let texts = crate::pdf::texts(vault::read_asset(dir, asset).ok()?)?;
                // Those of secure notebooks are not written in clear.
                let secure = notation_core::store::read_manifest(dir).is_ok_and(|m| m.secure);
                if let (Some(file), false) = (&file, secure) {
                    let _ = std::fs::create_dir_all(file.parent()?);
                    let _ = std::fs::write(file, serde_json::to_vec(&texts).ok()?);
                }
                texts
            }
        };
        known.insert(name.clone(), texts);
    }
    known.get(&name)
}

fn cache_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("notation").join("document-text-1"))
}
