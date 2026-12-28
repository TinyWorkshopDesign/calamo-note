//! Texts of the interface, from the catalog shared with the Apple app: the English
//! text is the key. Texts used only here are in it as `"extractionState": "manual"`.

use std::collections::HashMap;
use std::sync::OnceLock;

static TEXTS: OnceLock<HashMap<String, String>> = OnceLock::new();

/// Takes the language of the system, or `language` if given.
pub fn start(language: Option<&str>) {
    let system = || ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(|v| std::env::var(v).ok().filter(|v| !v.is_empty()));
    let name = language.map(str::to_owned).or_else(system).unwrap_or_default();
    let code = name.split(['_', '.', '-']).next().unwrap_or_default();
    let _ = TEXTS.set(read(code));
}

fn read(language: &str) -> HashMap<String, String> {
    let catalog: serde_json::Value = serde_json::from_str(include_str!("../../apple/Localization/Localizable.xcstrings")).expect("catalog of texts");
    let texts = catalog["strings"].as_object().expect("texts");
    // `OK` is the same everywhere.
    let same = |key: &String, t: &serde_json::Value| (t["shouldTranslate"] == false).then(|| key.clone());
    // English has only what is not said as its key: errors of the core.
    let translated = |t: &serde_json::Value| [language, "en"].iter().find_map(|l| t["localizations"][*l]["stringUnit"]["value"].as_str()).map(str::to_owned);
    texts.iter().filter_map(|(key, t)| Some((key.clone(), translated(t).or_else(|| same(key, t))?))).collect()
}

pub fn tr(text: &str) -> String {
    TEXTS.get().and_then(|t| t.get(text)).cloned().unwrap_or_else(|| text.to_owned())
}

/// With a number in the place of `%lld`.
pub fn tr_count(text: &str, n: usize) -> String {
    tr_args(text, &[&n.to_string()])
}

/// The shared catalog may number arguments to change their order.
/// Scan the format only, so a title containing a placeholder stays literal.
pub fn tr_args(text: &str, values: &[&str]) -> String {
    let format = tr(text);
    let mut rest = format.as_str();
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
        for source in [include_str!("ui.rs"), include_str!("app.rs"), include_str!("tools.rs"), include_str!("settings.rs"), include_str!("secure.rs"), include_str!("actions.rs"), include_str!("dialogs.rs"), include_str!("library_ui.rs"), include_str!("page_ui.rs"), include_str!("search_ui.rs"), include_str!("desk.rs"), include_str!("home.rs")] {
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

    /// Errors of the core say the name of the app, which is not the one in the code.
    #[test]
    fn errors_of_the_core_are_said_to_people() {
        for (language, text) in [("", "It is not a Calamo Note notebook."), ("en", "It is not a Calamo Note notebook."), ("fr", "It is not a Calamo Note notebook."), ("it", "Non è un quaderno di Calamo Note.")] {
            assert_eq!(read(language)["not a notation notebook"], text);
        }
        assert!(!read("en").contains_key("Untitled"));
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
