//! The icon of the app among the others, chosen in the settings: the drawings of the
//! other systems (`scripts/render-app-icons.swift`) and the nib of `assets/`, light, dark
//! or in the colors of the theme. Desktops take it from the entry `install.sh` made, which is given the
//! path of a picture: with another name each time, as they remember pictures by name.

use crate::config;
use crate::theme::{self, Palette};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Drawing {
    #[default]
    Nib,
    Blueprint,
    Anime,
    Terminal,
    Ribbon,
    Page,
    Dots,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Look {
    #[default]
    Light,
    Dark,
    Theme,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppIcon {
    pub drawing: Drawing,
    pub look: Look,
}

/// With their names in the catalog of texts.
pub const DRAWINGS: [(Drawing, &str); 7] = [
    (Drawing::Nib, "Nib"),
    (Drawing::Blueprint, "Blueprint"),
    (Drawing::Anime, "Anime"),
    (Drawing::Terminal, "Terminal"),
    (Drawing::Ribbon, "Ribbon"),
    (Drawing::Page, "Page"),
    (Drawing::Dots, "Dots"),
];
pub const LOOKS: [(Look, &str); 3] = [(Look::Light, "Light"), (Look::Dark, "Dark"), (Look::Theme, "Theme Colors")];

/// As they are in the files, pixels.
const SIDE: usize = 1024;
const APP_ID: &str = "design.tinyworkshop.notation";

macro_rules! files {
    ($name:literal) => {
        [
            include_bytes!(concat!("../../apple/Notation/Assets.xcassets/", $name, ".appiconset/light.png")),
            include_bytes!(concat!("../../apple/Notation/Assets.xcassets/", $name, ".appiconset/dark.png")),
            include_bytes!(concat!("../../apple/Notation/Assets.xcassets/", $name, ".appiconset/tinted.png")),
        ]
    };
}

fn file(icon: AppIcon) -> &'static [u8] {
    let all: [&[u8]; 3] = match icon.drawing {
        Drawing::Nib => [include_bytes!("../../assets/calamo-v2/app/linux.png"), include_bytes!("../../assets/calamo-v2/app/linux-dark.png"), include_bytes!("../../assets/calamo-v2/app/linux-tinted.png")],
        Drawing::Blueprint => files!("IconBlueprint"),
        Drawing::Anime => files!("IconAnime"),
        Drawing::Terminal => files!("IconTerminal"),
        Drawing::Ribbon => files!("IconRibbon"),
        Drawing::Page => files!("IconPage"),
        Drawing::Dots => files!("IconDots"),
    };
    all[icon.look as usize]
}

/// The icon with round corners, `side` pixels wide (a part of `SIDE`): RGBA, not premultiplied.
pub fn picture(icon: AppIcon, side: usize, colors: &Palette) -> Option<Vec<u8>> {
    let mut reader = png::Decoder::new(io::Cursor::new(file(icon))).read_info().ok()?;
    let mut bytes = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut bytes).ok()?;
    let channels = info.color_type.samples();
    if (info.width as usize, info.height as usize) != (SIDE, SIDE) || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    let step = SIDE / side;
    let (back, ink) = (if colors.dark { colors.panel } else { colors.window }, colors.accent);
    let mut out = Vec::with_capacity(side * side * 4);
    for y in 0..side {
        for x in 0..side {
            let mut sum = [0u32; 3];
            for (i, j) in (0..step).flat_map(|j| (0..step).map(move |i| (i, j))) {
                let at = ((y * step + j) * SIDE + x * step + i) * channels;
                for (c, s) in sum.iter_mut().enumerate() {
                    *s += bytes[at + if channels >= 3 { c } else { 0 }] as u32;
                }
            }
            let mut rgb = sum.map(|s| (s / (step * step) as u32) as u8);
            if icon.look == Look::Theme {
                // Gray in the file, from the background to the brightest ink.
                let c = theme::mix(back, ink, ((rgb[0] as f32 / 255.0 - 0.12) / 0.62).clamp(0.0, 1.0));
                rgb = [c.r(), c.g(), c.b()];
            }
            out.extend(rgb);
            out.push((255.0 * corner(x as f32 + 0.5, y as f32 + 0.5, side as f32)).round() as u8);
        }
    }
    Some(out)
}

/// How much of the pixel is inside the round corners.
fn corner(x: f32, y: f32, side: f32) -> f32 {
    let radius = side * 0.225;
    let d = |v: f32| (radius - v).max(v - (side - radius)).max(0.0);
    (radius - d(x).hypot(d(y)) + 0.5).clamp(0.0, 1.0)
}

