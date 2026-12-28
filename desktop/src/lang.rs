//! Texts of the interface, from the catalog shared with the Apple app: the English
//! text is the key. Texts used only here are in it as `"extractionState": "manual"`.

use notation_core::Locale;
use std::collections::HashMap;
use std::sync::OnceLock;

static TEXTS: OnceLock<HashMap<String, String>> = OnceLock::new();
static LOCALE: OnceLock<Locale> = OnceLock::new();

/// Takes the language of the system, or `language` if given.
pub fn start(language: Option<&str>) {
    let system = |of: &str| ["LC_ALL", of, "LANG"].into_iter().find_map(|v| std::env::var(v).ok().filter(|v| !v.is_empty()));
    let named = |of: &str| language.map(str::to_owned).or_else(|| system(of)).unwrap_or_default();
    let name = named("LC_MESSAGES");
    let code = name.split(['_', '.', '-']).next().unwrap_or_default();
    let _ = LOCALE.set(locale_of(&name, &named("LC_NUMERIC"), &named("LC_TIME")));
    let _ = TEXTS.set(read(code));
}

/// How numbers, dates and formulas are written in tables.
pub fn locale() -> Locale {
    LOCALE.get().cloned().unwrap_or_default()
}

/// The country in the name of a locale, as `it_IT.UTF-8`, or the first one of its language.
fn country(name: &str) -> String {
    let name = name.split(['.', '@']).next().unwrap_or_default();
    let mut parts = name.split(['_', '-']);
    let language = parts.next().unwrap_or_default();
    if let Some(country) = parts.find(|p| p.len() == 2) {
        return country.to_uppercase();
    }
    let first = [("en", "US"), ("cs", "CZ"), ("da", "DK"), ("el", "GR"), ("et", "EE"), ("ja", "JP"), ("ko", "KR"), ("nb", "NO"), ("nn", "NO"), ("sl", "SI"), ("sv", "SE"), ("uk", "UA"), ("vi", "VN"), ("zh", "CN"), ("hi", "IN")];
    first.iter().find(|f| f.0 == language).map_or_else(|| if language.len() == 2 { language.to_uppercase() } else { String::new() }, |f| f.1.into())
}

/// `numbers`, `dates`: names of locales, which can be others than that of the texts.
fn locale_of(texts: &str, numbers: &str, dates: &str) -> Locale {
    let language = texts.split(['_', '.', '-', '@']).next().unwrap_or_default();
    let (decimal, group) = match country(numbers).as_str() {
        "IT" | "DE" | "ES" | "NL" | "BE" | "LU" | "DK" | "GR" | "TR" | "ID" | "VN" | "RO" | "SI" | "HR" | "RS" | "IS" | "BR" | "AR" | "CL" | "CO" => (',', '.'),
        "FR" | "SE" | "NO" | "FI" | "PL" | "CZ" | "SK" | "HU" | "UA" | "RU" | "BY" | "BG" | "EE" | "LV" | "LT" | "PT" | "AT" => (',', '\u{a0}'),
        "CH" | "LI" => ('.', '\u{2019}'),
        _ => ('.', ','),
    };
    let date = match country(dates).as_str() {
        "US" | "PH" => "m/d/y",
        "IT" | "GB" | "IE" | "FR" | "ES" | "PT" | "BR" | "AR" | "CO" | "GR" | "BE" | "AU" | "NZ" | "IN" | "VN" | "ID" | "TH" | "MY" | "SG" | "HK" | "MX" => "d/m/y",
        "DE" | "AT" | "CH" | "LI" | "LU" | "PL" | "CZ" | "SK" | "FI" | "NO" | "DK" | "RO" | "RU" | "UA" | "BY" | "BG" | "TR" | "EE" | "LV" | "HR" | "SI" | "RS" | "IS" => "d.m.y",
        "NL" | "CL" => "d-m-y",
        "JP" | "CN" | "TW" => "y/m/d",
        _ => "y-m-d",
    };
    Locale { language: if language.len() < 2 || language == "POSIX" { "en".into() } else { language.into() }, decimal, group, date: date.into() }
}

