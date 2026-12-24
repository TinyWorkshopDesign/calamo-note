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
    let mut h = random_hex(16).to_uppercase().into_bytes();
    h[12] = b'4';
    h[16] = b"89AB"[(h[16] % 4) as usize];
    let h = String::from_utf8(h).unwrap();
    [&h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]].join("-")
}

impl Config {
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
        lock.try_lock().map_err(|_| io::Error::new(io::ErrorKind::ResourceBusy, "Notation is already open."))?;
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

    /// Writes the settings if they changed.
    pub fn save(&mut self) -> io::Result<()> {
        if self.settings == self.saved {
            return Ok(());
        }
        let (new, path) = (self.dir.join("settings.json.new"), self.dir.join("settings.json"));
        fs::write(&new, serde_json::to_vec_pretty(&self.settings)?)?;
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
    fn settings_come_back() {
        let dir = std::env::temp_dir().join(format!("notation-config-{}", random_hex(6)));
        let mut c = Config::open(Some(dir.clone())).unwrap();
        let device = c.settings.device.clone();
        assert!(notation_core::store::is_valid_device_id(&device) && device.len() == 16);
        c.settings.library = Some("/somewhere".into());
        c.save().unwrap();
        assert!(Config::open(Some(dir.clone())).is_err(), "one at a time");
        drop(c);
        let c = Config::open(Some(dir.clone())).unwrap();
        assert_eq!((c.settings.device.clone(), c.settings.library.clone()), (device, Some("/somewhere".into())));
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
