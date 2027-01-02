//! What is remembered between launches, in `$XDG_CONFIG_HOME/notation/settings.json`.

use crate::tools::Tools;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// Names the logs written by this installation (docs/file-format.md).
    pub device: String,
    /// The computer `device` was chosen on: see `this_machine`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub machine: String,
    /// Folder of the notebooks; none until it is chosen.
    pub library: Option<PathBuf>,
    pub tools: Tools,
    pub drawing: Drawing,
    pub fonts: Fonts,
    pub look: Look,
    pub secure: Secure,
    pub updates: Updates,
    pub list: List,
    pub desk: Desk,
}

/// Order of the notebooks in the list; folders are always by name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sort {
    #[default]
    Modified,
    Created,
    Title,
}

/// With their names in the catalog of texts.
pub const SORTS: [(Sort, &str); 3] = [(Sort::Modified, "Last Modified"), (Sort::Created, "Date Created"), (Sort::Title, "Title")];

/// How the library was left, and what this computer remembers of it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct List {
    pub sort: Sort,
    /// When notebooks were last opened here, by the name of their package (seconds).
    pub opened: std::collections::BTreeMap<String, f64>,
    /// When folders were shown, made or given something, by their path.
    pub opened_folders: std::collections::BTreeMap<String, f64>,
    /// When this computer first saw a notebook expire, by id and deletion time.
    pub expired: std::collections::BTreeMap<String, f64>,
    /// Folders of the sidebar shown without those inside.
    pub closed: Vec<String>,
    /// Of the cover proposed for the next notebook.
    pub next_cover: usize,
    /// The page (its id) a notebook was left at, by the name of its package. Not of secure ones.
    pub pages: std::collections::BTreeMap<String, String>,
}

/// The side of the window the tools are at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Edge {
    Left,
    Right,
    Top,
    #[default]
    Bottom,
}

/// With their names in the catalog of texts.
pub const EDGES: [(Edge, &str); 4] = [(Edge::Left, "Left"), (Edge::Right, "Right"), (Edge::Top, "At the Top"), (Edge::Bottom, "At the Bottom")];

impl Edge {
    pub fn is_vertical(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }
}

/// What is around the pages of a notebook, as it was left.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Desk {
    pub tools: Edge,
    /// The cover and the pages, beside the one in sight.
    pub pages: bool,
}

impl Default for Desk {
    fn default() -> Desk {
        Desk { tools: Edge::Bottom, pages: true }
    }
}

/// How pens, the mouse and fingers write: the Drawing menu of a notebook.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Drawing {
    /// Held still at the end, a stroke becomes a clean shape.
    pub shapes: bool,
    /// The tip of the tool under the pointer.
    pub hover: bool,
    /// One finger writes; two scroll and zoom.
    pub finger_draws: bool,
    /// Back to the last pen once the eraser was used.
    pub auto_deselect_eraser: bool,
}

impl Default for Drawing {
    fn default() -> Drawing {
        Drawing { shapes: true, hover: true, finger_draws: false, auto_deselect_eraser: false }
    }
}

/// Typefaces of the interface: `""` the system's, `serif`, `monospaced`, or the name of a
/// family. Folders can also have `interface`, whatever that has.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Fonts {
    pub interface: String,
    pub folders: String,
}

/// Colors of the interface, and the icon among those of the other apps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Look {
    pub appearance: crate::theme::Appearance,
    pub icon: crate::app_icon::AppIcon,
}

pub const SAME_AS_INTERFACE: &str = "interface";

impl Default for Fonts {
    fn default() -> Fonts {
        Fonts { interface: "monospaced".into(), folders: SAME_AS_INTERFACE.into() }
    }
}

impl Fonts {
    /// Of the folders, as it is to be drawn.
    pub fn of_folders(&self) -> &str {
        if self.folders == SAME_AS_INTERFACE { &self.interface } else { &self.folders }
    }
}

