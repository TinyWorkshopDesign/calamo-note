//! The folder of the notebooks: what is in it, read apart from the window, and
//! looked at again now and then because sync services change it.

use notation_core::cover::{self, CoverImage};
use notation_core::library::{self, LibraryChange};
use notation_core::{transfer, vault};
use notation_core::notebook::NotebookInfo;
use notation_core::{Cover, Mesh, Notebook, mesh, store};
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
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Folder {
    /// `Parent/Child`.
    pub path: String,
    /// `#rrggbb`; empty: the app's own.
    pub color: String,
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
    /// Last changed first.
    pub notebooks: Vec<Entry>,
    /// By path.
    pub folders: Vec<Folder>,
    /// Secure notebooks that are unlocked, last changed first.
    pub secure: Vec<Entry>,
    /// Those that are not: their folders and vaults.
    pub locked: Vec<(PathBuf, String)>,
    pub error: Option<String>,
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
    /// Makes the meshes of the first page.
    FirstPage { key: String, dir: PathBuf },
}

pub enum News {
    Library(Library),
    /// A notebook changed on disk: its folder.
    Changed(PathBuf),
    Cover { key: String, image: Option<CoverImage> },
    /// Paper and ink, and the size of the page.
    FirstPage { key: String, meshes: Option<(Mesh, Mesh, (f32, f32))> },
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

/// Sizes and dates of the logs of a package or of the library.
type Look = Vec<(String, u64, Option<SystemTime>)>;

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
    /// None for a package that can not be read, or is locked; and the vault of a secure one.
    packages: HashMap<PathBuf, (Look, Option<NotebookInfo>, Option<String>)>,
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
            Ok(Job::FirstPage { key, dir }) => {
                let meshes = Notebook::open(&dir, device).ok().and_then(|mut nb| {
                    let page = nb.info().pages.into_iter().next()?;
                    let size = (page.paper.width, page.paper.height);
                    Some((mesh::paper_mesh(page.template, &page.paper), nb.page_mesh(&page.id), size))
                });
                tell(News::FirstPage { key, meshes });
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
            let now = look(&dir.join(store::OPS_DIR));
            if self.packages.get(dir).is_some_and(|p| p.0 == now) {
                continue;
            }
            let vault = vault::vault_of(dir).ok().flatten();
            // A secure one opens while its vault is unlocked.
            let info = Notebook::open(dir, device).ok().map(|nb| nb.info());
            self.packages.insert(dir.clone(), (now, info, vault));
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
        let entries = |secure: bool| {
            let mut list: Vec<Entry> = self
                .packages
                .iter()
                .filter(|(_, p)| p.2.is_some() == secure)
                .filter_map(|(dir, (_, info, _))| Some(Entry { dir: dir.clone(), info: info.clone()? }))
                .filter(|e| e.info.deleted == 0)
                .collect();
            list.sort_by(|a, b| (b.info.modified, &b.info.id).cmp(&(a.info.modified, &a.info.id)));
            list
        };
        let (notebooks, secure) = (entries(false), entries(true));
        let mut locked: Vec<(PathBuf, String)> =
            self.packages.iter().filter(|(_, p)| p.1.is_none()).filter_map(|(dir, p)| Some((dir.clone(), p.2.clone()?))).collect();
        locked.sort();
        let listed = library::folders(&self.root).unwrap_or_default();
        // A folder exists if it is listed or a notebook is in it, and so do those it is in.
        let mut folders: BTreeMap<String, Folder> = BTreeMap::new();
        let used = listed.iter().filter(|f| f.listed).map(|f| f.path.as_str());
        for path in used.chain(notebooks.iter().map(|n| n.info.folder.as_str())).filter(|p| library::is_valid_folder(p)) {
            for end in path.match_indices('/').map(|(i, _)| i).chain([path.len()]) {
                let path = path[..end].to_owned();
                let color = listed.iter().find(|f| f.path == path).map(|f| f.color.clone()).unwrap_or_default();
                folders.insert(path.clone(), Folder { path, color });
            }
        }
        let mut folders: Vec<Folder> = folders.into_values().collect();
        folders.sort_by_key(|f| f.path.to_lowercase().replace('/', "\0"));
        Library { notebooks, folders, secure, locked, error: None }
    }
}

