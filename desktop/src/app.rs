//! The app without its window: what is open, what pointers and keys do, and each frame.

use crate::canvas::{Canvas, Source, Touch};
use crate::config::{Config, Edge, Fonts};
use crate::fonts::FontBook;
use crate::secure::{self, Done};
use crate::covers::Covers;
use crate::gfx::{Gfx, Overlay, Under};
use crate::lang::{tr, tr_args};
use crate::library::{self, Job, Library, News};
use crate::tools::Kind;
use crate::{settings, ui};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2};
use notation_core::Notebook;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Down,
    Move,
    Up,
    /// Out of reach, or taken away by the system.
    Gone,
}

/// What the pointer that is down is doing.
#[derive(Clone, Copy, PartialEq)]
enum Route {
    Interface,
    Page,
    /// It closed a menu.
    Nothing,
}

/// What the list shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Place {
    /// The folders last used and the notebooks in none.
    #[default]
    Main,
    Recents,
    Favorites,
    /// A folder, by its path.
    Folder(String),
    Secure,
    Deleted,
}

impl Place {
    /// Of the folder shown; "" for the others.
    pub fn folder(&self) -> &str {
        if let Place::Folder(f) = self { f } else { "" }
    }
}

/// Menu of a page, where it was asked for (points).
pub struct PageMenu {
    pub page: usize,
    pub at: Pos2,
    /// On what was selected there, not on the page.
    pub selection: bool,
}

/// What the window has to do after a frame.
pub struct Next {
    /// Seconds until another is needed, if it is.
    pub wait: Option<f64>,
    pub cursor: egui::CursorIcon,
}

/// What a locked notebook was to be unlocked for.
pub enum AfterUnlock {
    Open(PathBuf),
    Unprotect(PathBuf),
}

impl AfterUnlock {
    pub fn dir(&self) -> &Path {
        let (AfterUnlock::Open(dir) | AfterUnlock::Unprotect(dir)) = self;
        dir
    }
}

pub struct App {
    pub ctx: egui::Context,
    pub renderer: egui_wgpu::Renderer,
    /// Of the tables, under the ink, and what it draws in this frame.
    under_renderer: egui_wgpu::Renderer,
    pub under: Vec<egui::epaint::ClippedShape>,
    pub gfx: Gfx,
    pub config: Config,
    pub jobs: Sender<Job>,
    news: Receiver<News>,
    pub library: Library,
    /// The library was not read yet.
    pub loading: bool,
    pub covers: Covers,
    pub place: Place,
    /// What is asked over the list.
    pub dialog: Option<crate::dialogs::Dialog>,
    /// Notebooks (by folder) and folders (by `folder:path`) selected; None when not selecting.
    pub selection: Option<std::collections::BTreeSet<String>>,
    pub canvas: Option<Canvas>,
    pub menu: Option<PageMenu>,
    /// Where the mouse was last over the pages (pixels).
    pub pointer_at: Option<(f32, f32)>,
    /// Strokes and text boxes copied, as the core gives them.
    pub clipboard: Option<String>,
    /// Cells of a table copied, if they are what was copied last.
    pub cells: Option<crate::canvas::tables::Clip>,
    /// Letters copied while a cell was written.
    pub letters: Option<String>,
    /// The pages of the open notebook, small.
    pub thumbs: crate::thumbs::Thumbs,
    /// Those at the side are open over the others, in a narrow window.
    pub rail_over: bool,
    /// How far the tools were dragged from their edge.
    pub dock_drag: Option<egui::Vec2>,
    /// The icon of the app, beside its name.
    pub brand: Option<egui::TextureHandle>,
    /// All pages, small.
    pub pages_shown: bool,
    /// The paper of a page (by id) being chosen.
    pub paper_sheet: Option<String>,
    /// The title being written.
    pub renaming: Option<String>,
    /// Where the notebooks are, being written.
    pub typed_library: String,
    /// A folder chosen in the dialog of the system.
    pub chosen: (Sender<PathBuf>, Receiver<PathBuf>),
    pub error: Option<String>,
    pub fonts: FontBook,
    pub fonts_given: Option<Fonts>,
    /// The window of the settings, when it is open.
    pub settings: Option<settings::View>,
    /// Typed in the forms of secure notes.
    pub form: settings::PasswordForm,
    /// Asks for a new password (`Some(true)`: in place of the present one).
    pub password_sheet: Option<bool>,
    /// Asks for the password of notebooks still locked.
    pub unlock_sheet: bool,
    /// What it was asked for; None: to see them all.
    pub after_unlock: Option<AfterUnlock>,
    /// A folder chosen for the notebooks, waiting for an answer: copy them there?
    pub moving_to: Option<(PathBuf, Option<usize>)>,
    /// Notebooks copied so far, of how many.
    pub copying: Option<(usize, usize)>,
    /// Something runs apart: a password is tried or set.
    pub busy: bool,
    tasks: (Sender<Done>, Receiver<Done>),
    /// Searching all notebooks, when the field is open.
    /// How the desktop looks, and who tells when that changes.
    pub desktop: crate::theme::Desktop,
    follower: Option<(Sender<()>, Receiver<crate::theme::Desktop>)>,
    worn: Option<crate::theme::Palette>,
    /// The icon chosen is put among those of the other apps.
    pub gives_icon: bool,
    icon_given: Option<(crate::app_icon::AppIcon, Option<crate::theme::Palette>)>,
    icon_giver: Option<std::thread::JoinHandle<()>>,
    /// Those to choose from, as last shown.
    pub icon_pictures: crate::settings::IconPictures,
    /// A list of fonts is open: each is written in itself.
    pub lists_fonts: bool,
    pub finding: Option<Finding>,
    search_generation: u64,
    searching: bool,
    finder: (Sender<crate::library_search::Job>, Receiver<crate::library_search::News>),
    /// Files chosen in the dialogs of the system.
    pub files: (Sender<crate::files::Chosen>, Receiver<crate::files::Chosen>),
    /// What runs apart, to show: "Importing…".
    pub working: Option<&'static str>,
    /// The thread of imported documents.
    pub documents: (Sender<crate::pdf::Job>, Receiver<crate::pdf::Done>),
    /// In-app update check state and channel.
    pub updates: crate::updates::State,
    update_checks: (Sender<crate::updates::Outcome>, Receiver<crate::updates::Outcome>),
    wake: Arc<dyn Fn() + Send + Sync>,
    /// When the window was left, for secure notes to lock.
    left_at: Option<f64>,
    events: Vec<Event>,
    pub modifiers: Modifiers,
    routes: HashMap<u64, Route>,
    pen_is_near: bool,
    /// The last press on a page, for double clicks (pixels, seconds).
    clicked: Option<(f32, f32, f64)>,
    pixels: f32,
    pub time: f64,
    /// Of the bar in the last frame, points.
    pub bar_height: f32,
}

/// A search of all notebooks: what is typed, and what was found so far.
#[derive(Default)]
pub struct Finding {
    pub query: String,
    /// The query the results are for.
    asked: String,
    pub found: Vec<crate::library_search::Found>,
    /// Notebooks read, of how many; None once done.
    pub progress: Option<(usize, usize)>,
}

/// The second press of a double click.
fn opens_table(before: &Option<(f32, f32, f64)>, t: &Touch) -> bool {
    before.is_some_and(|(x, y, time)| t.time - time < 0.4 && (t.x - x).hypot(t.y - y) < 8.0)
}

