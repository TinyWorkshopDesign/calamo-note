//! The folder of the notebooks: what is in it, read apart from the window, and
//! looked at again now and then because sync services change it.

use notation_core::cover::{self, CoverImage};
use notation_core::library::{self, LibraryChange};
use notation_core::notebook::NotebookInfo;
use notation_core::{Cover, Mesh, Notebook, mesh, recognized, store, transfer, vault};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, SystemTime};
use std::{fs, io, thread};

/// Between looks at the folder.
const LOOK_EVERY: Duration = Duration::from_secs(2);

#[derive(Clone, Debug)]
pub struct Entry {
    pub dir: PathBuf,
    pub info: NotebookInfo,
    /// Of a secure notebook.
    pub vault: Option<String>,
    /// Only what the list shows of it is known: it has no pages.
    pub locked: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Folder {
    /// `Parent/Child`.
    pub path: String,
    /// `#rrggbb`; empty: the app's own.
    pub color: String,
    /// See `folders::SYMBOLS`; empty: none.
    pub symbol: String,
    /// Listed even with no notebook in it.
    pub listed: bool,
}

impl Folder {
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or_default()
    }

    pub fn depth(&self) -> usize {
        self.path.matches('/').count()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Library {
    /// Those that are not secure, last changed first.
    pub notebooks: Vec<Entry>,
    /// Deleted ones that can be recovered, the last deleted first; secure ones too.
    pub deleted: Vec<Entry>,
    /// By path.
    pub folders: Vec<Folder>,
    /// Secure notebooks that are unlocked, last changed first.
    pub secure: Vec<Entry>,
    /// Those that are locked.
    pub locked: Vec<Entry>,
    /// Secure ones the list would not show as they are, once locked.
    pub unlisted: Vec<PathBuf>,
    pub error: Option<String>,
}

impl Library {
    /// All that are in their folders, the secure ones with a padlock.
    pub fn listed(&self) -> impl Iterator<Item = &Entry> {
        self.notebooks.iter().chain(&self.secure).chain(&self.locked)
    }

    /// The UI snapshot can be older than a recovery sent by another device.
    /// Forget a notebook only after its removal succeeds.
    pub fn remove_deleted(&mut self, dir: &Path, device: &str, expired_at: Option<u64>, remove: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<bool> {
        let Some(index) = self.deleted.iter().position(|e| e.dir == dir) else { return Ok(false) };
        let old = &self.deleted[index].info;
        let Some(before) = complete_logs(dir)? else { return Ok(false) };
        let now = Notebook::open_listed(dir, device)?.info();
        if now.id != old.id || now.created != old.created || now.deleted == 0 || now.deleted != old.deleted
            || expired_at.is_some_and(|at| now.expires == 0 || now.expires > at)
            || complete_logs(dir)?.as_ref() != Some(&before)
        {
            return Ok(false);
        }
        remove(dir)?;
        self.deleted.remove(index);
        Ok(true)
    }

    /// Every locked notebook, also those in Recently Deleted.
    pub fn closed(&self) -> impl Iterator<Item = &Entry> {
        self.locked.iter().chain(self.deleted.iter().filter(|e| e.locked))
    }

    /// The vault of every secure notebook, locked or not.
    pub fn vaults(&self) -> impl Iterator<Item = &str> {
        self.listed().chain(&self.deleted).filter_map(|e| e.vault.as_deref())
    }

    pub fn has_secure(&self) -> bool {
        self.vaults().next().is_some()
    }

    /// Forgets what is inside the secure ones.
    pub fn lock(&mut self) {
        self.locked.append(&mut self.secure);
        for e in self.locked.iter_mut().chain(&mut self.deleted).filter(|e| e.vault.is_some()) {
            e.locked = true;
            e.info.pages.clear();
        }
        self.unlisted.clear();
    }
}

/// How `convert` leaves a notebook.
pub enum Protection {
    None,
    /// In a vault that is unlocked.
    Vault(String),
    /// With the lock kept of a vault that is locked: no password is needed.
    Lock(String),
}

pub enum Job {
    /// Looks at this folder from now on.
    Watch(PathBuf),
    /// Looks now.
    Look,
    /// Reads secure notebooks again: they were unlocked or locked.
    Secure,
    /// Draws a cover this wide, with room for a title of that size (fractions of the cover).
    Cover { key: String, cover: Cover, notebook: String, width: usize, title: Option<(f32, f32)> },
    /// A first-page cover before the notebook exists.
    NewPage { key: String, template: notation_core::PageTemplate, paper: notation_core::Paper, width: usize },
    /// Draws what is on the first page, for a card this wide (pixels).
    FirstPage { key: String, dir: PathBuf, sepia: bool, width: usize },
    /// Draws a page (by id) of a notebook that is not secure, this wide (pixels).
    Page { key: String, dir: PathBuf, page: String, sepia: bool, width: usize },
}

pub enum News {
    Library(Library),
    /// A notebook changed on disk: its folder.
    Changed(PathBuf),
    Cover { key: String, image: Option<CoverImage> },
    FirstPage { key: String, page: Option<FirstPage> },
}

/// What is on the first page of a notebook, or on another, from the paper up.
pub struct FirstPage {
    /// Points.
    pub size: (f32, f32),
    /// Of its picture, that fits in a card.
    pub pixels: (u32, u32),
    pub paper: Mesh,
    /// The page of an imported document (RGBA, not premultiplied).
    pub document: Option<Vec<u8>>,
    pub ink: Mesh,
    /// Over the paper and the document, under the ink.
    pub tables: Vec<crate::tables::Table>,
    /// False while the document is not there: another device is still sending it.
    pub is_complete: bool,
}

/// Reads the first page of a notebook, to be shown `width` pixels wide at most.
fn first_page(dir: &Path, device: &str, width: usize, sepia: bool) -> Option<FirstPage> {
    let nb = Notebook::open(dir, device).ok().filter(|nb| !nb.is_secure())?;
    let page = nb.info().pages.into_iter().next()?;
    let scale = cover_scale(page.paper, width);
    drawn(nb, page, scale, sepia)
}

fn page_pixels(paper: notation_core::Paper, scale: f32) -> (u32, u32) {
    ((paper.width * scale).round().max(1.0) as u32, (paper.height * scale).round().max(1.0) as u32)
}

fn cover_scale(paper: notation_core::Paper, width: usize) -> f32 {
    let width = width.max(1) as f32;
    (width / paper.width).min(width * crate::covers::TALL / paper.height)
}

/// A page for the search or to go on writing. Of a secure notebook there is none, also
/// while it is unlocked: it could have become so after this was asked for.
fn page(dir: &Path, device: &str, id: &str, width: usize, sepia: bool) -> Option<FirstPage> {
    let nb = Notebook::open(dir, device).ok().filter(|nb| !nb.is_secure())?;
    let page = nb.info().pages.into_iter().find(|p| p.id == id)?;
    let scale = width.max(1) as f32 / page.paper.width;
    // Long pages stay within what a card can hold.
    let most = 4096.0 / page.paper.height.max(1.0);
    drawn(nb, page, scale.min(most), sepia)
}

fn drawn(mut nb: Notebook, page: notation_core::notebook::PageInfo, scale: f32, sepia: bool) -> Option<FirstPage> {
    let size = (page.paper.width, page.paper.height);
    let pixels = page_pixels(page.paper, scale);
    let document = page.background.as_ref().and_then(|b| {
        let bytes = vault::read_asset(nb.dir(), &b.asset).ok()?;
        crate::pdf::page_picture(bytes, b.page, page.rotation / 90 % 4, size, pixels)
    });
    let is_complete = document.is_some() || page.background.is_none();
    let tables = if page.tables.is_empty() { Vec::new() } else { nb.tables(Some(&page.id), &crate::lang::locale()).iter().map(crate::tables::Table::new).collect() };
    Some(FirstPage { size, tables, pixels, paper: mesh::paper_mesh(page.template, &crate::page_ui::screen_paper(&page, sepia)), document, ink: nb.page_mesh(&page.id), is_complete })
}

/// Starts the thread that reads. `wake` is called when there are news.
pub fn start(device: String, wake: impl Fn() + Send + 'static) -> (Sender<Job>, Receiver<News>) {
    let (jobs, todo) = channel();
    let (out, news) = channel();
    thread::spawn(move || work(&device, &todo, |n| {
        let _ = out.send(n);
        wake();
    }));
    (jobs, news)
}

/// Sizes and dates of the logs of a package or of the library, and of what a package
/// can not be opened without.
type Look = Vec<(String, u64, Option<SystemTime>)>;

/// A transfer in progress or a torn log may contain a restore operation.
fn complete_logs(dir: &Path) -> io::Result<Option<Look>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut logs = Vec::new();
    for entry in fs::read_dir(dir.join(store::OPS_DIR))? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == ".DS_Store" { continue; }
        if store::device_of_log(&name).is_none() || !entry.file_type()?.is_file() { return Ok(None); }
        let mut file = fs::File::open(entry.path())?;
        let m = file.metadata()?;
        if m.len() == 0 { return Ok(None); }
        file.seek(SeekFrom::End(-1))?;
        let mut last = [0];
        file.read_exact(&mut last)?;
        if last != [b'\n'] { return Ok(None); }
        logs.push((name, m.len(), Some(m.modified()?)));
    }
    logs.sort();
    Ok((!logs.is_empty()).then_some(logs))
}

/// The files of a package come in any order, the manifest also after the logs.
fn look_at_package(dir: &Path) -> Look {
    let mut out = look(&dir.join(store::OPS_DIR));
    out.extend(look(&dir.join(recognized::RECOGNIZED_DIR)));
    for name in [store::MANIFEST_FILE, vault::LOCK_FILE] {
        if let Ok(m) = fs::metadata(dir.join(name)) {
            out.push((name.into(), m.len(), m.modified().ok()));
        }
    }
    // Documents come after the pages they are on. Hidden ones are on their way here.
    let documents = fs::read_dir(dir.join(store::ASSETS_DIR)).into_iter().flatten().flatten();
    let mut documents: Look = documents.filter_map(|e| Some((e.file_name().into_string().ok()?, e.metadata().ok()?.len(), None))).filter(|d| !d.0.starts_with('.')).collect();
    documents.sort();
    out.extend(documents);
    out
}

fn look(dir: &Path) -> Look {
    let mut out: Look = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.file_name().into_string().ok()?, e.metadata().ok()?)))
        .filter(|(name, _)| name.ends_with(".jsonl"))
        .map(|(name, m)| (name, m.len(), m.modified().ok()))
        .collect();
    out.sort();
    out
}

