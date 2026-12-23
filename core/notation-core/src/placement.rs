//! Turned pages.
//!
//! Turning a page only sets its rotation: paper size and strokes stay in the log
//! as they were, in the coordinates of the page before turning. In memory strokes
//! are kept as shown, so drawing, erasing and selecting need not know about it;
//! a `Placement` converts between the two, exactly (in the file's integers).

use crate::model::{InkPoint, Paper, Stroke, Tool};
use crate::ops::{decode_point, encode_point};
use crate::text::{TextFrame, FULL_TURN};

/// Azimuth of a quarter turn, two and three, in milliradians.
const TURN_AZIMUTH: [i32; 4] = [0, 1571, 3142, 4712];

/// How a page is shown: clockwise quarter turns of its stored paper.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Placement {
    turns: u8,
    /// Stored paper size in 1/100 pt; 0 when not turned (it does not matter then).
    width: i32,
    height: i32,
}

impl Placement {
    pub fn new(turns: u8, paper: &Paper) -> Placement {
        let q = |v: f32| (v * 100.0).round() as i32;
        match turns % 4 {
            0 => Placement::default(),
            turns => Placement { turns, width: q(paper.width), height: q(paper.height) },
        }
    }

    /// A stored stroke as shown.
    pub fn show(&self, s: Stroke) -> Stroke {
        self.convert(s, 1, |x, y| self.show_point(x, y))
    }

    /// A shown stroke as stored: the inverse of `show`.
    pub fn store(&self, s: Stroke) -> Stroke {
        self.convert(s, -1, |x, y| self.store_point(x, y))
    }

    /// A stored text box as shown.
    pub fn show_text(&self, f: TextFrame) -> TextFrame {
        self.convert_text(f, 1, self.show_point(f.x, f.y))
    }

    /// A shown text box as stored: the inverse of `show_text`.
    pub fn store_text(&self, f: TextFrame) -> TextFrame {
        self.convert_text(f, -1, self.store_point(f.x, f.y))
    }

    fn convert_text(&self, f: TextFrame, sign: i32, (x, y): (i32, i32)) -> TextFrame {
        TextFrame { x, y, angle: (f.angle + sign * self.turns as i32 * FULL_TURN / 4).rem_euclid(FULL_TURN), ..f }
    }

    fn show_point(&self, x: i32, y: i32) -> (i32, i32) {
        let (w, h) = (self.width, self.height);
        match self.turns {
            0 => (x, y),
            1 => (h - y, x),
            2 => (w - x, h - y),
            _ => (y, w - x),
        }
    }

    fn store_point(&self, x: i32, y: i32) -> (i32, i32) {
        let (w, h) = (self.width, self.height);
        match self.turns {
            0 => (x, y),
            1 => (y, h - x),
            2 => (w - x, h - y),
            _ => (w - y, x),
        }
    }

    fn convert(&self, mut s: Stroke, sign: i32, position: impl Fn(i32, i32) -> (i32, i32)) -> Stroke {
        if self.turns == 0 {
            return s;
        }
        for p in &mut s.points {
            let mut v = encode_point(p);
            (v[0], v[1]) = position(v[0], v[1]);
            v[4] += sign * TURN_AZIMUTH[self.turns as usize];
            *p = decode_point(&v) as InkPoint;
        }
        // The nib turns with the page; half a turn leaves it as it was.
        if s.style.tool == Tool::Fountain && self.turns % 2 == 1 {
            s.style.nib_turned = !s.style.nib_turned;
        }
        s
    }
}

/// Paper as shown after some quarter turns (or back: it is its own inverse).
pub fn turned_paper(paper: Paper, turns: u8) -> Paper {
    match turns % 2 {
        0 => paper,
        _ => Paper { width: paper.height, height: paper.width, ..paper },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Color, StrokeStyle};

    #[test]
    fn show_and_store_are_exact_inverses() {
        let paper = Paper { width: 595.28, height: 841.89, ..Paper::default() };
        let stroke = Stroke {
            id: "s".into(),
            page: "p".into(),
            style: StrokeStyle::new(Tool::Fountain, Color(0xff), 2.0),
            points: (0..500)
                .map(|i| InkPoint { azimuth: i as f32 * 0.01 - 3.0, ..InkPoint::new(i as f32 * 1.19 - 3.0, 841.89 - i as f32 * 1.7, 0.2) }.quantized())
                .collect(),
        };
        for turns in 0..4 {
            let p = Placement::new(turns, &paper);
            let shown = p.show(stroke.clone());
            assert_eq!(p.store(shown.clone()), stroke, "{turns} turns");
            assert_eq!(shown.style.nib_turned, turns % 2 == 1);
        }
    }

    #[test]
    fn text_turns_with_the_page() {
        let paper = Paper { width: 200.0, height: 300.0, ..Paper::default() };
        let frame = TextFrame { x: 1000, y: 2000, width: 5000, height: 1500, angle: 500 };
        for turns in 0..4 {
            let p = Placement::new(turns, &paper);
            let shown = p.show_text(frame);
            assert_eq!(shown.angle, 500 + turns as i32 * 9000);
            assert_eq!(p.store_text(shown), frame);
            // Written upright on a turned page: it is not in the file.
            assert_eq!(p.store_text(TextFrame { angle: 0, ..frame }).angle, (4 - turns as i32) % 4 * 9000);
        }
        assert_eq!((Placement::new(1, &paper).show_text(frame).x, Placement::new(1, &paper).show_text(frame).y), (28000, 1000));
    }

    #[test]
    fn turns_are_clockwise() {
        let paper = Paper { width: 200.0, height: 300.0, ..Paper::default() };
        let at = |turns: u8| {
            let s = Stroke {
                id: String::new(),
                page: String::new(),
                style: StrokeStyle::new(Tool::Pen, Color(0xff), 2.0),
                points: vec![InkPoint::new(10.0, 20.0, 0.2)],
            };
            let p = Placement::new(turns, &paper).show(s).points[0];
            (p.x, p.y)
        };
        // Near the top-left corner: goes to the top right, bottom right, bottom left.
        assert_eq!(at(1), (280.0, 10.0));
        assert_eq!(at(2), (190.0, 280.0));
        assert_eq!(at(3), (20.0, 190.0));
        assert_eq!(turned_paper(paper, 1).width, 300.0);
    }
}
