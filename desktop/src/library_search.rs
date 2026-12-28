//! Searching all notebooks at once: their titles, text boxes, imported documents and
//! handwriting that was read by another device. Search text stays in memory
//! only while searching this library. A notebook may become secure elsewhere.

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
        let mut next: Option<Job> = None;
        loop {
            let job = match next.take() {
                Some(j) => j,
                None => match inbox.recv() {
                    Ok(j) => j,
                    Err(_) => return,
                },
            };
            // A new query can supersede an earlier one, never a request to
            // discard the index when the library or protection changed.
            let mut job = job;
            for newer in inbox.try_iter() {
                if job.query.is_empty() { known.clear(); }
                job = newer;
            }
            let public: std::collections::HashSet<_> = job.notebooks.iter()
                .filter(|n| !n.secure).map(|n| n.dir.as_path()).collect();
            known.retain(|dir, _| public.contains(dir.as_path()));
            if job.query.is_empty() { continue; }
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
                    let Some(contents) = read(dir, &device) else { continue };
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
fn read(dir: &Path, device: &str) -> Option<Vec<Contents>> {
    let notebook = Notebook::open(dir, device).ok()?;
    // A queued job may predate the change of protection.
    if notebook.is_secure() { return None; }
    let info = notebook.info();
    let read = written::load(dir);
    let tables = if info.pages.iter().any(|p| !p.tables.is_empty()) { notebook.tables(None, &crate::lang::locale()) } else { Vec::new() };
    let mut documents = HashMap::new();
    Some(
        info.pages
            .iter()
            .map(|p| {
                let mut texts: Vec<String> = Vec::new();
                if let Some(bg) = &p.background {
                    if let Some(pages) = document_text(dir, &bg.asset, &mut documents) {
                        let own = pages.get(bg.page as usize).cloned().unwrap_or_default();
                        let scan = read.scan(&bg.asset, bg.page, p.rotation / 90 % 4).filter(|r| written::is_scan(&own) && !r.text.is_empty());
                        texts.push(scan.map_or(own, |r| r.text.clone()));
                    }
                }
                texts.extend(p.texts.iter().map(|t| t.content.text.clone()));
                texts.extend(tables.iter().filter(|t| t.page == p.id).flat_map(|t| &t.cells).filter(|c| c.error.is_none()).map(|c| c.text.clone()));
                let lines = if read.is_empty() { Vec::new() } else { written::keys(&notebook, p) };
                let written = lines.into_iter().filter_map(|key| read.line(key)).map(|l| l.into_iter().cloned().collect()).collect();
                Contents { texts, written }
            })
            .collect(),
    )
}

/// The text of each page of a document, read once.
fn document_text<'a>(dir: &Path, asset: &str, known: &'a mut HashMap<String, Vec<String>>) -> Option<&'a Vec<String>> {
    if !known.contains_key(asset) {
        let texts = crate::pdf::texts(vault::read_asset(dir, asset).ok()?)?;
        known.insert(asset.to_owned(), texts);
    }
    known.get(asset)
}

/// Old versions indexed documents before they were made secure. Their old
/// package may be gone, so there is no reliable mapping to current notebooks.
pub fn remove_old_index() -> std::io::Result<()> {
    if let Some(dir) = cache_dir() { clear_index(&dir)?; }
    Ok(())
}

fn clear_index(dir: &Path) -> std::io::Result<()> {
    use std::fs;
    use std::io::ErrorKind;
    let metadata = match fs::symlink_metadata(dir) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        result => result?,
    };
    if !metadata.is_dir() { return Err(std::io::Error::other("Invalid document cache directory")); }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_file() && entry.path().extension().is_some_and(|ext| ext == "json") {
            match fs::remove_file(entry.path()) {
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
    }
    Ok(())
}

fn cache_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("notation").join("document-text-1"))
}

#[test]
fn old_document_indexes_are_removed_without_touching_other_files() {
    let dir = std::env::temp_dir().join(format!("notation-index-{}", crate::config::uuid()));
    clear_index(&dir).unwrap();
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("asset.json"), b"[\"old text\"]").unwrap();
    std::fs::write(dir.join("other.txt"), b"keep").unwrap();
    clear_index(&dir).unwrap();
    clear_index(&dir).unwrap();
    assert!(!dir.join("asset.json").exists());
    assert_eq!(std::fs::read(dir.join("other.txt")).unwrap(), b"keep");
    std::fs::remove_dir_all(dir).unwrap();
}
