//! The fonts of the system: for the interface and the folders, as chosen in the settings,
//! and for what is on pages and covers, which keep their own.

use crate::config::Fonts;
use egui::{FontData, FontDefinitions, FontFamily};
use fontdb::{Database, Family, Query, Source, Weight};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Of the interface, semibold; `Proportional` is the regular one.
pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

/// Of the names of folders.
pub fn folders() -> FontFamily {
    FontFamily::Name("folders".into())
}

pub fn folders_bold() -> FontFamily {
    FontFamily::Name("folders bold".into())
}

/// The system's, for text on pages and titles on covers.
pub fn sans() -> FontFamily {
    FontFamily::Name("sans".into())
}

pub fn sans_bold() -> FontFamily {
    FontFamily::Name("sans bold".into())
}

pub fn serif() -> FontFamily {
    FontFamily::Name("serif".into())
}

pub fn serif_bold() -> FontFamily {
    FontFamily::Name("serif bold".into())
}

pub fn mono_bold() -> FontFamily {
    FontFamily::Name("mono bold".into())
}

fn page_family(family: &str, bold: bool) -> FontFamily {
    FontFamily::Name(format!("page {family}{}", if bold { " bold" } else { "" }).into())
}

/// Of text on pages: the designs of the system, or a family once `FontBook::use_family`
/// was given it (others are the system's).
pub fn of_text(font: &str, bold: bool, loaded: &std::collections::BTreeSet<String>) -> FontFamily {
    match (font, bold) {
        ("" | "rounded" | "interface", false) => sans(),
        ("" | "rounded" | "interface", true) => sans_bold(),
        ("serif", false) => serif(),
        ("serif", true) => serif_bold(),
        ("monospaced", false) => FontFamily::Monospace,
        ("monospaced", true) => mono_bold(),
        (family, bold) if loaded.contains(family) => page_family(family, bold),
        (_, false) => sans(),
        (_, true) => sans_bold(),
    }
}

/// A family written in itself, in the list of fonts: once `FontBook::add_samples` was called.
pub fn sample(family: &str) -> FontFamily {
    FontFamily::Name(format!("sample {family}").into())
}

/// Families with Chinese and Japanese characters: the first found is used for
/// what the main font lacks.
const EASTERN: [&str; 8] = [
    "Noto Sans CJK JP", "Noto Sans JP", "Source Han Sans JP", "Source Han Sans", "IPAGothic", "VL Gothic", "Hiragino Sans", "Droid Sans Fallback",
];
const EASTERN_SERIF: [&str; 5] = ["Noto Serif CJK JP", "Noto Serif JP", "Source Han Serif JP", "IPAMincho", "Hiragino Mincho ProN"];

/// Families that read well in short labels, from plain to handwritten: those of them
/// that are installed are offered first.
const SUGGESTED: [&str; 20] = [
    "Inter", "Cantarell", "Noto Sans", "Ubuntu", "Fira Sans", "Source Sans 3", "Open Sans", "IBM Plex Sans", "Lato", "Roboto",
    "Noto Serif", "Merriweather", "Source Serif 4", "EB Garamond", "Libertinus Serif", "IBM Plex Serif", "Courier Prime", "Comic Neue", "Caveat", "Patrick Hand",
];

/// The design of the system for `""`, `serif` and `monospaced`.
pub const DESIGNS: [(&str, &str); 3] = [("", "System"), ("serif", "System Serif"), ("monospaced", "System Monospaced")];

pub struct FontBook {
    db: Database,
    sans: fontdb::ID,
    strong: fontdb::ID,
    serif: fontdb::ID,
    serif_strong: fontdb::ID,
    mono: fontdb::ID,
    mono_strong: fontdb::ID,
    eastern: Option<fontdb::ID>,
    eastern_serif: Option<fontdb::ID>,
    data: BTreeMap<String, Arc<FontData>>,
    /// Every family, by name, without those made of pictures.
    pub families: Vec<String>,
    pub suggested: Vec<String>,
    samples: bool,
    faces: HashMap<(String, u16), Option<fontdb::ID>>,
    /// Families of text on pages, given to egui.
    pub on_pages: std::collections::BTreeSet<String>,
}