/// Fingers and pens are told to the interface as touches, which scroll its lists.
fn id_of(source: Source) -> u64 {
    match source {
        Source::Mouse => 0,
        Source::Pen | Source::Eraser => 1,
        Source::Finger(id) => 2 + id as u64,
    }
}

impl App {
    /// `wake` is called, from another thread, when there is something new to show.
    pub fn new(gfx: Gfx, config: Config, wake: impl Fn() + Send + Sync + 'static) -> Result<App, String> {
        let ctx = egui::Context::default();
        let fonts = FontBook::new().ok_or("There are no fonts on this system.")?;
        ui::set_style(&ctx);
        let renderer = egui_wgpu::Renderer::new(&gfx.device, gfx.format, Default::default());
        let under_renderer = gfx.under_renderer();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(wake);
        let (jobs, news) = library::start(config.settings.device.clone(), { let wake = wake.clone(); move || wake() });
        let documents = crate::pdf::start({ let wake = wake.clone(); move || wake() });
        let finder = crate::library_search::start(config.settings.device.clone(), { let wake = wake.clone(); move || wake() });
        let mut app = App {
            desktop: Default::default(),
            follower: None,
            worn: None,
            gives_icon: false,
            icon_given: None,
            icon_giver: None,
            icon_pictures: Default::default(),
            lists_fonts: false,
            finding: None,
            finder,
            search_generation: 0,
            searching: false,
            files: std::sync::mpsc::channel(),
            working: None,
            documents,
            updates: Default::default(),
            update_checks: std::sync::mpsc::channel(),
            ctx,
            renderer,
            under_renderer,
            under: Vec::new(),
            gfx,
            config,
            jobs,
            news,
            library: Library::default(),
            loading: false,
            covers: Covers::default(),
            place: Place::Main,
            dialog: None,
            selection: None,
            canvas: None,
            menu: None,
            pointer_at: None,
            clipboard: None,
            cells: None,
            letters: None,
            thumbs: Default::default(),
            rail_over: false,
            dock_drag: None,
            brand: None,
            pages_shown: false,
            paper_sheet: None,
            renaming: None,
            typed_library: "~/Notation".into(),
            chosen: std::sync::mpsc::channel(),
            error: crate::library_search::remove_old_index().err().map(|e| format!("Could not clear the old document index: {e}")),
            fonts,
            fonts_given: None,
            settings: None,
            form: Default::default(),
            password_sheet: None,
            unlock_sheet: false,
            after_unlock: None,
            moving_to: None,
            copying: None,
            busy: false,
            tasks: std::sync::mpsc::channel(),
            wake,
            left_at: None,
            events: Vec::new(),
            modifiers: Modifiers::default(),
            routes: HashMap::new(),
            pen_is_near: false,
            clicked: None,
            pixels: 1.0,
            time: 0.0,
            bar_height: 0.0,
        };
        if let Some(root) = app.config.settings.library.clone() {
            app.watch(root);
        }
        Ok(app)
    }

    fn watch(&mut self, root: PathBuf) {
        self.loading = true;
        let _ = self.jobs.send(Job::Watch(root));
    }

    /// Uses the notebooks of this folder from now on, making it if it is not there.
    pub fn use_library(&mut self, root: &Path) {
        if let Err(e) = std::fs::create_dir_all(root) {
            self.error = Some(e.to_string());
            return;
        }
        if let Err(e) = self.config.select_library(root) {
            self.error = Some(e.to_string());
            return;
        }
        self.place = Place::Main;
        self.selection = None;
        self.library = Library::default();
        self.watch(root.to_owned());
    }

    /// A folder chosen in the settings: the notebooks can be copied there first.
    pub fn choose_library(&mut self, root: &Path) {
        let Some(now) = self.config.settings.library.clone() else { return self.use_library(root) };
        let same = |a: &Path, b: &Path| a.canonicalize().ok().zip(b.canonicalize().ok()).is_some_and(|(a, b)| a == b) || a == b;
        if same(&now, root) {
            return;
        }
        let count = library::packages(&now).ok().map(|items| items.len());
        if count == Some(0) && notation_core::library::folders(&now).is_ok_and(|folders| !folders.iter().any(|f| f.listed)) {
            self.use_library(root);
        } else {
            self.moving_to = Some((root.to_owned(), count));
        }
    }

    /// The answer about `moving_to`.
    pub fn move_library(&mut self, copies: bool) {
        let Some((to, count)) = self.moving_to.take() else { return };
        let (Some(from), true) = (self.config.settings.library.clone(), copies) else { return self.use_library(&to) };
        if let Err(e) = std::fs::create_dir_all(&to) {
            self.error = Some(tr_args("This folder can not be used: %@", &[&e.to_string()]));
            return;
        }
        if !self.close() { return; }
        self.copying = Some((0, count.unwrap_or_default()));
        let (device, tell, wake) = (self.config.settings.device.clone(), self.tasks.0.clone(), self.wake.clone());
        std::thread::spawn(move || {
            let outcome = library::copy_all(&from, &to, &device, |done, count| {
                let _ = tell.send(Done::Copying(done, count));
                wake();
            });
            let _ = tell.send(Done::Copied { to, outcome });
            wake();
        });
    }

    /// Runs apart from the window, and tells when it is done.
    pub fn run(&mut self, job: impl FnOnce() -> Done + Send + 'static) {
        self.busy = true;
        let (tell, wake) = (self.tasks.0.clone(), self.wake.clone());
        std::thread::spawn(move || {
            let _ = tell.send(job());
            wake();
        });
    }

    // MARK: - Secure notes

    pub fn secure_state(&self) -> secure::State {
        secure::state(&self.library, self.config.settings.secure.vault.as_ref())
    }

    pub fn unlock(&mut self) {
        if self.busy || self.form.password.is_empty() {
            return;
        }
        let job = secure::unlock(&self.library, self.config.settings.secure.vault.as_ref(), self.after_unlock.as_ref().map(AfterUnlock::dir), &self.form.password);
        self.run(job);
    }

    /// The first password, or (`change`) another in place of the present one.
    pub fn set_password(&mut self, change: bool) {
        if self.busy || !self.form.is_ready(change) {
            return;
        }
        let job: Box<dyn FnOnce() -> Done + Send> = if change {
            Box::new(secure::change(&self.form.old, &self.form.password, self.library.secure.iter().map(|e| e.dir.clone()).collect()))
        } else {
            Box::new(secure::make(&self.form.password))
        };
        self.run(job);
    }

    fn unlocked(&mut self) {
        if let Some(known) = secure::to_keep(&self.library, self.config.settings.secure.vault.as_ref()) {
            self.config.settings.secure.vault = Some(known);
        }
        let _ = self.jobs.send(Job::Secure);
    }

    /// Closes what is secure and forgets the keys.
    pub fn lock(&mut self) {
        if notation_core::vault::unlocked_vaults().is_empty() {
            return;
        }
        if self.canvas.as_ref().is_some_and(|c| c.is_secure()) {
            self.close_for_lock(true);
        }
        secure::lock();
        self.form = Default::default();
        (self.clipboard, self.cells, self.letters) = (None, None, None);
        (self.unlock_sheet, self.after_unlock, self.left_at) = (false, None, None);
        self.library.lock();
        let _ = self.jobs.send(Job::Secure);
    }

