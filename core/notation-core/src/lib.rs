//! Notation core: stroke model, smoothing, tessellation, eraser hit-testing,
//! undo/redo, document model and the notebook file format.
//!
//! Platform independent; the Apple app uses it through `notation-ffi`, and
//! `desktop/` draws the same meshes with wgpu.

pub mod bridge;
pub mod cover;
pub mod document;
pub mod erase;
pub mod formula;
pub mod geometry;
pub mod ink;
pub mod library;
pub mod mesh;
pub mod model;
pub mod notebook;
pub mod number;
pub mod ops;
pub mod placement;
pub mod recognized;
pub mod shapes;
pub mod sheet;
pub mod store;
pub mod table;
pub mod text;
pub mod transfer;
pub mod vault;
pub mod writing;

pub use cover::Cover;
pub use erase::Eraser;
pub use ink::RawSample;
pub use mesh::{Mesh, Vertex};
pub use model::{Background, Color, Dash, InkPoint, Paper, PageTemplate, Stroke, StrokeStyle, Tool, PAGE_HEIGHT, PAGE_WIDTH};
pub use notebook::{Notebook, NotebookInfo};
pub use number::Locale;
pub use text::{TextAlign, TextBox, TextContent, TextFrame, TextRun};
