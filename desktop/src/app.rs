//! The app without its window: what is open, what pointers and keys do, and each frame.

use crate::canvas::{Canvas, Source, Touch};
use crate::config::Config;
use crate::covers::Covers;
use crate::gfx::{Gfx, Overlay};
use crate::library::{self, Entry, Job, Library, News};
use crate::tools::Kind;
use crate::{fonts, ui};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2};
use notation_core::Notebook;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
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

/// Menu of a page, where it was asked for (points).
pub struct PageMenu {
    pub page: usize,
    pub at: Pos2,
}

/// What the window has to do after a frame.
pub struct Next {
    /// Seconds until another is needed, if it is.
    pub wait: Option<f64>,
    pub cursor: egui::CursorIcon,
}

pub struct App {
    pub ctx: egui::Context,
    renderer: egui_wgpu::Renderer,
    pub gfx: Gfx,
    pub config: Config,
    pub jobs: Sender<Job>,
    news: Receiver<News>,
    pub library: Library,
    /// The library was not read yet.
    pub loading: bool,
    pub covers: Covers,
    /// The one shown in the list; "" for all.
    pub folder: String,
    pub canvas: Option<Canvas>,
    pub menu: Option<PageMenu>,
    /// The title being written.
    pub renaming: Option<String>,
    /// Where the notebooks are, being written.
    pub typed_library: String,
    /// A folder chosen in the dialog of the system.
    pub chosen: (Sender<PathBuf>, Receiver<PathBuf>),
    pub error: Option<String>,
    events: Vec<Event>,
    pub modifiers: Modifiers,
    routes: HashMap<u64, Route>,
    pen_is_near: bool,
    pixels: f32,
    pub time: f64,
    /// Of the bar in the last frame, points.
    pub bar_height: f32,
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
    pub fn new(gfx: Gfx, config: Config, wake: impl Fn() + Send + 'static) -> Result<App, String> {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::load().ok_or("There are no fonts on this system.")?);
        ui::set_style(&ctx);
        let renderer = egui_wgpu::Renderer::new(&gfx.device, gfx.format, Default::default());
        let (jobs, news) = library::start(config.settings.device.clone(), wake);
        let mut app = App {
            ctx,
            renderer,
            gfx,
            config,
            jobs,
            news,
            library: Library::default(),
            loading: false,
            covers: Covers::default(),
            folder: String::new(),
            canvas: None,
            menu: None,
            renaming: None,
            typed_library: "~/Notation".into(),
            chosen: std::sync::mpsc::channel(),
            error: None,
            events: Vec::new(),
            modifiers: Modifiers::default(),
            routes: HashMap::new(),
            pen_is_near: false,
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
        self.config.settings.library = Some(root.to_owned());
        self.save_settings();
        self.folder.clear();
        self.library = Library::default();
        self.watch(root.to_owned());
    }

    fn save_settings(&mut self) {
        if let Err(e) = self.config.save() {
            self.error = Some(e.to_string());
        }
    }

    pub fn open(&mut self, dir: &Path) {
        match Notebook::open(dir, &self.config.settings.device) {
            Ok(nb) => self.show(nb),
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    fn show(&mut self, notebook: Notebook) {
        self.close();
        self.canvas = Some(Canvas::new(notebook));
    }

    pub fn create(&mut self) {
        let Some(root) = self.config.settings.library.clone() else { return };
        match library::create(&root, &self.config.settings.device, "", &self.folder) {
            Ok(nb) => self.show(nb),
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    /// Back to the list.
    pub fn close(&mut self) {
        self.menu = None;
        self.renaming = None;
        self.routes.clear();
        if let Some(mut c) = self.canvas.take() {
            c.save();
            self.error = c.error.take().or(self.error.take());
            let _ = self.jobs.send(Job::Look);
        }
    }

    /// Writes everything before leaving.
    pub fn quit(&mut self) {
        self.close();
        self.save_settings();
    }

    /// Notebooks of the folder shown, with those inside it.
    pub fn listed(&self) -> Vec<Entry> {
        let inside = |f: &str| self.folder.is_empty() || f == self.folder || f.strip_prefix(&self.folder).is_some_and(|r| r.starts_with('/'));
        self.library.notebooks.iter().filter(|e| inside(&e.info.folder)).cloned().collect()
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
                } else if self.menu.take().is_some() || self.has_popup() {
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
                if let Some(c) = &mut self.canvas {
                    match phase {
                        Phase::Down => c.press(t, tools),
                        Phase::Move => c.moved(t),
                        Phase::Up => c.release(t),
                        Phase::Gone => c.leave(t.source, t.time),
                    }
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

    /// The mouse is over a page, where it writes.
    pub fn is_over_page(&self) -> bool {
        self.ctx.input(|i| i.pointer.latest_pos()).is_some_and(|p| !self.is_over_interface(p))
    }

    /// As the rest of the desktop.
    pub fn set_dark(&self, dark: bool) {
        self.ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
    }

    fn has_popup(&self) -> bool {
        egui::Popup::is_any_open(&self.ctx)
    }

    /// The pen came near: the fingers already on the page are its hand.
    fn lift_fingers(&mut self, time: f64) {
        for (id, route) in &mut self.routes {
            if *id >= 2 && *route == Route::Page {
                *route = Route::Nothing;
            }
        }
        if let Some(c) = &mut self.canvas {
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
            return;
        }
        if let Some(page) = self.canvas.as_ref().filter(|c| !c.is_busy()).and_then(|c| c.page_at(x, y)) {
            self.menu = Some(PageMenu { page, at });
        }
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
        if pressed && !self.ctx.egui_wants_keyboard_input() && self.shortcut(key) {
            return;
        }
        self.events.push(Event::Key { key, physical_key: None, pressed, repeat, modifiers: self.modifiers });
    }

    pub fn text(&mut self, text: String) {
        self.events.push(Event::Text(text));
    }

    fn shortcut(&mut self, key: Key) -> bool {
        let (ctrl, shift, time) = (self.modifiers.ctrl, self.modifiers.shift, self.time);
        if self.canvas.is_none() {
            if ctrl && key == Key::N {
                self.create();
            }
            return ctrl && key == Key::N;
        }
        if key == Key::Escape && self.menu.take().is_some() {
            return true;
        }
        let Some(c) = &mut self.canvas else { return false };
        let tools = &mut self.config.settings.tools;
        match (ctrl, key) {
            (true, Key::Z) => c.undo(!shift, time),
            (true, Key::Y) => c.undo(false, time),
            (true, Key::Plus | Key::Equals) => c.zoom_by(1.25, c.middle()),
            (true, Key::Minus) => c.zoom_by(0.8, c.middle()),
            (true, Key::Num0) => c.show_whole_width(),
            (true, Key::W) => self.close(),
            (false, Key::P) => tools.kind = Kind::Pen,
            (false, Key::B) => tools.kind = Kind::Pencil,
            (false, Key::H) => tools.kind = Kind::Highlighter,
            (false, Key::E) => tools.kind = Kind::Eraser,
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
                News::Library(library) => {
                    self.covers.keep(&library, ui::title, &mut self.renderer);
                    self.library = library;
                    self.loading = false;
                }
                News::Changed(dir) => {
                    if let Some(c) = self.canvas.as_mut().filter(|c| c.notebook.dir() == dir) {
                        if !c.reload() {
                            // In the middle of a stroke: later.
                            let _ = self.jobs.send(Job::Look);
                        }
                    }
                }
                News::Cover { key, image } => self.covers.drawn(&self.ctx, &key, image),
                News::FirstPage { key, meshes } => self.covers.page_drawn(&mut self.gfx, &mut self.renderer, &key, meshes),
            }
        }
        while let Ok(root) = self.chosen.1.try_recv() {
            self.use_library(&root);
        }
    }

    /// Still reading or drawing what the window shows.
    pub fn is_waiting(&self) -> bool {
        self.loading || self.covers.is_waiting()
    }

    /// `pixels`: per point.
    pub fn frame(&mut self, target: &wgpu::TextureView, size: (u32, u32), pixels: f32, time: f64) -> Next {
        (self.pixels, self.time) = (pixels, time);
        self.take_news();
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
        let mut wait = None;
        if let Some(c) = &mut self.canvas {
            c.top = self.bar_height * pixels;
            c.resize((size.0 as f32, size.1 as f32), pixels);
            wait = c.tick(time);
        }
        let ctx = self.ctx.clone();
        let mut output = ctx.run_ui(input, |ui| ui::show(self, ui));
        self.save_settings();

        let dark = ctx.theme() == egui::Theme::Dark;
        let clear = if dark { [0.11, 0.11, 0.12] } else { [0.90, 0.90, 0.92] };
        let draws = self.canvas.as_mut().map(|c| c.draws(&self.gfx, &self.config.settings.tools)).unwrap_or_default();
        let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
        let overlay = Overlay { renderer: &mut self.renderer, jobs: &jobs, textures: &output.textures_delta, pixels_per_point: output.pixels_per_point };
        self.gfx.render(target, size, clear, &draws, Some(overlay));
        output.textures_delta.clear();
        let again = output.viewport_output.values().map(|v| v.repaint_delay.as_secs_f64()).fold(f64::INFINITY, f64::min);
        if again < 1e6 {
            wait = Some(wait.map_or(again, |w| w.min(again)));
        }
        Next { wait, cursor: output.platform_output.cursor_icon }
    }
}