/// The vault in use, kept here: without it a password chosen before there is any
/// secure notebook would be forgotten at the first lock.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KnownVault {
    pub id: String,
    /// Opens with the password alone (`vault::lock_of`).
    pub lock: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Secure {
    pub vault: Option<KnownVault>,
    /// Seconds after the window is left until secure notes lock by themselves.
    pub auto_lock: u32,
}

/// Choices of `auto_lock`, with their names in the catalog of texts.
pub const AUTO_LOCK: [(u32, &str); 5] =
    [(0, "Immediately"), (60, "After 1 minute"), (300, "After 5 minutes"), (900, "After 15 minutes"), (3600, "After 1 hour")];

impl Default for Secure {
    /// As on the Mac: another app is often used beside the note that is open.
    fn default() -> Secure {
        Secure { vault: None, auto_lock: 300 }
    }
}

/// Automatic and manual update check preferences.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Updates {
    /// Checks GitHub once a day for a newer version.
    pub automatic: bool,
    /// Unix timestamp (seconds) of the last successful check; 0 until checked.
    pub last_checked: u64,
    /// Release tag whose banner was dismissed in the library.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub dismissed: String,
}

impl Default for Updates {
    fn default() -> Updates {
        Updates { automatic: true, last_checked: 0, dismissed: String::new() }
    }
}

pub struct Config {
    dir: PathBuf,
    pub settings: Settings,
    saved: Settings,
    /// Held as long as the app runs.
    _lock: fs::File,
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

pub fn random_hex(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    getrandom::fill(&mut b).expect("random numbers");
    b.iter().map(|b| format!("{b:02x}")).collect()
}

/// Tells this computer from others, "" if the system has no name for it. Settings are
/// copied from one to another, with the rest of a home folder or kept in sync, and two
/// computers that write the same logs lose what one of them wrote. Not the id of the
/// system itself, which is not to be given away.
fn this_machine() -> String {
    let id = fs::read_to_string("/etc/machine-id").unwrap_or_default();
    if id.trim().is_empty() { String::new() } else { scrambled(id.trim()) }
}

/// FNV-1a, which is the same everywhere and forever.
fn scrambled(id: &str) -> String {
    let mix = |h: u64, b: u8| (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
    format!("{:016x}", "notation:".bytes().chain(id.bytes()).fold(0xcbf29ce484222325, mix))
}

/// A version 4 UUID, as the ids of notebooks are.
pub fn uuid() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("random numbers");
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|v| format!("{v:02X}")).collect();
    [&h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]].join("-")
}

impl Config {
    pub fn recovery_dir(&self) -> PathBuf {
        self.dir.join("recovery")
    }

    /// `dir`: another place than the usual one.
    pub fn open(dir: Option<PathBuf>) -> io::Result<Config> {
        Config::open_on(&this_machine(), dir)
    }

    fn open_on(machine: &str, dir: Option<PathBuf>) -> io::Result<Config> {
        let dir = dir.unwrap_or_else(|| {
            let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
            base.unwrap_or_else(|| home().join(".config")).join("notation")
        });
        fs::create_dir_all(&dir)?;
        // Two at once would write to the same log.
        let lock = fs::File::create(dir.join("lock"))?;
        lock.try_lock().map_err(|_| io::Error::new(io::ErrorKind::ResourceBusy, "Calamo Note is already open."))?;
        let settings = match fs::read(dir.join("settings.json")) {
            // Not replaced with new ones: the name of this device would be lost.
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| io::Error::other(format!("{}: {e}", dir.join("settings.json").display())))?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Settings::default(),
            Err(e) => return Err(e),
        };
        let mut config = Config { dir, saved: Settings::default(), settings, _lock: lock };
        let settings = &mut config.settings;
        let is_copy = !machine.is_empty() && !settings.machine.is_empty() && settings.machine != machine;
        if settings.device.is_empty() || is_copy {
            settings.device = random_hex(8);
        }
        if !machine.is_empty() {
            settings.machine = machine.to_owned();
        }
        config.save()?;
        Ok(config)
    }

    /// Switch only if the new path can be saved.
    pub fn select_library(&mut self, root: &Path) -> io::Result<()> {
        let previous = self.settings.library.replace(root.to_owned());
        if let Err(error) = self.save() {
            self.settings.library = previous;
            return Err(error);
        }
        Ok(())
    }

    /// Writes the settings if they changed.
    pub fn save(&mut self) -> io::Result<()> {
        if self.settings == self.saved {
            return Ok(());
        }
        let (new, path) = (self.dir.join("settings.json.new"), self.dir.join("settings.json"));
        let bytes = serde_json::to_vec_pretty(&self.settings)?;
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        use std::io::Write;
        let mut file = options.open(&new)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&new, &path)?;
        self.saved = self.settings.clone();
        Ok(())
    }
}

