//! Notation for Linux. See README.md.

mod actions;
mod app;
mod app_icon;
/// The icons, drawn once for all platforms.
// Generated: a coordinate of 3.14 is not a rounded pi.
#[allow(clippy::approx_constant)]
#[path = "../../assets/calamo-v2/native/calamo_paths.rs"]
mod calamo_paths;
mod canvas;
mod config;
mod cover_art;
mod covers;
mod desk;
mod dialogs;
mod export;
mod files;
mod folders;
mod fonts;
mod gfx;
mod home;
mod icons;
mod lang;
mod library;
mod library_search;
mod library_ui;
mod page_ui;
mod pdf;
mod picture;
mod search;
mod search_ui;
mod secure;
mod settings;
mod texts;
mod table_ui;
mod tables;
mod theme;
mod thumbs;
mod tools;
mod ui;
mod updates;
mod window;
mod written;

use std::path::PathBuf;
use std::process::ExitCode;

const HELP: &str = "\
notation [NOTEBOOK]

  NOTEBOOK             a .notation folder to open
  --library FOLDER     where the notebooks are, from now on
  --config FOLDER      another place for the settings (for tests)
  --language CODE      instead of that of the system
  --version            prints the version
  --pen                prints what the pen and the touch screen say
  --picture FILE       writes a picture of the app instead of opening a window, after
                       --do \"ACTIONS\" (see src/picture.rs); --size 1200x800, --scale 2, --dark,
                       --theme FILE with the colors of a theme of Omarchy
";

#[derive(Default)]
struct Arguments {
    notebook: Option<PathBuf>,
    library: Option<PathBuf>,
    config: Option<PathBuf>,
    language: Option<String>,
    version: bool,
    pen: bool,
    picture: Option<PathBuf>,
    actions: String,
    size: (f32, f32),
    scale: f32,
    dark: bool,
    theme: Option<PathBuf>,
}

fn read(arguments: impl Iterator<Item = std::ffi::OsString>) -> Result<Arguments, String> {
    let mut out = Arguments { size: (1200.0, 800.0), scale: 1.0, ..Default::default() };
    let mut list = arguments;
    while let Some(a) = list.next() {
        let name = a.to_string_lossy().into_owned();
        let mut value = || list.next().ok_or(format!("{name} needs a value."));
        let absolute = |p: std::ffi::OsString| std::path::absolute(p).map_err(|e| e.to_string());
        match name.as_str() {
            "--library" => out.library = Some(absolute(value()?)?),
            "--config" => out.config = Some(absolute(value()?)?),
            "--language" => out.language = Some(value()?.to_string_lossy().into_owned()),
            "--version" => out.version = true,
            "--pen" => out.pen = true,
            "--picture" => out.picture = Some(absolute(value()?)?),
            "--do" => out.actions = value()?.to_string_lossy().into_owned(),
            "--size" => {
                let v = value()?.to_string_lossy().into_owned();
                out.size = v.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).ok_or("--size is like 1200x800.")?;
            }
            "--scale" => out.scale = value()?.to_string_lossy().parse().map_err(|_| "--scale is a number.")?,
            "--dark" => out.dark = true,
            "--theme" => out.theme = Some(absolute(value()?)?),
            _ if name.starts_with('-') => return Err(HELP.into()),
            _ => out.notebook = Some(absolute(a)?),
        }
    }
    Ok(out)
}

fn run() -> Result<(), String> {
    let a = read(std::env::args_os().skip(1))?;
    // scripts/update.sh asks for it.
    if a.version {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    lang::start(a.language.as_deref());
    // Tests leave what is installed as it is.
    let is_installed = a.config.is_none();
    let mut config = config::Config::open(a.config).map_err(|e| e.to_string())?;
    if a.library.is_some() {
        config.settings.library = a.library;
    }
    if let Some(file) = &a.picture {
        return picture::take(config, &picture::Options { file, notebook: a.notebook.as_deref(), size: a.size, scale: a.scale, dark: a.dark, theme: a.theme.as_deref(), actions: &a.actions });
    }
    window::run(config, a.notebook, a.pen, is_installed)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
