//! Shape recognition: turns a hand-drawn stroke into a clean line, ellipse
//! (circle) or polygon (triangle, rectangle, ...), used when the user holds
//! the Pencil still at the end of a stroke.

use crate::geometry::{point_segment_distance, V2};
use crate::model::InkPoint;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Line(V2, V2),
    /// Centre, semi-axes, rotation of the first axis (radians).
    Ellipse { center: V2, a: f32, b: f32, angle: f32 },
    /// Closed polygon, corners in drawing order.
    Polygon(Vec<V2>),
}

/// Minimum path length (points) for recognition.
const MIN_LENGTH: f32 = 10.0;
/// Angles within this of horizontal/vertical (or 45° for lines) snap to it.
const ANGLE_SNAP: f32 = 4.0 * PI / 180.0;

fn dist(a: V2, b: V2) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn path_length(p: &[V2]) -> f32 {
    p.windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// `n` points evenly spaced along the path (removes sampling-density bias).
fn resample(p: &[V2], n: usize) -> Vec<V2> {
    let total = path_length(p);
    if p.len() < 2 || total <= 0.0 {
        return vec![p[0]; n];
    }
    let step = total / (n - 1) as f32;
    let mut out = vec![p[0]];
    let mut acc = 0.0;
    let mut target = step;
    for w in p.windows(2) {
        let d = dist(w[0], w[1]);
        while d > 0.0 && acc + d >= target && out.len() < n {
            let t = (target - acc) / d;
            out.push((w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t));
            target += step;
        }
        acc += d;
    }
    while out.len() < n {
        out.push(*p.last().unwrap());
    }
    out
}

/// Ramer–Douglas–Peucker simplification (indices of kept points).
fn rdp(p: &[V2], eps: f32) -> Vec<usize> {
    fn rec(p: &[V2], lo: usize, hi: usize, eps: f32, keep: &mut Vec<usize>) {
        let mut best = (0.0, lo);
        for i in lo + 1..hi {
            let d = point_segment_distance(p[i], p[lo], p[hi]);
            if d > best.0 {
                best = (d, i);
            }
        }
        if best.0 > eps {
            rec(p, lo, best.1, eps, keep);
            keep.push(best.1);
            rec(p, best.1, hi, eps, keep);
        }
    }
    let mut keep = vec![0];
    if p.len() > 1 {
        rec(p, 0, p.len() - 1, eps, &mut keep);
        keep.push(p.len() - 1);
    }
    keep
}

/// Snaps an angle to the nearest multiple of `step` if within ANGLE_SNAP.
fn snap_angle(angle: f32, step: f32) -> f32 {
    let k = (angle / step).round();
    if (angle - k * step).abs() < ANGLE_SNAP { k * step } else { angle }
}

fn polygon_error(samples: &[V2], corners: &[V2]) -> f32 {
    let n = corners.len();
    samples
        .iter()
        .map(|&p| (0..n).map(|i| point_segment_distance(p, corners[i], corners[(i + 1) % n])).fold(f32::INFINITY, f32::min))
        .sum::<f32>()
        / samples.len() as f32
}

fn fit_ellipse(samples: &[V2]) -> (V2, f32, f32, f32, f32) {
    let n = samples.len() as f32;
    let c = (samples.iter().map(|p| p.0).sum::<f32>() / n, samples.iter().map(|p| p.1).sum::<f32>() / n);
    let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
    for p in samples {
        let (x, y) = (p.0 - c.0, p.1 - c.1);
        sxx += x * x;
        syy += y * y;
        sxy += x * y;
    }
    let angle = 0.5 * (2.0 * sxy).atan2(sxx - syy);
    let (s, co) = angle.sin_cos();
    let (mut su, mut sv) = (0.0, 0.0);
    for p in samples {
        let (x, y) = (p.0 - c.0, p.1 - c.1);
        su += (x * co + y * s).powi(2);
        sv += (-x * s + y * co).powi(2);
    }
    // For points spread evenly around an ellipse, rms along an axis = semi-axis / √2.
    let a = (2.0 * su / n).sqrt().max(0.5);
    let b = (2.0 * sv / n).sqrt().max(0.5);
    let err = samples
        .iter()
        .map(|p| {
            let (x, y) = (p.0 - c.0, p.1 - c.1);
            let (u, v) = (x * co + y * s, -x * s + y * co);
            (((u / a).powi(2) + (v / b).powi(2)).sqrt() - 1.0).abs()
        })
        .sum::<f32>()
        / n;
    (c, a, b, angle, err)
}

/// Recognizes a shape, or None if the stroke is not clearly one.
pub fn recognize(points: &[InkPoint]) -> Option<Shape> {
    let p: Vec<V2> = points.iter().map(|q| (q.x, q.y)).collect();
    if p.len() < 2 {
        return None;
    }
    let length = path_length(&p);
    if length < MIN_LENGTH {
        return None;
    }
    let (start, end) = (p[0], *p.last().unwrap());
    let chord = dist(start, end);

    // Line: everything close to the chord.
    let max_dev = p.iter().map(|&q| point_segment_distance(q, start, end)).fold(0.0, f32::max);
    // (Path length is inflated by hand jitter, so only rule out back-and-forth.)
    if chord > 0.5 * length && max_dev <= (0.05 * chord).max(2.0) {
        let angle = snap_angle((end.1 - start.1).atan2(end.0 - start.0), PI / 4.0);
        let end = (start.0 + chord * angle.cos(), start.1 + chord * angle.sin());
        return Some(Shape::Line(start, end));
    }

    // Closed shapes: the end comes back near the start.
    if chord > 0.2 * length {
        return None;
    }
    let samples = resample(&p, 96);
    let (minx, maxx) = samples.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |m, q| (m.0.min(q.0), m.1.max(q.0)));
    let (miny, maxy) = samples.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |m, q| (m.0.min(q.1), m.1.max(q.1)));
    let size = ((maxx - minx).powi(2) + (maxy - miny).powi(2)).sqrt();
    if size < 6.0 {
        return None;
    }

    // Polygon corners: simplify the closed path, then merge the start/end corner.
    let mut closed = samples.clone();
    closed.push(samples[0]);
    let keep = rdp(&closed, 0.07 * size);
    let mut corners: Vec<V2> = keep.iter().map(|&i| closed[i]).collect();
    corners.pop(); // same as the first
    // The start point is often mid-edge: drop it if it is nearly collinear.
    if corners.len() > 3 {
        let n = corners.len();
        if point_segment_distance(corners[0], corners[n - 1], corners[1]) < 0.05 * size {
            corners.remove(0);
        }
    }
    let poly_err = if (3..=6).contains(&corners.len()) { polygon_error(&samples, &corners) / size } else { f32::INFINITY };
    let (center, a, b, angle, ell_err) = fit_ellipse(&samples);

    if poly_err < 0.03 && poly_err < 0.6 * ell_err {
        return Some(Shape::Polygon(refine_polygon(corners)));
    }
    if ell_err < 0.1 {
        let (a, b, angle) = if (a - b).abs() < 0.12 * a.max(b) {
            let r = 0.5 * (a + b);
            (r, r, 0.0)
        } else {
            (a, b, snap_angle(angle, PI / 2.0))
        };
        return Some(Shape::Ellipse { center, a, b, angle });
    }
    if poly_err < 0.045 {
        return Some(Shape::Polygon(refine_polygon(corners)));
    }
    None
}

