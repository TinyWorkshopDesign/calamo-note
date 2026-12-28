//! The tools of the bar, with their colors and sizes.

use notation_core::{Color, StrokeStyle, TextAlign, TextContent, Tool};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Pen,
    Pencil,
    Highlighter,
    Eraser,
    /// Selects what it goes around, or what it touches.
    Lasso,
    /// Writes in a box where the page is touched.
    Text,
    /// Draws tables, and writes in their cells.
    Table,
}

const SEPIA: u32 = 0x502C17FF;

pub const KINDS: [Kind; 7] = [Kind::Pen, Kind::Pencil, Kind::Highlighter, Kind::Eraser, Kind::Lasso, Kind::Text, Kind::Table];

/// Of text, with their names in the catalog of texts.
pub const TEXT_COLORS: [(u32, &str); 10] = [
    (0x1C1C1EFF, "Black"),
    (0x8E8E93FF, "Gray"),
    (0x1E4FD8FF, "Blue"),
    (0xD2281EFF, "Red"),
    (0xE8710AFF, "Orange"),
    (0x1E8C3AFF, "Green"),
    (0x0F8B8DFF, "Teal"),
    (0x8E44ADFF, "Purple"),
    (0xD6336CFF, "Pink"),
    (0x8B5A2BFF, "Brown"),
];

/// Points offered for text.
pub const TEXT_SIZES: [f32; 13] = [8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 36.0, 48.0, 64.0, 96.0];
/// Heights of lines, in times the font's own.
pub const SPACINGS: [f32; 4] = [1.0, 1.15, 1.5, 2.0];

/// Offered under the pen, with their names in the catalog of texts.
pub const PENS: [(Tool, &str); 4] =
    [(Tool::Pen, "Felt Pen"), (Tool::Ballpoint, "Ballpoint"), (Tool::Fountain, "Fountain Pen"), (Tool::Brush, "Brush Pen")];

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Pen => "Pen",
            Kind::Pencil => "Pencil",
            Kind::Highlighter => "Highlighter",
            Kind::Eraser => "Eraser",
            Kind::Lasso => "Lasso",
            Kind::Text => "Text",
            Kind::Table => "Table",
        }
    }

    /// `sepia`: with the theme Leonardo, in place of the black.
    pub fn colors(self, sepia: bool) -> &'static [u32] {
        match self {
            Kind::Pen if sepia => &[SEPIA, 0x1E4FD8FF, 0xD2281EFF, 0x1E8C3AFF, 0x8E44ADFF],
            Kind::Pencil if sepia => &[SEPIA, 0x111114FF, 0x1E4FD8FF, 0xD2281EFF, 0x8B5A2BFF],
            Kind::Pen => &[0x1C1C1EFF, 0x1E4FD8FF, 0xD2281EFF, 0x1E8C3AFF, 0x8E44ADFF],
            Kind::Pencil => &[0x38383CFF, 0x111114FF, 0x1E4FD8FF, 0xD2281EFF, 0x8B5A2BFF],
            Kind::Highlighter => &[0xFFD60A66, 0x34C75966, 0xFF6FAE66, 0x5AC8FA66, 0xFF9F0A66],
            Kind::Eraser | Kind::Lasso | Kind::Text | Kind::Table => &[],
        }
    }

    /// Page points for ink, screen radius for the eraser.
    pub fn sizes(self) -> [f32; 3] {
        match self {
            Kind::Pen => [1.0, 2.0, 4.0],
            Kind::Pencil => [1.4, 2.4, 5.0],
            Kind::Highlighter => [8.0, 14.0, 24.0],
            Kind::Eraser => [5.0, 12.0, 28.0],
            Kind::Lasso | Kind::Text | Kind::Table => [1.0; 3],
        }
    }
}

/// How a tool was left: places in the lists above.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub color: usize,
    pub size: usize,
}

