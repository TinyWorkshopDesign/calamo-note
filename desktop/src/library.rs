//! The folder of the notebooks: what is in it, read apart from the window, and
//! looked at again now and then because sync services change it.

use notation_core::cover::{self, CoverImage};
use notation_core::library::{self, LibraryChange};
use notation_core::notebook::NotebookInfo;
use notation_core::{Cover, Mesh, Notebook, mesh, store, vault};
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
    /// Secure notebooks, which can not be opened here yet.
    pub secure: usize,
    pub error: Option<String>,
}

pub enum Job {
    /// Looks at this folder from now on.
    Watch(PathBuf),
    /// Looks now.
    Look,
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

/// Sizes and dates of the logs of a package or of the library, and of what a package
/// can not be opened without.
type Look = Vec<(String, u64, Option<SystemTime>)>;

/// The files of a package come in any order, the manifest also after the logs.
fn look_at_package(dir: &Path) -> Look {
    let mut out = look(&dir.join(store::OPS_DIR));
    for name in [store::MANIFEST_FILE, vault::LOCK_FILE] {
        if let Ok(m) = fs::metadata(dir.join(name)) {
            out.push((name.into(), m.len(), m.modified().ok()));
        }
    }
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
    /// None for a package that can not be read, or is secure.
    packages: HashMap<PathBuf, (Look, Option<NotebookInfo>, bool)>,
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
            let now = look_at_package(dir);
            if self.packages.get(dir).is_some_and(|p| p.0 == now) {
                continue;
            }
            let secure = store::read_manifest(dir).is_ok_and(|m| m.secure);
            let info = if secure { None } else { Notebook::open(dir, device).ok().map(|nb| nb.info()) };
            self.packages.insert(dir.clone(), (now, info, secure));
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
        let mut notebooks: Vec<Entry> = self
            .packages
            .iter()
            .filter_map(|(dir, (_, info, _))| Some(Entry { dir: dir.clone(), info: info.clone()? }))
            .filter(|e| e.info.deleted == 0)
            .collect();
        notebooks.sort_by(|a, b| (b.info.modified, &b.info.id).cmp(&(a.info.modified, &a.info.id)));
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
        Library { notebooks, folders, secure: self.packages.values().filter(|p| p.2).count(), error: None }
    }
}

/// Makes a notebook in a folder of the library ("" = none).
pub fn create(root: &Path, device: &str, title: &str, folder: &str) -> io::Result<Notebook> {
    fs::create_dir_all(root)?;
    let id = crate::config::uuid();
    let dir = root.join(format!("{id}.{}", store::PACKAGE_EXTENSION));
    let mut nb = Notebook::create(&dir, device, &id, title, notation_core::PageTemplate::Lined)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_is_read_and_followed() {
        let root = std::env::temp_dir().join(format!("notation-library-{}", crate::config::random_hex(6)));
        let mut nb = create(&root, "here", "Optics", "School/Physics").unwrap();
        create(&root, "here", "Diary", "").unwrap();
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

    fn reader(root: &Path) -> Reader {
        Reader { root: root.to_owned(), folders: Vec::new(), packages: HashMap::new() }
    }

    /// Two computers and a service that brings files from one to the other, one at a time.
    #[test]
    fn notebooks_come_a_file_at_a_time() {
        let base = std::env::temp_dir().join(format!("notation-two-{}", crate::config::random_hex(6)));
        let (a, b) = (base.join("a"), base.join("b"));
        let nb = create(&a, "aaaa", "Optics", "").unwrap();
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
}