    /// Secure notes do not stay unlocked once none of them is on the screen.
    fn lock_if_not_shown(&mut self) {
        let in_settings = self.settings.as_ref().is_some_and(|s| s.shows_secure());
        let shown = self.canvas.as_ref().map_or(self.place == Place::Secure, |c| c.is_secure()) || in_settings || self.password_sheet.is_some() || matches!(self.dialog, Some(crate::dialogs::Dialog::Protect(_)));
        if !shown && !self.busy {
            self.lock();
        }
    }

    /// Forgets a password that no notebook has, for another to be chosen.
    pub fn forget_unused_vault(&mut self) {
        if !self.library.has_secure() {
            self.config.settings.secure.vault = None;
            secure::lock();
        }
    }

    /// Asks for the password of a notebook, then does something with it.
    pub fn unlock_for(&mut self, after: AfterUnlock) {
        self.form = Default::default();
        (self.unlock_sheet, self.after_unlock) = (true, Some(after));
    }

    /// Whether a notebook can not be opened before the password is given.
    fn is_locked(&self, dir: &Path) -> bool {
        let vault = self.library.closed().find(|e| e.dir == dir).and_then(|e| e.vault.as_ref());
        vault.is_some_and(|v| !notation_core::vault::unlocked_vaults().contains(v))
    }

    /// Takes the protection of a notebook away; asks for the password if it is locked.
    pub fn unprotect(&mut self, dir: &Path) {
        if self.is_locked(dir) { self.unlock_for(AfterUnlock::Unprotect(dir.to_owned())) } else { self.protect(vec![dir.to_owned()], false) }
    }

    pub fn can_protect(&self) -> bool {
        secure::can_protect(secure::kept(&self.library, self.config.settings.secure.vault.as_ref()))
    }

