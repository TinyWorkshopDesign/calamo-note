//! The window of the app, and what the system says about pens, mice, fingers and keys.

use crate::app::{App, Next, Phase};
use crate::canvas::{Source, Touch};
use crate::config::Config;
use crate::gfx::Gfx;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::cursor::{Cursor, CursorIcon};
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ButtonSource, ElementState, MouseButton, MouseScrollDelta, PointerKind, PointerSource, StartCause, TabletToolButton, TabletToolData, TabletToolKind, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::Key;
use winit::window::{Window, WindowAttributes, WindowId};

/// Of the app, for the desktop: the same as the name of its `.desktop` file.
#[cfg(target_os = "linux")]
const APP_ID: &str = "design.tinyworkshop.notation";
/// Points scrolled by a notch of a wheel.
const NOTCH: f32 = 60.0;

/// The pen as its system describes it.
#[derive(Default)]
struct Pen {
    is_down: bool,
    button: bool,
    /// Its button says the same as its point.
    button_as_point: bool,
    has_pressure: bool,
    source: Option<Source>,
}

impl Pen {
    /// What a button of the pen does; None for those on its side, which make it an eraser.
    /// The first of them is told as if it were the point: they are told apart by the
    /// pressure, which only the point has.
    fn press(&mut self, button: TabletToolButton, is_pressed: bool, force: Option<f64>) -> Option<Phase> {
        let presses = force.is_none_or(|f| f > 0.0) || !self.has_pressure;
        if button != TabletToolButton::Contact {
            self.button = is_pressed;
            return None;
        }
        let is_point = match (is_pressed, self.is_down, self.button_as_point) {
            (true, down, _) => !down && presses,
            (false, true, true) => !presses,
            (false, down, _) => down,
        };
        if is_point {
            self.is_down = is_pressed;
            return Some(if is_pressed { Phase::Down } else { Phase::Up });
        }
        (self.button, self.button_as_point) = (is_pressed, is_pressed);
        None
    }
}

struct Shown {
    window: Arc<dyn Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    app: App,
}

struct Shell {
    proxy: EventLoopProxy,
    /// Until there is a window to give it to.
    config: Option<Config>,
    open: Option<PathBuf>,
    shown: Option<Shown>,
    start: Instant,
    pen: Pen,
    mouse: PhysicalPosition<f64>,
    /// The page is dragged with the middle button.
    drags: bool,
    /// Prints what the pen says.
    tells_pen: bool,
    is_installed: bool,
    /// Why it could not start.
    error: Rc<RefCell<Option<String>>>,
}

/// `is_installed`: the icon among the other apps is that of this one.
pub fn run(config: Config, open: Option<PathBuf>, tells_pen: bool, is_installed: bool) -> Result<(), String> {
    let events = EventLoop::new().map_err(|e| e.to_string())?;
    let error = Rc::new(RefCell::new(None));
    let shell = Shell {
        proxy: events.create_proxy(),
        config: Some(config),
        open,
        shown: None,
        start: Instant::now(),
        pen: Pen::default(),
        mouse: PhysicalPosition::default(),
        drags: false,
        tells_pen,
        is_installed,
        error: error.clone(),
    };
    events.run_app(Box::new(shell)).map_err(|e| e.to_string())?;
    error.take().map_or(Ok(()), Err)
}

