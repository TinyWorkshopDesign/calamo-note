//! Files chosen in the dialogs of the system: documents to import, and where to
//! export. The dialogs run beside the window, which goes on meanwhile.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Sender;

pub enum Chosen {
    /// New notebooks from these documents.
    Import(Vec<PathBuf>),
    /// Pages of a document after the page in sight.
    Insert(PathBuf),
    /// The whole notebook as a document.
    ExportPdf(PathBuf),
    /// Page `.1` as a picture.
    ExportPng(PathBuf, usize),
}

/// Asks for documents (`many`: more than one) and tells what was chosen.
#[allow(unused_variables)]
pub fn open_pdf(tell: Sender<Chosen>, wake: Arc<dyn Fn() + Send + Sync>, many: bool, then: fn(Vec<PathBuf>) -> Chosen) {
    #[cfg(target_os = "linux")]
    std::thread::spawn(move || {
        let dialog = rfd::FileDialog::new().add_filter("PDF", &["pdf", "PDF"]);
        let chosen = if many { dialog.pick_files().unwrap_or_default() } else { dialog.pick_file().into_iter().collect() };
        if !chosen.is_empty() {
            let _ = tell.send(then(chosen));
            wake();
        }
    });
}

/// Asks where to write a file named `name` at first, and tells it.
#[allow(unused_variables)]
pub fn save(tell: Sender<Chosen>, wake: Arc<dyn Fn() + Send + Sync>, name: String, kind: &'static str, then: impl FnOnce(PathBuf) -> Chosen + Send + 'static) {
    #[cfg(target_os = "linux")]
    std::thread::spawn(move || {
        let extension = kind.to_lowercase();
        if let Some(mut path) = rfd::FileDialog::new().add_filter(kind, &[extension.as_str()]).set_file_name(format!("{name}.{extension}")).save_file() {
            if path.extension().is_none() {
                path.set_extension(&extension);
            }
            let _ = tell.send(then(path));
            wake();
        }
    });
}

/// A name for a file, from a title.
pub fn file_name(title: &str) -> String {
    let name: String = title.chars().map(|c| if matches!(c, '/' | '\\' | ':' | '\0') { '-' } else { c }).collect();
    let name = name.trim().trim_start_matches('.').to_string();
    if name.is_empty() { "Calamo Note".into() } else { name }
}
