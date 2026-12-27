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

/// Of titles: with serifs in the theme Leonardo.
pub fn title() -> FontFamily {
    if crate::theme::now().sepia { serif_bold() } else { bold() }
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

/// Letters a font needs to be offered: those for other scripts lack some.
const NEEDED: &str = "AZaz09àèéìòùçñöüÀÈÉ";

/// Fonts that come with the app, as few systems have any that are not much alike. All
/// under the Apache License 2.0 (`fonts/LICENSE.txt`).
const OWN: [&[u8]; 15] = [
    include_bytes!("../fonts/RobotoSlab.ttf"),
    include_bytes!("../fonts/SpecialElite-Regular.ttf"),
    include_bytes!("../fonts/ComingSoon-Regular.ttf"),
    include_bytes!("../fonts/Schoolbell-Regular.ttf"),
    include_bytes!("../fonts/JustAnotherHand-Regular.ttf"),
    include_bytes!("../fonts/PermanentMarker-Regular.ttf"),
    include_bytes!("../fonts/HomemadeApple-Regular.ttf"),
    include_bytes!("../fonts/Calligraffitti-Regular.ttf"),
    include_bytes!("../fonts/Satisfy-Regular.ttf"),
    include_bytes!("../fonts/Yellowtail-Regular.ttf"),
    include_bytes!("../fonts/Aclonica-Regular.ttf"),
    include_bytes!("../fonts/Chewy-Regular.ttf"),
    include_bytes!("../fonts/MaidenOrange-Regular.ttf"),
    include_bytes!("../fonts/Syncopate-Regular.ttf"),
    include_bytes!("../fonts/Ultra-Regular.ttf"),
];

/// Kinds of fonts, as they are listed; also their names in the catalog of texts.
pub const KINDS: [&str; 5] = ["Sans Serif", "Serif", "Monospaced", "Handwriting", "Decorative"];

/// Those of `OWN` and others whose files do not say it, or say it wrong.
const KNOWN: [(&str, usize); 32] = [
    ("Roboto Slab", 1), ("Special Elite", 2),
    ("Coming Soon", 3), ("Schoolbell", 3), ("Just Another Hand", 3), ("Permanent Marker", 3), ("Homemade Apple", 3), ("Calligraffitti", 3), ("Satisfy", 3), ("Yellowtail", 3),
    ("Aclonica", 4), ("Chewy", 4), ("Maiden Orange", 4), ("Syncopate", 4), ("Ultra", 4),
    ("Caveat", 3), ("Patrick Hand", 3), ("Comic Neue", 3), ("Comic Relief", 3), ("Comic Sans", 3), ("Dancing Script", 3), ("Pacifico", 3), ("Kalam", 3), ("Indie Flower", 3),
    ("Shadows Into Light", 3), ("Architects Daughter", 3), ("Gochi Hand", 3), ("Great Vibes", 3), ("Lobster", 4), ("Bebas", 4), ("Righteous", 4), ("Press Start", 4),
];

/// Words that tell fonts of one design apart: they look alike in a list.
const VARIANTS: [&str; 35] = [
    "Display", "Text", "Caption", "Subhead", "Headline", "Micro", "UI", "Condensed", "SemiCondensed", "ExtraCondensed", "Narrow", "Expanded", "Thin", "ExtraLight", "Light", "Medium",
    "SemiBold", "Semibold", "Bold", "ExtraBold", "Black", "Heavy", "SC", "Duo", "Duospace", "Quattro", "S", "V", "NL", "Nerd", "Font", "Propo", "Variable", "VF", "Mono",
];

/// The name of the design: `iA Writer` for `iA Writer Duo S`. Those of one kind are
/// compared, so what makes them of that kind does not count.
fn design(family: &str) -> String {
    let mut words: Vec<&str> = family.split_whitespace().collect();
    while words.len() > 1 && VARIANTS.contains(words.last().unwrap()) {
        words.pop();
    }
    words.join(" ")
}

/// Which of `KINDS` a font is, by its name and what its file says.
fn kind(family: &str, monospaced: bool, file: Option<&ttf_parser::Face>) -> usize {
    if let Some((_, kind)) = KNOWN.iter().find(|k| family.starts_with(k.0)) {
        return *kind;
    }
    let has = |parts: &[&str]| parts.iter().any(|p| family.contains(p));
    if monospaced || has(&["Mono", "Code", "Typewriter", "Courier", "Duo"]) {
        return 2;
    }
    if has(&["Handwriting", "Script", "Hand", "Brush", "Marker"]) {
        return 3;
    }
    if has(&["Sans", "Gothic", "Grotesk", "Grotesque"]) {
        return 0;
    }
    if has(&["Serif", "Slab", "Garamond", "Baskerville", "Bodoni", "Caslon", "Times", "Georgia", "Roman", "Antiqua"]) {
        return 1;
    }
    // Class of the family and PANOSE.
    let os2 = file.and_then(|f| f.raw_face().table(ttf_parser::Tag::from_bytes(b"OS/2"))).filter(|t| t.len() >= 42);
    let Some(t) = os2 else { return 0 };
    match (t[32], t[33], t[30]) {
        (3, ..) | (0, _, 10) => 3,
        (4, ..) | (0, _, 9) => 4,
        (2, 2..=10, _) => 1,
        (2, 0 | 1, 1..=5 | 7) | (0, _, 1..=5 | 7) => 1,
        _ => 0,
    }
}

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
    /// See `groups`.
    groups: Option<Vec<(&'static str, Vec<String>)>>,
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
        for font in OWN {
            db.load_font_source(Source::Binary(Arc::new(font)));
        }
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
            groups: None,
            samples: false,
            faces: HashMap::new(),
            on_pages: Default::default(),
        })
    }

    /// The fonts to choose from, by kind: those that can write the languages of the app,
    /// one of each design. Left out are those for other scripts only, which this system
    /// uses anyway where they are needed, and those made of pictures.
    pub fn groups(&mut self) -> &[(&'static str, Vec<String>)] {
        if self.groups.is_none() {
            // Listed first, as the designs of the system.
            let mut designs: std::collections::HashSet<(usize, String)> = [self.sans, self.serif, self.mono]
                .iter()
                .enumerate()
                .filter_map(|(kind, id)| Some((kind, design(&self.db.face(*id)?.families.first()?.0))))
                .collect();
            let mut families: Vec<String> = self.db.faces().filter_map(|f| f.families.first().map(|n| n.0.clone())).collect();
            // Of those of one design, the one with the shortest name.
            families.sort_by_key(|n| (n.len(), n.to_lowercase()));
            families.dedup();
            let mut groups: Vec<(&'static str, Vec<String>)> = KINDS.iter().map(|k| (*k, Vec::new())).collect();
            for family in families {
                let pictures = ["Emoji", "Symbol", "Dingbats", "Braille", "Ornaments", "Icons", "Awesome"];
                // Their letters are those of other fonts.
                if family.starts_with('.') || family.contains(" CJK ") || pictures.iter().any(|p| family.contains(p)) {
                    continue;
                }
                let Some(id) = self.face(&family, Weight::NORMAL) else { continue };
                let monospaced = self.db.face(id).is_some_and(|f| f.monospaced);
                let found = self.db.with_face_data(id, |data, index| {
                    let file = ttf_parser::Face::parse(data, index).ok()?;
                    NEEDED.chars().all(|c| file.glyph_index(c).is_some()).then(|| kind(&family, monospaced, Some(&file)))
                });
                if let Some(kind) = found.flatten() {
                    if designs.insert((kind, design(&family))) {
                        groups[kind].1.push(family);
                    }
                }
            }
            groups.iter_mut().for_each(|g| g.1.sort_by_key(|n| n.to_lowercase()));
            // Those least like the usual ones first.
            groups.sort_by_key(|g| ["Handwriting", "Decorative", "Serif", "Sans Serif"].iter().position(|k| *k == g.0).unwrap_or(usize::MAX));
            groups.retain(|g| !g.1.is_empty());
            self.groups = Some(groups);
        }
        self.groups.as_deref().unwrap_or_default()
    }

    /// Whether it is among those of `groups`.
    pub fn lists(&self, family: &str) -> bool {
        self.groups.iter().flatten().any(|g| g.1.iter().any(|f| f == family))
    }

    /// The upright face of a family nearest to a weight.
    fn face(&mut self, family: &str, weight: Weight) -> Option<fontdb::ID> {
        let db = &self.db;
        *self.faces.entry((family.to_owned(), weight.0)).or_insert_with(|| {
            let id = db.query(&Query { families: &[Family::Name(family)], weight, ..Default::default() })?;
            // Some files say the same weight of the regular and of the bold: their names do not.
            let found = db.face(id)?;
            let is_heavy = |name: &str| name.contains("Bold") || name.contains("Black");
            if weight != Weight::NORMAL || !is_heavy(&found.post_script_name) {
                return Some(id);
            }
            let plain = db.faces().find(|f| f.style == found.style && f.weight == found.weight && !is_heavy(&f.post_script_name) && f.families.iter().any(|n| n.0 == family));
            Some(plain.map_or(id, |f| f.id))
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

    /// Also writes every family listed in itself from now on, for the list of fonts.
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
            let families: Vec<String> = self.groups().iter().flat_map(|g| g.1.clone()).collect();
            for family in families {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants_are_one_design() {
        assert_eq!(design("iA Writer Duo S"), "iA Writer");
        assert_eq!(design("Noto Serif Display"), "Noto Serif");
        assert_eq!(design("Black"), "Black");
        assert_ne!(design("Noto Sans"), design("Noto Serif"));
    }

    #[test]
    fn kinds_are_told_apart() {
        for (name, kind_of) in [("Noto Sans", 0), ("Noto Serif", 1), ("Liberation Mono", 2), ("Caveat", 3), ("Ultra", 4), ("Something", 0)] {
            assert_eq!(kind(name, false, None), kind_of, "{name}");
        }
    }

    #[test]
    fn the_list_is_short_and_varied() {
        let Some(mut book) = FontBook::new() else { return };
        let groups = book.groups().to_vec();
        for (name, some) in [("Handwriting", 8), ("Decorative", 5)] {
            assert!(groups.iter().find(|g| g.0 == name).is_some_and(|g| g.1.len() >= some), "{name}");
        }
        for g in &groups {
            println!("{}: {}", g.0, g.1.join(", "));
        }
        let all: Vec<&String> = groups.iter().flat_map(|g| &g.1).collect();
        for other in ["Arabic", "Hebrew", "Syriac", "Thaana", "CJK", "Thai", "Emoji"] {
            assert!(!all.iter().any(|f| f.contains(other)), "{other}");
        }
        assert!(book.lists("Satisfy") && !book.lists("Nobody has this"));
    }
}