impl Shell {
    fn make(&mut self, events: &dyn ActiveEventLoop) -> Result<Shown, String> {
        #[allow(unused_mut)]
        let mut wanted = WindowAttributes::default().with_title("Calamo Note").with_surface_size(LogicalSize::new(1200.0, 800.0)).with_min_surface_size(LogicalSize::new(420.0, 320.0));
        #[cfg(target_os = "linux")]
        if winit::platform::wayland::ActiveEventLoopExtWayland::is_wayland(events) {
            wanted = wanted.with_platform_attributes(Box::new(winit::platform::wayland::WindowAttributesWayland::default().with_name(APP_ID, "")));
        }
        let window: Arc<dyn Window> = events.create_window(wanted).map_err(|e| e.to_string())?.into();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(Box::new(events.owned_display_handle())));
        let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let gfx = Gfx::new(&instance, Some(&surface))?;
        let size = window.surface_size();
        let modes = surface.get_capabilities(&gfx.present_adapter).present_modes;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: gfx.format,
            color_space: Default::default(),
            width: size.width.max(1),
            height: size.height.max(1),
            // The newest frame is shown, without waiting for those before: ink stays close to the pen.
            present_mode: if modes.contains(&wgpu::PresentMode::Mailbox) { wgpu::PresentMode::Mailbox } else { wgpu::PresentMode::AutoVsync },
            desired_maximum_frame_latency: 1,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: vec![],
        };
        surface.configure(&gfx.device, &config);
        if self.tells_pen {
            println!("Drawing with {}, {:?}, scale {}", gfx.adapter, config.present_mode, window.scale_factor());
        }
        let proxy = self.proxy.clone();
        let settings = self.config.take().ok_or("The window was closed by the system.")?;
        let mut app = App::new(gfx, settings, move || proxy.wake_up())?;
        app.follow_desktop();
        app.gives_icon = self.is_installed;
        if self.is_installed {
            app.check_updates_if_needed();
        }
        if let Some(path) = self.open.take() {
            app.open(&path);
        }
        Ok(Shown { window, surface, config, app })
    }

    fn time(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    fn touch(&self, source: Source, at: PhysicalPosition<f64>) -> Touch {
        Touch { source, x: at.x as f32, y: at.y as f32, pressure: None, altitude: std::f32::consts::FRAC_PI_2, azimuth: 0.0, time: self.time() }
    }

    fn pen_touch(&mut self, kind: TabletToolKind, data: &TabletToolData, at: PhysicalPosition<f64>) -> Touch {
        let force = data.force.map(|f| f.normalized(None) as f32);
        self.pen.has_pressure |= force.is_some_and(|f| f > 0.0);
        // What a stroke began as, it stays.
        let source = self.pen.source.filter(|_| self.pen.is_down).unwrap_or(if kind == TabletToolKind::Eraser || self.pen.button { Source::Eraser } else { Source::Pen });
        self.pen.source = Some(source);
        let mut t = self.touch(source, at);
        t.pressure = force.filter(|_| self.pen.has_pressure);
        if let Some(angle) = data.clone().angle() {
            (t.altitude, t.azimuth) = (angle.altitude as f32, angle.azimuth as f32);
        }
        t
    }

    fn draw(&mut self, events: &dyn ActiveEventLoop) {
        let time = self.time();
        let Some(s) = &mut self.shown else { return };
        // A moment that has passed would come again at once, for ever, with nothing drawn.
        events.set_control_flow(ControlFlow::Wait);
        use wgpu::CurrentSurfaceTexture::*;
        let texture = match s.surface.get_current_texture() {
            Success(t) => t,
            Suboptimal(t) => {
                drop(t);
                return s.again();
            }
            Outdated | Lost => return s.again(),
            Timeout => return s.window.request_redraw(),
            Occluded | Validation => return,
        };
        let view = texture.texture.create_view(&Default::default());
        let size = (texture.texture.width(), texture.texture.height());
        let Next { wait, cursor } = s.app.frame(&view, size, s.window.scale_factor() as f32, time);
        s.window.set_cursor(Cursor::Icon(if s.app.canvas.is_some() && cursor == egui::CursorIcon::Default && s.app.is_over_page() { CursorIcon::Crosshair } else { cursor_icon(cursor) }));
        s.window.pre_present_notify();
        s.app.gfx.queue.present(texture);
        events.set_control_flow(match wait {
            None => return,
            Some(w) if w <= 0.001 => return s.window.request_redraw(),
            Some(w) => ControlFlow::WaitUntil(Instant::now() + Duration::from_secs_f64(w)),
        });
    }
}

impl Shown {
    fn again(&mut self) {
        self.surface.configure(&self.app.gfx.device, &self.config);
        self.window.request_redraw();
    }
}

impl ApplicationHandler for Shell {
    fn can_create_surfaces(&mut self, events: &dyn ActiveEventLoop) {
        match self.make(events) {
            Ok(shown) => {
                shown.window.request_redraw();
                self.shown = Some(shown);
            }
            Err(e) => {
                self.error.replace(Some(e));
                events.exit();
            }
        }
    }

    fn new_events(&mut self, _: &dyn ActiveEventLoop, cause: StartCause) {
        if let (StartCause::ResumeTimeReached { .. }, Some(s)) = (cause, &self.shown) {
            s.window.request_redraw();
        }
    }