/// How new text looks; the options of the text tool change it when no text is
/// being written or selected.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TextStyle {
    /// `""`, `serif`, `rounded`, `monospaced` or a family.
    pub font: String,
    /// Points.
    pub size: f32,
    pub color: u32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub align: TextAlign,
    pub spacing: f32,
}

impl Default for TextStyle {
    fn default() -> TextStyle {
        TextStyle { font: String::new(), size: 16.0, color: TEXT_COLORS[0].0, bold: false, italic: false, underline: false, strike: false, align: TextAlign::Left, spacing: 1.0 }
    }
}

impl TextStyle {
    /// Of a new box.
    pub fn content(&self) -> TextContent {
        TextContent {
            text: String::new(),
            font: self.font.clone(),
            size: (self.size * 100.0).round() as i32,
            color: Color(self.color),
            align: self.align,
            bold: self.bold,
            italic: self.italic,
            underline: self.underline,
            strike: self.strike,
            spacing: (self.spacing * 100.0).round() as i32,
            runs: Vec::new(),
            lists: Vec::new(),
        }
    }

    /// As a box looks, for what is written next.
    pub fn of(c: &TextContent) -> TextStyle {
        TextStyle {
            font: c.font.clone(),
            size: c.size as f32 / 100.0,
            color: c.color.0,
            bold: c.bold,
            italic: c.italic,
            underline: c.underline,
            strike: c.strike,
            align: c.align,
            spacing: c.spacing as f32 / 100.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Tools {
    pub kind: Kind,
    /// Place in `PENS`.
    pub pen: usize,
    /// Cuts strokes instead of removing them whole.
    pub partial: bool,
    choices: Vec<Choice>,
    pub text: TextStyle,
    /// The last that writes, to go back to after the eraser.
    #[serde(skip)]
    pub last_ink: Option<Kind>,
    /// Of the theme in use.
    #[serde(skip)]
    pub sepia: bool,
}

impl Default for Tools {
    fn default() -> Tools {
        Tools { kind: Kind::Pen, pen: 0, partial: true, choices: vec![Choice { color: 0, size: 1 }; KINDS.len()], text: TextStyle::default(), last_ink: None, sepia: false }
    }
}

impl Tools {
    pub fn choose(&mut self, kind: Kind) {
        if matches!(self.kind, Kind::Pen | Kind::Pencil | Kind::Highlighter) {
            self.last_ink = Some(self.kind);
        }
        self.kind = kind;
    }

    /// From the eraser to the pen used before it.
    pub fn back_to_ink(&mut self) {
        if self.kind == Kind::Eraser {
            self.kind = self.last_ink.unwrap_or(Kind::Pen);
        }
    }

    /// Settings written before there were more tools have fewer.
    pub fn choice(&mut self, kind: Kind) -> &mut Choice {
        if self.choices.len() < KINDS.len() {
            self.choices.resize(KINDS.len(), Choice { color: 0, size: 1 });
        }
        &mut self.choices[kind as usize]
    }

    fn chosen(&self, kind: Kind) -> Choice {
        self.choices.get(kind as usize).copied().unwrap_or(Choice { color: 0, size: 1 })
    }

    pub fn color(&self) -> Option<u32> {
        let colors = self.kind.colors(self.sepia);
        colors.get(self.chosen(self.kind).color).or(colors.first()).copied()
    }

    fn size(&self, kind: Kind) -> f32 {
        kind.sizes()[self.chosen(kind).size.min(2)]
    }

    /// Of the ink, with its width in page points; None for the eraser.
    pub fn ink(&self) -> Option<StrokeStyle> {
        let tool = match self.kind {
            Kind::Pen => PENS[self.pen.min(PENS.len() - 1)].0,
            Kind::Pencil => Tool::Pencil,
            Kind::Highlighter => Tool::Highlighter,
            Kind::Eraser | Kind::Lasso | Kind::Text | Kind::Table => return None,
        };
        Some(StrokeStyle::new(tool, Color(self.color()?), self.size(self.kind)))
    }

    /// Radius in points on screen.
    pub fn eraser(&self) -> f32 {
        self.size(Kind::Eraser)
    }
}