/// Makes a notebook in a folder of the library ("" = none), or secure in a vault that
/// is unlocked.
pub fn create(root: &Path, device: &str, title: &str, folder: &str, vault: Option<&str>) -> io::Result<Notebook> {
    fs::create_dir_all(root)?;
    let id = crate::config::uuid();
    let dir = root.join(format!("{id}.{}", store::PACKAGE_EXTENSION));
    let template = notation_core::PageTemplate::Lined;
    let mut nb = match vault {
        Some(v) => Notebook::create_secure(v, &dir, device, &id, title, template)?,
        None => Notebook::create(&dir, device, &id, title, template)?,
    };
    let designs = cover::catalog();
    // One after the other, as they come.
    let design = &designs[id.bytes().map(usize::from).sum::<usize>() % designs.len()];
    nb.set_cover(Cover { design: design.id.into(), ..Default::default() });
    if !folder.is_empty() {
        nb.set_folder(folder);
        // It stays when the last notebook leaves.
        library::change(root, device, vec![LibraryChange::SetFolderListed { folder: folder.into(), listed: true }])?;
    }
    nb.flush()?;
    Ok(nb)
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
pub fn packages(root: &Path) -> Vec<PathBuf> {
    let mut list: Vec<PathBuf> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == store::PACKAGE_EXTENSION) && !p.file_name().is_some_and(|n| n.as_encoded_bytes()[0] == b'.'))
        .collect();
    list.sort();
    list
}

/// Copies every notebook of `from` to `to`, joined with the same one if it is there, and
/// the folders `to` does not list yet, with their looks. Nothing is removed from `from`:
/// other devices can have it. `progress` is told how many are done, of how many.
pub fn copy_all(from: &Path, to: &Path, device: &str, progress: impl Fn(usize, usize)) -> Copied {
    let mut out = Copied::default();
    let items = packages(from);
    for (i, item) in items.iter().enumerate() {
        progress(i, items.len());
        match transfer::merge_package(item, &to.join(item.file_name().unwrap_or_default())) {
            Ok(()) => out.done += 1,
            Err(e) => (out.failed, out.reason) = (out.failed + 1, Some(e.to_string())),
        }
    }
    progress(items.len(), items.len());
    let known = library::folders(to).unwrap_or_default();
    let mut changes = Vec::new();
    for f in library::folders(from).unwrap_or_default().into_iter().filter(|f| f.listed) {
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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn notebooks_are_copied_with_their_folders() {
        let base = std::env::temp_dir().join(format!("notation-copy-{}", crate::config::random_hex(6)));
        let (from, to) = (base.join("from"), base.join("to"));
        create(&from, "here", "Optics", "School/Physics", None).unwrap();
        create(&from, "here", "Diary", "", None).unwrap();
        let told = std::cell::Cell::new((0, 0));
        let out = copy_all(&from, &to, "here", |done, count| told.set((done, count)));
        assert_eq!((out.done, out.failed, told.get()), (2, 0, (2, 2)));
        assert_eq!(packages(&from).len(), 2, "nothing is removed");
        let mut r = Reader { root: to.clone(), folders: Vec::new(), packages: HashMap::new() };
        let library = r.read("here", true).0.unwrap();
        assert_eq!(library.notebooks.len(), 2);
        assert!(library::folders(&to).unwrap().iter().any(|f| f.path == "School/Physics" && f.listed));
        // Again: joined with themselves.
        assert_eq!(copy_all(&from, &to, "here", |_, _| {}).done, 2);
        assert_eq!(packages(&to).len(), 2);
        fs::remove_dir_all(base).unwrap();
    }

    /// The only test that unlocks: vaults are kept for the whole program.
    #[test]
    fn secure_notebooks_are_listed_while_unlocked() {
        let root = std::env::temp_dir().join(format!("notation-secure-{}", crate::config::random_hex(6)));
        let vault = vault::create("a few words").unwrap();
        let mut nb = create(&root, "here", "Diary", "", Some(&vault)).unwrap();
        nb.set_title("Secret");
        nb.flush().unwrap();
        create(&root, "here", "Plain", "", None).unwrap();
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
        assert_eq!(library.locked[0].1, vault);
        assert_eq!(crate::secure::state(&library, Some(&known)), crate::secure::State::Locked);
        let crate::secure::Done::Unlocked(false) = crate::secure::unlock(&library, Some(&known), "wrong words")() else { panic!("opened") };
        let crate::secure::Done::Unlocked(true) = crate::secure::unlock(&library, Some(&known), "a few words")() else { panic!("not opened") };
        r.packages.retain(|_, p| p.2.is_none());
        assert_eq!(r.read("here", true).0.unwrap().secure.len(), 1);
        let crate::secure::Done::PasswordChanged(Err(_)) = crate::secure::change("wrong", "other words", vec![])() else { panic!("changed") };
        let dirs = packages(&root);
        let crate::secure::Done::PasswordChanged(Ok(())) = crate::secure::change("a few words", "other words", dirs)() else { panic!("not changed") };
        vault::lock_all();
        let library = r.read("here", false).0.unwrap_or(library);
        let crate::secure::Done::Unlocked(true) = crate::secure::unlock(&library, None, "other words")() else { panic!("new password") };
        vault::lock_all();
        fs::remove_dir_all(root).unwrap();
    }
}