    /// There are news from the thread that reads.
    fn proxy_wake_up(&mut self, _: &dyn ActiveEventLoop) {
        if let Some(s) = &mut self.shown {
            // The icon changes with the theme also while the window is out of sight, and not drawn.
            s.app.take_look();
            s.window.request_redraw();
        }
    }

    fn window_event(&mut self, events: &dyn ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if self.shown.is_none() {
            return;
        }
        if self.tells_pen {
            if let WindowEvent::PointerMoved { source: PointerSource::TabletTool { .. }, .. }
            | WindowEvent::PointerButton { button: ButtonSource::TabletTool { .. } | ButtonSource::Touch { .. }, .. }
            | WindowEvent::PointerEntered { .. }
            | WindowEvent::PointerLeft { .. } = &event
            {
                println!("{:.3} {event:?}", self.time());
            }
        }
        let mut pointer = None;
        match event {
            WindowEvent::CloseRequested => {
                if let Some(s) = &mut self.shown {
                    if !s.app.quit() { return s.window.request_redraw(); }
                }
                return events.exit();
            }
            WindowEvent::RedrawRequested => return self.draw(events),
            WindowEvent::SurfaceResized(PhysicalSize { width, height }) if width > 0 && height > 0 => {
                let s = self.shown.as_mut().unwrap();
                (s.config.width, s.config.height) = (width, height);
                s.surface.configure(&s.app.gfx.device, &s.config);
            }
            WindowEvent::PointerMoved { position, source, .. } => match source {
                PointerSource::Touch { finger_id, .. } => pointer = Some((Phase::Move, self.touch(Source::Finger(finger_id.into_raw()), position))),
                PointerSource::TabletTool { kind, data } => pointer = Some((Phase::Move, self.pen_touch(kind, &data, position))),
                _ => {
                    let (dx, dy) = ((position.x - self.mouse.x) as f32, (position.y - self.mouse.y) as f32);
                    self.mouse = position;
                    if self.drags {
                        self.shown.as_mut().unwrap().app.canvas.iter_mut().for_each(|c| c.pan(dx, dy));
                    } else {
                        pointer = Some((Phase::Move, self.touch(Source::Mouse, position)));
                    }
                }
            },
            WindowEvent::PointerButton { state, position, button, .. } => {
                let phase = if state == ElementState::Pressed { Phase::Down } else { Phase::Up };
                match button {
                    ButtonSource::Touch { finger_id, .. } => pointer = Some((phase, self.touch(Source::Finger(finger_id.into_raw()), position))),
                    ButtonSource::TabletTool { kind, button, data } => {
                        let force = data.force.map(|f| f.normalized(None));
                        self.pen.has_pressure |= force.is_some_and(|f| f > 0.0);
                        let before = self.pen.is_down;
                        let phase = self.pen.press(button, phase == Phase::Down, force);
                        // Where a stroke begins it is decided what it is; where it ends that still holds.
                        let now = std::mem::replace(&mut self.pen.is_down, before);
                        let t = self.pen_touch(kind, &data, position);
                        self.pen.is_down = now;
                        pointer = Some((phase.unwrap_or(Phase::Move), t));
                    }
                    ButtonSource::Mouse(MouseButton::Left) => pointer = Some((phase, self.touch(Source::Mouse, position))),
                    ButtonSource::Mouse(MouseButton::Right) if phase == Phase::Down => {
                        self.shown.as_mut().unwrap().app.secondary(position.x as f32, position.y as f32);
                    }
                    ButtonSource::Mouse(MouseButton::Middle) => self.drags = phase == Phase::Down,
                    _ => {}
                }
            }
            WindowEvent::PointerLeft { position, kind, .. } => {
                let at = position.unwrap_or(self.mouse);
                let source = match kind {
                    PointerKind::Touch(id) => Source::Finger(id.into_raw()),
                    PointerKind::TabletTool(_) => std::mem::take(&mut self.pen).source.unwrap_or(Source::Pen),
                    _ => Source::Mouse,
                };
                pointer = Some((Phase::Gone, self.touch(source, at)));
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let s = self.shown.as_mut().unwrap();
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (x * NOTCH * s.window.scale_factor() as f32, y * NOTCH * s.window.scale_factor() as f32),
                    MouseScrollDelta::PixelDelta(p) => (p.x as f32, p.y as f32),
                    #[allow(unreachable_patterns)]
                    _ => return,
                };
                s.app.scroll(dx, dy, self.mouse.x as f32, self.mouse.y as f32);
            }
            WindowEvent::PinchGesture { delta, .. } => {
                let at = (self.mouse.x as f32, self.mouse.y as f32);
                self.shown.as_mut().unwrap().app.zoom(1.0 + delta as f32, Some(at));
            }
            WindowEvent::ModifiersChanged(m) => {
                let m = m.state();
                self.shown.as_mut().unwrap().app.modifiers =
                    egui::Modifiers { alt: m.alt_key(), ctrl: m.control_key(), shift: m.shift_key(), mac_cmd: false, command: m.control_key() };
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let app = &mut self.shown.as_mut().unwrap().app;
                let is_pressed = event.state == ElementState::Pressed;
                let name = match &event.logical_key {
                    Key::Named(n) => format!("{n:?}"),
                    Key::Character(c) => c.to_uppercase(),
                    _ => String::new(),
                };
                if let Some(key) = egui::Key::from_name(&name) {
                    app.key(key, is_pressed, event.repeat);
                }
                if let Some(text) = event.text.filter(|t| is_pressed && !app.modifiers.ctrl && !app.modifiers.alt && !t.chars().any(char::is_control)) {
                    app.text(text.to_string());
                }
            }
            WindowEvent::Focused(focused) => {
                let time = self.time();
                let app = &mut self.shown.as_mut().unwrap().app;
                app.time = time;
                app.focused(focused);
                // Changes are safe before something else is done.
                if let Some(c) = app.canvas.as_mut().filter(|c| !focused && !c.is_busy()) {
                    c.save_cell();
                    c.save();
                }
            }
            WindowEvent::ThemeChanged(_) | WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Occluded(false) => {}
            _ => return,
        }
        let s = self.shown.as_mut().unwrap();
        if let Some((phase, touch)) = pointer {
            s.app.pointer(phase, touch);
        }
        s.window.request_redraw();
    }
}

