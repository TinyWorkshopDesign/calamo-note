//! The tools of the bar, with their colors and sizes.

use notation_core::{Color, StrokeStyle, Tool};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Pen,
    Pencil,
    Highlighter,
    Eraser,
}

pub const KINDS: [Kind; 4] = [Kind::Pen, Kind::Pencil, Kind::Highlighter, Kind::Eraser];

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
        }
    }

    pub fn colors(self) -> &'static [u32] {
        match self {
            Kind::Pen => &[0x1C1C1EFF, 0x1E4FD8FF, 0xD2281EFF, 0x1E8C3AFF, 0x8E44ADFF],
            Kind::Pencil => &[0x38383CFF, 0x111114FF, 0x1E4FD8FF, 0xD2281EFF, 0x8B5A2BFF],
            Kind::Highlighter => &[0xFFD60A66, 0x34C75966, 0xFF6FAE66, 0x5AC8FA66, 0xFF9F0A66],
            Kind::Eraser => &[],
        }
    }

    /// Points on screen; of the eraser, its radius.
    pub fn sizes(self) -> [f32; 3] {
        match self {
            Kind::Pen => [1.0, 2.0, 4.0],
            Kind::Pencil => [1.4, 2.4, 5.0],
            Kind::Highlighter => [8.0, 14.0, 24.0],
            Kind::Eraser => [5.0, 12.0, 28.0],
        }
    }
}

/// How a tool was left: places in the lists above.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub color: usize,
    pub size: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Tools {
    pub kind: Kind,
    /// Place in `PENS`.
    pub pen: usize,
    /// Cuts strokes instead of removing them whole.
    pub partial: bool,
    choices: [Choice; 4],
    /// The last that writes, to go back to after the eraser.
    #[serde(skip)]
    pub last_ink: Option<Kind>,
}

impl Default for Tools {
    fn default() -> Tools {
        Tools { kind: Kind::Pen, pen: 0, partial: true, choices: [Choice { color: 0, size: 1 }; 4], last_ink: None }
    }
}

impl Tools {
    pub fn choose(&mut self, kind: Kind) {
        if self.kind != Kind::Eraser {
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

    pub fn choice(&mut self, kind: Kind) -> &mut Choice {
        &mut self.choices[kind as usize]
    }

    pub fn color(&self) -> Option<u32> {
        let colors = self.kind.colors();
        colors.get(self.choices[self.kind as usize].color).or(colors.first()).copied()
    }

    fn size(&self, kind: Kind) -> f32 {
        kind.sizes()[self.choices[kind as usize].size.min(2)]
    }

    /// Of the ink, with its width in points on screen; None for the eraser.
    pub fn ink(&self) -> Option<StrokeStyle> {
        let tool = match self.kind {
            Kind::Pen => PENS[self.pen.min(PENS.len() - 1)].0,
            Kind::Pencil => Tool::Pencil,
            Kind::Highlighter => Tool::Highlighter,
            Kind::Eraser => return None,
        };
        Some(StrokeStyle::new(tool, Color(self.color()?), self.size(self.kind)))
    }

    /// Radius in points on screen.
    pub fn eraser(&self) -> f32 {
        self.size(Kind::Eraser)
    }
}