fn data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| config::home().join(".local/share"))
}

/// Whether the entry has a picture given by the app, and not the one it was installed with.
pub fn was_put() -> bool {
    let entry = data_dir().join("applications").join(format!("{APP_ID}.desktop"));
    let ours = format!("Icon={}", data_dir().join("notation").join("icons").display());
    fs::read_to_string(entry).is_ok_and(|t| t.lines().any(|l| l.starts_with(&ours)))
}

/// Puts the icon in the entry of the app, if it has one.
pub fn put(icon: AppIcon, colors: &Palette) -> io::Result<()> {
    put_in(&data_dir(), icon, colors)
}

fn put_in(data: &Path, icon: AppIcon, colors: &Palette) -> io::Result<()> {
    let entry = data.join("applications").join(format!("{APP_ID}.desktop"));
    let text = match fs::read_to_string(&entry) {
        Ok(t) => t,
        // Not installed: run from where it was built.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let dir = data.join("notation").join("icons");
    // The nib was drawn again: under its old name the picture made before would stay.
    let drawing = if icon.drawing == Drawing::Nib { "pennino".into() } else { format!("{:?}", icon.drawing) };
    let mut name = format!("{drawing}-{:?}", icon.look).to_lowercase();
    if icon.look == Look::Theme {
        let c = |c: egui::Color32| format!("{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
        name += &format!("-{}-{}", c(if colors.dark { colors.panel } else { colors.window }), c(colors.accent));
    }
    let path = dir.join(format!("{name}.png"));
    let line = format!("Icon={}", path.display());
    if text.lines().any(|l| l == line) && path.exists() {
        return Ok(());
    }
    fs::create_dir_all(&dir)?;
    let side = SIDE / 2;
    let pixels = picture(icon, side, colors).ok_or_else(|| io::Error::other("The icon can not be read."))?;
    // Under its name only once it is whole.
    let part = path.with_extension("part");
    let mut encoder = png::Encoder::new(io::BufWriter::new(fs::File::create(&part)?), side as u32, side as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().and_then(|mut w| w.write_image_data(&pixels))?;
    fs::rename(&part, &path)?;
    let new: String = text.lines().map(|l| if l.starts_with("Icon=") { format!("{line}\n") } else { format!("{l}\n") }).collect();
    let beside = entry.with_extension("desktop.new");
    fs::write(&beside, new)?;
    fs::rename(&beside, &entry)?;
    // Those used before.
    for old in fs::read_dir(&dir)?.flatten().map(|e| e.path()) {
        if old != path && old.extension().is_some_and(|e| e == "png") {
            let _ = fs::remove_file(old);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_can_be_drawn() {
        for (drawing, _) in DRAWINGS {
            for (look, _) in LOOKS {
                let p = picture(AppIcon { drawing, look }, 64, &Palette::dark()).unwrap();
                assert_eq!(p.len(), 64 * 64 * 4);
                assert_eq!((p[3], p[(32 * 64 + 32) * 4 + 3]), (0, 255), "round corners");
            }
        }
    }

    #[test]
    fn only_the_icon_of_the_entry_changes() {
        let data = std::env::temp_dir().join(format!("notation-icon-{}", config::random_hex(6)));
        let icon = |drawing, look| AppIcon { drawing, look };
        put_in(&data, icon(Drawing::Page, Look::Dark), &Palette::dark()).unwrap();
        assert!(!data.exists(), "not installed");
        let entry = data.join("applications").join(format!("{APP_ID}.desktop"));
        fs::create_dir_all(entry.parent().unwrap()).unwrap();
        fs::write(&entry, "[Desktop Entry]\nName=Notation\nIcon=design.tinyworkshop.notation\nExec=\"/a b\" %f\n").unwrap();
        for wanted in [icon(Drawing::Page, Look::Dark), icon(Drawing::Nib, Look::Theme)] {
            put_in(&data, wanted, &Palette::dark()).unwrap();
            let text = fs::read_to_string(&entry).unwrap();
            let path = text.lines().find_map(|l| l.strip_prefix("Icon=")).unwrap().to_owned();
            assert_eq!(text, format!("[Desktop Entry]\nName=Notation\nIcon={path}\nExec=\"/a b\" %f\n"));
            assert!(Path::new(&path).exists());
            assert_eq!(fs::read_dir(data.join("notation/icons")).unwrap().count(), 1);
        }
        fs::remove_dir_all(data).unwrap();
    }
}
