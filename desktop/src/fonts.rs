//! The fonts of the system, for the interface and for the titles on covers.

use egui::{FontData, FontDefinitions, FontFamily};
use fontdb::{Database, Family, Query, Source, Weight};
use std::sync::Arc;

pub fn serif() -> FontFamily {
    FontFamily::Name("serif".into())
}

pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

/// Families with Chinese and Japanese characters: the first found is used for
/// what the main font lacks.
const EASTERN: [&str; 8] = [
    "Noto Sans CJK JP", "Noto Sans JP", "Source Han Sans JP", "Source Han Sans", "IPAGothic", "VL Gothic", "Hiragino Sans", "Droid Sans Fallback",
];
const EASTERN_SERIF: [&str; 5] = ["Noto Serif CJK JP", "Noto Serif JP", "Source Han Serif JP", "IPAMincho", "Hiragino Mincho ProN"];

/// None if the system has no fonts at all.
pub fn load() -> Option<FontDefinitions> {
    let mut db = Database::new();
    db.load_system_fonts();
    let mut fonts = FontDefinitions::empty();
    let find = |db: &Database, families: &[Family], weight| db.query(&Query { families, weight, ..Default::default() });
    // Any upright font, if those asked for are not there.
    let any = db.faces().find(|f| f.style == fontdb::Style::Normal && f.weight == Weight::NORMAL).map(|f| f.id);
    let sans = find(&db, &[Family::SansSerif, Family::Name("Noto Sans"), Family::Name("Liberation Sans"), Family::Name("DejaVu Sans"), Family::Name("Helvetica")], Weight::NORMAL).or(any)?;
    let strong = find(&db, &[Family::SansSerif, Family::Name("Noto Sans"), Family::Name("Liberation Sans"), Family::Name("DejaVu Sans"), Family::Name("Helvetica")], Weight::SEMIBOLD).unwrap_or(sans);
    let serif_face = find(&db, &[Family::Serif, Family::Name("Noto Serif"), Family::Name("Liberation Serif"), Family::Name("DejaVu Serif"), Family::Name("Times")], Weight::SEMIBOLD).unwrap_or(sans);
    let mono = find(&db, &[Family::Monospace, Family::Name("Noto Sans Mono"), Family::Name("Liberation Mono")], Weight::NORMAL).unwrap_or(sans);
    let named = |db: &Database, names: &[&str]| names.iter().find_map(|n| find(db, &[Family::Name(n)], Weight::NORMAL));
    let eastern = named(&db, &EASTERN);
    let eastern_serif = named(&db, &EASTERN_SERIF).or(eastern);
    for (family, faces) in [
        (FontFamily::Proportional, [Some(sans), eastern]),
        (bold(), [Some(strong), eastern]),
        (serif(), [Some(serif_face), eastern_serif]),
        (FontFamily::Monospace, [Some(mono), eastern]),
    ] {
        let mut names = Vec::new();
        for id in faces.into_iter().flatten() {
            let name = format!("{id}");
            if !fonts.font_data.contains_key(&name) {
                let Some(data) = data(&mut db, id) else { continue };
                fonts.font_data.insert(name.clone(), Arc::new(data));
            }
            names.push(name);
        }
        fonts.families.insert(family, names);
    }
    Some(fonts)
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
