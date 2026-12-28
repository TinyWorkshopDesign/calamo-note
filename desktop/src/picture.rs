//! The app without a window, for tests and pictures of it: does what it is told, as if
//! with a pen, and writes what would be on screen.
//!
//! Actions are separated by `;` and use points:
//!   pen X,Y[,PRESSURE] X,Y…   a stroke; also `eraser`, `mouse`, `finger`
//!   pinch X,Y FACTOR          two fingers around there
//!   tap X,Y FINGERS           that many fingers, for a moment
//!   size WxH                  the window becomes this big
//!   right X,Y                 the right button of the mouse
//!   shift                     the next stroke is with this key down
//!   key [Ctrl+][Shift+]NAME   and `text TEXT`
//!   open TITLE                a notebook of the list
//!   wait SECONDS (of its clock), sleep SECONDS (really, for what others write meanwhile)

use crate::app::{App, Phase};
use crate::canvas::{Source, Touch};
use crate::config::Config;
use crate::gfx::Gfx;
use crate::theme::{Desktop, Palette};
use std::path::Path;
use std::time::{Duration, Instant};

pub struct Options<'a> {
    pub file: &'a Path,
    pub notebook: Option<&'a Path>,
    /// Points.
    pub size: (f32, f32),
    pub scale: f32,
    pub dark: bool,
    /// Colors of a theme.
    pub theme: Option<&'a Path>,
    pub actions: &'a str,
}

struct Stage {
    app: App,
    target: wgpu::Texture,
    scale: f32,
    time: f64,
}

pub fn take(config: Config, options: &Options) -> Result<(), String> {
    let gfx = Gfx::new(&wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle()), None)?;
    let size = ((options.size.0 * options.scale) as u32, (options.size.1 * options.scale) as u32);
    let target = gfx.picture(size);
    println!("{}", gfx.adapter);
    let mut app = App::new(gfx, config, || {})?;
    let theme = match options.theme {
        Some(file) => Some(std::fs::read_to_string(file).ok().and_then(|t| Palette::read(&t)).ok_or("The theme can not be read.")?),
        None => None,
    };
    app.desktop = Desktop { theme, dark: options.dark };
    let mut stage = Stage { app, target, scale: options.scale, time: 0.0 };
    if let Some(dir) = options.notebook {
        stage.app.open(dir);
    }
    stage.settle()?;
    for action in options.actions.split(';').map(str::trim).filter(|a| !a.is_empty()) {
        stage.act(action).ok_or_else(|| format!("What is \"{action}\"?"))?;
        stage.settle()?;
    }
    let pixels = stage.app.gfx.read(&stage.target)?;
    let size = (stage.target.width(), stage.target.height());
    stage.app.quit();
    let file = std::fs::File::create(options.file).map_err(|e| e.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), size.0, size.1);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().and_then(|mut w| w.write_image_data(&pixels)).map_err(|e| e.to_string())
}

fn numbers(text: &str) -> Option<Vec<f32>> {
    text.split(',').map(|n| n.parse().ok()).collect()
}

impl Stage {
    fn frame(&mut self) -> Option<f64> {
        let view = self.target.create_view(&Default::default());
        self.app.frame(&view, (self.target.width(), self.target.height()), self.scale, self.time).wait
    }

    /// Frames until nothing moves and everything was read.
    fn settle(&mut self) -> Result<(), String> {
        let start = Instant::now();
        for i in 0.. {
            let wait = self.frame();
            self.time += 1.0 / 60.0;
            if self.app.is_waiting() {
                std::thread::sleep(Duration::from_millis(5));
            } else if i > 3 && wait.is_none_or(|w| w > 0.02) {
                break;
            }
            if start.elapsed() > Duration::from_secs(30) {
                return Err("It never stops.".into());
            }
        }
        Ok(())
    }

    fn touch(&self, source: Source, p: &[f32]) -> Option<Touch> {
        let (x, y) = (*p.first()? * self.scale, *p.get(1)? * self.scale);
        let pressure = if matches!(source, Source::Pen | Source::Eraser) { Some(p.get(2).copied().unwrap_or(0.3)) } else { None };
        Some(Touch { source, x, y, pressure, altitude: 1.0, azimuth: 0.6, time: self.time })
    }