fn sans_names() -> [Family<'static>; 5] {
    [Family::SansSerif, Family::Name("Noto Sans"), Family::Name("Liberation Sans"), Family::Name("DejaVu Sans"), Family::Name("Helvetica")]
}

fn serif_names() -> [Family<'static>; 5] {
    [Family::Serif, Family::Name("Noto Serif"), Family::Name("Liberation Serif"), Family::Name("DejaVu Serif"), Family::Name("Times")]
}

fn mono_names() -> [Family<'static>; 3] {
    [Family::Monospace, Family::Name("Noto Sans Mono"), Family::Name("Liberation Mono")]
}

impl FontBook {
    /// None if the system has no fonts at all.
    pub fn new() -> Option<FontBook> {
        let mut db = Database::new();
        db.load_system_fonts();
        let find = |db: &Database, families: &[Family], weight| db.query(&Query { families, weight, ..Default::default() });
        // Any upright font, if those asked for are not there.
        let any = db.faces().find(|f| f.style == fontdb::Style::Normal && f.weight == Weight::NORMAL).map(|f| f.id);
        let sans = find(&db, &sans_names(), Weight::NORMAL).or(any)?;
        let strong = find(&db, &sans_names(), Weight::SEMIBOLD).unwrap_or(sans);
        let serif = find(&db, &serif_names(), Weight::NORMAL).unwrap_or(sans);
        let serif_strong = find(&db, &serif_names(), Weight::SEMIBOLD).unwrap_or(serif);
        let mono = find(&db, &mono_names(), Weight::NORMAL).unwrap_or(sans);
        let mono_strong = find(&db, &mono_names(), Weight::BOLD).unwrap_or(mono);
        let named = |db: &Database, names: &[&str]| names.iter().find_map(|n| find(db, &[Family::Name(n)], Weight::NORMAL));
        let eastern = named(&db, &EASTERN);
        let eastern_serif = named(&db, &EASTERN_SERIF).or(eastern);
        let pictures = ["Emoji", "Symbol", "Dingbats", "Braille", "Ornaments", "Icons", "Awesome", "Nerd Font"];
        let mut families: Vec<String> = db
            .faces()
            .filter_map(|f| f.families.first().map(|n| n.0.clone()))
            .filter(|n| !n.starts_with('.') && !pictures.iter().any(|p| n.contains(p)))
            .collect();
        families.sort_by_key(|n| n.to_lowercase());
        families.dedup();
        let suggested = SUGGESTED.iter().filter(|s| families.iter().any(|f| f == *s)).map(|s| s.to_string()).collect();
        Some(FontBook {
            db,
            sans,
            strong,
            serif,
            serif_strong,
            mono,
            mono_strong,
            eastern,
            eastern_serif,
            data: BTreeMap::new(),
            families,
            suggested,
            samples: false,
            faces: HashMap::new(),
            on_pages: Default::default(),
        })
    }

    /// The upright face of a family nearest to a weight.
    fn face(&mut self, family: &str, weight: Weight) -> Option<fontdb::ID> {
        let db = &self.db;
        *self.faces.entry((family.to_owned(), weight.0)).or_insert_with(|| {
            db.query(&Query { families: &[Family::Name(family)], weight, ..Default::default() })
        })
    }

    /// Regular and semibold of a choice of the settings.
    fn chosen(&mut self, choice: &str) -> (fontdb::ID, fontdb::ID) {
        match choice {
            "" => (self.sans, self.strong),
            "serif" => (self.serif, self.serif_strong),
            "monospaced" => (self.mono, self.mono_strong),
            family => match self.face(family, Weight::NORMAL) {
                Some(regular) => (regular, self.face(family, Weight::SEMIBOLD).unwrap_or(regular)),
                // Not on this system (any more).
                None => (self.sans, self.strong),
            },
        }
    }

    fn name_of(&mut self, id: fontdb::ID) -> Option<String> {
        let name = format!("{id}");
        if !self.data.contains_key(&name) {
            self.data.insert(name.clone(), Arc::new(data(&mut self.db, id)?));
        }
        Some(name)
    }

    /// Also writes every family in itself from now on, for the list of fonts.
    pub fn add_samples(&mut self) {
        self.samples = true;
    }

    pub fn has_samples(&self) -> bool {
        self.samples
    }

