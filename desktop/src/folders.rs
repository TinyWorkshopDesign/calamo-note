//! Folders of the library: names in the notebooks' own logs, and those listed when
//! empty, with their colors and symbols, in the library beside them (docs/file-format.md).
//! What changing them takes is worked out here, and done by the app.

use crate::library::{Entry, Folder};
use notation_core::library::LibraryChange;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

/// Levels offered; deeper ones, from another version, are shown anyway.
pub const MAX_DEPTH: usize = 2;

/// Pictures a folder can have, with the names of the file format and their English names.
pub const SYMBOLS: [(&str, &str); 61] = [
    ("book", "Book"), ("school", "School"), ("science", "Science"), ("math", "Math"), ("language", "Language"),
    ("history", "History"), ("music", "Music"), ("art", "Art"), ("work", "Work"), ("home", "Home"),
    ("travel", "Travel"), ("idea", "Idea"), ("heart", "Heart"), ("star", "Star"), ("code", "Code"),
    ("sport", "Sport"), ("health", "Health"), ("food", "Food"), ("money", "Money"), ("archive", "Archive"),
    ("calendar", "Calendar"), ("tasks", "Tasks"), ("clock", "Time"), ("flag", "Flag"), ("bookmark", "Bookmark"),
    ("camera", "Photography"), ("film", "Cinema"), ("computer", "Computer"), ("mail", "Mail"), ("chat", "Messages"),
    ("mountains", "Mountains"), ("sun", "Sun"), ("weather", "Weather"), ("nature", "Nature"), ("location", "Location"),
    ("car", "Car"), ("coffee", "Coffee"), ("gift", "Gift"), ("tools", "Tools"), ("chart", "Statistics"),
    ("motocross", "Motocross"),
    ("homeAssistant", "Home Assistant"), ("wifi", "Wi-Fi"), ("bolt", "Energy"), ("gear", "Settings"), ("key", "Key"),
    ("shield", "Shield"), ("network", "Network"), ("phone", "Phone"), ("headphones", "Headphones"), ("games", "Games"),
    ("people", "People"), ("pets", "Pets"), ("shopping", "Shopping"), ("tag", "Tag"), ("documents", "Documents"),
    ("drawing", "Drawing"), ("bell", "Bell"), ("moon", "Moon"), ("flame", "Fire"), ("bike", "Bicycle"),
];

/// Colors a folder can have; the first is the app's own.
pub const COLORS: [(&str, &str); 11] = [
    ("", "Default"), ("#c0392b", "Red"), ("#d9772b", "Orange"), ("#c79a1e", "Yellow"), ("#2f8f5b", "Green"), ("#2a8c99", "Teal"),
    ("#4a55c0", "Indigo"), ("#8547a8", "Purple"), ("#d0608f", "Pink"), ("#8a6242", "Brown"), ("#66707a", "Gray"),
];

pub fn name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or_default()
}

pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(p, _)| p)
}

pub fn depth(path: &str) -> usize {
    if path.is_empty() { 0 } else { path.matches('/').count() + 1 }
}

pub fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() { name.to_owned() } else { format!("{parent}/{name}") }
}

/// The folder itself and those it is in, from the outermost.
pub fn chain(path: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in path.split('/').filter(|n| !n.is_empty()) {
        out.push(join(out.last().map_or("", |s| s.as_str()), n));
    }
    out
}

/// A name as it can be used in a path.
pub fn clean(name: &str) -> String {
    name.replace('/', "-").lines().collect::<Vec<_>>().join(" ").trim().to_owned()
}

/// The folder, or one inside it.
pub fn contains(folder: &str, other: &str) -> bool {
    other == folder || other.strip_prefix(folder).is_some_and(|r| r.starts_with('/'))
}

/// What a change of folders takes: the library, notebooks to file elsewhere, and
/// notebooks to delete.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    pub library: Vec<LibraryChange>,
    pub refile: Vec<(PathBuf, String)>,
    pub delete: Vec<PathBuf>,
}

pub struct Folders<'a> {
    pub all: &'a [Folder],
}

