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
        if config.settings.device.is_empty() {
            config.settings.device = random_hex(8);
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
    fn uuids_look_right() {
        let id = uuid();
        assert_eq!(id.len(), 36);
        assert_eq!(id.as_bytes()[14], b'4');
        assert!(b"89AB".contains(&id.as_bytes()[19]));
    }
}
