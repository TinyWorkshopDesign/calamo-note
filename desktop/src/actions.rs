//! What can be done to the notebooks and folders of the library, from the list: each
//! change is written at once, and the folder looked at again.

use crate::app::{App, Place};
use crate::config::Sort;
use crate::folders::{self, Folders, Plan};
use crate::lang::{tr, tr_args};
use crate::library::{self, Entry, Job, Protection};
use crate::secure::{self, Done};
use notation_core::Cover;
use notation_core::notebook::DELETED_KEPT_MS;
use std::path::{Path, PathBuf};

/// How many are listed among the recents.
const RECENTS: usize = 20;
const RECENT_FOLDERS: usize = 6;
/// A day passes from when a deleted notebook is first seen expired until it is removed:
/// it could have been recovered on a computer that was off.
const EXPIRED_WAIT: f64 = 24.0 * 60.0 * 60.0;

/// Of the selection: a folder is `folder:` and its path, a notebook its package.
pub fn folder_item(path: &str) -> String {
    format!("folder:{path}")
}

fn seconds() -> f64 {
    library::now_ms() as f64 / 1000.0
}

fn key(dir: &Path) -> String {
    dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn sorted(mut list: Vec<Entry>, sort: Sort) -> Vec<Entry> {
    match sort {
        Sort::Modified => list.sort_by(|a, b| b.info.modified.cmp(&a.info.modified)),
        Sort::Created => list.sort_by(|a, b| b.info.created.cmp(&a.info.created)),
        Sort::Title => list.sort_by_cached_key(|e| crate::ui::title(e).to_lowercase()),
    }
    list
}

/// Covers with a motif, the first offered.
pub const MOTIFS: [&str; 4] = ["rosette", "waves", "orbit", "leaf"];

impl App {
    fn root(&self) -> Option<PathBuf> {
        self.config.settings.library.clone()
    }

    fn device(&self) -> String {
        self.config.settings.device.clone()
    }

    /// Changes notebooks that are not open; the first error is told.
    fn edit_all(&mut self, dirs: &[PathBuf], change: impl Fn(&mut notation_core::Notebook)) {
        let device = self.device();
        for dir in dirs {
            if let Err(e) = library::edit(dir, &device, &change) {
                self.error = Some(e.to_string());
                break;
            }
        }
        let _ = self.jobs.send(Job::Look);
    }

    fn change_library(&mut self, changes: Vec<notation_core::library::LibraryChange>) {
        let (Some(root), false) = (self.root(), changes.is_empty()) else { return };
        if let Err(e) = notation_core::library::change(&root, &self.device(), changes) {
            self.error = Some(e.to_string());
        }
    }

    fn apply(&mut self, plan: Plan) {
        self.change_library(plan.library);
        let device = self.device();
        let now = library::now_ms();
        for (dir, folder) in &plan.refile {
            if let Err(e) = library::edit(dir, &device, |nb| nb.set_folder(folder)) {
                self.error = Some(e.to_string());
            }
        }
        for dir in &plan.delete {
            if let Err(e) = library::edit(dir, &device, |nb| nb.set_deleted(now)) {
                self.error = Some(e.to_string());
            }
        }
        let _ = self.jobs.send(Job::Look);
    }

    pub fn folders(&self) -> Folders<'_> {
        Folders { all: &self.library.folders }
    }

    // MARK: - Notebooks

    pub fn rename(&mut self, dir: &Path, title: &str) {
        let title = title.trim().to_owned();
        self.edit_all(&[dir.to_owned()], |nb| nb.set_title(&title));
    }

    /// Writes what changed of the title and of the cover, also of the open notebook.
    pub fn save_cover(&mut self, entry: &Entry, title: &str, cover: &Cover) {
        let title = (title.trim() != entry.info.title).then(|| title.trim().to_owned());
        let cover = (*cover != entry.info.cover).then(|| cover.clone());
        if title.is_none() && cover.is_none() {
            return;
        }
        let change = |nb: &mut notation_core::Notebook| {
            if let Some(t) = &title {
                nb.set_title(t);
            }
            if let Some(c) = &cover {
                nb.set_cover(c.clone());
            }
        };
        match &mut self.canvas {
            Some(c) => {
                change(&mut c.notebook);
                c.edited(self.time);
                c.save();
            }
            None => self.edit_all(std::slice::from_ref(&entry.dir), change),
        }
    }

    pub fn set_favorite(&mut self, dirs: &[PathBuf], favorite: bool) {
        self.edit_all(dirs, |nb| nb.set_favorite(favorite));
    }

    /// Files notebooks in a folder ("" = none).
    pub fn move_to(&mut self, dirs: &[PathBuf], folder: &str) {
        let entries: Vec<&Entry> = self.library.listed().filter(|e| dirs.contains(&e.dir)).collect();
        let plan = self.folders().file(&entries, folder);
        self.apply(plan);
        self.note_used(folder);
    }

    /// Among the deleted ones, where they can be recovered for 30 days.
    pub fn delete(&mut self, dirs: &[PathBuf]) {
        let folders: Vec<String> = self.library.listed().filter(|e| dirs.contains(&e.dir)).map(|e| e.info.folder.clone()).collect();
        let listing = folders.iter().filter(|f| !f.is_empty()).flat_map(|f| self.folders().listing(f)).collect();
        self.change_library(listing);
        let now = library::now_ms();
        self.edit_all(dirs, |nb| nb.set_deleted(now));
    }

    /// Takes them back, each in its folder, even if that was deleted.
    pub fn recover(&mut self, dirs: &[PathBuf]) {
        let folders: Vec<String> = self.library.deleted.iter().filter(|e| dirs.contains(&e.dir)).map(|e| e.info.folder.clone()).collect();
        let listing = folders.iter().filter(|f| !f.is_empty()).flat_map(|f| self.folders().listing(f)).collect();
        self.change_library(listing);
        self.edit_all(dirs, |nb| nb.set_deleted(0));
    }

    /// Removes the packages, for good.
    pub fn remove(&mut self, dirs: &[PathBuf]) {
        self.remove_checked(dirs, None);
    }

    fn remove_checked(&mut self, dirs: &[PathBuf], expired_at: Option<u64>) {
        let device = self.device();
        for dir in dirs {
            match self.library.remove_deleted(dir, &device, expired_at, |path| std::fs::remove_dir_all(path)) {
                Err(e) => self.error = Some(e.to_string()),
                Ok(false) if expired_at.is_none() => {
                    let title = self.library.deleted.iter().find(|e| e.dir == *dir).map(crate::ui::title).unwrap_or_else(|| key(dir));
                    self.error = Some(tr_args("“%@” was being changed by another device. Try again in a moment.", &[&title]));
                }
                Ok(_) => {}
            }
        }
        let _ = self.jobs.send(Job::Look);
    }

    /// Removes notebooks deleted long ago, a day after this computer first saw them expired.
    pub fn remove_expired(&mut self) {
        let now = seconds();
        let old = std::mem::take(&mut self.config.settings.list.expired);
        let mut gone = Vec::new();
        for e in self.library.deleted.iter().filter(|e| e.info.expires != 0 && e.info.expires <= library::now_ms()) {
            // A date to come is from when the clock was wrong.
            // Recovering and deleting again starts a separate grace period.
            let key = format!("{}:{}", e.info.id, e.info.deleted);
            let first = old.get(&key).copied().unwrap_or(now).min(now);
            self.config.settings.list.expired.insert(key, first);
            if now - first >= EXPIRED_WAIT {
                gone.push(e.dir.clone());
            }
        }
        if !gone.is_empty() {
            self.remove_checked(&gone, Some(library::now_ms()));
        }
    }

    /// Makes a notebook as chosen in its sheet, and opens it.
    pub fn make_notebook(&mut self, title: &str, template: notation_core::PageTemplate, cover: Cover) {
        let Some(root) = self.root() else { return };
        let vault = if self.place == Place::Secure { secure::vault_in_use(&self.library) } else { None };
        let folder = self.place.folder().to_owned();
        let made = library::make(&root, &self.device(), &crate::config::uuid(), title.trim(), &folder, vault.as_deref(), template, cover).and_then(|mut nb| {
            // Written on warm paper, which stays its own whatever the theme is later.
            if crate::theme::now().sepia {
                if let Some(paper) = nb.info().pages.first().map(|p| p.paper) {
                    nb.set_paper(None, notation_core::Paper { color: notation_core::Color(crate::page_ui::WARM), ..paper });
                    nb.flush()?;
                }
            }
            Ok(nb)
        });
        match made {
            Ok(nb) => {
                if !folder.is_empty() {
                    self.note_used(&folder);
                }
                self.open(&nb.dir().to_owned());
            }
            Err(e) => self.error = Some(e.to_string()),
        }
        self.config.settings.list.next_cover += 1;
    }

    /// Cover proposed for a new notebook: another motif and another color each time.
    pub fn next_cover(&self) -> Cover {
        let catalog = notation_core::cover::catalog();
        let n = self.config.settings.list.next_cover;
        let motifs: Vec<_> = catalog.iter().filter(|d| MOTIFS.contains(&d.id)).collect();
        let Some(design) = motifs.get(n % motifs.len().max(1)) else { return Cover::default() };
        let v = &design.variants[n % design.variants.len()];
        // With no color it is the first, and the theme Leonardo shows its winch.
        let color = if n % design.variants.len() == 0 && crate::theme::now().sepia { String::new() } else { format!("#{:06x}", v.color) };
        Cover { design: design.id.into(), color, ..Default::default() }
    }

    // MARK: - Secure notebooks

    /// Encrypts notebooks with the password there is, without asking for it, or takes the
    /// protection away once they are unlocked. They stay in their folders. Each becomes a
    /// new one, checked before the old is removed.
    pub fn protect(&mut self, dirs: Vec<PathBuf>, secure: bool) {
        let known = secure::kept(&self.library, self.config.settings.secure.vault.as_ref()).filter(|k| notation_core::vault::can_protect(&k.lock));
        let how = match (secure, secure::vault_in_use(&self.library), known) {
            (false, ..) => Protection::None,
            (true, Some(vault), _) => Protection::Vault(vault),
            (true, None, Some(known)) => Protection::Lock(known.lock.clone()),
            (true, None, None) => return,
        };
        // Those that are so already are left alone.
        let dirs: Vec<PathBuf> = dirs.into_iter().filter(|d| self.library.listed().any(|e| &e.dir == d && e.vault.is_some() != secure)).collect();
        if dirs.is_empty() || self.busy {
            return;
        }
        let titles: Vec<String> =
            dirs.iter().map(|d| self.library.listed().find(|e| &e.dir == d).map(crate::ui::title).unwrap_or_default()).collect();
        self.run(move || {
            for (dir, title) in dirs.iter().zip(titles) {
                if let Err(e) = library::convert(dir, &how) {
                    let why = if e.to_string() == "changed meanwhile" {
                        tr_args("“%@” was being changed by another device. Try again in a moment.", &[&title])
                    } else {
                        e.to_string()
                    };
                    return Done::Converted(Err(why));
                }
            }
            Done::Converted(Ok(()))
        });
    }

    // MARK: - Folders

    /// A new folder, into which `items` (of the selection) go.
    pub fn add_folder(&mut self, name: &str, parent: &str, color: &str, symbol: &str, items: &[String]) {
        let Some((path, changes)) = self.folders().add(name, parent, color, symbol) else { return };
        self.change_library(changes);
        self.note_used(&path);
        if !items.is_empty() {
            // Read again: it is in the library now.
            if let Some(root) = self.root() {
                self.library.folders = library::folders_of(&root, &self.library);
            }
            self.drop_into(items, &path);
        }
        let _ = self.jobs.send(Job::Look);
    }

    pub fn change_folder(&mut self, path: &str, name: &str, into: &str, color: &str, symbol: &str) {
        let Some(f) = self.folders().get(path).cloned() else { return };
        let all: Vec<Entry> = self.library.listed().chain(&self.library.deleted).cloned().collect();
        let plan = self.folders().change(&f, name, into, color, symbol, &all);
        // What is shown moves with it.
        let new = folders::join(into, &folders::clean(name));
        if let Place::Folder(shown) = &self.place {
            if folders::contains(path, shown) {
                let rest = shown[path.len()..].to_owned();
                self.place = Place::Folder(self.folders().named(&new, Some(path)).map_or(new.clone(), |s| s.path.clone()) + &rest);
            }
        }
        self.apply(plan);
    }

    pub fn delete_folders(&mut self, paths: &[String]) {
        let list: Vec<crate::library::Folder> = paths.iter().filter_map(|p| self.folders().get(p).cloned()).collect();
        let refs: Vec<&crate::library::Folder> = list.iter().collect();
        let plan = self.folders().delete(&refs, &self.library.listed().cloned().collect::<Vec<_>>());
        if let Place::Folder(shown) = &self.place {
            if paths.iter().any(|p| folders::contains(p, shown)) {
                self.place = Place::Main;
            }
        }
        self.apply(plan);
    }

    /// Notebooks and folders of the selection put in a folder ("" = none).
    pub fn drop_into(&mut self, items: &[String], path: &str) {
        let folders: Vec<crate::library::Folder> = items
            .iter()
            .filter_map(|i| i.strip_prefix("folder:"))
            // One inside another of them goes with it.
            .filter(|p| !items.iter().filter_map(|i| i.strip_prefix("folder:")).any(|o| o != *p && folders::contains(o, p)))
            .filter_map(|p| self.folders().get(p).cloned())
            .collect();
        for f in folders {
            if self.folders().can_move(&f, path) {
                self.change_folder(&f.path, folders::name(&f.path), path, &f.color, &f.symbol);
                if let Some(root) = self.root() {
                    self.library.folders = library::folders_of(&root, &self.library);
                }
            }
        }
        let dirs: Vec<PathBuf> = items.iter().filter(|i| !i.starts_with("folder:")).map(PathBuf::from).collect();
        if !dirs.is_empty() {
            self.move_to(&dirs, path);
        }
    }

    // MARK: - Recents

    pub fn note_opened(&mut self, dir: &Path) {
        let opened = &mut self.config.settings.list.opened;
        opened.insert(key(dir), seconds());
        while opened.len() > 2 * RECENTS {
            let oldest = opened.iter().min_by(|a, b| a.1.total_cmp(b.1)).map(|(k, _)| k.clone()).unwrap_or_default();
            opened.remove(&oldest);
            self.config.settings.list.pages.remove(&oldest);
        }
    }

    /// Remembers the page a notebook is left at. Of a secure one nothing is written outside it.
    pub fn note_page(&mut self) {
        let Some(c) = &self.canvas else { return };
        let (name, page) = (key(c.notebook.dir()), c.pages.get(c.shown_page()).map(|p| p.id.clone()));
        let pages = &mut self.config.settings.list.pages;
        match page.filter(|_| !c.is_secure()) {
            Some(page) => pages.insert(name, page),
            None => pages.remove(&name),
        };
    }

    /// The notebook to go on with, the page it was left at, and when it was last used
    /// (seconds since 1970).
    pub fn to_resume(&self) -> Option<(Entry, usize, f64)> {
        let e = self.library.listed().max_by(|a, b| self.last_use(a).total_cmp(&self.last_use(b)))?;
        let left = self.config.settings.list.pages.get(&key(&e.dir));
        let page = left.and_then(|id| e.info.pages.iter().position(|p| &p.id == id)).unwrap_or(0);
        Some((e.clone(), page, self.last_use(e)))
    }

    /// How long ago that was.
    pub fn ago(when: f64) -> String {
        let minutes = ((seconds() - when).max(0.0) / 60.0) as usize;
        match minutes {
            0 => tr("Just now"),
            1..60 => crate::lang::tr_count("%lld min ago", minutes),
            60..1440 => crate::lang::tr_count("%lld h ago", minutes / 60),
            _ => crate::lang::tr_count("%lld d ago", minutes / 1440),
        }
    }

    /// A folder was shown, made or given something.
    pub fn note_used(&mut self, path: &str) {
        if path.is_empty() {
            return;
        }
        let used = &mut self.config.settings.list.opened_folders;
        used.insert(path.to_owned(), seconds());
        while used.len() > 4 * RECENT_FOLDERS {
            let oldest = used.iter().min_by(|a, b| a.1.total_cmp(b.1)).map(|(k, _)| k.clone()).unwrap_or_default();
            used.remove(&oldest);
        }
    }

    fn last_use(&self, e: &Entry) -> f64 {
        self.config.settings.list.opened.get(&key(&e.dir)).copied().unwrap_or(0.0).max(e.info.modified as f64 / 1000.0)
    }

    /// The last opened here or changed anywhere, the latest first.
    pub fn recents(&self) -> Vec<Entry> {
        let mut list: Vec<(f64, &Entry)> = self.library.listed().map(|e| (self.last_use(e), e)).collect();
        list.sort_by(|a, b| b.0.total_cmp(&a.0));
        list.into_iter().take(RECENTS).map(|(_, e)| e.clone()).collect()
    }

    /// The folders last used, at any level: shown here, or a notebook right inside opened or changed.
    pub fn recent_folders(&self) -> Vec<crate::library::Folder> {
        let mut used = self.config.settings.list.opened_folders.clone();
        for e in self.library.listed().filter(|e| !e.info.folder.is_empty()) {
            let u = used.entry(e.info.folder.clone()).or_default();
            *u = u.max(self.last_use(e));
        }
        let mut list: Vec<(f64, usize, &crate::library::Folder)> =
            self.library.folders.iter().enumerate().map(|(i, f)| (used.get(&f.path).copied().unwrap_or(0.0), i, f)).collect();
        list.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        list.into_iter().take(RECENT_FOLDERS).map(|(_, _, f)| f.clone()).collect()
    }

    /// Shows a place of the library.
    pub fn go(&mut self, place: Place) {
        if let Place::Folder(f) = &place {
            self.note_used(&f.clone());
        }
        self.place = place;
        self.finding = None;
        self.selection = None;
    }

    /// How many days a deleted notebook has left, as said under it.
    pub fn days_left(e: &Entry) -> String {
        let expires = if e.info.expires != 0 { e.info.expires } else { e.info.deleted + DELETED_KEPT_MS };
        let days = (expires.saturating_sub(library::now_ms()) as f64 / 86_400_000.0).ceil() as usize;
        let left = match days {
            0 => tr("Removed soon"),
            1 => tr("1 day left"),
            n => crate::lang::tr_count("%lld days left", n),
        };
        if e.info.folder.is_empty() { left } else { format!("{left} · {}", e.info.folder) }
    }
}