/// Quadrilaterals with near-right angles become exact rectangles.
fn refine_polygon(corners: Vec<V2>) -> Vec<V2> {
    if corners.len() != 4 {
        return corners;
    }
    let right = (0..4).all(|i| {
        let (p, q, r) = (corners[(i + 3) % 4], corners[i], corners[(i + 1) % 4]);
        let (u, v) = ((p.0 - q.0, p.1 - q.1), (r.0 - q.0, r.1 - q.1));
        let cos = (u.0 * v.0 + u.1 * v.1) / ((u.0.hypot(u.1)) * (v.0.hypot(v.1))).max(1e-6);
        cos.abs() < 0.26 // within ~15° of 90°
    });
    if !right {
        return corners;
    }
    // Orientation of the longest edge, snapped to the axes.
    let (i, _) = (0..4)
        .map(|i| (i, dist(corners[i], corners[(i + 1) % 4])))
        .fold((0, 0.0), |m, x| if x.1 > m.1 { x } else { m });
    let (p, q) = (corners[i], corners[(i + 1) % 4]);
    let angle = snap_angle((q.1 - p.1).atan2(q.0 - p.0), PI / 2.0);
    let (s, c) = angle.sin_cos();
    let local: Vec<V2> = corners.iter().map(|p| (p.0 * c + p.1 * s, -p.0 * s + p.1 * c)).collect();
    let (u0, u1) = local.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |m, q| (m.0.min(q.0), m.1.max(q.0)));
    let (v0, v1) = local.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |m, q| (m.0.min(q.1), m.1.max(q.1)));
    [(u0, v0), (u1, v0), (u1, v1), (u0, v1)].iter().map(|&(u, v)| (u * c - v * s, u * s + v * c)).collect()
}