fn cursor_icon(c: egui::CursorIcon) -> CursorIcon {
    match c {
        egui::CursorIcon::PointingHand => CursorIcon::Pointer,
        egui::CursorIcon::Text => CursorIcon::Text,
        egui::CursorIcon::Grabbing => CursorIcon::Grabbing,
        egui::CursorIcon::Grab => CursorIcon::Grab,
        egui::CursorIcon::Crosshair => CursorIcon::Crosshair,
        egui::CursorIcon::ResizeColumn => CursorIcon::ColResize,
        egui::CursorIcon::ResizeRow => CursorIcon::RowResize,
        egui::CursorIcon::ResizeHorizontal => CursorIcon::EwResize,
        egui::CursorIcon::ResizeVertical => CursorIcon::NsResize,
        egui::CursorIcon::ResizeNwSe => CursorIcon::NwseResize,
        _ => CursorIcon::Default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TabletToolButton::{Barrel, Contact};

    #[test]
    fn point_and_buttons_of_the_pen_are_told_apart() {
        let mut pen = Pen { has_pressure: true, ..Default::default() };
        assert_eq!(pen.press(Contact, true, Some(0.2)), Some(Phase::Down));
        assert_eq!(pen.press(Contact, false, Some(0.0)), Some(Phase::Up));
        // The first button, told as the point, before touching.
        assert_eq!(pen.press(Contact, true, Some(0.0)), None);
        assert!(pen.button && !pen.is_down);
        assert_eq!(pen.press(Contact, true, Some(0.3)), Some(Phase::Down));
        assert_eq!(pen.press(Contact, false, Some(0.0)), Some(Phase::Up));
        assert!(pen.button);
        assert_eq!(pen.press(Contact, false, Some(0.0)), None);
        assert!(!pen.button);
        // While writing.
        assert_eq!(pen.press(Contact, true, Some(0.3)), Some(Phase::Down));
        assert_eq!(pen.press(Contact, true, Some(0.3)), None);
        assert_eq!(pen.press(Contact, false, Some(0.3)), None);
        assert!(pen.is_down && !pen.button);
        assert_eq!(pen.press(Contact, false, Some(0.0)), Some(Phase::Up));
        assert_eq!(pen.press(Barrel, true, Some(0.0)), None);
        assert!(pen.button);
    }

    #[test]
    fn a_pen_without_pressure_writes() {
        let mut pen = Pen::default();
        assert_eq!(pen.press(Contact, true, None), Some(Phase::Down));
        assert_eq!(pen.press(Contact, false, None), Some(Phase::Up));
    }
}
