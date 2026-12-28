//! Ink model: width curve and live smoothing of input samples.

use crate::model::{InkPoint, StrokeStyle, Tool};
use std::f32::consts::FRAC_PI_2;

/// Pressure gain. Normalized Pencil force while writing normally sits around
/// 0.01...0.25, so the curve saturates early: 1 - exp(-p / PRESSURE_GAIN).
pub const PRESSURE_GAIN: f32 = 0.12;
/// Width factor at zero pressure (the thinnest hairline relative to nominal).
pub const MIN_WIDTH_FACTOR: f32 = 0.3;
/// Width factor added at full pressure.
pub const PRESSURE_WIDTH_RANGE: f32 = 0.95;
/// Extra width when the pencil lies flat (altitude 0).
pub const TILT_WIDTH_GAIN: f32 = 0.6;

/// Exponential smoothing factors (1 = no smoothing), applied per input sample.
pub const POSITION_SMOOTHING: f32 = 0.55;
pub const PRESSURE_SMOOTHING: f32 = 0.35;

/// Pen width as a function of pressure (0...1) and altitude (radians).
pub fn pen_width(nominal: f32, pressure: f32, altitude: f32) -> f32 {
    let p = pressure.clamp(0.0, 1.0);
    let gain = 1.0 - (-p / PRESSURE_GAIN).exp();
    let pressure_factor = MIN_WIDTH_FACTOR + PRESSURE_WIDTH_RANGE * gain;
    let tilt = 1.0 - altitude.clamp(0.0, FRAC_PI_2) / FRAC_PI_2;
    nominal * pressure_factor * (1.0 + TILT_WIDTH_GAIN * tilt)
}

fn gain(pressure: f32, k: f32) -> f32 {
    1.0 - (-pressure.clamp(0.0, 1.0) / k).exp()
}

fn tilt(altitude: f32) -> f32 {
    1.0 - altitude.clamp(0.0, FRAC_PI_2) / FRAC_PI_2
}

/// Angle of the fountain pen's nib edge (radians from +x, y down): a stroke
/// along this direction is thinnest, across it thickest.
pub const NIB_ANGLE: f32 = -0.7;

/// Width of a stroke at a point, without the direction-dependent part.
fn base_width(style: &StrokeStyle, p: &InkPoint) -> f32 {
    let w = style.width;
    match style.tool {
        Tool::Pen => pen_width(w, p.pressure, p.altitude),
        Tool::Highlighter if style.pressure => w * (0.35 + 0.9 * gain(p.pressure, 0.15)),
        Tool::Highlighter => w,
        Tool::Ballpoint => w * (0.75 + 0.35 * gain(p.pressure, 0.12)) * (1.0 + 0.15 * tilt(p.altitude)),
        Tool::Fountain => w * (0.7 + 0.5 * gain(p.pressure, 0.12)),
        Tool::Brush => w * (0.12 + 2.0 * gain(p.pressure, 0.18).powf(1.3)) * (1.0 + 1.0 * tilt(p.altitude)),
        Tool::Pencil => w * (1.05 + 0.5 * gain(p.pressure, 0.12)),
    }
}

/// Half width at a point, independent of direction (hit testing, bounds).
/// For the fountain pen this is the mean over directions.
pub fn radius(style: &StrokeStyle, p: &InkPoint) -> f32 {
    let w = base_width(style, p);
    0.5 * match style.tool {
        Tool::Fountain => w * 0.85,
        // Shading: the mean of the contact ellipse's axes.
        Tool::Pencil => w * (1.0 + 0.5 * (PENCIL_MAJOR + PENCIL_MINOR) * pencil_shade(p.altitude)),
        _ => w,
    }
}