    /// A family of text on a page: true if it is new here and installed, and the
    /// fonts must be given again.
    pub fn use_family(&mut self, family: &str) -> bool {
        if matches!(family, "" | "serif" | "rounded" | "monospaced" | "interface") || self.on_pages.contains(family) {
            return false;
        }
        if self.face(family, Weight::NORMAL).is_none() {
            return false;
        }
        self.on_pages.insert(family.to_owned());
        true
    }

    /// The main face of text on pages in this font, as it is in its file (for documents).
    pub fn face_of_text(&mut self, font: &str, bold: bool) -> Option<Arc<FontData>> {
        let id = match (font, bold) {
            ("" | "rounded" | "interface", false) => self.sans,
            ("" | "rounded" | "interface", true) => self.strong,
            ("serif", false) => self.serif,
            ("serif", true) => self.serif_strong,
            ("monospaced", false) => self.mono,
            ("monospaced", true) => self.mono_strong,
            (family, bold) => match self.face(family, if bold { Weight::BOLD } else { Weight::NORMAL }).or_else(|| self.face(family, Weight::NORMAL)) {
                Some(id) => id,
                None if bold => self.strong,
                None => self.sans,
            },
        };
        let name = self.name_of(id)?;
        self.data.get(&name).cloned()
    }

    /// What egui is given, for these choices.
    pub fn definitions(&mut self, fonts: &Fonts) -> FontDefinitions {
        let (regular, strong) = self.chosen(&fonts.interface);
        let (folder, folder_strong) = self.chosen(fonts.of_folders());
        let mut out: Vec<(FontFamily, Vec<Option<fontdb::ID>>)> = vec![
            (FontFamily::Proportional, vec![Some(regular), Some(self.sans), self.eastern]),
            (bold(), vec![Some(strong), Some(self.strong), self.eastern]),
            (folders(), vec![Some(folder), Some(self.sans), self.eastern]),
            (folders_bold(), vec![Some(folder_strong), Some(self.strong), self.eastern]),
            (sans(), vec![Some(self.sans), self.eastern]),
            (sans_bold(), vec![Some(self.strong), self.eastern]),
            (serif(), vec![Some(self.serif), self.eastern_serif]),
            (serif_bold(), vec![Some(self.serif_strong), self.eastern_serif]),
            (FontFamily::Monospace, vec![Some(self.mono), self.eastern]),
            (mono_bold(), vec![Some(self.mono_strong), self.eastern]),
        ];
        for family in self.on_pages.clone() {
            let regular = self.face(&family, Weight::NORMAL);
            let strong = self.face(&family, Weight::BOLD).or(regular);
            out.push((page_family(&family, false), vec![regular, Some(self.sans), self.eastern]));
            out.push((page_family(&family, true), vec![strong, Some(self.strong), self.eastern]));
        }
        if self.samples {
            for family in self.families.clone() {
                let face = self.face(&family, Weight::NORMAL);
                out.push((sample(&family), vec![face, Some(self.sans), self.eastern]));
            }
            for (choice, _) in DESIGNS {
                let face = self.chosen(choice).0;
                out.push((sample(choice), vec![Some(face), Some(self.sans), self.eastern]));
            }
        }
        let mut defs = FontDefinitions::empty();
        for (family, faces) in out {
            let mut names: Vec<String> = Vec::new();
            for id in faces.into_iter().flatten() {
                if let Some(name) = self.name_of(id).filter(|n| !names.contains(n)) {
                    names.push(name);
                }
            }
            defs.families.insert(family, names);
        }
        defs.font_data = self.data.clone();
        defs
    }
}

/// The font as it is in its file: fonts of eastern languages are large, and only the
/// parts in use are read.
fn data(db: &mut Database, id: fontdb::ID) -> Option<FontData> {
    let (Source::File(_) | Source::SharedFile(..) | Source::Binary(_)) = db.face_source(id)?.0;
    // SAFETY: fonts of the system are replaced when they are updated, not written over.
    let (shared, index) = unsafe { db.make_shared_face_data(id)? };
    // Kept as long as the app runs, as the fonts are.
    let bytes: &'static [u8] = (**Box::leak(Box::new(shared))).as_ref();
    let mut data = FontData::from_static(bytes);
    data.index = index;
    Some(data)
}