/// Points of the clean shape, spaced about 1 pt apart, carrying the stroke's
/// typical pressure and tilt.
pub fn shape_points(shape: &Shape, stroke: &[InkPoint]) -> Vec<InkPoint> {
    let median = |f: fn(&InkPoint) -> f32| -> f32 {
        let mut v: Vec<f32> = stroke.iter().map(f).collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v[v.len() / 2]
    };
    let pressure = median(|p| p.pressure);
    let altitude = median(|p| p.altitude);
    let azimuth = stroke.last().map(|p| p.azimuth).unwrap_or(0.0);
    let duration = stroke.last().map(|p| p.t).unwrap_or(0.0);

    let path: Vec<V2> = match shape {
        Shape::Line(a, b) => vec![*a, *b],
        Shape::Ellipse { center, a, b, angle } => {
            let n = ((PI * (a + b)) as usize).clamp(32, 720);
            let (s, c) = angle.sin_cos();
            (0..=n)
                .map(|i| {
                    let t = i as f32 / n as f32 * TAU;
                    let (u, v) = (a * t.cos(), b * t.sin());
                    (center.0 + u * c - v * s, center.1 + u * s + v * c)
                })
                .collect()
        }
        Shape::Polygon(corners) => {
            let mut v = corners.clone();
            v.push(corners[0]);
            v
        }
    };
    // Densify straight segments so pressure/width stay uniform along them.
    let mut dense: Vec<V2> = vec![path[0]];
    for w in path.windows(2) {
        let steps = (dist(w[0], w[1]).ceil() as usize).max(1);
        for k in 1..=steps {
            let t = k as f32 / steps as f32;
            dense.push((w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t));
        }
    }
    let n = dense.len().max(2) - 1;
    dense
        .iter()
        .enumerate()
        .map(|(i, &(x, y))| {
            InkPoint { x, y, pressure, altitude, azimuth, t: duration * i as f32 / n as f32 }.quantized()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wobbly(f: impl Fn(f32) -> (f32, f32), n: usize) -> Vec<InkPoint> {
        (0..=n)
            .map(|i| {
                let t = i as f32 / n as f32;
                let (x, y) = f(t);
                let j = (i as f32 * 1.7).sin() * 0.8; // hand jitter
                InkPoint::new(x + j, y - j, 0.15)
            })
            .collect()
    }

    #[test]
    fn line_snaps_to_horizontal() {
        let pts = wobbly(|t| (10.0 + 100.0 * t, 50.0 + 3.0 * t), 80);
        match recognize(&pts) {
            Some(Shape::Line(a, b)) => assert!((a.1 - b.1).abs() < 0.01, "{a:?} {b:?}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn circle_and_ellipse() {
        let circle = wobbly(|t| (100.0 + 40.0 * (t * TAU).cos(), 100.0 + 41.0 * (t * TAU).sin()), 200);
        match recognize(&circle) {
            Some(Shape::Ellipse { a, b, .. }) => assert!((a - b).abs() < 1e-3 && (a - 40.5).abs() < 3.0, "{a} {b}"),
            other => panic!("{other:?}"),
        }
        let ellipse = wobbly(|t| (100.0 + 70.0 * (t * TAU).cos(), 100.0 + 30.0 * (t * TAU).sin()), 200);
        match recognize(&ellipse) {
            Some(Shape::Ellipse { a, b, angle, .. }) => {
                assert!((a - 70.0).abs() < 5.0 && (b - 30.0).abs() < 5.0, "{a} {b}");
                assert_eq!(angle, 0.0);
            }
            other => panic!("{other:?}"),
        }
    }

    fn polyline(corners: &[V2], per_edge: usize) -> impl Fn(f32) -> (f32, f32) + '_ {
        move |t| {
            let n = corners.len();
            let x = t * n as f32;
            let i = (x.floor() as usize).min(n - 1);
            let f = x - i as f32;
            let _ = per_edge;
            let (a, b) = (corners[i], corners[(i + 1) % n]);
            (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f)
        }
    }

    #[test]
    fn rectangle_and_triangle() {
        let rect = [(10.0, 10.0), (130.0, 12.0), (128.0, 80.0), (11.0, 79.0)];
        match recognize(&wobbly(polyline(&rect, 0), 240)) {
            Some(Shape::Polygon(c)) => {
                assert_eq!(c.len(), 4);
                // Axis aligned after refinement.
                assert!((c[0].1 - c[1].1).abs() < 0.01 && (c[1].0 - c[2].0).abs() < 0.01, "{c:?}");
            }
            other => panic!("{other:?}"),
        }
        let tri = [(50.0, 10.0), (110.0, 100.0), (-10.0, 100.0)];
        match recognize(&wobbly(polyline(&tri, 0), 240)) {
            Some(Shape::Polygon(c)) => assert_eq!(c.len(), 3),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn scribbles_are_not_shapes() {
        let s = wobbly(|t| (t * 100.0, 30.0 * (t * 25.0).sin()), 300);
        assert_eq!(recognize(&s), None);
        assert_eq!(recognize(&wobbly(|t| (t * 3.0, 0.0), 10)), None); // too short
    }

    #[test]
    fn shape_points_are_dense_and_uniform() {
        let stroke = wobbly(|t| (100.0 * t, 0.0), 50);
        let pts = shape_points(&Shape::Line((0.0, 0.0), (100.0, 0.0)), &stroke);
        assert!(pts.len() >= 100);
        assert!(pts.iter().all(|p| p.pressure == pts[0].pressure && p.y == 0.0));
    }
}