    pub fn create_secure(&mut self) {
        let (Some(root), Some(vault)) = (self.config.settings.library.clone(), secure::vault_in_use(&self.library)) else { return };
        match library::create(&root, &self.config.settings.device, "", "", Some(&vault)) {
            Ok(nb) => self.show(nb),
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    /// The window was left or came back: secure notes lock some time after.
    pub fn focused(&mut self, focused: bool) {
        self.left_at = if focused { None } else { Some(self.time) };
        if let Some((ask, _)) = self.follower.as_ref().filter(|_| focused) {
            let _ = ask.send(());
        }
        if focused && self.gives_icon {
            self.check_updates_if_needed();
        }
    }

    // MARK: - Updates

    pub fn check_updates_if_needed(&mut self) {
        let u = &self.config.settings.updates;
        if crate::updates::is_due(u.automatic, u.last_checked, crate::updates::now_unix()) {
            self.check_updates(false);
        }
    }

    pub fn check_updates(&mut self, manual: bool) {
        if self.updates.checking {
            return;
        }
        self.updates.checking = true;
        if manual {
            self.updates.error = None;
        }
        crate::updates::spawn_check(manual, self.update_checks.0.clone(), self.wake.clone());
    }

    pub fn dismiss_update_banner(&mut self) {
        if let Some(rel) = &self.updates.available {
            self.config.settings.updates.dismissed = rel.tag.clone();
        }
    }

    fn take_updates(&mut self) {
        while let Ok(outcome) = self.update_checks.1.try_recv() {
            self.updates.checking = false;
            match outcome.result {
                Ok(release) => {
                    self.config.settings.updates.last_checked = outcome.checked_at;
                    self.updates.available = release;
                    self.updates.error = None;
                }
                Err(_) => {
                    if outcome.manual {
                        self.updates.error = Some("Could not check for updates.".into());
                    }
                }
            }
        }
    }

    fn clear_search_index(&mut self) {
        if !self.searching { return; }
        self.searching = false;
        self.search_generation += 1;
        if let Some(f) = &mut self.finding {
            f.asked.clear();
            f.found.clear();
            f.progress = None;
        }
        let _ = self.finder.0.send(crate::library_search::Job {
            generation: self.search_generation, query: String::new(), notebooks: Vec::new(),
        });
    }

    /// Searches again when the query changed, and takes what was found.
    fn take_found(&mut self) {
        use crate::library_search::{Job, News};
        if self.finding.as_ref().is_none_or(|f| f.query.trim().is_empty()) {
            self.clear_search_index();
            while self.finder.1.try_recv().is_ok() {}
            return;
        }
        let Some(f) = &mut self.finding else { return };
        if f.query.trim() != f.asked {
            let notebooks: Vec<_> = self.library.listed()
                .map(|e| crate::library_search::Searched { dir: e.dir.clone(), title: e.info.title.clone(), modified: e.info.modified, secure: e.vault.is_some() })
                .collect();
            f.asked = f.query.trim().to_string();
            self.search_generation += 1;
            self.searching = true;
            f.found.clear();
            f.progress = Some((0, notebooks.len()));
            let _ = self.finder.0.send(Job { generation: self.search_generation, query: f.asked.clone(), notebooks });
        }
        while let Ok(news) = self.finder.1.try_recv() {
            match news {
                News::Found { generation, found } if generation == self.search_generation => f.found.push(found),
                News::Progress { generation, done, total } if generation == self.search_generation => f.progress = Some((done, total)),
                News::Done { generation } if generation == self.search_generation => f.progress = None,
                _ => {}
            }
        }
    }

    /// Opens the search of all notebooks, or goes to its field.
    pub fn find(&mut self) {
        // Secure ones do not stay unlocked behind it.
        if matches!(self.place, Place::Secure | Place::Deleted) {
            self.go(Place::Main);
        }
        self.selection = None;
        self.finding.get_or_insert_with(Default::default);
        self.ctx.memory_mut(|m| m.request_focus(egui::Id::unique("library search")));
    }

    /// From the search of the open notebook to that of all of them, for the same words.
    pub fn search_everywhere(&mut self) {
        let query = self.canvas.as_ref().and_then(|c| c.search.as_ref()).map(|s| s.query.clone());
        if !self.close() {
            return;
        }
        self.find();
        if let (Some(f), Some(query)) = (&mut self.finding, query.filter(|q| !q.is_empty())) {
            f.query = query;
        }
    }

    /// Opens a notebook at a page.
    pub fn open_at(&mut self, dir: &Path, page: usize) {
        self.open(dir);
        if let Some(c) = &mut self.canvas {
            c.go_to = Some(page);
        }
    }

    /// Opens a notebook found, at a result: its search shows it.
    pub fn open_found(&mut self, dir: &Path, page: Option<usize>) {
        let query = self.finding.as_ref().map(|f| f.asked.clone()).unwrap_or_default();
        self.open(dir);
        if let (Some(c), Some(page)) = (&mut self.canvas, page) {
            c.go_to = Some(page);
            let mut s = crate::search::Search::new();
            s.query = query;
            s.dirty = true;
            c.search = Some(s);
        }
    }

    /// Asks for documents to make notebooks of.
    pub fn ask_import(&self) {
        crate::files::open_pdf(self.files.0.clone(), self.wake.clone(), true, crate::files::Chosen::Import);
    }

    /// Asks for a document to put in the notebook open.
    pub fn ask_insert(&self) {
        let Some(session) = self.canvas.as_ref().map(|c| c.session.clone()) else { return };
        crate::files::open_pdf(self.files.0.clone(), self.wake.clone(), false, move |mut p| crate::files::Chosen::Insert(p.remove(0), session));
    }

    /// Asks where to write the notebook open as a document, or page `page` as a picture.
    pub fn ask_export(&self, page: Option<usize>) {
        let Some(c) = &self.canvas else { return };
        let title = if c.title.is_empty() { tr("Untitled") } else { c.title.clone() };
        let name = crate::files::file_name(&title);
        let session = c.session.clone();
        match page {
            None => crate::files::save(self.files.0.clone(), self.wake.clone(), name, "PDF", move |p| crate::files::Chosen::ExportPdf(p, session)),
            Some(i) => {
                let Some(id) = c.pages.get(i).map(|p| p.id.clone()) else { return };
                crate::files::save(self.files.0.clone(), self.wake.clone(), format!("{name} {}", i + 1), "PNG", move |p| crate::files::Chosen::ExportPng(p, session, id));
            }
        }
    }

    /// Does what a file was chosen for.
    pub fn chosen_file(&mut self, chosen: crate::files::Chosen) {
        use crate::files::Chosen;
        let time = self.time;
        if !chosen.applies_to(self.canvas.as_ref().map(|c| c.session.as_str())) { return; }
        match chosen {
            Chosen::Import(paths) => {
                let Some(root) = self.config.settings.library.clone() else { return };
                let device = self.config.settings.device.clone();
                let folder = match &self.place {
                    Place::Folder(f) => f.clone(),
                    _ => String::new(),
                };
                let vault = if self.place == Place::Secure { secure::vault_in_use(&self.library) } else { None };
                self.working = Some("Importing…");
                self.run(move || Done::Imported(paths.iter().map(|p| library::import_pdf(&root, &device, p, &folder, vault.as_deref())).collect()));
            }
            Chosen::Insert(path, _) => {
                if let Some(c) = &mut self.canvas {
                    if let Err(e) = c.insert_pdf(&path, time) {
                        self.error = Some(tr(&e));
                    }
                }
            }
            Chosen::ExportPdf(path, _) => {
                let Some(c) = &mut self.canvas else { return };
                let pages: Vec<usize> = (0..c.pages.len()).collect();
                let made = crate::export::document(c, &mut self.gfx, &self.ctx, &mut self.fonts, &pages);
                if let Err(e) = made.and_then(|bytes| notation_core::store::write_atomic(&path, |f| std::io::Write::write_all(f, &bytes)).map_err(|e| e.to_string())) {
                    self.error = Some(format!("{}: {e}", tr("Export failed")));
                }
            }
            Chosen::ExportPng(path, _, id) => {
                let Some(c) = &mut self.canvas else { return };
                let Some(i) = c.pages.iter().position(|p| p.id == id) else {
                    self.error = Some(tr("Export failed"));
                    return;
                };
                let made = crate::export::picture(c, &mut self.gfx, &self.ctx, &mut self.fonts, i);
                if let Err(e) = made.and_then(|bytes| notation_core::store::write_atomic(&path, |f| std::io::Write::write_all(f, &bytes)).map_err(|e| e.to_string())) {
                    self.error = Some(format!("{}: {e}", tr("Export failed")));
                }
            }
        }
    }

    fn take_documents(&mut self) {
        while let Ok(done) = self.documents.1.try_recv() {
            let Some(c) = &mut self.canvas else { continue };
            match done {
                crate::pdf::Done::Picture(p) => c.picture_done(p, &self.gfx),
                crate::pdf::Done::Text { key, text } => c.text_done(key, text),
            }
        }
    }

    fn take_tasks(&mut self) {
        while let Ok(done) = self.tasks.1.try_recv() {
            match done {
                Done::Unlocked(opened) => {
                    self.busy = false;
                    self.form.password.clear();
                    if opened {
                        self.form.problem = None;
                        self.unlock_sheet = false;
                        self.unlocked();
                        match self.after_unlock.take() {
                            Some(AfterUnlock::Open(dir)) => self.open(&dir),
                            Some(AfterUnlock::Unprotect(dir)) => self.protect(vec![dir], false),
                            None => {}
                        }
                    } else {
                        self.form.problem = Some(tr("This is not the password."));
                    }
                }
                Done::VaultMade(made) => {
                    self.busy = false;
                    match made.map(|id| secure::known(&id)) {
                        Ok(known) => {
                            self.config.settings.secure.vault = known;
                            self.form = Default::default();
                            self.password_sheet = None;
                            let _ = self.jobs.send(Job::Secure);
                        }
                        Err(why) => self.form.problem = Some(why),
                    }
                }
                Done::PasswordChanged(changed) => {
                    self.busy = false;
                    match changed {
                        Ok(()) => {
                            self.form = Default::default();
                            self.password_sheet = None;
                            self.unlocked();
                        }
                        Err(why) => self.form.problem = Some(why),
                    }
                }
                Done::Copying(done, count) => self.copying = Some((done, count)),
                Done::Imported(made) => {
                    (self.busy, self.working) = (false, None);
                    let _ = self.jobs.send(Job::Look);
                    let errors: Vec<String> = made.iter().filter_map(|m| m.as_ref().err()).map(|e| tr(e)).collect();
                    if let Some(e) = errors.first() {
                        self.error = Some(e.clone());
                    }
                    // One notebook made: it opens.
                    if let [Ok(dir)] = made.as_slice() {
                        self.open(dir);
                    }
                }
                Done::Converted(done) => {
                    self.clear_search_index();
                    self.busy = false;
                    if let Err(why) = done {
                        self.error = Some(why);
                    }
                    let _ = self.jobs.send(Job::Secure);
                    let _ = self.jobs.send(Job::Look);
                }
                Done::Copied { to, outcome } => {
                    self.copying = None;
                    if let Some(reason) = outcome.reason.map(|r| tr(&r)) {
                        self.error = Some(match outcome.failed {
                            0 => reason,
                            1 => tr_args("A notebook stayed where it was, nothing is lost: %@", &[&reason]),
                            n => tr_args("%lld notebooks stayed where they were, nothing is lost: %@", &[&n.to_string(), &reason]),
                        });
                    } else {
                        self.use_library(&to);
                    }
                }
            }
        }
    }

    fn save_settings(&mut self) {
        if let Err(e) = self.config.save() {
            self.error = Some(e.to_string());
        }
    }

    pub fn open(&mut self, dir: &Path) {
        if self.is_locked(dir) {
            return self.unlock_for(AfterUnlock::Open(dir.to_owned()));
        }
        match Notebook::open(dir, &self.config.settings.device) {
            Ok(nb) => self.show(nb),
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    fn show(&mut self, mut notebook: Notebook) {
        if !self.close() { return; }
        if let Err(e) = notebook.secure_recovery(&self.config.recovery_dir(), false) {
            self.error = Some(e.to_string());
            return;
        }
        self.note_opened(&notebook.dir().to_owned());
        let mut canvas = Canvas::new(notebook);
        canvas.documents = Some(self.documents.0.clone());
        self.canvas = Some(canvas);
    }

    /// Asks for the title, paper and cover of a new notebook; a secure one is made at once.
    pub fn new_notebook(&mut self) {
        match self.place {
            Place::Secure => self.create_secure(),
            Place::Deleted => {}
            _ => {
                let cover = self.next_cover();
                self.dialog = Some(crate::dialogs::Dialog::NewNotebook { id: crate::config::uuid(), title: String::new(), template: notation_core::PageTemplate::Lined, cover, tab: "" });
            }
        }
    }

    /// Back to the list.
    pub fn close(&mut self) -> bool {
        self.close_for_lock(false)
    }

    fn close_for_lock(&mut self, locking: bool) -> bool {
        if let Some(c) = &mut self.canvas {
            if !c.prepare_close(self.time) {
                if !locking || !c.is_secure() { return false; }
                if let Err(e) = c.notebook.secure_recovery(&self.config.recovery_dir(), true) {
                    c.error = Some(e.to_string());
                }
            }
        }
        if self.canvas.is_some() {
            self.note_page();
            self.dialog = None;
            self.thumbs.clear(&mut self.renderer);
        }
        self.menu = None;
        self.renaming = None;
        self.rail_over = false;
        self.dock_drag = None;
        self.routes.clear();
        self.pages_shown = false;
        self.paper_sheet = None;
        if let Some(mut c) = self.canvas.take() {
            self.error = c.error.take().or(self.error.take());
            let _ = self.jobs.send(Job::Look);
            let _ = self.documents.0.send(crate::pdf::Job::Close);
            // Secure notes lock when one is closed, but not among the others in their list:
            // the password would be asked for each.
            if !locking && c.is_secure() && self.place != Place::Secure {
                drop(c);
                self.lock();
            }
        }
        true
    }

    /// Writes everything before leaving.
    pub fn quit(&mut self) -> bool {
        if !self.close() { return false; }
        self.save_settings();
        if let Some(giver) = self.icon_giver.take() {
            let _ = giver.join();
        }
        true
    }

    // MARK: - Pointers

    fn point(&self, t: &Touch) -> Pos2 {
        pos2(t.x / self.pixels, t.y / self.pixels)
    }

    fn is_over_interface(&self, at: Pos2) -> bool {
        self.canvas.is_none() || self.ctx.layer_id_at(at).is_some_and(|l| l.order != egui::Order::Background)
    }

    pub fn pointer(&mut self, phase: Phase, t: Touch) {
        let (id, at) = (id_of(t.source), self.point(&t));
        if t.source == Source::Mouse {
            self.pointer_at = Some((t.x, t.y));
        }
        if matches!(t.source, Source::Pen | Source::Eraser) {
            let near = phase != Phase::Gone;
            if near && !self.pen_is_near {
                self.lift_fingers(t.time);
            }
            self.pen_is_near = near;
        } else if matches!(t.source, Source::Finger(_)) && phase == Phase::Down && self.pen_is_near {
            // The hand that holds the pen.
            self.routes.insert(id, Route::Nothing);
            return;
        }
        let route = match phase {
            Phase::Down => {
                let route = if self.is_over_interface(at) {
                    Route::Interface
                } else if self.menu.take().is_some() || self.canvas.as_mut().is_some_and(|c| c.sheet.menu.take().is_some()) || self.has_popup() {
                    // Told to the interface too, which closes its own.
                    self.tell(Phase::Down, &t, at);
                    self.tell(Phase::Up, &t, at);
                    Route::Nothing
                } else {
                    // Nothing keeps being written in.
                    self.ctx.memory_mut(|m| m.stop_text_input());
                    Route::Page
                };
                self.routes.insert(id, route);
                Some(route)
            }
            Phase::Move => self.routes.get(&id).copied(),
            Phase::Up | Phase::Gone => self.routes.remove(&id),
        };
        match route {
            Some(Route::Interface) => self.tell(phase, &t, at),
            Some(Route::Nothing) => {}
            Some(Route::Page) => {
                let tools = &self.config.settings.tools;
                let mut erased = false;
                if let Some(c) = &mut self.canvas {
                    c.sheet.shift = self.modifiers.shift;
                    match phase {
                        Phase::Down if tools.kind == Kind::Lasso && t.source == Source::Mouse && opens_table(&self.clicked, &t) && c.open_table_at(t.x, t.y) => {}
                        Phase::Down => c.press(t, tools),
                        Phase::Move => c.moved(t),
                        Phase::Up => erased = c.release(t),
                        Phase::Gone => c.leave(t.source, t.time),
                    }
                }
                if phase == Phase::Down {
                    self.clicked = Some((t.x, t.y, t.time));
                }
                self.take_table_tool();
                // The other end of the pen is an eraser of its own, and leaves the tool as it was.
                if erased && t.source != Source::Eraser && self.config.settings.drawing.auto_deselect_eraser {
                    self.config.settings.tools.back_to_ink();
                }
            }
            // Near, without touching.
            None => {
                let over = self.is_over_interface(at);
                self.tell(phase, &t, at);
                if let Some(c) = &mut self.canvas {
                    if over || phase == Phase::Gone { c.leave(t.source, t.time) } else { c.moved(t) }
                }
            }
        }
    }

    /// A table was opened with another tool: now it is that for tables.
    pub fn take_table_tool(&mut self) {
        if self.canvas.as_mut().is_some_and(|c| std::mem::take(&mut c.sheet.wants_tool)) {
            self.config.settings.tools.choose(Kind::Table);
        }
    }

    /// How the mouse looks over the tables, with their tool.
    pub fn table_cursor(&self) -> Option<egui::CursorIcon> {
        let c = self.canvas.as_ref().filter(|_| self.config.settings.tools.kind == Kind::Table && self.is_over_page())?;
        self.pointer_at.map(|(x, y)| c.table_cursor(x, y))
    }

    /// The mouse is over a page, where it writes.
    pub fn is_over_page(&self) -> bool {
        self.ctx.input(|i| i.pointer.latest_pos()).is_some_and(|p| !self.is_over_interface(p))
    }

    /// Looks as the rest of the desktop from now on, when the settings say so.
    pub fn follow_desktop(&mut self) {
        let wake = self.wake.clone();
        self.follower = Some(crate::theme::follow(move || wake()));
    }

    /// The colors and the icon that are wanted now.
    pub fn take_look(&mut self) {
        if let Some((_, told)) = &self.follower {
            self.desktop = told.try_iter().last().unwrap_or(self.desktop);
        }
        let look = &self.config.settings.look;
        let palette = self.desktop.palette(look.appearance);
        if self.worn != Some(palette) {
            crate::theme::wear(&self.ctx, palette);
            self.worn = Some(palette);
        }
        self.config.settings.tools.sepia = palette.sepia;
        // The one it was installed with stays until another is chosen.
        let icon = look.icon;
        let wanted = (icon, if icon.look == crate::app_icon::Look::Theme { Some(palette) } else { None });
        if self.gives_icon && self.icon_given.as_ref() != Some(&wanted) {
            if self.icon_given.is_some() || icon != Default::default() || crate::app_icon::was_put() {
                // Drawing it takes a moment: not while the window waits. One after the other.
                let before = self.icon_giver.take();
                self.icon_giver = Some(std::thread::spawn(move || {
                    if let Some(before) = before {
                        let _ = before.join();
                    }
                    if let Err(e) = crate::app_icon::put(icon, &palette) {
                        eprintln!("The icon could not be changed: {e}");
                    }
                }));
            }
            self.icon_given = Some(wanted);
        }
    }

    fn has_popup(&self) -> bool {
        egui::Popup::is_any_open(&self.ctx)
    }

    /// The pen came near: the fingers already on the page are its hand.
    fn lift_fingers(&mut self, time: f64) {
        let mut lifted = Vec::new();
        for (id, route) in &mut self.routes {
            if *id >= 2 && *route == Route::Page {
                *route = Route::Nothing;
                lifted.push(Source::Finger((*id - 2) as usize));
            }
        }
        if let Some(c) = &mut self.canvas {
            // Also one that was writing.
            lifted.into_iter().for_each(|f| c.leave(f, time));
            c.drop_fingers();
            c.leave(Source::Mouse, time);
        }
    }

    fn tell(&mut self, phase: Phase, t: &Touch, pos: Pos2) {
        let button = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: self.modifiers };
        let is_mouse = t.source == Source::Mouse;
        let is_down = self.routes.contains_key(&id_of(t.source)) || phase == Phase::Up;
        if !is_mouse && is_down {
            let phase = match phase {
                Phase::Down => egui::TouchPhase::Start,
                Phase::Move => egui::TouchPhase::Move,
                Phase::Up => egui::TouchPhase::End,
                Phase::Gone => egui::TouchPhase::Cancel,
            };
            self.events.push(Event::Touch { device_id: egui::TouchDeviceId(0), id: egui::TouchId(id_of(t.source)), phase, pos, force: None });
        }
        match phase {
            Phase::Down => self.events.extend([Event::PointerMoved(pos), button(true)]),
            Phase::Move => self.events.push(Event::PointerMoved(pos)),
            Phase::Up => {
                self.events.push(button(false));
                if matches!(t.source, Source::Finger(_)) {
                    self.events.push(Event::PointerGone);
                }
            }
            Phase::Gone => self.events.push(Event::PointerGone),
        }
    }

    /// The right button of the mouse.
    pub fn secondary(&mut self, x: f32, y: f32) {
        let at = pos2(x / self.pixels, y / self.pixels);
        self.menu = None;
        if self.is_over_interface(at) {
            // Menus of the list, of folders and notebooks.
            let button = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: self.modifiers };
            self.events.extend([Event::PointerMoved(at), button(true), button(false)]);
            return;
        }
        let time = self.time;
        let tools = &mut self.config.settings.tools;
        let Some(c) = self.canvas.as_mut().filter(|c| !c.is_busy()) else { return };
        c.sheet.menu = None;
        let Some(page) = c.page_at(x, y).or(c.sheet.open.is_some().then(|| c.shown_page())) else { return };
        c.finish_text(time);
        c.sheet.time = time;
        // A table has menus of its own; with the lasso it is one of the things there.
        if tools.kind != Kind::Lasso && c.text_at(page, c.on_page(page, x, y)).is_none() && c.table_menu_at(x, y) {
            if tools.kind != Kind::Table {
                tools.choose(Kind::Table);
            }
            return;
        }
        c.close_table();
        // What is there: a text box, or with the lasso a stroke too.
        let p = c.on_page(page, x, y);
        let selects = tools.kind == Kind::Lasso || c.text_at(page, p).is_some();
        let selection = selects && c.take_at(x, y);
        if selection && tools.kind != Kind::Lasso {
            tools.choose(Kind::Lasso);
        } else if !selection && tools.kind == Kind::Lasso {
            c.clear_selection();
        }
        self.menu = Some(PageMenu { page, at, selection });
    }

    /// A wheel or a touchpad, pixels. With Ctrl it zooms.
    pub fn scroll(&mut self, dx: f32, dy: f32, x: f32, y: f32) {
        let at = pos2(x / self.pixels, y / self.pixels);
        if self.is_over_interface(at) {
            self.events.push(Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(dx, dy) / self.pixels,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: self.modifiers,
            });
        } else if self.modifiers.ctrl {
            self.zoom((dy / self.pixels * 0.004).exp(), Some((x, y)));
        } else if let Some(c) = &mut self.canvas {
            self.menu = None;
            c.pan(dx, dy);
        }
    }

    pub fn zoom(&mut self, factor: f32, at: Option<(f32, f32)>) {
        if let Some(c) = &mut self.canvas {
            self.menu = None;
            c.zoom_by(factor, at.unwrap_or(c.middle()));
        }
    }

    // MARK: - Keys

    pub fn key(&mut self, key: Key, pressed: bool, repeat: bool) {
        if pressed && (!self.ctx.egui_wants_keyboard_input() || crate::search_ui::shortcut(&self.ctx, self.modifiers, key)) && self.shortcut(key) {
            return;
        }
        self.events.push(Event::Key { key, physical_key: None, pressed, repeat, modifiers: self.modifiers });
    }

    pub fn text(&mut self, text: String) {
        // To the cell in use, unless something else is written over the pages.
        if self.table_has_keys() && !self.ctx.egui_wants_keyboard_input() {
            if let Some(c) = &mut self.canvas {
                c.type_text(&text);
            }
            return;
        }
        self.events.push(Event::Text(text));
    }

    /// A table is in use, with nothing asked over it.
    fn table_has_keys(&self) -> bool {
        let asks = self.dialog.is_some() || self.settings.is_some() || self.paper_sheet.is_some() || self.pages_shown || self.password_sheet.is_some() || self.unlock_sheet;
        !asks && self.canvas.as_ref().is_some_and(|c| c.sheet.open.is_some() && c.sheet.ask.is_none() && c.sheet.rename.is_none())
    }

    /// Cells, or the letters selected in one: what was copied last is what is pasted.
    pub fn copy_cells(&mut self, cut: bool) {
        let Some(c) = &mut self.canvas else { return };
        if c.sheet.open.as_ref().is_some_and(|o| o.whole) {
            let id = c.sheet.open.as_ref().map(|o| o.table.clone()).unwrap_or_default();
            if let Some(json) = c.copy_table(&id, cut) {
                self.copied(Some(json));
            }
            return;
        }
        if c.sheet.open.as_ref().is_some_and(|o| !o.fresh) {
            if let Some(text) = c.copy_letters(cut) {
                self.letters = Some(text);
            }
            return;
        }
        if let Some(clip) = c.copy_cells(cut) {
            (self.cells, self.letters) = (Some(clip), None);
        }
    }

    /// Strokes, texts and tables were copied, if any.
    pub fn copied(&mut self, json: Option<String>) {
        if json.is_some() {
            (self.clipboard, self.cells, self.letters) = (json, None, None);
        }
    }

    /// In the cells in use.
    pub fn paste_in_cells(&mut self, values: bool) {
        let Some(c) = &mut self.canvas else { return };
        if let Some(text) = &self.letters {
            return c.paste_text(text);
        }
        let Some(clip) = &mut self.cells else { return };
        if c.sheet.open.as_ref().is_some_and(|o| !o.fresh) {
            return c.paste_text(&clip.text.clone());
        }
        if c.paste_cells(clip, values) {
            clip.cut = false;
        }
    }

    /// On a page, where the pointer is; cells become a table there.
    pub fn paste(&mut self, at: Option<(f32, f32)>) {
        let time = self.time;
        let Some(c) = &mut self.canvas else { return };
        if let Some(clip) = &mut self.cells {
            if c.paste_as_table(clip, at) {
                clip.cut = false;
            }
            return self.take_table_tool();
        }
        let Some(json) = &self.clipboard else { return };
        c.paste(json, at, time);
        // A table alone is ready to be used.
        if let Some(id) = c.selected_table().map(|t| t.id.clone()).filter(|_| self.config.settings.tools.kind == Kind::Table) {
            c.clear_selection();
            c.open_cell(&id, Default::default());
            c.select_whole_table();
        } else if c.has_selection() {
            self.config.settings.tools.choose(Kind::Lasso);
        }
    }

    pub fn can_paste(&self) -> bool {
        self.clipboard.is_some() || self.cells.is_some()
    }

    /// Keys of the table in use; false: they are for the notebook.
    fn table_shortcut(&mut self, key: Key) -> bool {
        let (ctrl, shift) = (self.modifiers.ctrl, self.modifiers.shift);
        let Some(c) = &mut self.canvas else { return false };
        c.sheet.time = self.time;
        if c.is_busy() {
            // Escape leaves everything as it was; the other keys wait.
            if key == Key::Escape {
                c.cancel_table_gesture();
            }
            return true;
        }
        let whole = c.sheet.open.as_ref().is_some_and(|o| o.whole);
        match (ctrl, key) {
            (true, Key::C) => self.copy_cells(false),
            (true, Key::X) => self.copy_cells(true),
            // A table on the page does not go in a cell.
            (true, Key::V) if whole || self.cells.is_none() && self.letters.is_none() => {
                c.close_table();
                self.paste(self.pointer_at);
            }
            (true, Key::V) => self.paste_in_cells(shift),
            _ => return c.table_key(key, ctrl, shift),
        }
        true
    }

    fn shortcut(&mut self, key: Key) -> bool {
        let (ctrl, shift, time) = (self.modifiers.ctrl, self.modifiers.shift, self.time);
        if ctrl && key == Key::Comma && self.config.settings.library.is_some() {
            if !self.close() { return true; }
            self.settings = Some(settings::View::default());
            return true;
        }
        if key == Key::Escape && (self.settings.is_some() || self.password_sheet.is_some() || self.unlock_sheet || self.moving_to.is_some()) {
            return false;
        }
        if self.canvas.is_none() {
            if self.dialog.is_some() || self.settings.is_some() {
                return false;
            }
            if key == Key::Escape && self.selection.take().is_some() {
                return true;
            }
            if key == Key::Escape && self.finding.take().is_some() {
                return true;
            }
            if key == Key::Escape && self.place != Place::Main && !self.has_popup() {
                self.go(Place::Main);
                return true;
            }
            if ctrl && key == Key::F && self.config.settings.library.is_some() {
                self.find();
                return true;
            }
            if ctrl && key == Key::N && self.config.settings.library.is_some() {
                self.new_notebook();
                return true;
            }
            return false;
        }
        if key == Key::Escape && self.menu.take().is_some() {
            return true;
        }
        if key == Key::Escape && self.canvas.as_mut().is_some_and(|c| c.sheet.menu.take().is_some()) {
            return true;
        }
        if self.canvas.as_ref().is_some_and(|c| c.sheet.ask.is_some() || c.sheet.rename.is_some()) {
            return false;
        }
        if key == Key::Escape && self.dock_drag.take().is_some() {
            return true;
        }
        if key == Key::Escape && matches!(self.dialog, Some(crate::dialogs::Dialog::Cover { .. })) && !self.has_popup() {
            self.dialog = None;
            return true;
        }
        if self.paper_sheet.is_some() || self.dialog.is_some() {
            return false;
        }
        if self.pages_shown {
            self.pages_shown = key != Key::Escape;
            return key == Key::Escape;
        }
        if self.table_has_keys() && !(key == Key::Escape && self.has_popup()) && self.table_shortcut(key) {
            return true;
        }
        if ctrl && shift && key == Key::F {
            self.search_everywhere();
            return true;
        }
        if ctrl && key == Key::F {
            crate::search_ui::open(self);
            return true;
        }
        if key == Key::F9 {
            crate::desk::toggle_rail(self);
            return true;
        }
        let edge = match key {
            Key::ArrowLeft => Some(Edge::Left),
            Key::ArrowRight => Some(Edge::Right),
            Key::ArrowUp => Some(Edge::Top),
            Key::ArrowDown => Some(Edge::Bottom),
            _ => None,
        };
        if let Some(edge) = edge.filter(|_| ctrl && shift) {
            crate::desk::move_tools(self, edge);
            return true;
        }
        let Some(c) = &mut self.canvas else { return false };
        if let Some(s) = &mut c.search {
            match (ctrl, key) {
                (true, Key::G) => {
                    s.step(!shift);
                    return true;
                }
                (false, Key::Escape) => {
                    c.search = None;
                    return true;
                }
                _ => {}
            }
        }
        if c.has_selection() {
            match (ctrl, key) {
                (true, Key::C) => {
                    let json = c.copy();
                    self.copied(json);
                }
                (true, Key::X) => {
                    let json = c.copy();
                    c.delete_selection(time, true);
                    self.copied(json);
                }
                (true, Key::D) => c.duplicate(time),
                (false, Key::Delete | Key::Backspace) => c.delete_selection(time, false),
                (false, Key::Escape) => c.clear_selection(),
                _ => return self.tool_key(ctrl, shift, key),
            }
            return true;
        }
        self.tool_key(ctrl, shift, key)
    }

    fn tool_key(&mut self, ctrl: bool, shift: bool, key: Key) -> bool {
        let time = self.time;
        let Some(c) = &mut self.canvas else { return false };
        let tools = &mut self.config.settings.tools;
        let kind = match (ctrl, key) {
            (false, Key::P) => Some(Kind::Pen),
            (false, Key::B) => Some(Kind::Pencil),
            (false, Key::H) => Some(Kind::Highlighter),
            (false, Key::E) => Some(Kind::Eraser),
            (false, Key::L) => Some(Kind::Lasso),
            (false, Key::T) => Some(Kind::Text),
            (false, Key::G) => Some(Kind::Table),
            _ => None,
        };
        if let Some(kind) = kind {
            tools.choose(kind);
            c.tool_changed(kind, time);
            return true;
        }
        match (ctrl, key) {
            (true, Key::V) => {
                if !self.can_paste() {
                    return false;
                }
                self.paste(self.pointer_at);
            }
            (true, Key::A) => {
                tools.choose(Kind::Lasso);
                c.tool_changed(Kind::Lasso, time);
                c.select_all();
            }
            (true, Key::Z) => c.undo(!shift, time),
            (true, Key::Y) => c.undo(false, time),
            (true, Key::Plus | Key::Equals) => c.zoom_by(1.25, c.middle()),
            (true, Key::Minus) => c.zoom_by(0.8, c.middle()),
            (true, Key::Num0) => c.show_whole_width(),
            (true, Key::W) => { self.close(); }
            (false, Key::Escape) => {
                // First what is open over the pages.
                if self.has_popup() {
                    return false;
                }
                if !std::mem::take(&mut self.rail_over) {
                    self.close();
                }
            }
            (false, Key::ArrowDown) => c.pan(0.0, -60.0 * self.pixels),
            (false, Key::ArrowUp) => c.pan(0.0, 60.0 * self.pixels),
            (false, Key::ArrowLeft) => c.pan(60.0 * self.pixels, 0.0),
            (false, Key::ArrowRight) => c.pan(-60.0 * self.pixels, 0.0),
            (false, Key::PageDown) => c.show_page(c.shown_page() + 1),
            (false, Key::PageUp) => c.show_page(c.shown_page().saturating_sub(1)),
            (false, Key::Home) => c.show_page(0),
            (false, Key::End) => c.show_page(c.pages.len().saturating_sub(1)),
            _ => return false,
        }
        true
    }

    // MARK: - Frames

    fn take_news(&mut self) {
        while let Ok(news) = self.news.try_recv() {
            match news {
                News::Library(mut library) => {
                    self.clear_search_index();
                    // Read before it was locked.
                    if notation_core::vault::unlocked_vaults().is_empty() {
                        library.lock();
                    }
                    let unlisted = std::mem::take(&mut library.unlisted);
                    self.covers.keep(&library, self.canvas.as_ref().map(|c| c.id.as_str()), ui::title, &mut self.renderer);
                    self.library = library;
                    self.loading = false;
                    self.remove_expired();
                    // An open one does it by itself.
                    for dir in unlisted.iter().filter(|d| self.canvas.as_ref().is_none_or(|c| c.notebook.dir() != d.as_path())) {
                        let _ = crate::library::edit(dir, &self.config.settings.device, |nb| {
                            nb.update_listing();
                        });
                    }
                    // Those that left, deleted or changed elsewhere.
                    let lib = &self.library;
                    if let Some(sel) = &mut self.selection {
                        sel.retain(|i| match i.strip_prefix("folder:") {
                            Some(p) => lib.folders.iter().any(|f| f.path == p),
                            None => lib.listed().any(|e| e.dir.to_string_lossy() == i.as_str()),
                        });
                    }
                }
                News::Changed(dir) => {
                    if let Some(c) = self.canvas.as_mut().filter(|c| c.notebook.dir() == dir) {
                        c.reload();
                    }
                }
                News::Cover { key, image } => self.covers.drawn(&self.ctx, &key, image),
                News::FirstPage { key, page } => self.covers.page_drawn(&mut self.gfx, &mut self.renderer, &key, page),
            }
        }
        while let Ok(root) = self.chosen.1.try_recv() {
            self.choose_library(&root);
        }
        self.take_tasks();
    }

    /// Fonts as chosen in the settings, given to egui again when they change.
    fn give_fonts(&mut self) {
        // Families of the text boxes shown: of the notebook open, or of the first pages in the list.
        let texts: Vec<&notation_core::TextBox> = match &self.canvas {
            Some(c) => c.pages.iter().flat_map(|p| &p.texts).collect(),
            None => {
                let lists = self.library.notebooks.iter().chain(&self.library.secure).chain(&self.library.deleted);
                // One that has a cover can be about to be given another.
                let shown = lists.filter(|e| self.dialog.is_some() || !crate::covers::is_drawn(&e.info.cover));
                shown.filter_map(|e| e.info.pages.first()).flat_map(|p| &p.texts).collect()
            }
        };
        let mut new = false;
        for t in texts {
            new |= self.fonts.use_family(&t.content.font);
            for r in &t.content.runs {
                new |= r.font.as_deref().is_some_and(|f| self.fonts.use_family(f));
            }
        }
        if new {
            self.fonts_given = None;
        }
        let wanted = &self.config.settings.fonts;
        let samples = self.settings.as_ref().is_some_and(|s| s.lists_fonts()) || std::mem::take(&mut self.lists_fonts);
        if samples && !self.fonts.has_samples() {
            self.fonts.add_samples();
            self.fonts_given = None;
        }
        if self.fonts_given.as_ref() != Some(wanted) {
            self.ctx.set_fonts(self.fonts.definitions(wanted));
            self.fonts_given = Some(wanted.clone());
            self.covers.fonts_changed();
        }
    }

    /// Still reading or drawing what the window shows.
    pub fn is_waiting(&self) -> bool {
        self.loading || self.covers.is_waiting() || self.busy || self.copying.is_some() || self.finding.as_ref().is_some_and(|f| f.progress.is_some()) || self.canvas.as_ref().is_some_and(|c| c.is_loading())
    }

    /// `pixels`: per point.
    pub fn frame(&mut self, target: &wgpu::TextureView, size: (u32, u32), pixels: f32, time: f64) -> Next {
        (self.pixels, self.time) = (pixels, time);
        self.take_news();
        self.take_documents();
        self.take_found();
        self.take_updates();
        while let Ok(chosen) = self.files.1.try_recv() {
            self.chosen_file(chosen);
        }
        self.take_look();
        self.give_fonts();
        let mut wait = None;
        if secure::State::Unlocked == self.secure_state() {
            match self.left_at.map(|at| at + self.config.settings.secure.auto_lock as f64 - time) {
                Some(left) if left <= 0.0 => self.lock(),
                Some(left) => wait = Some(left),
                None => self.lock_if_not_shown(),
            }
        }
        let screen = egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(size.0 as f32, size.1 as f32) / pixels);
        let mut input = egui::RawInput {
            screen_rect: Some(screen),
            max_texture_side: Some(self.gfx.device.limits().max_texture_dimension_2d as usize),
            time: Some(time),
            events: std::mem::take(&mut self.events),
            focused: true,
            ..Default::default()
        };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(pixels);
        if let Some(c) = &mut self.canvas {
            c.set_around(crate::desk::around(screen, &self.config.settings.desk).map(|side| side * pixels));
            c.set_covered(self.bar_height * pixels);
            c.drawing = self.config.settings.drawing.clone();
            c.resize((size.0 as f32, size.1 as f32), pixels);
            if let Some(w) = c.tick(time) {
                wait = Some(wait.map_or(w, |v: f64| v.min(w)));
            }
        }
        let ctx = self.ctx.clone();
        let mut output = ctx.run_ui(input, |ui| ui::show(self, ui));
        self.take_table_tool();
        if let Some(c) = &mut self.canvas {
            // From now on texts can be measured.
            c.sheet.fonts.get_or_insert_with(|| ctx.clone());
        }
        self.save_settings();

        let back = crate::theme::now().back;
        let clear = [back.r(), back.g(), back.b()].map(|c| c as f64 / 255.0);
        let (draws, after) = self.canvas.as_mut().map(|c| c.draws(&self.gfx, &self.config.settings.tools)).unwrap_or_default();
        let under_jobs = ctx.tessellate(std::mem::take(&mut self.under), output.pixels_per_point);
        let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
        let overlay = Overlay { under: Under { renderer: &mut self.under_renderer, jobs: &under_jobs, after }, renderer: &mut self.renderer, jobs: &jobs, textures: &output.textures_delta, pixels_per_point: output.pixels_per_point };
        self.gfx.render(target, size, clear, &draws, Some(overlay));
        output.textures_delta.clear();
        let again = output.viewport_output.values().map(|v| v.repaint_delay.as_secs_f64()).fold(f64::INFINITY, f64::min);
        if again < 1e6 {
            wait = Some(wait.map_or(again, |w| w.min(again)));
        }
        let cursor = output.platform_output.cursor_icon;
        let cursor = if cursor == egui::CursorIcon::Default { self.table_cursor().unwrap_or(cursor) } else { cursor };
        Next { wait, cursor }
    }
}
