//! Text boxes: typed text on a page, under the ink.
//!
//! The file says what is written, where and how; each platform lays the text out
//! and draws it with its own fonts. Numbers are integers, as for strokes, so that
//! turning a page and turning it back changes nothing.

use crate::geometry::{Affine, V2};
use crate::model::Color;
use serde::{Deserialize, Serialize};

/// A full turn, in 1/100 degree.
pub const FULL_TURN: i32 = 36000;

/// Where a box is. The text starts at `(x, y)`, runs for `width` in the direction
/// of `angle` and wraps there; lines follow each other at a right angle to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextFrame {
    /// 1/100 point, like the other lengths.
    pub x: i32,
    pub y: i32,
    pub width: i32,
    /// As laid out by the app that wrote it (the text is never cut there).
    pub height: i32,
    /// Clockwise, in 1/100 degree, from 0 to 35999.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub angle: i32,
}

fn is_zero(v: &i32) -> bool {
    *v == 0
}

fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl TextAlign {
    fn is_left(&self) -> bool {
        *self == TextAlign::Left
    }
}

/// Part of a text that differs from the style of its box; what is not set is as
/// in the box.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextRun {
    /// In Unicode code points.
    pub length: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strike: Option<bool>,
}

/// What is written in a box and how it looks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextContent {
    pub text: String,
    /// `""` for the interface font, `serif`, `rounded`, `monospaced`, or the name
    /// of a font family; readers without it use the interface font.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub font: String,
    /// 1/100 point.
    pub size: i32,
    pub color: Color,
    #[serde(default, skip_serializing_if = "TextAlign::is_left")]
    pub align: TextAlign,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub underline: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub strike: bool,
    /// Height of the lines, in percent of the font's own.
    #[serde(default = "single", skip_serializing_if = "is_single")]
    pub spacing: i32,
    /// One after the other from the start; the text after them is as in the box.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<TextRun>,
    /// For each line of the text (between line breaks): `bullet`, `number` or `""`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lists: Vec<String>,
}

fn single() -> i32 {
    100
}

fn is_single(v: &i32) -> bool {
    *v == 100
}

impl TextContent {
    /// With letters `scale` times as large (at least one point).
    pub fn scaled(&self, scale: f32) -> TextContent {
        let size = |v: i32| ((v as f32 * scale).round() as i32).max(100);
        let mut out = TextContent { size: size(self.size), ..self.clone() };
        for r in &mut out.runs {
            r.size = r.size.map(size);
        }
        out
    }