/// How much a tilted pencil shades instead of writing: 0 at normal writing
/// angles, 1 with the Pencil almost flat.
pub fn pencil_shade(altitude: f32) -> f32 {
    let t = ((tilt(altitude) - 0.45) / 0.4).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Extra size of the tilted lead's contact ellipse at full shade, relative to
/// the writing width: along the lean direction (major) and across it (minor).
pub const PENCIL_MAJOR: f32 = 6.0;
pub const PENCIL_MINOR: f32 = 1.0;

/// Extra width of what is drawn of a pencil line, for its soft edges: the shader fades
/// them out, so the line looks as wide as `radius`, which is still what is touched.
pub const PENCIL_SOFT_EDGE: f32 = 1.15;

/// Upper bound of the half width for any point of a stroke with this style.
pub fn max_radius(style: &StrokeStyle) -> f32 {
    let w = style.width;
    0.5 * match style.tool {
        Tool::Pen => w * (MIN_WIDTH_FACTOR + PRESSURE_WIDTH_RANGE) * (1.0 + TILT_WIDTH_GAIN),
        Tool::Highlighter => w * if style.pressure { 1.25 } else { 1.0 },
        Tool::Ballpoint => w * 1.1 * 1.15,
        Tool::Fountain => w * 1.2 * 1.25,
        Tool::Brush => w * 2.12 * 2.0,
        Tool::Pencil => w * 1.55 * PENCIL_SOFT_EDGE * (1.0 + PENCIL_MAJOR),
    }
}

/// Opacity factor at a point (multiplies the color's alpha). For the pencil
/// it is graphite coverage, used by the grain shader.
pub fn opacity(style: &StrokeStyle, p: &InkPoint) -> f32 {
    match style.tool {
        // For the pencil this is graphite coverage: how far into the paper's
        // tooth the lead reaches (the shader turns it into grain).
        Tool::Pencil => (0.3 + 0.65 * gain(p.pressure, 0.12)) * (1.0 - 0.55 * pencil_shade(p.altitude)),
        _ => 1.0,
    }
}

/// Surface material for the shader: 0 = solid, 1 = graphite grain.
pub fn material(style: &StrokeStyle) -> u32 {
    if style.tool == Tool::Pencil { 1 } else { 0 }
}

/// Pencil width whose grain uses the paper texture at its default size.
pub const PENCIL_REFERENCE_WIDTH: f32 = 2.4;

/// Texture detail scale for the shader: pencil grain is proportional to the
/// stroke width (clamped), so a thin line drawn zoomed in stays continuous and
/// the grain of a thick one stays fine.
pub fn texture_scale(style: &StrokeStyle) -> f32 {
    match style.tool {
        Tool::Pencil => (style.width / PENCIL_REFERENCE_WIDTH).clamp(0.1, 1.5),
        _ => 1.0,
    }
}

/// Distance over which a brush stroke tapers in at its start and out at its end.
const BRUSH_TAPER: f32 = 8.0;

/// Per-point (x, y, half width, opacity) used for tessellation. Unlike
/// `radius` this includes the direction (fountain nib) and end tapers (brush).
pub fn profile(points: &[InkPoint], style: &StrokeStyle) -> Vec<(f32, f32, f32, f32)> {
    let n = points.len();
    let mut out: Vec<(f32, f32, f32, f32)> =
        points.iter().map(|p| (p.x, p.y, 0.5 * base_width(style, p), opacity(style, p))).collect();
    match style.tool {
        Tool::Fountain if n > 1 => {
            let angle = if style.nib_turned { NIB_ANGLE + FRAC_PI_2 } else { NIB_ANGLE };
            let (nx, ny) = (angle.cos(), angle.sin());
            for i in 0..n {
                // Direction over a few neighbours, so jitter does not flicker the width.
                let a = &points[i.saturating_sub(2)];
                let b = &points[(i + 2).min(n - 1)];
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let l = (dx * dx + dy * dy).sqrt();
                let across = if l > 1e-4 { ((dx * ny - dy * nx) / l).abs() } else { 0.6 };
                out[i].2 *= 0.25 + 1.0 * across;
            }
        }
        Tool::Pencil => {
            // A tilted lead touches the paper with an ellipse elongated in the
            // direction the Pencil leans (azimuth). The stroke is as wide as
            // that ellipse measured across the direction of motion: shading
            // sideways to the lean is wide, along it narrower.
            for i in 0..n {
                out[i].2 *= PENCIL_SOFT_EDGE;
                let shade = pencil_shade(points[i].altitude);
                if shade <= 0.0 {
                    continue;
                }
                let a = 1.0 + PENCIL_MAJOR * shade;
                let b = 1.0 + PENCIL_MINOR * shade;
                let p0 = &points[i.saturating_sub(2)];
                let p1 = &points[(i + 2).min(n - 1)];
                let (dx, dy) = (p1.x - p0.x, p1.y - p0.y);
                let l = (dx * dx + dy * dy).sqrt();
                let (ux, uy) = (points[i].azimuth.cos(), points[i].azimuth.sin());
                // Component of the lean direction across the motion (1 if no motion yet).
                let c = if l > 1e-4 { ((ux * -dy + uy * dx) / l).abs() } else { 1.0 };
                out[i].2 *= (a * a * c * c + b * b * (1.0 - c * c)).sqrt();
            }
        }
        Tool::Brush if n > 1 => {
            let mut along = vec![0.0f32; n];
            for i in 1..n {
                along[i] = along[i - 1] + ((points[i].x - points[i - 1].x).powi(2) + (points[i].y - points[i - 1].y).powi(2)).sqrt();
            }
            let total = along[n - 1];
            for i in 0..n {
                let d = along[i].min(total - along[i]);
                let t = (d / BRUSH_TAPER).clamp(0.0, 1.0);
                out[i].2 *= 0.25 + 0.75 * t * t * (3.0 - 2.0 * t);
            }
        }
        _ => {}
    }
    out
}

/// A raw input sample from the platform (absolute timestamp in seconds).
#[derive(Clone, Copy, Debug)]
pub struct RawSample {
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
    pub altitude: f32,
    pub azimuth: f32,
    pub timestamp: f64,
}

/// Turns raw samples into smoothed, quantized stroke points. The stored points
/// are the smoothed ones, so partial erasing never changes the shape of what is left.
/// While drawing, `tail` bridges the smoothing lag to the last raw sample and the
/// predicted samples; it is rendered but never stored.
#[derive(Debug, Default)]
pub struct StrokeBuilder {
    points: Vec<InkPoint>,
    state: Option<InkPoint>,
    last_raw: Option<InkPoint>,
    start_time: f64,
}

impl StrokeBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    fn to_point(&self, s: &RawSample) -> InkPoint {
        InkPoint {
            x: s.x,
            y: s.y,
            pressure: s.pressure.clamp(0.0, 1.0),
            altitude: s.altitude.clamp(0.0, FRAC_PI_2),
            azimuth: s.azimuth,
            t: ((s.timestamp - self.start_time).max(0.0)) as f32,
        }
    }

    pub fn add(&mut self, s: &RawSample) {
        if self.state.is_none() {
            self.start_time = s.timestamp;
            let p = self.to_point(s);
            self.state = Some(p);
            self.last_raw = Some(p);
            self.points.push(p.quantized());
            return;
        }
        let raw = self.to_point(s);
        let st = self.state.as_mut().unwrap();
        let k = POSITION_SMOOTHING;
        let kp = PRESSURE_SMOOTHING;
        st.x += k * (raw.x - st.x);
        st.y += k * (raw.y - st.y);
        st.pressure += kp * (raw.pressure - st.pressure);
        st.altitude += kp * (raw.altitude - st.altitude);
        st.azimuth = raw.azimuth;
        st.t = raw.t;
        let q = st.quantized();
        self.last_raw = Some(raw);
        if let Some(last) = self.points.last() {
            if last.x == q.x && last.y == q.y {
                // Same position after quantization: keep the latest attributes only.
                *self.points.last_mut().unwrap() = q;
                return;
            }
        }
        self.points.push(q);
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    pub fn points(&self) -> &[InkPoint] {
        &self.points
    }

    /// Points to render while drawing: stored points, then the last raw sample
    /// and the predicted samples (with the current smoothed pressure).
    pub fn preview(&self, predicted: &[RawSample]) -> Vec<InkPoint> {
        let mut out = self.points.clone();
        let (Some(st), Some(raw)) = (self.state, self.last_raw) else { return out };
        let mut push = |mut p: InkPoint| {
            p.pressure = st.pressure;
            p.altitude = st.altitude;
            out.push(p);
        };
        push(raw);
        for s in predicted {
            push(self.to_point(s));
        }
        out
    }

    /// Finishes the stroke at the last raw sample so it ends where the pen lifted.
    pub fn finish(mut self) -> Vec<InkPoint> {
        if let (Some(st), Some(raw)) = (self.state, self.last_raw) {
            let mut end = raw;
            end.pressure = st.pressure;
            end.altitude = st.altitude;
            let q = end.quantized();
            if let Some(last) = self.points.last() {
                if last.x != q.x || last.y != q.y {
                    self.points.push(q);
                }
            }
        }
        self.points
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_curve_tapers_visibly_in_writing_range() {
        let thin = pen_width(2.0, 0.01, FRAC_PI_2);
        let normal = pen_width(2.0, 0.12, FRAC_PI_2);
        let firm = pen_width(2.0, 0.23, FRAC_PI_2);
        assert!(thin < normal && normal < firm);
        // Light vs firm writing must differ clearly (natural taper).
        assert!(firm / thin > 2.5, "ratio {}", firm / thin);
        // Normal writing is close to the nominal width.
        assert!((normal / 2.0 - 0.9).abs() < 0.2, "normal factor {}", normal / 2.0);
        // Tilt widens.
        assert!(pen_width(2.0, 0.12, 0.5) > normal);
        assert!(pen_width(2.0, 1.0, 0.0) <= 2.0 * max_radius(&StrokeStyle::new(Tool::Pen, crate::model::Color(0), 2.0)) + 1e-4);
    }

    fn style(tool: Tool) -> StrokeStyle {
        StrokeStyle::new(tool, crate::model::Color(0x000000ff), 2.0)
    }

    #[test]
    fn tools_have_distinct_behaviour() {
        let light = InkPoint::new(0.0, 0.0, 0.02);
        let firm = InkPoint::new(0.0, 0.0, 0.25);
        let ratio = |t: Tool| radius(&style(t), &firm) / radius(&style(t), &light);
        // Ballpoint barely reacts to pressure, brush a lot.
        assert!(ratio(Tool::Ballpoint) < 1.4);
        assert!(ratio(Tool::Brush) > 4.0, "brush {}", ratio(Tool::Brush));
        // Pencil: darker with pressure, lighter and wider when tilted.
        let s = style(Tool::Pencil);
        assert!(opacity(&s, &firm) > 1.4 * opacity(&s, &light));
        let mut tilted = firm;
        tilted.altitude = 0.3;
        assert!(opacity(&s, &tilted) < opacity(&s, &firm));
        assert!(radius(&s, &tilted) > 1.5 * radius(&s, &firm));
        // Normal writing angles do not shade.
        let mut writing = firm;
        writing.altitude = 0.95;
        assert_eq!(pencil_shade(writing.altitude), 0.0);
        assert_eq!(radius(&s, &writing), radius(&s, &firm));
        assert_eq!(material(&s), 1);
        assert_eq!(material(&style(Tool::Pen)), 0);
        // Every tool stays within its bound.
        for t in [Tool::Pen, Tool::Highlighter, Tool::Ballpoint, Tool::Fountain, Tool::Brush, Tool::Pencil] {
            let st = style(t);
            for p in [0.0, 0.1, 1.0] {
                for alt in [0.0, 0.8, FRAC_PI_2] {
                    let mut q = InkPoint::new(0.0, 0.0, p);
                    q.altitude = alt;
                    for r in profile(&[q, InkPoint { x: 10.0, ..q }], &st) {
                        assert!(r.2 <= max_radius(&st) + 1e-4, "{t:?} {p} {alt}");
                    }
                }
            }
        }
    }

    #[test]
    fn fountain_width_follows_direction() {
        let s = style(Tool::Fountain);
        let line = |dx: f32, dy: f32| -> f32 {
            let pts: Vec<InkPoint> = (0..10).map(|i| InkPoint::new(i as f32 * dx, i as f32 * dy, 0.15)).collect();
            profile(&pts, &s)[5].2
        };
        let along = line(NIB_ANGLE.cos(), NIB_ANGLE.sin());
        let across = line(-NIB_ANGLE.sin(), NIB_ANGLE.cos());
        assert!(across > 3.0 * along, "across {across} along {along}");
    }

    #[test]
    fn pencil_shading_follows_the_lean_direction() {
        let s = style(Tool::Pencil);
        // Horizontal stroke with the Pencil almost flat.
        let width = |azimuth: f32| -> f32 {
            let pts: Vec<InkPoint> = (0..10)
                .map(|i| InkPoint { altitude: 0.2, azimuth, ..InkPoint::new(i as f32, 0.0, 0.15) })
                .collect();
            profile(&pts, &s)[5].2
        };
        let leaning_across = width(std::f32::consts::FRAC_PI_2);
        let leaning_along = width(0.0);
        assert!(leaning_across > 3.0 * leaning_along, "across {leaning_across} along {leaning_along}");
        assert!(leaning_across <= max_radius(&s));
    }

    #[test]
    fn brush_tapers_at_both_ends() {
        let pts: Vec<InkPoint> = (0..=40).map(|i| InkPoint::new(i as f32, 0.0, 0.2)).collect();
        let prof = profile(&pts, &style(Tool::Brush));
        assert!(prof[0].2 < 0.5 * prof[20].2);
        assert!(prof[40].2 < 0.5 * prof[20].2);
    }

    fn sample(x: f32, y: f32, t: f64) -> RawSample {
        RawSample { x, y, pressure: 0.2, altitude: 1.2, azimuth: 0.0, timestamp: t }
    }

    #[test]
    fn builder_smooths_and_ends_at_last_raw_sample() {
        let mut b = StrokeBuilder::new();
        for i in 0..10 {
            b.add(&sample(i as f32 * 10.0, 0.0, 100.0 + i as f64 / 240.0));
        }
        // Smoothing lags behind the raw input.
        assert!(b.points().last().unwrap().x < 90.0);
        let preview = b.preview(&[sample(100.0, 0.0, 0.0)]);
        assert_eq!(preview.last().unwrap().x, 100.0);
        let pts = b.finish();
        assert_eq!(pts.last().unwrap().x, 90.0);
        assert_eq!(pts[0].t, 0.0);
        assert!(pts.last().unwrap().t > 0.03);
        // Stored points are already quantized.
        for p in &pts {
            assert_eq!(*p, p.quantized());
        }
    }
}
