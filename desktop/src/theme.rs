//! The colors of the interface: light, dark, or those of the desktop's theme. Omarchy
//! keeps the theme in use as a list of colors; it is looked at while the app runs, so
//! that the window changes with everything else.

use crate::config;
use egui::{Color32, Stroke, Visuals};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

/// Between looks at the theme.
const LOOK_EVERY: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Appearance {
    /// Its theme, or else light or dark as it is.
    #[default]
    Desktop,
    Light,
    Dark,
}

/// With their names in the catalog of texts.
pub const APPEARANCES: [(Appearance, &str); 3] = [(Appearance::Desktop, "As the Desktop"), (Appearance::Light, "Light"), (Appearance::Dark, "Dark")];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    /// Around the pages.
    pub back: Color32,
    pub panel: Color32,
    pub sidebar: Color32,
    /// Bars, menus and sheets, over the rest.
    pub window: Color32,
    /// Behind rows that go together, on a sheet.
    pub card: Color32,
    /// Where one types.
    pub field: Color32,
    pub border: Color32,
    pub button: Color32,
    pub hover: Color32,
    pub active: Color32,
    pub text: Color32,
    pub weak: Color32,
    pub accent: Color32,
    /// On the accent.
    pub on_accent: Color32,
}

const BLUE: Color32 = Color32::from_rgb(0x0A, 0x84, 0xFF);

impl Palette {
    pub const LIGHT: Palette = Palette {
        dark: false,
        back: Color32::from_rgb(230, 230, 235),
        panel: Color32::from_gray(248),
        sidebar: Color32::from_gray(240),
        window: Color32::from_gray(248),
        card: Color32::from_gray(239),
        field: Color32::from_gray(255),
        border: Color32::from_gray(205),
        button: Color32::from_gray(230),
        hover: Color32::from_gray(220),
        active: Color32::from_gray(212),
        text: Color32::from_gray(25),
        weak: Color32::from_gray(110),
        accent: BLUE,
        on_accent: Color32::WHITE,
    };

    pub const DARK: Palette = Palette {
        dark: true,
        back: Color32::from_rgb(18, 18, 20),
        panel: Color32::from_rgb(28, 28, 30),
        sidebar: Color32::from_rgb(36, 36, 39),
        window: Color32::from_rgb(40, 40, 43),
        card: Color32::from_rgb(52, 52, 56),
        field: Color32::from_rgb(20, 20, 22),
        border: Color32::from_rgb(66, 66, 70),
        button: Color32::from_rgb(60, 60, 64),
        hover: Color32::from_rgb(70, 70, 75),
        active: Color32::from_rgb(84, 84, 90),
        text: Color32::from_gray(235),
        weak: Color32::from_gray(160),
        accent: BLUE,
        on_accent: Color32::WHITE,
    };

    /// Made of the background, the text and the accent of a theme: the shades between
    /// them are always there to be told apart, whatever else the theme has.
    fn of(back: Color32, text: Color32, accent: Color32) -> Palette {
        // The farthest of the two, for themes with little contrast.
        let end = if luminance(back) < 0.18 { Color32::WHITE } else { Color32::BLACK };
        let text = readable(text, back, end, 7.0);
        let dark = luminance(back) < luminance(text);
        let shade = |t| mix(back, text, t);
        Palette {
            dark,
            back: if dark { mix(back, Color32::BLACK, 0.3) } else { shade(0.08) },
            panel: back,
            sidebar: shade(0.04),
            window: if dark { shade(0.06) } else { back },
            card: shade(if dark { 0.11 } else { 0.05 }),
            field: if dark { mix(back, Color32::BLACK, 0.25) } else { mix(back, Color32::WHITE, 0.7) },
            border: shade(0.2),
            button: shade(0.12),
            hover: shade(0.18),
            active: shade(0.26),
            text,
            weak: readable(shade(0.62), back, text, 4.0),
            accent: readable(accent, back, text, 2.5),
            on_accent: {
                let accent = readable(accent, back, text, 2.5);
                if contrast(Color32::WHITE, accent) >= 3.0 { Color32::WHITE } else { ink_on(accent) }
            },
        }
    }

    /// `colors.toml` of a theme; None if it is not one, or only half written.
    pub fn read(toml: &str) -> Option<Palette> {
        let colors: HashMap<&str, Color32> = toml
            .lines()
            .filter_map(|l| {
                let (key, value) = l.split_once('=')?;
                Some((key.trim(), hex(value.trim().split(['"', '\'']).nth(1)?)?))
            })
            .collect();
        let get = |key| colors.get(key).copied();
        let (back, text) = (get("background")?, get("foreground")?);
        Some(Palette::of(back, text, get("accent").or_else(|| get("blue")).or_else(|| get("color4")).unwrap_or(BLUE)))
    }