impl Folders<'_> {
    pub fn get(&self, path: &str) -> Option<&Folder> {
        self.all.iter().find(|f| f.path == path)
    }

    /// The one with this path, whatever the case.
    pub fn named(&self, path: &str, except: Option<&str>) -> Option<&Folder> {
        let lower = path.to_lowercase();
        self.all.iter().find(|f| Some(f.path.as_str()) != except && f.path.to_lowercase() == lower)
    }

    /// Those right inside one ("" = at the top).
    pub fn inside(&self, path: &str) -> Vec<&Folder> {
        self.all.iter().filter(|f| parent(&f.path) == path).collect()
    }

    /// Those inside one, at any level.
    pub fn descendants(&self, path: &str) -> Vec<&Folder> {
        self.all.iter().filter(|f| f.path.strip_prefix(path).is_some_and(|r| r.starts_with('/'))).collect()
    }

    /// Changes that list a folder and those it is in, where they are not yet.
    pub fn listing(&self, path: &str) -> Vec<LibraryChange> {
        chain(path)
            .into_iter()
            .filter(|p| !self.get(p).is_some_and(|f| f.listed))
            .map(|p| LibraryChange::SetFolderListed { folder: p, listed: true })
            .collect()
    }

    /// A new empty folder: its path, or that of one that already has the name.
    pub fn add(&self, name: &str, parent: &str, color: &str, symbol: &str) -> Option<(String, Vec<LibraryChange>)> {
        let clean = clean(name);
        if clean.is_empty() {
            return None;
        }
        let path = join(parent, &clean);
        if let Some(same) = self.named(&path, None) {
            return Some((same.path.clone(), Vec::new()));
        }
        let mut changes = self.listing(&path);
        changes.push(LibraryChange::SetFolderStyle { folder: path.clone(), color: color.into(), symbol: symbol.into() });
        Some((path, changes))
    }

    /// Notebooks filed in a folder ("" = none): folders stay listed when the last leaves.
    pub fn file(&self, notebooks: &[&Entry], folder: &str) -> Plan {
        let involved: BTreeSet<&str> = notebooks.iter().map(|e| e.info.folder.as_str()).chain([folder]).filter(|f| !f.is_empty()).collect();
        Plan {
            library: involved.into_iter().flat_map(|f| self.listing(f)).collect(),
            refile: notebooks.iter().filter(|e| e.info.folder != folder).map(|e| (e.dir.clone(), folder.to_owned())).collect(),
            delete: Vec::new(),
        }
    }

    /// 1: no folder inside; 2: one level of them.
    fn levels(&self, folder: &Folder) -> usize {
        let own = depth(&folder.path);
        self.descendants(&folder.path).iter().map(|f| depth(&f.path)).max().unwrap_or(own) - own + 1
    }

    /// Whether a folder can go inside another ("" = at the top).
    pub fn can_move(&self, folder: &Folder, into: &str) -> bool {
        parent(&folder.path) != into && !contains(&folder.path, into) && depth(into) + self.levels(folder) <= MAX_DEPTH
    }

    /// Whether those can all go inside a new folder.
    pub fn can_gather(&self, moved: &[&Folder]) -> bool {
        moved.iter().all(|f| self.levels(f) < MAX_DEPTH)
    }

    /// Changes a folder. A new name or place moves what is inside, deleted notebooks
    /// too; if another folder is there already, the two become one.
    pub fn change(&self, folder: &Folder, name: &str, into: &str, color: &str, symbol: &str, notebooks: &[Entry]) -> Plan {
        let clean = clean(name);
        let mut plan = Plan::default();
        if clean.is_empty() {
            return plan;
        }
        let target = join(into, &clean);
        if target == folder.path {
            if (color, symbol) != (folder.color.as_str(), folder.symbol.as_str()) {
                plan.library = self.listing(&folder.path);
                plan.library.push(LibraryChange::SetFolderStyle { folder: folder.path.clone(), color: color.into(), symbol: symbol.into() });
            }
            return plan;
        }
        if contains(&folder.path, &target) {
            return plan;
        }
        let old: Vec<&Folder> = [folder].into_iter().chain(self.descendants(&folder.path)).collect();
        let others: Vec<&Folder> = self.all.iter().filter(|f| !contains(&folder.path, &f.path)).collect();
        let mut moved: HashMap<String, String> = HashMap::new();
        let mut listed: Vec<String> = Vec::new();
        for f in old {
            let wanted = format!("{target}{}", &f.path[folder.path.len()..]);
            let same = others.iter().find(|o| o.path.to_lowercase() == wanted.to_lowercase());
            let new = same.map_or(wanted, |s| s.path.clone());
            if same.is_none() {
                let (c, s) = if f.path == folder.path { (color, symbol) } else { (f.color.as_str(), f.symbol.as_str()) };
                let missing: Vec<String> = chain(&new).into_iter().filter(|p| !listed.contains(p) && !self.get(p).is_some_and(|f| f.listed)).collect();
                for p in missing {
                    plan.library.push(LibraryChange::SetFolderListed { folder: p.clone(), listed: true });
                    listed.push(p);
                }
                plan.library.push(LibraryChange::SetFolderStyle { folder: new.clone(), color: c.into(), symbol: s.into() });
            }
            plan.library.push(LibraryChange::SetFolderListed { folder: f.path.clone(), listed: false });
            moved.insert(f.path.clone(), new);
        }
        for e in notebooks.iter().filter(|e| contains(&folder.path, &e.info.folder)) {
            let to = moved.get(&e.info.folder).cloned().unwrap_or_else(|| format!("{}{}", moved[&folder.path], &e.info.folder[folder.path.len()..]));
            plan.refile.push((e.dir.clone(), to));
        }
        plan
    }

    /// Removes folders and those inside them; their notebooks go among the deleted
    /// ones and keep their folder, which comes back with them.
    pub fn delete(&self, list: &[&Folder], notebooks: &[Entry]) -> Plan {
        let mut plan = Plan::default();
        for f in list {
            plan.library.push(LibraryChange::SetFolderListed { folder: f.path.clone(), listed: false });
            for d in self.descendants(&f.path) {
                plan.library.push(LibraryChange::SetFolderListed { folder: d.path.clone(), listed: false });
            }
        }
        let outside: BTreeSet<&str> = list.iter().map(|f| parent(&f.path)).filter(|p| !p.is_empty() && !list.iter().any(|f| contains(&f.path, p))).collect();
        plan.library.extend(outside.into_iter().flat_map(|p| self.listing(p)));
        plan.delete = notebooks.iter().filter(|e| list.iter().any(|f| contains(&f.path, &e.info.folder))).map(|e| e.dir.clone()).collect();
        plan
    }

    /// The notebooks in a folder and in those inside it.
    pub fn count<'a>(&self, folder: &str, notebooks: impl Iterator<Item = &'a Entry>) -> usize {
        notebooks.filter(|e| contains(folder, &e.info.folder)).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notation_core::notebook::NotebookInfo;

    fn folder(path: &str, listed: bool) -> Folder {
        Folder { path: path.into(), color: String::new(), symbol: String::new(), listed }
    }

    fn entry(dir: &str, folder: &str) -> Entry {
        let info = NotebookInfo {
            id: dir.into(),
            title: String::new(),
            folder: folder.into(),
            cover: Default::default(),
            created: 0,
            modified: 0,
            deleted: 0,
            expires: 0,
            favorite: false,
            pages: Vec::new(),
            can_undo: false,
            can_redo: false,
            revision: 0,
        };
        Entry { dir: dir.into(), info, vault: None, locked: false }
    }

    #[test]
    fn paths_are_taken_apart() {
        assert_eq!((name("A/B"), parent("A/B"), depth("A/B"), depth("")), ("B", "A", 2, 0));
        assert_eq!(chain("A/B/C"), ["A", "A/B", "A/B/C"]);
        assert_eq!(clean("  a/b\nc "), "a-b c");
        assert!(contains("A", "A/B") && contains("A", "A") && !contains("A", "AB"));
    }

    #[test]
    fn a_folder_is_added_once() {
        let all = [folder("School", true)];
        let f = Folders { all: &all };
        assert_eq!(f.add("school", "", "", "").unwrap(), ("School".into(), vec![]));
        let (path, changes) = f.add("Physics", "School", "#c0392b", "science").unwrap();
        assert_eq!(path, "School/Physics");
        assert_eq!(changes.len(), 2, "listed, then its look: {changes:?}");
        assert!(f.add("  ", "", "", "").is_none());
    }

    #[test]
    fn a_renamed_folder_takes_what_is_inside() {
        let all = [folder("School", true), folder("School/Physics", false), folder("Work", true)];
        let f = Folders { all: &all };
        let notebooks = [entry("/a", "School/Physics"), entry("/b", "School"), entry("/c", "Work")];
        let plan = f.change(&all[0], "Studies", "", "", "", &notebooks);
        let mut refile = plan.refile.clone();
        refile.sort();
        assert_eq!(refile, [("/a".into(), "Studies/Physics".into()), ("/b".into(), "Studies".into())]);
        assert!(plan.library.contains(&LibraryChange::SetFolderListed { folder: "School".into(), listed: false }));
        // Onto one that is there: the two become one.
        let plan = f.change(&all[0], "work", "", "", "", &notebooks);
        assert!(plan.refile.contains(&("/b".into(), "Work".into())));
        assert!(!plan.library.iter().any(|c| matches!(c, LibraryChange::SetFolderStyle { folder, .. } if folder == "Work")));
    }

    #[test]
    fn folders_go_two_levels_deep() {
        let all = [folder("A", true), folder("A/B", true), folder("C", true)];
        let f = Folders { all: &all };
        assert!(!f.can_move(&all[0], "C"), "A has a folder inside");
        assert!(f.can_move(&all[2], "A"));
        assert!(f.can_move(&all[1], ""));
        assert!(!f.can_move(&all[0], "A/B"));
    }

    #[test]
    fn deleted_folders_delete_their_notebooks() {
        let all = [folder("A", true), folder("A/B", true)];
        let f = Folders { all: &all };
        let notebooks = [entry("/a", "A/B"), entry("/b", ""), entry("/c", "A")];
        let plan = f.delete(&[&all[1]], &notebooks);
        assert_eq!(plan.delete, [PathBuf::from("/a")]);
        assert_eq!(plan.library.len(), 1, "A stays listed already: {:?}", plan.library);
        let plan = f.delete(&[&all[0]], &notebooks);
        assert_eq!(plan.delete.len(), 2);
    }
}
