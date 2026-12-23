//! Core data types: ink points, styles, strokes, pages.

use serde::{Deserialize, Serialize};

/// Page size in document points (A4 portrait, 1 pt = 1/72 inch).
pub const PAGE_WIDTH: f32 = 595.0;
pub const PAGE_HEIGHT: f32 = 842.0;

/// One sample of a stroke, in page coordinates (points, origin top-left).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InkPoint {
    pub x: f32,
    pub y: f32,
    /// Normalized force, 0...1.
    pub pressure: f32,
    /// Pencil altitude in radians, pi/2 = perpendicular to the screen.
    pub altitude: f32,
    /// Pencil azimuth in radians, 0 = pointing along +x.
    pub azimuth: f32,
    /// Seconds since the first sample of the stroke.
    pub t: f32,
}

impl InkPoint {
    pub fn new(x: f32, y: f32, pressure: f32) -> Self {
        InkPoint { x, y, pressure, altitude: std::f32::consts::FRAC_PI_2, azimuth: 0.0, t: 0.0 }
    }

    /// Rounds every field to the precision of the file format, so a stroke looks
    /// the same before saving, after loading and on every other device.
    pub fn quantized(self) -> Self {
        crate::ops::decode_point(&crate::ops::encode_point(&self))
    }

    pub fn lerp(a: &InkPoint, b: &InkPoint, t: f32) -> InkPoint {
        let l = |u: f32, v: f32| u + (v - u) * t;
        InkPoint {
            x: l(a.x, b.x),
            y: l(a.y, b.y),
            pressure: l(a.pressure, b.pressure),
            altitude: l(a.altitude, b.altitude),
            azimuth: l(a.azimuth, b.azimuth),
            t: l(a.t, b.t),
        }
    }
}

/// Ink tools. Each has its own width/opacity behaviour (see `ink`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    /// Felt-tip pen: clear pressure taper (the original pen).
    Pen,
    Highlighter,
    /// Nearly constant width, slight pressure response.
    Ballpoint,
    /// Italic nib: width depends on the stroke direction.
    Fountain,
    /// Strong pressure and tilt response, tapered ends.
    Brush,
    /// Graphite: translucent, grainy, darker with pressure, shades when tilted.
    Pencil,
}

impl Tool {
    /// Index used across the C ABI (`NT_TOOL_*`).
    pub fn from_index(i: u32) -> Tool {
        match i {
            1 => Tool::Highlighter,
            2 => Tool::Ballpoint,
            3 => Tool::Fountain,
            4 => Tool::Brush,
            5 => Tool::Pencil,
            _ => Tool::Pen,
        }
    }

    pub fn is_highlighter(self) -> bool {
        self == Tool::Highlighter
    }
}

/// RGBA color, 0xRRGGBBAA.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Color(pub u32);

impl Color {
    pub fn rgba(self) -> [u8; 4] {
        self.0.to_be_bytes()
    }
    /// Packed for GPU vertex attributes (bytes r, g, b, a in memory order).
    pub fn packed_le(self) -> u32 {
        u32::from_le_bytes(self.rgba())
    }
    pub fn to_hex(self) -> String {
        format!("#{:08x}", self.0)
    }
    pub fn from_hex(s: &str) -> Option<Color> {
        let h = s.strip_prefix('#')?;
        match h.len() {
            8 => u32::from_str_radix(h, 16).ok().map(Color),
            6 => u32::from_str_radix(h, 16).ok().map(|v| Color((v << 8) | 0xff)),
            _ => None,
        }
    }
}

impl Serialize for Color {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Color::from_hex(&s).ok_or_else(|| serde::de::Error::custom("invalid color"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StrokeStyle {
    pub tool: Tool,
    pub color: Color,
    /// Nominal width in points (pen: width at normal writing pressure).
    pub width: f32,
    /// Line pattern; omitted in files when solid.
    #[serde(default, skip_serializing_if = "Dash::is_solid")]
    pub dash: Dash,
    /// Highlighter only: width follows pressure (pens always do).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pressure: bool,
    /// Fountain pen only: the nib is held a quarter turn from its usual angle.
    /// Set for strokes on pages turned after (or before) writing, so that
    /// turning a page does not change the shape of its ink.
    #[serde(rename = "nibTurned", default, skip_serializing_if = "std::ops::Not::not")]
    pub nib_turned: bool,
}

impl StrokeStyle {
    pub const fn new(tool: Tool, color: Color, width: f32) -> StrokeStyle {
        StrokeStyle { tool, color, width, dash: Dash::Solid, pressure: false, nib_turned: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dash {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

impl Dash {
    pub fn is_solid(&self) -> bool {
        *self == Dash::Solid
    }
    pub fn from_index(i: u32) -> Dash {
        match i {
            1 => Dash::Dashed,
            2 => Dash::Dotted,
            _ => Dash::Solid,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub id: String,
    pub page: String,
    pub style: StrokeStyle,
    pub points: Vec<InkPoint>,
}

impl Stroke {
    pub fn bounds(&self) -> crate::geometry::Rect {
        let mut r = crate::geometry::Rect::empty();
        for p in &self.points {
            r.include(p.x, p.y);
        }
        r.outset(crate::ink::max_radius(&self.style))
    }
}

/// Paper of a page: size in points, color, and the spacing of its ruling
/// (0 = the template's default).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Paper {
    pub width: f32,
    pub height: f32,
    pub color: Color,
    #[serde(default)]
    pub spacing: f32,
}

impl Default for Paper {
    fn default() -> Self {
        Paper { width: PAGE_WIDTH, height: PAGE_HEIGHT, color: Color(0xFFFFFFFF), spacing: 0.0 }
    }
}

impl Paper {
    /// Sanitized copy (sizes and spacing within sensible limits).
    pub fn clamped(self) -> Paper {
        Paper {
            width: self.width.clamp(100.0, 4000.0),
            height: self.height.clamp(100.0, 4000.0),
            color: Color(self.color.0 | 0xFF),
            spacing: if self.spacing <= 0.0 { 0.0 } else { self.spacing.clamp(4.0, 200.0) },
        }
    }
}

/// A page drawn from an imported document (e.g. a PDF page), under the ink.
/// `asset` is a path inside the notebook package (`assets/<id>.pdf`); assets
/// are written once and never modified. `page` is zero-based.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Background {
    pub asset: String,
    pub page: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PageTemplate {
    #[default]
    Blank,
    Lined,
    Grid,
    Dotted,
    /// Japanese manuscript paper: columns of squares with room for readings.
    Genkoyoshi,
    /// Lines for vertical writing, in a frame.
    Vertical,
}

impl PageTemplate {
    pub fn from_index(i: u32) -> PageTemplate {
        match i {
            1 => PageTemplate::Lined,
            2 => PageTemplate::Grid,
            3 => PageTemplate::Dotted,
            4 => PageTemplate::Genkoyoshi,
            5 => PageTemplate::Vertical,
            _ => PageTemplate::Blank,
        }
    }
    pub fn index(self) -> u32 {
        match self {
            PageTemplate::Blank => 0,
            PageTemplate::Lined => 1,
            PageTemplate::Grid => 2,
            PageTemplate::Dotted => 3,
            PageTemplate::Genkoyoshi => 4,
            PageTemplate::Vertical => 5,
        }
    }
}