    pub fn visuals(&self) -> Visuals {
        let mut v = if self.dark { Visuals::dark() } else { Visuals::light() };
        v.panel_fill = self.panel;
        v.window_fill = self.window;
        v.window_stroke = Stroke::new(1.0, self.border);
        v.faint_bg_color = self.sidebar;
        v.extreme_bg_color = self.field;
        v.text_edit_bg_color = Some(self.field);
        v.weak_text_color = Some(self.weak);
        v.hyperlink_color = self.accent;
        v.selection.bg_fill = self.accent;
        v.selection.stroke = Stroke::new(1.0, self.on_accent);
        let w = &mut v.widgets;
        for (state, fill) in [(&mut w.noninteractive, self.window), (&mut w.inactive, self.button), (&mut w.hovered, self.hover), (&mut w.active, self.active), (&mut w.open, self.button)] {
            (state.bg_fill, state.weak_bg_fill) = (fill, fill);
            state.fg_stroke.color = self.text;
            state.bg_stroke.color = self.border;
        }
        for state in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            state.corner_radius = 9.into();
            state.expansion = 0.0;
        }
        v
    }
}

fn hex(text: &str) -> Option<Color32> {
    let digits = text.strip_prefix('#')?;
    let n = u32::from_str_radix(digits.get(..6)?, 16).ok()?;
    matches!(digits.len(), 6 | 8).then(|| Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

fn luminance(c: Color32) -> f32 {
    let l = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * l(c.r()) + 0.7152 * l(c.g()) + 0.0722 * l(c.b())
}

/// From 1, the same, to 21, black on white.
fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The color, moved towards `end` as much as it takes to be told from `back`.
fn readable(color: Color32, back: Color32, end: Color32, least: f32) -> Color32 {
    (0..=10).map(|i| mix(color, end, i as f32 / 10.0)).find(|c| contrast(*c, back) >= least).unwrap_or(end)
}

/// Black or white, the one that is seen best there.
pub fn ink_on(back: Color32) -> Color32 {
    if contrast(Color32::BLACK, back) >= contrast(Color32::WHITE, back) { Color32::BLACK } else { Color32::WHITE }
}

// MARK: - In use

thread_local! {
    /// The interface is drawn by one thread.
    static NOW: Cell<Palette> = const { Cell::new(Palette::LIGHT) };
}

pub fn now() -> Palette {
    NOW.get()
}

pub fn accent() -> Color32 {
    now().accent
}

pub fn on_accent() -> Color32 {
    now().on_accent
}

/// Uses these colors from now on.
pub fn wear(ctx: &egui::Context, palette: Palette) {
    NOW.set(palette);
    let theme = if palette.dark { egui::Theme::Dark } else { egui::Theme::Light };
    ctx.set_theme(theme);
    ctx.set_visuals_of(theme, palette.visuals());
}

// MARK: - The desktop

/// How the desktop looks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Desktop {
    /// Of its theme, if it has one with colors.
    pub theme: Option<Palette>,
    pub dark: bool,
}

impl Desktop {
    pub fn palette(&self, wanted: Appearance) -> Palette {
        match wanted {
            Appearance::Light => Palette::LIGHT,
            Appearance::Dark => Palette::DARK,
            Appearance::Desktop => self.theme.unwrap_or(if self.dark { Palette::DARK } else { Palette::LIGHT }),
        }
    }
}

/// Where Omarchy has the colors of the theme in use, now and in older versions.
fn theme_files() -> [PathBuf; 2] {
    let base = |variable: &str, usual: &str| std::env::var_os(variable).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| config::home().join(usual));
    [("XDG_STATE_HOME", ".local/state"), ("XDG_CONFIG_HOME", ".config")].map(|(v, u)| base(v, u).join("omarchy/current/theme/colors.toml"))
}

/// Light or dark, as desktops with settings of this kind say.
fn prefers_dark() -> bool {
    let out = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "color-scheme"]).output();
    out.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("dark"))
}

/// Looks at the desktop from now on. What it looks like comes at once, then when it
/// changes; something sent the other way asks to look again also at light and dark.
pub fn follow(wake: impl Fn() + Send + 'static) -> (Sender<()>, Receiver<Desktop>) {
    follow_files(theme_files().into(), LOOK_EVERY, wake)
}