fn read(language: &str) -> HashMap<String, String> {
    let catalog: serde_json::Value = serde_json::from_str(include_str!("../../apple/Localization/Localizable.xcstrings")).expect("catalog of texts");
    let texts = catalog["strings"].as_object().expect("texts");
    // `OK` is the same everywhere.
    let same = |key: &String, t: &serde_json::Value| (t["shouldTranslate"] == false).then(|| key.clone());
    // English has only what is not said as its key: errors of the core.
    let translated = |t: &serde_json::Value| [language, "en"].iter().find_map(|l| t["localizations"][*l]["stringUnit"]["value"].as_str()).map(str::to_owned);
    let mut all: HashMap<String, String> = texts.iter().filter_map(|(key, t)| Some((key.clone(), translated(t).or_else(|| same(key, t))?))).collect();
    // Those that change with their number: its form for one is beside it.
    for (key, t) in texts {
        let forms = [language, "en"].iter().map(|l| &t["localizations"][*l]["variations"]["plural"]).find(|p| p.is_object());
        let form = |name: &str| forms?[name]["stringUnit"]["value"].as_str().map(str::to_owned);
        if let Some(other) = form("other") {
            all.entry(key.clone()).or_insert(other);
            all.extend(form("one").map(|one| (one_of(key), one)));
        }
    }
    all
}

/// Where the form of a text for one is.
fn one_of(text: &str) -> String {
    format!("{text}\u{0}one")
}

pub fn tr(text: &str) -> String {
    TEXTS.get().and_then(|t| t.get(text)).cloned().unwrap_or_else(|| text.to_owned())
}

/// With a number in the place of `%lld`.
pub fn tr_count(text: &str, n: usize) -> String {
    if let Some(one) = TEXTS.get().and_then(|t| t.get(&one_of(text))).filter(|_| n == 1) {
        return filled(one, &["1"]);
    }
    tr_args(text, &[&n.to_string()])
}

/// The shared catalog may number arguments to change their order.
/// Scan the format only, so a title containing a placeholder stays literal.
pub fn tr_args(text: &str, values: &[&str]) -> String {
    filled(&tr(text), values)
}