struct Reader {
    root: PathBuf,
    folders: Look,
    /// None for a package that can not be read; the vault of a secure one, and how it is.
    packages: HashMap<PathBuf, (Look, Option<NotebookInfo>, Option<String>, Closed)>,
}

#[derive(Clone, Copy, Default)]
struct Closed {
    locked: bool,
    /// See `Library::unlisted`.
    unlisted: bool,
}

fn work(device: &str, todo: &Receiver<Job>, tell: impl Fn(News)) {
    let mut reader: Option<Reader> = None;
    loop {
        match todo.recv_timeout(LOOK_EVERY) {
            Ok(Job::Watch(root)) => {
                let mut r = Reader { root, folders: Vec::new(), packages: HashMap::new() };
                let (library, _) = r.read(device, true);
                tell(News::Library(library.unwrap_or_default()));
                reader = Some(r);
            }
            Ok(Job::Secure) => {
                let Some(r) = &mut reader else { continue };
                r.packages.retain(|_, p| p.2.is_none());
                let (library, _) = r.read(device, true);
                tell(News::Library(library.unwrap_or_default()));
            }
            Ok(Job::Look) | Err(RecvTimeoutError::Timeout) => {
                let Some(r) = &mut reader else { continue };
                let (library, changed) = r.read(device, false);
                changed.into_iter().for_each(|dir| tell(News::Changed(dir)));
                if let Some(library) = library {
                    tell(News::Library(library));
                }
            }
            Ok(Job::Cover { key, cover, notebook, width, title }) => {
                tell(News::Cover { key, image: cover::render(&cover, cover::seed_of(&notebook), width, title) });
            }
            Ok(Job::NewPage { key, template, paper, width }) => {
                let scale = cover_scale(paper, width);
                let page = FirstPage {
                    size: (paper.width, paper.height),
                    pixels: page_pixels(paper, scale),
                    paper: mesh::paper_mesh(template, &paper), document: None, ink: Mesh::default(), tables: Vec::new(), is_complete: true,
                };
                tell(News::FirstPage { key, page: Some(page) });
            }
            Ok(Job::FirstPage { key, dir, sepia, width }) => {
                let page = first_page(&dir, device, width, sepia);
                tell(News::FirstPage { key, page });
            }
            Ok(Job::Page { key, dir, page: id, sepia, width }) => {
                let page = page(&dir, device, &id, width, sepia);
                tell(News::FirstPage { key, page });
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

impl Reader {
    /// The library if it changed (or `anyway`), and the notebooks that did.
    fn read(&mut self, device: &str, anyway: bool) -> (Option<Library>, Vec<PathBuf>) {
        let dirs: Vec<PathBuf> = match fs::read_dir(&self.root) {
            Ok(list) => list
                .flatten()
                .map(|e| e.path())
                // Hidden ones are on their way here.
                .filter(|p| p.extension().is_some_and(|e| e == store::PACKAGE_EXTENSION) && !p.file_name().is_some_and(|n| n.as_encoded_bytes()[0] == b'.'))
                .collect(),
            Err(e) => return (anyway.then(|| Library { error: Some(e.to_string()), ..Default::default() }), Vec::new()),
        };
        let mut changed = Vec::new();
        for dir in &dirs {
            let now = look_at_package(dir);
            if self.packages.get(dir).is_some_and(|p| p.0 == now) {
                continue;
            }
            let vault = vault::vault_of(dir).ok().flatten();
            // A secure one opens while its vault is unlocked; else only what is listed.
            let nb = Notebook::open_listed(dir, device).ok();
            let closed = nb.as_ref().map(|nb| Closed { locked: nb.is_locked(), unlisted: nb.is_listing_old() }).unwrap_or_default();
            self.packages.insert(dir.clone(), (now, nb.map(|nb| nb.info()), vault, closed));
            changed.push(dir.clone());
        }
        let before = self.packages.len();
        self.packages.retain(|dir, _| dirs.contains(dir));
        let folders = look(&self.root.join(library::LIBRARY_DIR));
        if !anyway && changed.is_empty() && before == self.packages.len() && folders == self.folders {
            return (None, changed);
        }
        self.folders = folders;
        (Some(self.library()), changed)
    }

    fn library(&self) -> Library {
        let entries = |which: &dyn Fn(&Entry) -> bool| {
            let mut list: Vec<Entry> = self
                .packages
                .iter()
                .filter_map(|(dir, (_, info, vault, c))| Some(Entry { dir: dir.clone(), info: info.clone()?, vault: vault.clone(), locked: c.locked }))
                .filter(which)
                .collect();
            list.sort_by(|a, b| (b.info.modified, &b.info.id).cmp(&(a.info.modified, &a.info.id)));
            list
        };
        let notebooks = entries(&|e| e.info.deleted == 0 && e.vault.is_none());
        let secure = entries(&|e| e.info.deleted == 0 && e.vault.is_some() && !e.locked);
        let locked = entries(&|e| e.info.deleted == 0 && e.locked);
        let mut deleted = entries(&|e| e.info.deleted != 0);
        deleted.sort_by(|a, b| (b.info.deleted, &b.info.id).cmp(&(a.info.deleted, &a.info.id)));
        let unlisted = self.packages.iter().filter(|(_, p)| p.3.unlisted).map(|(dir, _)| dir.clone()).collect();
        let mut out = Library { notebooks, deleted, folders: Vec::new(), secure, locked, unlisted, error: None };
        out.folders = folders_of(&self.root, &out);
        out
    }
}

/// Makes a notebook in a folder of the library ("" = none), or secure in a vault that
/// is unlocked.
pub fn create(root: &Path, device: &str, title: &str, folder: &str, vault: Option<&str>) -> io::Result<Notebook> {
    let designs = cover::catalog();
    // One after the other, as they come.
    let id = crate::config::uuid();
    let design = &designs[id.bytes().map(usize::from).sum::<usize>() % designs.len()];
    let cover = Cover { design: design.id.into(), automatic: true, ..Default::default() };
    make(root, device, &id, title, folder, vault, notation_core::PageTemplate::Lined, cover)
}

/// Makes a notebook with this paper and cover.
#[allow(clippy::too_many_arguments)]
pub fn make(root: &Path, device: &str, id: &str, title: &str, folder: &str, vault: Option<&str>, template: notation_core::PageTemplate, cover: Cover) -> io::Result<Notebook> {
    fs::create_dir_all(root)?;
    let dir = root.join(format!("{id}.{}", store::PACKAGE_EXTENSION));
    let mut nb = match vault {
        Some(v) => Notebook::create_secure(v, &dir, device, id, title, template)?,
        None => Notebook::create(&dir, device, id, title, template)?,
    };
    nb.set_cover(cover);
    if !folder.is_empty() {
        nb.set_folder(folder);
        // It stays when the last notebook leaves.
        library::change(root, device, vec![LibraryChange::SetFolderListed { folder: folder.into(), listed: true }])?;
    }
    nb.flush()?;
    Ok(nb)
}

/// Every folder, each followed by those inside it: those listed in the library, those a
/// notebook is in, and those they are in.
pub fn folders_of(root: &Path, of: &Library) -> Vec<Folder> {
    let listed = library::folders(root).unwrap_or_default();
    let mut folders: BTreeMap<String, Folder> = BTreeMap::new();
    let used = listed.iter().filter(|f| f.listed).map(|f| f.path.as_str());
    for path in used.chain(of.listed().map(|n| n.info.folder.as_str())).filter(|p| library::is_valid_folder(p)) {
        for end in path.match_indices('/').map(|(i, _)| i).chain([path.len()]) {
            let path = path[..end].to_owned();
            let known = listed.iter().find(|f| f.path == path);
            let (color, symbol) = known.map(|f| (f.color.clone(), f.symbol.clone())).unwrap_or_default();
            folders.insert(path.clone(), Folder { path, color, symbol, listed: known.is_some_and(|f| f.listed) });
        }
    }
    let mut folders: Vec<Folder> = folders.into_values().collect();
    folders.sort_by_key(|f| f.path.to_lowercase().replace('/', "\0"));
    folders
}

/// Changes a notebook that is not open, and writes the change; of one that is locked,
/// what the list shows.
pub fn edit(dir: &Path, device: &str, change: impl FnOnce(&mut Notebook)) -> io::Result<()> {
    let mut nb = Notebook::open_listed(dir, device)?;
    change(&mut nb);
    nb.flush()
}

/// Milliseconds since 1970.
pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Makes a copy of a notebook with another id, secure or not, read again and compared, and removes the old one: other devices see it the same way.
pub fn convert(dir: &Path, how: &Protection) -> io::Result<PathBuf> {
    let root = dir.parent().ok_or_else(|| io::Error::other("no library"))?;
    let id = crate::config::uuid();
    let dest = root.join(format!("{id}.{}", store::PACKAGE_EXTENSION));
    let logs = look(&dir.join(store::OPS_DIR));
    match how {
        Protection::Vault(v) => vault::protect(dir, &dest, &id, v)?,
        Protection::Lock(lock) => vault::protect_locked(dir, &dest, &id, lock)?,
        Protection::None => vault::unprotect(dir, &dest, &id)?,
    }
    // Something came in meanwhile, and it is not in the copy.
    if look(&dir.join(store::OPS_DIR)) != logs {
        let _ = fs::remove_dir_all(&dest);
        return Err(io::Error::other("changed meanwhile"));
    }
    fs::remove_dir_all(dir)?;
    Ok(dest)
}

/// What came of copying the notebooks to another folder.
#[derive(Debug, Default)]
pub struct Copied {
    pub done: usize,
    /// Of those that could not be copied, and why the last of them could not.
    pub failed: usize,
    pub reason: Option<String>,
}

/// Packages of a library, also secure and deleted ones: all that can be taken along.
pub fn packages(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut list: Vec<PathBuf> = fs::read_dir(root)?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<io::Result<Vec<_>>>()?
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == store::PACKAGE_EXTENSION) && !p.file_name().is_some_and(|n| n.as_encoded_bytes()[0] == b'.'))
        .collect();
    list.sort();
    Ok(list)
}

/// Copies every notebook of `from` to `to`, joined with the same one if it is there, and
/// the folders `to` does not list yet, with their looks. Nothing is removed from `from`:
/// other devices can have it. `progress` is told how many are done, of how many.
pub fn copy_all(from: &Path, to: &Path, device: &str, progress: impl Fn(usize, usize)) -> Copied {
    let mut out = Copied::default();
    let read = || -> io::Result<_> {
        Ok((packages(from)?, library::folders(from)?, library::folders(to)?))
    };
    let (items, folders, known) = match read() {
        Ok(values) => values,
        Err(e) => return Copied { reason: Some(e.to_string()), ..out },
    };
    for (i, item) in items.iter().enumerate() {
        progress(i, items.len());
        match transfer::merge_package(item, &to.join(item.file_name().unwrap_or_default())) {
            Ok(()) => out.done += 1,
            Err(e) => (out.failed, out.reason) = (out.failed + 1, Some(e.to_string())),
        }
    }
    progress(items.len(), items.len());
    let mut changes = Vec::new();
    for f in folders.into_iter().filter(|f| f.listed) {
        if known.iter().any(|k| k.path == f.path && k.listed) {
            continue;
        }
        changes.push(LibraryChange::SetFolderListed { folder: f.path.clone(), listed: true });
        if !f.color.is_empty() || !f.symbol.is_empty() {
            changes.push(LibraryChange::SetFolderStyle { folder: f.path, color: f.color, symbol: f.symbol });
        }
    }
    if let Err(e) = library::change(to, device, changes) {
        out.reason = out.reason.or(Some(e.to_string()));
    }
    out
}

/// A notebook made of the pages of a document, titled after its file. It is made
/// in a hidden folder and moved in once complete, so that neither the list nor
/// sync ever see half of it.
pub fn import_pdf(root: &Path, device: &str, source: &Path, folder: &str, vault: Option<&str>) -> Result<PathBuf, String> {
    let bytes = fs::read(source).map_err(|_| "The PDF could not be read.".to_string())?;
    let sizes = crate::pdf::page_sizes(bytes)?;
    let id = crate::config::uuid();
    let work = root.join(format!(".import-{id}"));
    let made = (|| -> Result<PathBuf, String> {
        let title = source.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let designs = cover::catalog();
        let design = &designs[id.bytes().map(usize::from).sum::<usize>() % designs.len()];
        let cover = Cover { design: design.id.into(), automatic: true, ..Default::default() };
        let mut nb = make(&work, device, &id, &title, "", vault, notation_core::PageTemplate::Blank, cover).map_err(|e| e.to_string())?;
        let blank = nb.info().pages.first().map(|p| p.id.clone());
        let asset = format!("assets/{}.pdf", crate::config::uuid());
        vault::add_asset(nb.dir(), &asset, source).map_err(|_| "The PDF could not be read.".to_string())?;
        nb.insert_document_pages(None, &asset, &sizes);
        if let Some(blank) = blank {
            nb.delete_page(&blank);
        }
        if !folder.is_empty() {
            nb.set_folder(folder);
        }
        nb.flush().map_err(|e| e.to_string())?;
        let dir = nb.dir().to_path_buf();
        drop(nb);
        let dest = root.join(format!("{id}.{}", store::PACKAGE_EXTENSION));
        fs::rename(dir, &dest).map_err(|e| e.to_string())?;
        Ok(dest)
    })();
    let _ = fs::remove_dir_all(&work);
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_expiration_and_failed_removal_keep_the_notebook() {
        let root = std::env::temp_dir().join(format!("notation-expiry-{}", crate::config::uuid()));
        let mut nb = create(&root, "here", "Diary", "", None).unwrap();
        nb.set_deleted(1);
        nb.flush().unwrap();
        let dir = nb.dir().to_owned();
        let mut reader = Reader { root: root.clone(), folders: Vec::new(), packages: HashMap::new() };
        let mut library = reader.read("here", true).0.unwrap();
        let expiry = library.deleted[0].info.expires;
        let transfer = dir.join("ops/.syncthing.other.jsonl.tmp");
        fs::write(&transfer, "in transit").unwrap();
        library.remove_deleted(&dir, "here", Some(expiry), |_| panic!("still syncing")).unwrap();
        fs::remove_file(transfer).unwrap();
        library.remove_deleted(&dir, "here", Some(expiry - 1), |_| panic!("not expired")).unwrap();
        let failed = library.remove_deleted(&dir, "here", Some(expiry), |_| Err(io::ErrorKind::PermissionDenied.into()));
        assert!(failed.is_err() && library.deleted.len() == 1 && dir.exists());
        edit(&dir, "other", |n| n.set_deleted(0)).unwrap();
        for cutoff in [None, Some(expiry)] {
            assert!(!library.remove_deleted(&dir, "here", cutoff, |_| panic!("already recovered")).unwrap());
        }
        edit(&dir, "other", |n| n.set_deleted(2)).unwrap();
        library.remove_deleted(&dir, "here", Some(u64::MAX), |_| panic!("different deletion")).unwrap();
        let mut updated = reader.read("here", true).0.unwrap();
        assert!(updated.remove_deleted(&dir, "here", None, |p| fs::remove_dir_all(p)).unwrap());
        assert!(updated.deleted.is_empty() && !dir.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn library_is_read_and_followed() {
        let root = std::env::temp_dir().join(format!("notation-library-{}", crate::config::random_hex(6)));
        let mut nb = create(&root, "here", "Optics", "School/Physics", None).unwrap();
        create(&root, "here", "Diary", "", None).unwrap();
        let mut r = Reader { root: root.clone(), folders: Vec::new(), packages: HashMap::new() };
        let library = r.read("here", true).0.unwrap();
        assert_eq!(library.notebooks.len(), 2);
        assert_eq!(library.folders.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["School", "School/Physics"]);
        assert_eq!((library.folders[1].name(), library.folders[1].depth()), ("Physics", 1));
        assert!(r.read("here", false).0.is_none(), "nothing changed");
        nb.set_title("Lenses");
        nb.flush().unwrap();
        let (library, changed) = r.read("here", false);
        assert_eq!(changed, [nb.dir().to_path_buf()]);
        assert!(library.unwrap().notebooks.iter().any(|n| n.info.title == "Lenses"));
        nb.set_deleted(1);
        nb.flush().unwrap();
        assert_eq!(r.read("here", false).0.unwrap().notebooks.len(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn missing_source_is_not_an_empty_library() {
        let root = std::env::temp_dir().join(crate::config::random_hex(16));
        let out = copy_all(&root, &root.join("to"), "here", |_, _| panic!("unexpected progress"));
        assert!(out.reason.is_some());
        assert!(!root.exists());
    }

    #[test]
    fn notebooks_are_copied_with_their_folders() {
        let base = std::env::temp_dir().join(format!("notation-copy-{}", crate::config::random_hex(6)));
        let (from, to) = (base.join("from"), base.join("to"));
        create(&from, "here", "Optics", "School/Physics", None).unwrap();
        create(&from, "here", "Diary", "", None).unwrap();
        let told = std::cell::Cell::new((0, 0));
        let out = copy_all(&from, &to, "here", |done, count| told.set((done, count)));
        assert_eq!((out.done, out.failed, told.get()), (2, 0, (2, 2)));
        assert_eq!(packages(&from).unwrap().len(), 2, "nothing is removed");
        let mut r = Reader { root: to.clone(), folders: Vec::new(), packages: HashMap::new() };
        let library = r.read("here", true).0.unwrap();
        assert_eq!(library.notebooks.len(), 2);
        assert!(library::folders(&to).unwrap().iter().any(|f| f.path == "School/Physics" && f.listed));
        // Again: joined with themselves.
        assert_eq!(copy_all(&from, &to, "here", |_, _| {}).done, 2);
        assert_eq!(packages(&to).unwrap().len(), 2);
        fs::remove_dir_all(base).unwrap();
    }

    /// The only test that unlocks: vaults are kept for the whole program.
    #[test]
    fn secure_notebooks_are_listed_while_unlocked() {
        let root = std::env::temp_dir().join(format!("notation-secure-{}", crate::config::random_hex(6)));
        let vault = vault::create("a few words").unwrap();
        let ctx = egui::Context::default();
        let before = crate::theme::now();
        crate::theme::wear(&ctx, crate::theme::Desktop::default().palette(crate::theme::Appearance::Leonardo));
        let mut nb = create(&root, "here", "Diary", "", Some(&vault)).unwrap();
        crate::theme::wear(&ctx, before);
        let reopened = Notebook::open(nb.dir(), "reader").unwrap().info();
        assert_eq!(reopened.pages[0].paper.color.0, 0xFFFFFFFF);
        assert!(reopened.cover.automatic);
        nb.set_title("Secret");
        let text = serde_json::json!({ "page": nb.page_ids()[0], "x": 5000, "y": 5000, "width": 20000,
            "height": 2000, "text": "Private contents", "size": 1700, "color": "#1c1c1eff" });
        nb.add_text(serde_json::from_value(text).unwrap()).unwrap();
        nb.flush().unwrap();
        // A stale library snapshot must not let an unlocked secure book into the index.
        {
            use crate::library_search::{start, Job, News, Searched};
            let (send, results) = start("reader".into(), || {});
            let item = Searched { dir: nb.dir().to_owned(), title: "Secret".into(), modified: 1, secure: false };
            send.send(Job { generation: 1, query: "Private contents".into(), notebooks: vec![item] }).unwrap();
            loop {
                match results.recv_timeout(std::time::Duration::from_secs(5)).unwrap() {
                    News::Done { .. } => break,
                    News::Found { .. } => panic!("secure contents indexed"),
                    News::Progress { .. } => {}
                }
            }
        }
        // Nor is a page of it drawn small, for the search or to go on writing.
        for sepia in [false, true] {
            assert!(first_page(nb.dir(), "reader", 200, sepia).is_none());
            assert!(page(nb.dir(), "reader", &nb.page_ids()[0], 200, sepia).is_none());
        }
        let plain = create(&root, "here", "Plain", "", None).unwrap();
        assert_eq!(page(plain.dir(), "reader", &plain.page_ids()[0], 200, false).unwrap().pixels.0, 200);
        assert!(page(plain.dir(), "reader", "another", 200, false).is_none());
        let mut r = Reader { root: root.clone(), folders: Vec::new(), packages: HashMap::new() };
        let library = r.read("here", true).0.unwrap();
        assert_eq!((library.notebooks.len(), library.secure.len(), library.locked.len()), (1, 1, 0));
        assert_eq!(library.secure[0].info.title, "Secret");
        assert_eq!(crate::secure::vault_in_use(&library).as_deref(), Some(vault.as_str()));
        let known = crate::secure::known(&vault).unwrap();
        vault::lock_all();
        r.packages.retain(|_, p| p.2.is_none());
        let library = r.read("here", true).0.unwrap();
        assert_eq!((library.secure.len(), library.locked.len()), (0, 1));
        assert_eq!(library.locked[0].vault.as_deref(), Some(vault.as_str()));
        assert!(library.locked[0].info.title == "Secret" && library.locked[0].info.pages.is_empty());
        // Another one made secure without the password stays in its folder.
        let plain = create(&root, "here", "Pin", "Bank", None).unwrap().dir().to_path_buf();
        assert!(crate::secure::can_protect(Some(&known)) && !crate::secure::can_protect(None));
        let left = convert(&plain, &Protection::Lock(known.lock.clone())).unwrap();
        let closed = r.read("here", true).0.unwrap();
        assert!(!plain.exists() && closed.locked.iter().any(|e| e.dir == left && e.info.title == "Pin" && e.info.folder == "Bank"));
        assert!(closed.folders.iter().any(|f| f.path == "Bank"));
        // Filed and deleted while it is locked.
        edit(&left, "here", |nb| nb.set_deleted(5)).unwrap();
        let deleted = r.read("here", false).0.unwrap();
        assert!(deleted.deleted.len() == 1 && deleted.deleted[0].locked && deleted.closed().count() == 2);
        let crate::secure::Done::Unlocked(false) = crate::secure::unlock(&deleted, None, Some(&left), "wrong words")() else { panic!("opened") };
        let crate::secure::Done::Unlocked(true) = crate::secure::unlock(&deleted, None, Some(&left), "a few words")() else { panic!("not opened") };
        assert!(Notebook::open(&left, "here").is_ok());
        vault::lock_all();
        fs::remove_dir_all(&left).unwrap();
        assert_eq!(crate::secure::state(&library, Some(&known)), crate::secure::State::Locked);
        let crate::secure::Done::Unlocked(false) = crate::secure::unlock(&library, Some(&known), None, "wrong words")() else { panic!("opened") };
        let crate::secure::Done::Unlocked(true) = crate::secure::unlock(&library, Some(&known), None, "a few words")() else { panic!("not opened") };
        r.packages.retain(|_, p| p.2.is_none());
        assert_eq!(r.read("here", true).0.unwrap().secure.len(), 1);
        let crate::secure::Done::PasswordChanged(Err(_)) = crate::secure::change("wrong", "other words", vec![])() else { panic!("changed") };
        let dirs = packages(&root).unwrap();
        let crate::secure::Done::PasswordChanged(Ok(())) = crate::secure::change("a few words", "other words", dirs)() else { panic!("not changed") };
        vault::lock_all();
        let library = r.read("here", false).0.unwrap_or(library);
        // A password chosen on another computer before the notebooks came there: a vault
        // that has none is not the one to use, and gives its place to theirs.
        let early = vault::create("chosen too early").unwrap();
        let early = crate::secure::known(&early).unwrap();
        vault::lock_all();
        assert!(crate::secure::kept(&Library::default(), Some(&early)).is_some() && crate::secure::kept(&library, Some(&early)).is_none());
        let crate::secure::Done::Unlocked(false) = crate::secure::unlock(&library, Some(&early), None, "chosen too early")() else { panic!("the empty one") };
        let crate::secure::Done::Unlocked(true) = crate::secure::unlock(&library, Some(&early), None, "other words")() else { panic!("new password") };
        assert_eq!(crate::secure::to_keep(&library, Some(&early)).unwrap().id, vault);
        vault::lock_all();
        fs::remove_dir_all(root).unwrap();
    }

    fn reader(root: &Path) -> Reader {
        Reader { root: root.to_owned(), folders: Vec::new(), packages: HashMap::new() }
    }

    /// Two computers and a service that brings files from one to the other, one at a time.
    #[test]
    fn notebooks_come_a_file_at_a_time() {
        let base = std::env::temp_dir().join(format!("notation-two-{}", crate::config::random_hex(6)));
        let (a, b) = (base.join("a"), base.join("b"));
        let nb = create(&a, "aaaa", "Optics", "", None).unwrap();
        let name = nb.dir().file_name().unwrap().to_owned();
        let dir = b.join(&name);
        fs::create_dir_all(dir.join("ops")).unwrap();
        let mut r = reader(&b);
        let shown = |r: &mut Reader| r.read("bbbb", false).0.map(|l| l.notebooks.len());

        // Being written, under the name Syncthing gives it.
        fs::write(dir.join("ops/.syncthing.aaaa.jsonl.tmp"), "{").unwrap();
        assert_eq!(shown(&mut r), Some(0));
        assert_eq!(shown(&mut r), None);
        // The log before the manifest: not a notebook yet, but it has to be looked at again.
        fs::remove_file(dir.join("ops/.syncthing.aaaa.jsonl.tmp")).unwrap();
        fs::copy(nb.dir().join("ops/aaaa.jsonl"), dir.join("ops/aaaa.jsonl")).unwrap();
        assert_eq!(shown(&mut r), Some(0));
        fs::copy(nb.dir().join("manifest.json"), dir.join("manifest.json")).unwrap();
        assert_eq!(shown(&mut r), Some(1), "the manifest came last");
        // There is no library folder, and none is made by looking.
        assert!(!b.join("library").exists());

        // Open here while the other computer goes on, and the other way round.
        let (mut nb, mut here) = (nb, Notebook::open(&dir, "bbbb").unwrap());
        nb.set_title("Lenses");
        nb.flush().unwrap();
        fs::copy(nb.dir().join("ops/aaaa.jsonl"), dir.join("ops/aaaa.jsonl")).unwrap();
        assert_eq!(r.read("bbbb", false).1, [dir.as_path()]);
        assert!(here.reload().unwrap());
        here.add_page(notation_core::PageTemplate::Grid);
        here.flush().unwrap();
        fs::copy(dir.join("ops/bbbb.jsonl"), nb.dir().join("ops/bbbb.jsonl")).unwrap();
        assert!(nb.reload().unwrap());
        assert_eq!((nb.info().title, nb.info().pages.len()), ("Lenses".into(), 2));
        assert_eq!((here.info().title, here.info().pages.len()), ("Lenses".into(), 2));

        // Removed on the other computer.
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(shown(&mut r), Some(0));
        here.set_title("Too late");
        assert!(here.flush().is_err() && here.has_pending() && !dir.exists(), "half a notebook is not made again");
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn the_first_page_has_its_document() {
        let root = std::env::temp_dir().join(format!("notation-first-page-{}", crate::config::random_hex(6)));
        let mut nb = create(&root, "here", "Imported", "", None).unwrap();
        let dir = nb.dir().to_path_buf();
        assert!(first_page(&dir, "here", 100, false).is_some_and(|p| p.is_complete && p.document.is_none()));
        // A page of 200 by 100 points, black on its left half.
        let mut document = krilla::Document::new();
        let mut page = document.start_page_with(krilla::page::PageSettings::from_wh(200.0, 100.0).unwrap());
        let mut path = krilla::geom::PathBuilder::new();
        path.push_rect(krilla::geom::Rect::from_xywh(0.0, 0.0, 100.0, 100.0).unwrap());
        page.surface().draw_path(&path.finish().unwrap());
        page.finish();
        let source = root.join("source.pdf");
        fs::write(&source, document.finish().unwrap()).unwrap();
        let first = nb.info().pages[0].id.clone();
        nb.insert_document_pages(None, "assets/a.pdf", &[(200.0, 100.0)]);
        nb.delete_page(&first);
        nb.flush().unwrap();
        // The pages came before the document.
        let mut r = Reader { root: root.clone(), folders: Vec::new(), packages: HashMap::new() };
        r.read("here", true);
        assert!(first_page(&dir, "here", 100, false).is_some_and(|p| !p.is_complete));
        vault::add_asset(&dir, "assets/a.pdf", &source).unwrap();
        assert_eq!(r.read("here", false).1, [dir.clone()]);
        let p = first_page(&dir, "here", 100, false).unwrap();
        assert_eq!((p.pixels, p.is_complete), ((100, 50), true));
        let alpha = |x: usize, y: usize| p.document.as_ref().unwrap()[(y * 100 + x) * 4 + 3];
        assert_eq!((alpha(25, 25), alpha(75, 25)), (255, 0));
        // Turned, the left half is above.
        let page = nb.info().pages[0].id.clone();
        nb.rotate_page(&page, 1, false);
        nb.flush().unwrap();
        let p = first_page(&dir, "here", 100, false).unwrap();
        let (w, h) = (p.pixels.0 as usize, p.pixels.1 as usize);
        let alpha = |x: usize, y: usize| p.document.as_ref().unwrap()[(y * w + x) * 4 + 3];
        assert!(h > w);
        assert_eq!((alpha(w / 2, h / 4), alpha(w / 2, h * 3 / 4)), (255, 0));
        fs::remove_dir_all(root).unwrap();
    }
}