    /// All of it in one color.
    pub fn recolored(&self, color: Color) -> TextContent {
        let mut out = TextContent { color, ..self.clone() };
        for r in &mut out.runs {
            r.color = None;
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextBox {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub page: String,
    #[serde(flatten)]
    pub frame: TextFrame,
    #[serde(flatten)]
    pub content: TextContent,
}

fn centi(v: f32) -> i32 {
    (v * 100.0).round() as i32
}

impl TextFrame {
    fn at(&self, along: f32, down: f32) -> V2 {
        let (sin, cos) = (self.angle as f32 / 100.0).to_radians().sin_cos();
        (self.x as f32 / 100.0 + along * cos - down * sin, self.y as f32 / 100.0 + along * sin + down * cos)
    }

    fn size(&self) -> V2 {
        (self.width as f32 / 100.0, self.height as f32 / 100.0)
    }

    /// Corners in page points, from where the text starts, clockwise.
    pub fn corners(&self) -> [V2; 4] {
        let (w, h) = self.size();
        [self.at(0.0, 0.0), self.at(w, 0.0), self.at(w, h), self.at(0.0, h)]
    }

    /// Whether a point is in the box, or closer to it than `slack`.
    pub fn contains(&self, p: V2, slack: f32) -> bool {
        let (sin, cos) = (self.angle as f32 / 100.0).to_radians().sin_cos();
        let (dx, dy) = (p.0 - self.x as f32 / 100.0, p.1 - self.y as f32 / 100.0);
        let (along, down) = (dx * cos + dy * sin, dy * cos - dx * sin);
        let (w, h) = self.size();
        (-slack..=w + slack).contains(&along) && (-slack..=h + slack).contains(&down)
    }

    /// Points spread evenly over the box, to tell how much of it is in an area.
    pub fn samples(&self) -> impl Iterator<Item = V2> + '_ {
        const N: usize = 5;
        let (w, h) = self.size();
        let part = |i: usize| (i as f32 + 0.5) / N as f32;
        (0..N * N).map(move |i| self.at(w * part(i % N), h * part(i / N)))
    }

    /// Moved, turned and scaled around its middle by `t`. Text is never mirrored.
    pub fn transformed(&self, t: Affine) -> TextFrame {
        let (w, h) = self.size();
        let (cx, cy) = t.apply(self.at(w * 0.5, h * 0.5));
        let scale = t.scale();
        let turned = TextFrame {
            x: 0,
            y: 0,
            width: centi(w * scale),
            height: centi(h * scale),
            angle: (self.angle + centi(t.rotation().to_degrees())).rem_euclid(FULL_TURN),
        };
        let (w, h) = turned.size();
        let (mx, my) = turned.at(w * 0.5, h * 0.5);
        TextFrame { x: centi(cx - mx), y: centi(cy - my), ..turned }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: TextFrame = TextFrame { x: 1000, y: 2000, width: 10000, height: 4000, angle: 0 };

    fn turn(degrees: f32) -> Affine {
        let (s, c) = degrees.to_radians().sin_cos();
        Affine { a: c, b: s, c: -s, d: c, tx: 0.0, ty: 0.0 }
    }

    #[test]
    fn corners_follow_the_angle() {
        assert_eq!(FRAME.corners(), [(10.0, 20.0), (110.0, 20.0), (110.0, 60.0), (10.0, 60.0)]);
        // A quarter turn clockwise: the text runs down, its lines go left.
        let c = TextFrame { angle: 9000, ..FRAME }.corners();
        for (p, q) in c.iter().zip([(10.0, 20.0), (10.0, 120.0), (-30.0, 120.0), (-30.0, 20.0)]) {
            assert!((p.0 - q.0).abs() < 0.01 && (p.1 - q.1).abs() < 0.01, "{p:?} {q:?}");
        }
    }

    #[test]
    fn transforms_act_on_the_corners() {
        let t = Affine { tx: 5.0, ty: -3.0, ..turn(30.0) };
        for (p, q) in FRAME.transformed(t).corners().iter().zip(FRAME.corners()) {
            let q = t.apply(q);
            assert!((p.0 - q.0).abs() < 0.05 && (p.1 - q.1).abs() < 0.05, "{p:?} {q:?}");
        }
        let twice = FRAME.transformed(Affine { a: 2.0, b: 0.0, c: 0.0, d: 2.0, tx: 0.0, ty: 0.0 });
        assert_eq!(twice, TextFrame { x: 2000, y: 4000, width: 20000, height: 8000, angle: 0 });
        assert_eq!(FRAME.transformed(turn(-90.0)).angle, 27000);
    }

    #[test]
    fn plain_text_is_stored_without_defaults() {
        let t = TextBox {
            id: "a-1-0".into(),
            page: "p".into(),
            frame: FRAME,
            content: TextContent {
                text: "One\ntwo".into(),
                font: String::new(),
                size: 1600,
                color: Color(0x1c1c1eff),
                align: TextAlign::Left,
                bold: false,
                italic: false,
                underline: false,
                strike: false,
                spacing: 100,
                runs: Vec::new(),
                lists: Vec::new(),
            },
        };
        let json = serde_json::to_string(&t).unwrap();
        assert_eq!(
            json,
            r##"{"id":"a-1-0","page":"p","x":1000,"y":2000,"width":10000,"height":4000,"text":"One\ntwo","size":1600,"color":"#1c1c1eff"}"##
        );
        assert_eq!(serde_json::from_str::<TextBox>(&json).unwrap(), t);

        // Formatted text keeps what differs, also from a bold box.
        let run = |length| TextRun { length, ..TextRun::default() };
        let rich = TextContent {
            bold: true,
            runs: vec![TextRun { bold: Some(false), size: Some(2000), ..run(3) }, TextRun { color: Some(Color(0xff0000ff)), ..run(2) }],
            lists: vec!["bullet".into()],
            ..t.content.clone()
        };
        let json = serde_json::to_string(&rich).unwrap();
        assert!(json.ends_with(r##""bold":true,"runs":[{"length":3,"size":2000,"bold":false},{"length":2,"color":"#ff0000ff"}],"lists":["bullet"]}"##), "{json}");
        assert_eq!(serde_json::from_str::<TextContent>(&json).unwrap(), rich);
        let large = rich.scaled(1.5);
        assert_eq!((large.size, large.runs[0].size, large.runs[1].size), (2400, Some(3000), None));
        assert_eq!(rich.recolored(Color(0xff)).runs[1], run(2));
    }
}