fn filled(format: &str, values: &[&str]) -> String {
    let mut rest = format;
    let mut out = String::new();
    let mut next = 0;
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        let numbered = after.split_once('$').and_then(|(n, tail)| Some((n.parse::<usize>().ok()?.checked_sub(1)?, tail)));
        let (index, kind) = numbered.unwrap_or((next, after));
        let tail = kind.strip_prefix('@').or_else(|| kind.strip_prefix("lld"));
        if let (Some(tail), Some(value)) = (tail, values.get(index)) {
            out.push_str(value);
            rest = tail;
            if numbered.is_none() {
                next += 1;
            }
        } else {
            out.push('%');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every text of the interface is in the catalog, translated.
    #[test]
    fn texts_are_translated() {
        let italian = read("it");
        let mut missing = Vec::new();
        for source in [include_str!("ui.rs"), include_str!("app.rs"), include_str!("tools.rs"), include_str!("settings.rs"), include_str!("secure.rs"), include_str!("actions.rs"), include_str!("dialogs.rs"), include_str!("library_ui.rs"), include_str!("page_ui.rs"), include_str!("search_ui.rs"), include_str!("desk.rs"), include_str!("home.rs"), include_str!("table_ui.rs"), include_str!("canvas/tables.rs")] {
            for call in ["tr(\"", "tr_count(\"", "tr_args(\""] {
                for part in source.split(call).skip(1) {
                    let text = part.split("\")").next().unwrap().split("\",").next().unwrap().replace("\\\"", "\"");
                    if !italian.contains_key(&text) {
                        missing.push(text);
                    }
                }
            }
        }
        for kind in crate::tools::KINDS {
            missing.extend((!italian.contains_key(kind.name())).then(|| kind.name().to_owned()));
        }
        let names = crate::config::AUTO_LOCK.iter().map(|a| a.1).chain(crate::fonts::DESIGNS.iter().map(|d| d.1));
        missing.extend(names.filter(|n| !italian.contains_key(*n)).map(str::to_owned));
        let lists = crate::dialogs::TEMPLATES.iter().map(|t| t.1).chain(crate::dialogs::LABELS.iter().map(|l| l.1)).chain(crate::dialogs::TABS.iter().map(|t| t.1));
        let lists = lists.chain(crate::folders::SYMBOLS.iter().map(|s| s.1)).chain(crate::folders::COLORS.iter().map(|c| c.1)).chain(crate::config::SORTS.iter().map(|s| s.1));
        let lists = lists.chain(crate::tools::TEXT_COLORS.iter().map(|c| c.1)).chain(crate::page_ui::NAMES.iter().copied()).chain(crate::fonts::KINDS);
        let lists = lists.chain(crate::config::EDGES.iter().map(|e| e.1)).chain(crate::theme::APPEARANCES.iter().map(|a| a.1)).chain(crate::app_icon::DRAWINGS.iter().map(|d| d.1)).chain(crate::app_icon::LOOKS.iter().map(|l| l.1));
        missing.extend(lists.filter(|n| !italian.contains_key(*n)).map(str::to_owned));
        missing.extend(crate::tools::PENS.iter().filter(|p| !italian.contains_key(p.1)).map(|p| p.1.to_owned()));
        assert!(missing.is_empty(), "not in the catalog: {missing:?}");
    }

    #[test]
    fn numbers_and_dates_are_those_of_the_country() {
        assert_eq!(locale_of("it_IT.UTF-8", "it_IT.UTF-8", "it_IT.UTF-8"), Locale::italian());
        assert_eq!(locale_of("it", "it", "it"), Locale::italian());
        // The system in English, with Italian numbers.
        let l = locale_of("en_US.UTF-8", "it_IT.UTF-8", "de_DE@euro");
        assert_eq!((l.language.as_str(), l.decimal, l.group, l.date.as_str()), ("en", ',', '.', "d.m.y"));
        assert_eq!(locale_of("C", "C", "C"), Locale::default());
        assert_eq!(locale_of("zh-Hant-TW", "", "zh-Hant-TW").date, "y/m/d");
        assert_eq!(country("de"), "DE");
    }

    /// Errors of the core say the name of the app, which is not the one in the code.
    #[test]
    fn errors_of_the_core_are_said_to_people() {
        for (language, text) in [("", "It is not a Calamo Note notebook."), ("en", "It is not a Calamo Note notebook."), ("fr", "It is not a Calamo Note notebook."), ("it", "Non è un quaderno di Calamo Note.")] {
            assert_eq!(read(language)["not a notation notebook"], text);
        }
        assert!(!read("en").contains_key("Untitled"));
    }

    #[test]
    fn one_has_a_form_of_its_own() {
        let italian = read("it");
        assert_eq!((italian["%lld rows"].as_str(), italian[&one_of("%lld rows")].as_str()), ("%lld righe", "%lld riga"));
    }

    #[test]
    fn values_take_their_places() {
        let english = read("en");
        assert_eq!(tr_args(&english["%lld of %@"], &["1", "3"]), "1 of 3");
        assert_eq!(tr_args("%2$@ %1$lld", &["2", "A %@"]), "A %@ 2");
        assert_eq!(tr_args("Notebook %lld of %lld…", &["2", "5"]), "Notebook 2 of 5…");
        assert_eq!(tr_args("Use “%@”?", &["Notes"]), "Use “Notes”?");
    }
}
