//! The colors of the interface: those of the desktop's theme, or of one chosen in the
//! settings. Omarchy keeps the theme in use as a list of colors; it is looked at while the
//! app runs, so that the window changes with everything else.
//!
//! Every palette is made the same way, from a background, a text and an accent.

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
    Gruvbox,
    Catppuccin,
    Nord,
    TokyoNight,
    Everforest,
    /// Warm paper and sepia.
    Leonardo,
}

/// With their names in the catalog of texts.
pub const APPEARANCES: [(Appearance, &str); 9] = [
    (Appearance::Desktop, "System"),
    (Appearance::Light, "Apple Light"),
    (Appearance::Dark, "Apple Dark"),
    (Appearance::Leonardo, "Leonardo"),
    (Appearance::Gruvbox, "Gruvbox"),
    (Appearance::Catppuccin, "Catppuccin"),
    (Appearance::Nord, "Nord"),
    (Appearance::TokyoNight, "Tokyo Night"),
    (Appearance::Everforest, "Everforest"),
];

/// Corners of buttons and fields, and of what floats over the rest.
pub const CORNER: u8 = 5;
pub const BIG_CORNER: u8 = 8;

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
    /// Behind what is chosen, whose text is in the accent.
    pub tint: Color32,
    /// Titles with serifs, and sepia first among the inks.
    pub sepia: bool,
}

const BLUE: Color32 = Color32::from_rgb(0x0A, 0x84, 0xFF);

const fn c(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

impl Palette {
    pub fn light() -> Palette {
        Palette { weak: c(0x535b65), ..Palette::of(c(0xfcfbf8), c(0x1e2833), c(0x00675e)) }
    }

    pub fn dark() -> Palette {
        Palette { weak: c(0xb1bbd4), ..Palette::of(c(0x191c25), c(0xe0e6fc), c(0x94c5ff)) }
    }

    /// The theme chosen; None: that of the desktop.
    fn named(which: Appearance) -> Option<Palette> {
        let (back, text, accent) = match which {
            Appearance::Desktop => return None,
            Appearance::Light => return Some(Palette::light()),
            Appearance::Dark => return Some(Palette::dark()),
            Appearance::Gruvbox => (0x282828, 0xd4be98, 0x7daea3),
            Appearance::Catppuccin => (0x1e1e2e, 0xcdd6f4, 0x89b4fa),
            Appearance::Nord => (0x2e3440, 0xd8dee9, 0x81a1c1),
            Appearance::TokyoNight => (0x1a1b26, 0xa9b1d6, 0x7aa2f7),
            Appearance::Everforest => (0x2d353b, 0xd3c6aa, 0x7fbbb3),
            Appearance::Leonardo => (0xf9efd8, 0x442810, 0x783714),
        };
        let p = Palette::of(c(back), c(text), c(accent));
        Some(Palette { sepia: which == Appearance::Leonardo, ..p })
    }

    /// Made of the background, the text and the accent of a theme: the shades between
    /// them are always there to be told apart, whatever else the theme has.
    fn of(back: Color32, text: Color32, accent: Color32) -> Palette {
        // The farthest of the two, for themes with little contrast.
        let end = if luminance(back) < 0.18 { Color32::WHITE } else { Color32::BLACK };
        let text = readable(text, back, end, 6.5);
        let dark = luminance(back) < luminance(text);
        let accent = readable(accent, back, text, 2.5);
        let shade = |t| mix(back, text, t);
        Palette {
            dark,
            back: shade(0.11),
            panel: back,
            sidebar: shade(0.06),
            window: shade(0.04),
            card: shade(0.08),
            field: shade(0.06),
            border: shade(0.19),
            button: shade(0.09),
            hover: shade(0.14),
            active: shade(0.2),
            text,
            weak: readable(shade(0.68), back, text, 4.5),
            accent,
            on_accent: if contrast(back, accent) >= 4.0 { back } else { ink_on(accent) },
            tint: mix(back, accent, 0.13),
            sepia: false,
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
            state.corner_radius = CORNER.into();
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
pub fn contrast(a: Color32, b: Color32) -> f32 {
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
    static NOW: Cell<Palette> = Cell::new(Palette::light());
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
        Palette::named(wanted).or(self.theme).unwrap_or_else(|| if self.dark { Palette::dark() } else { Palette::light() })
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
        assert_eq!(p.on_accent, p.panel);
        // Half written, or something else.
        assert_eq!(Palette::read("background = \"#1a1b26\"\nforegr"), None);
        assert_eq!(Palette::read("background = \"red\"\nforeground = \"#zzzzzz\""), None);
        assert_eq!(hex("#ééé"), None);
    }

    #[test]
    fn everything_can_be_read_in_any_theme() {
        let c = |t: &str| hex(t).unwrap();
        let mut all: Vec<Palette> = APPEARANCES.iter().filter_map(|a| Palette::named(a.0)).collect();
        assert_eq!(all.len(), APPEARANCES.len() - 1);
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
            assert!(contrast(p.accent, p.tint) > 2.0, "chosen {p:?}");
            assert!(contrast(p.on_accent, p.accent) > 2.9, "on accent {p:?}");
        }
    }

    #[test]
    fn themes_keep_their_colors() {
        for (which, back, text, accent) in [
            (Appearance::Light, "#fcfbf8", "#1e2833", "#00675e"),
            (Appearance::Dark, "#191c25", "#e0e6fc", "#94c5ff"),
            (Appearance::Gruvbox, "#282828", "#d4be98", "#7daea3"),
            (Appearance::Catppuccin, "#1e1e2e", "#cdd6f4", "#89b4fa"),
            (Appearance::Nord, "#2e3440", "#d8dee9", "#81a1c1"),
            (Appearance::TokyoNight, "#1a1b26", "#a9b1d6", "#7aa2f7"),
            (Appearance::Everforest, "#2d353b", "#d3c6aa", "#7fbbb3"),
            (Appearance::Leonardo, "#f9efd8", "#442810", "#783714"),
        ] {
            let p = Desktop { theme: Palette::read(NIGHT), dark: true }.palette(which);
            assert_eq!((p.panel, p.text, p.accent), (hex(back).unwrap(), hex(text).unwrap(), hex(accent).unwrap()), "{which:?}");
            assert_eq!(p.sepia, which == Appearance::Leonardo);
        }
        // As settings of earlier versions have them.
        for (name, which) in [("desktop", Appearance::Desktop), ("light", Appearance::Light), ("dark", Appearance::Dark)] {
            assert_eq!(serde_json::from_str::<Appearance>(&format!("\"{name}\"")).unwrap(), which);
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
        assert_eq!(d.palette(Appearance::Light), Palette::light());
        assert_eq!(Desktop { theme: None, dark: true }.palette(Appearance::Desktop), Palette::dark());
        assert_eq!(Desktop::default().palette(Appearance::Desktop), Palette::light());
    }
}