fn follow_files(files: Vec<PathBuf>, every: Duration, wake: impl Fn() + Send + 'static) -> (Sender<()>, Receiver<Desktop>) {
    let (ask, asked) = channel();
    let (tell, told) = channel();
    let read = move || files.iter().find_map(|f| Palette::read(&std::fs::read_to_string(f).ok()?));
    let theme = read();
    let mut last = Desktop { theme, dark: theme.map_or_else(prefers_dark, |t| t.dark) };
    // Before the first frame.
    let _ = tell.send(last);
    std::thread::spawn(move || {
        loop {
            let again = match asked.recv_timeout(every) {
                Ok(()) => true,
                Err(RecvTimeoutError::Timeout) => false,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            // While a theme is put in the place of another there is none for a moment.
            let theme = read().or_else(|| {
                std::thread::sleep(Duration::from_millis(300));
                read()
            });
            let dark = match theme {
                Some(t) => t.dark,
                None if again => prefers_dark(),
                None => last.dark,
            };
            let now = Desktop { theme, dark };
            if now != last {
                last = now;
                if tell.send(now).is_err() {
                    return;
                }
                wake();
            }
        }
    });
    (ask, told)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NIGHT: &str = "mode = \"dark\"\n\naccent = \"#7aa2f7\"\nbackground = \"#1a1b26\"\n# text\nforeground = \"#a9b1d6\"\nred = \"#f7768e\"\n";

    #[test]
    fn a_theme_is_read() {
        let p = Palette::read(NIGHT).unwrap();
        assert!(p.dark);
        assert_eq!((p.panel, p.accent), (Color32::from_rgb(0x1a, 0x1b, 0x26), Color32::from_rgb(0x7a, 0xa2, 0xf7)));
        assert_eq!(p.on_accent, Color32::BLACK);
        // Half written, or something else.
        assert_eq!(Palette::read("background = \"#1a1b26\"\nforegr"), None);
        assert_eq!(Palette::read("background = \"red\"\nforeground = \"#zzzzzz\""), None);
        assert_eq!(hex("#ééé"), None);
    }

    #[test]
    fn everything_can_be_read_in_any_theme() {
        let c = |t: &str| hex(t).unwrap();
        let mut all = vec![Palette::LIGHT, Palette::DARK];
        for (back, text, accent) in [
            ("#1a1b26", "#a9b1d6", "#7aa2f7"),
            ("#eff1f5", "#4c4f69", "#1e66f5"),
            ("#ffffff", "#000000", "#6e6e6e"),
            ("#000000", "#ffffff", "#8d8d8d"),
            // Hardly any contrast.
            ("#777777", "#808080", "#7a7a7a"),
            ("#222222", "#333333", "#232323"),
            ("#fdf6e3", "#93a1a1", "#eee8d5"),
        ] {
            all.push(Palette::of(c(back), c(text), c(accent)));
        }
        for p in all {
            for back in [p.panel, p.sidebar, p.window, p.card, p.field] {
                assert!(contrast(p.text, back) > 4.0, "text {p:?}");
                assert!(contrast(p.weak, back) > 2.5, "weak {p:?}");
            }
            assert!(contrast(p.accent, p.window) > 2.0, "accent {p:?}");
            assert!(contrast(p.on_accent, p.accent) > 2.9, "on accent {p:?}");
        }
    }

    #[test]
    fn a_theme_put_in_the_place_of_another_is_seen() {
        let dir = std::env::temp_dir().join(format!("notation-theme-{}", config::random_hex(6)));
        let (theme, next) = (dir.join("theme"), dir.join("next"));
        for d in [&theme, &next] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(theme.join("colors.toml"), NIGHT).unwrap();
        std::fs::write(next.join("colors.toml"), "background = \"#ffffff\"\nforeground = \"#000000\"\n").unwrap();
        let (_ask, told) = follow_files(vec![dir.join("none"), theme.join("colors.toml")], Duration::from_millis(20), || {});
        let look = || told.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(look().dark);
        std::fs::remove_dir_all(&theme).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        std::fs::rename(&next, &theme).unwrap();
        let now = look();
        assert!(!now.dark && now.theme.unwrap().panel == Color32::WHITE);
        assert!(told.try_recv().is_err(), "nothing else, also while there was no theme");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_choice_wins_over_the_desktop() {
        let theme = Palette::read(NIGHT);
        let d = Desktop { theme, dark: true };
        assert_eq!(d.palette(Appearance::Desktop), theme.unwrap());
        assert_eq!(d.palette(Appearance::Light), Palette::LIGHT);
        assert_eq!(Desktop { theme: None, dark: true }.palette(Appearance::Desktop), Palette::DARK);
        assert_eq!(Desktop::default().palette(Appearance::Desktop), Palette::LIGHT);
    }
}