/// `~` for the home folder, to show a path or to read one that was typed.
pub fn short(path: &Path) -> String {
    match path.strip_prefix(home()) {
        Ok(rest) if !home().as_os_str().is_empty() => Path::new("~").join(rest).display().to_string(),
        _ => path.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_library_switch_keeps_the_previous_path() {
        let dir = std::env::temp_dir().join(format!("notation-switch-{}", random_hex(6)));
        let mut c = Config::open(Some(dir.clone())).unwrap();
        c.select_library(Path::new("first")).unwrap();
        fs::create_dir(dir.join("settings.json.new")).unwrap();
        assert!(c.select_library(Path::new("second")).is_err());
        assert_eq!(c.settings.library.as_deref(), Some(Path::new("first")));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn settings_come_back() {
        let dir = std::env::temp_dir().join(format!("notation-config-{}", random_hex(6)));
        let mut c = Config::open(Some(dir.clone())).unwrap();
        let device = c.settings.device.clone();
        assert!(notation_core::store::is_valid_device_id(&device) && device.len() == 16);
        c.settings.library = Some("/somewhere".into());
        assert_eq!(c.settings.desk, Desk { tools: Edge::Bottom, pages: true });
        c.settings.desk = Desk { tools: Edge::Left, pages: false };
        c.settings.look.appearance = crate::theme::Appearance::TokyoNight;
        c.settings.list.pages.insert("book".into(), "page".into());
        c.settings.tools.sepia = true;
        c.save().unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.join("settings.json")).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        assert!(Config::open(Some(dir.clone())).is_err(), "one at a time");
        drop(c);
        let c = Config::open(Some(dir.clone())).unwrap();
        assert_eq!((c.settings.device.clone(), c.settings.library.clone()), (device, Some("/somewhere".into())));
        assert_eq!(c.settings.list.pages["book"], "page");
        assert!(!c.settings.tools.sepia, "sepia comes from the current theme");
        assert_eq!((c.settings.desk.tools, c.settings.desk.pages, c.settings.look.appearance), (Edge::Left, false, crate::theme::Appearance::TokyoNight));
        drop(c);
        fs::write(dir.join("settings.json"), "{").unwrap();
        assert!(Config::open(Some(dir.clone())).is_err(), "broken settings are not replaced");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn copied_settings_get_a_device_of_their_own() {
        let dir = std::env::temp_dir().join(format!("notation-config-{}", random_hex(6)));
        let device = |machine: &str| Config::open_on(machine, Some(dir.clone())).unwrap().settings.device.clone();
        let first = device("");
        // From before computers were told apart, or where they can not be.
        assert_eq!(device("one"), first);
        assert_eq!(device("one"), first);
        assert_eq!(device(""), first);
        let second = device("two");
        assert_ne!(second, first);
        assert_eq!(device("two"), second);
        fs::remove_dir_all(dir).unwrap();
        assert_eq!(scrambled("a").len(), 16);
        assert_ne!(scrambled("a"), scrambled("b"));
    }

    #[test]
    fn uuids_look_right() {
        let id = uuid();
        assert_eq!(id.len(), 36);
        assert_eq!(id.as_bytes()[14], b'4');
        assert!(b"89AB".contains(&id.as_bytes()[19]));
    }
}