    fn act(&mut self, action: &str) -> Option<()> {
        let (what, rest) = action.split_once(' ').unwrap_or((action, ""));
        let source = match what {
            "pen" => Source::Pen,
            "eraser" => Source::Eraser,
            "mouse" => Source::Mouse,
            "finger" => Source::Finger(0),
            "shift" => {
                self.app.modifiers = egui::Modifiers::SHIFT;
                return Some(());
            }
            "pinch" => {
                let (at, factor) = rest.split_once(' ')?;
                let (at, factor) = (numbers(at)?, factor.parse::<f32>().ok()?);
                let side = |k: f32, s: f32| [at[0] + 60.0 * k * s, at[1]];
                for (id, s) in [(0, -1.0), (1, 1.0)] {
                    self.app.pointer(Phase::Down, self.touch(Source::Finger(id), &side(1.0, s))?);
                }
                for i in 0..=20 {
                    let k = 1.0 + (factor - 1.0) * i as f32 / 20.0;
                    for (id, s) in [(0, -1.0), (1, 1.0)] {
                        self.app.pointer(Phase::Move, self.touch(Source::Finger(id), &side(k, s))?);
                    }
                    self.time += 0.008;
                    self.frame();
                }
                self.time += 0.2;
                for (id, s) in [(0, -1.0), (1, 1.0)] {
                    self.app.pointer(Phase::Up, self.touch(Source::Finger(id), &side(factor, s))?);
                }
                return Some(());
            }
            "tap" => {
                let (at, count) = rest.split_once(' ')?;
                let (at, count) = (numbers(at)?, count.parse::<usize>().ok()?);
                for phase in [Phase::Down, Phase::Up] {
                    for i in 0..count {
                        self.app.pointer(phase, self.touch(Source::Finger(i), &[at[0] + 50.0 * i as f32, *at.get(1)?])?);
                    }
                    self.time += 0.1;
                    self.frame();
                }
                return Some(());
            }
            "size" => {
                let (w, h) = rest.split_once('x')?;
                self.target = self.app.gfx.picture(((w.parse::<f32>().ok()? * self.scale) as u32, (h.parse::<f32>().ok()? * self.scale) as u32));
                return Some(());
            }
            "right" => {
                let p = numbers(rest)?;
                self.app.secondary(p[0] * self.scale, *p.get(1)? * self.scale);
                return Some(());
            }
            "key" => {
                let mut parts: Vec<&str> = rest.split('+').collect();
                let key = egui::Key::from_name(parts.pop()?)?;
                let ctrl = parts.contains(&"Ctrl");
                self.app.modifiers = egui::Modifiers { ctrl, command: ctrl, shift: parts.contains(&"Shift"), ..Default::default() };
                self.app.key(key, true, false);
                self.app.key(key, false, false);
                self.app.modifiers = Default::default();
                return Some(());
            }
            "text" => {
                self.app.text(rest.into());
                return Some(());
            }
            "open" => {
                let dir = self.app.library.listed().find(|e| e.info.title == rest)?.dir.clone();
                self.app.open(&dir);
                return Some(());
            }
            "import" | "insert" | "export" | "picture" => {
                use crate::files::Chosen;
                let path = std::path::PathBuf::from(rest);
                let canvas = self.app.canvas.as_ref();
                self.app.chosen_file(match what {
                    "import" => Chosen::Import(vec![path]),
                    "insert" => Chosen::Insert(path, canvas?.session.clone()),
                    "export" => Chosen::ExportPdf(path, canvas?.session.clone()),
                    _ => Chosen::ExportPng(path, canvas?.session.clone(), canvas?.pages.get(canvas?.shown_page())?.id.clone()),
                });
                return Some(());
            }
            "wait" => {
                self.time += rest.parse::<f64>().ok()?;
                return Some(());
            }
            "sleep" => {
                // Time for the thread that looks at the folder, too.
                let seconds = rest.parse::<f64>().ok().filter(|s| (0.0..=60.0).contains(s))?;
                std::thread::sleep(Duration::from_secs_f64(seconds));
                self.time += seconds;
                return Some(());
            }
            _ => return None,
        };
        let points: Vec<Vec<f32>> = rest.split_whitespace().map(numbers).collect::<Option<_>>()?;
        let first = self.touch(source, points.first()?)?;
        self.app.pointer(Phase::Move, first);
        self.frame();
        self.app.pointer(Phase::Down, first);
        for pair in points.windows(2) {
            let mut p = pair.to_vec();
            p.iter_mut().for_each(|p| p.resize(3, 0.3));
            let steps = ((p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]) / 3.0).ceil().max(1.0) as usize;
            for i in 1..=steps {
                self.time += 0.005;
                let k = i as f32 / steps as f32;
                let at: Vec<f32> = (0..3).map(|j| p[0][j] + (p[1][j] - p[0][j]) * k).collect();
                self.app.pointer(Phase::Move, self.touch(source, &at)?);
                if i % 3 == 0 {
                    self.frame();
                }
            }
        }
        self.app.pointer(Phase::Up, self.touch(source, points.last()?)?);
        self.frame();
        if source != Source::Mouse {
            self.app.pointer(Phase::Gone, self.touch(source, points.last()?)?);
        }
        Some(())
    }
}
