//! Eraser hit-testing and stroke splitting.
//!
//! The eraser is a capsule: the segment from the previous to the current eraser
//! position, with a radius. Whole-stroke erasing removes every stroke whose ink
//! touches it. Partial erasing cuts the stroke where it passes through the
//! capsule and keeps the pieces outside it (cut points are interpolated).

use crate::geometry::{point_segment_distance, segment_segment_distance, Rect, V2};
use crate::ink;
use crate::model::{InkPoint, Stroke};

#[derive(Clone, Copy, Debug)]
pub struct Eraser {
    pub a: V2,
    pub b: V2,
    pub radius: f32,
}

impl Eraser {
    pub fn bounds(&self) -> Rect {
        let mut r = Rect::empty();
        r.include(self.a.0, self.a.1);
        r.include(self.b.0, self.b.1);
        r.outset(self.radius)
    }
}

/// True if the eraser touches the stroke's ink.
pub fn hits(stroke: &Stroke, e: &Eraser) -> bool {
    if !stroke.bounds().intersects(&e.bounds()) {
        return false;
    }
    let pts = &stroke.points;
    let r = |p: &InkPoint| e.radius + ink::radius(&stroke.style, p);
    if pts.len() == 1 {
        return point_segment_distance((pts[0].x, pts[0].y), e.a, e.b) <= r(&pts[0]);
    }
    pts.windows(2).any(|w| {
        let d = segment_segment_distance((w[0].x, w[0].y), (w[1].x, w[1].y), e.a, e.b);
        d <= r(&w[0]).max(r(&w[1]))
    })
}

/// Pieces shorter than this (points) are dropped after a cut.
const MIN_PIECE_LENGTH: f32 = 0.5;

/// Splits the stroke around the eraser. Returns None if nothing is erased,
/// otherwise the remaining pieces (possibly none).
pub fn split(stroke: &Stroke, e: &Eraser) -> Option<Vec<Vec<InkPoint>>> {
    if !stroke.bounds().intersects(&e.bounds()) {
        return None;
    }
    // A point is erased when the eraser reaches halfway into the ink around it.
    let inside = |p: &InkPoint| {
        point_segment_distance((p.x, p.y), e.a, e.b) < e.radius + 0.5 * ink::radius(&stroke.style, p)
    };
    let pts = &stroke.points;
    if pts.is_empty() {
        return None;
    }
    if pts.len() == 1 {
        return if inside(&pts[0]) { Some(Vec::new()) } else { None };
    }

    let step = (e.radius * 0.25).clamp(0.05, 0.5);
    let mut pieces: Vec<Vec<InkPoint>> = Vec::new();
    let mut cur: Vec<InkPoint> = Vec::new();
    let mut removed = false;
    if inside(&pts[0]) {
        removed = true;
    } else {
        cur.push(pts[0]);
    }
    for w in pts.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        let len = ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt();
        let steps = ((len / step).ceil() as usize).max(1);
        let mut prev_in = inside(a);
        let mut prev_t = 0.0f32;
        for k in 1..=steps {
            let t = k as f32 / steps as f32;
            let now_in = inside(&InkPoint::lerp(a, b, t));
            if now_in != prev_in {
                removed = true;
                // Bisect the boundary between prev_t and t.
                let (mut lo, mut hi) = (prev_t, t);
                for _ in 0..12 {
                    let mid = 0.5 * (lo + hi);
                    if inside(&InkPoint::lerp(a, b, mid)) == prev_in {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                let bp = InkPoint::lerp(a, b, if prev_in { hi } else { lo }).quantized();
                if prev_in {
                    cur = vec![bp];
                } else {
                    cur.push(bp);
                    pieces.push(std::mem::take(&mut cur));
                }
            } else if now_in {
                removed = true;
            }
            prev_in = now_in;
            prev_t = t;
        }
        if !prev_in {
            cur.push(*b);
        }
    }
    if !cur.is_empty() {
        pieces.push(cur);
    }
    if !removed {
        return None;
    }
    let length = |p: &Vec<InkPoint>| -> f32 {
        p.windows(2).map(|w| ((w[1].x - w[0].x).powi(2) + (w[1].y - w[0].y).powi(2)).sqrt()).sum()
    };
    pieces.retain(|p| length(p) >= MIN_PIECE_LENGTH);
    Some(pieces)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Color, StrokeStyle, Tool};

    fn line(x0: f32, x1: f32, n: usize) -> Stroke {
        Stroke {
            id: "s".into(),
            page: "p".into(),
            style: StrokeStyle { tool: Tool::Pen, color: Color(0xff), width: 1.0 },
            points: (0..=n).map(|i| InkPoint::new(x0 + (x1 - x0) * i as f32 / n as f32, 0.0, 0.1)).collect(),
        }
    }

    #[test]
    fn whole_stroke_hit() {
        let s = line(0.0, 100.0, 10);
        assert!(hits(&s, &Eraser { a: (50.0, -3.0), b: (50.0, -3.0), radius: 3.0 }));
        assert!(!hits(&s, &Eraser { a: (50.0, -10.0), b: (50.0, -10.0), radius: 3.0 }));
        // Fast eraser motion crossing the stroke between two samples.
        assert!(hits(&s, &Eraser { a: (45.0, -20.0), b: (55.0, 20.0), radius: 1.0 }));
    }

    #[test]
    fn split_in_the_middle() {
        let s = line(0.0, 100.0, 4); // points every 25 pt: the cut must be interpolated
        let pieces = split(&s, &Eraser { a: (50.0, 0.0), b: (50.0, 0.0), radius: 5.0 }).unwrap();
        assert_eq!(pieces.len(), 2);
        let end_left = pieces[0].last().unwrap().x;
        let start_right = pieces[1][0].x;
        let half_ink = 0.5 * ink::radius(&s.style, &s.points[0]);
        assert!((end_left - (45.0 - half_ink)).abs() < 0.05, "{end_left}");
        assert!((start_right - (55.0 + half_ink)).abs() < 0.05, "{start_right}");
        assert_eq!(pieces[0][0].x, 0.0);
        assert_eq!(pieces[1].last().unwrap().x, 100.0);
    }

    #[test]
    fn split_at_end_and_miss_and_all() {
        let s = line(0.0, 100.0, 50);
        let pieces = split(&s, &Eraser { a: (100.0, 0.0), b: (100.0, 0.0), radius: 10.0 }).unwrap();
        assert_eq!(pieces.len(), 1);
        assert!(pieces[0].last().unwrap().x < 90.0);
        assert!(split(&s, &Eraser { a: (50.0, 30.0), b: (60.0, 30.0), radius: 5.0 }).is_none());
        assert_eq!(split(&s, &Eraser { a: (-10.0, 0.0), b: (110.0, 0.0), radius: 5.0 }).unwrap().len(), 0);
    }
}
