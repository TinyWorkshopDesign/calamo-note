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

/// Half width (radius) of the stroke at a point.
pub fn radius(style: &StrokeStyle, p: &InkPoint) -> f32 {
    match style.tool {
        Tool::Pen => 0.5 * pen_width(style.width, p.pressure, p.altitude),
        Tool::Highlighter => 0.5 * style.width,
    }
}

/// Upper bound of `radius` for any point of a stroke with this style.
pub fn max_radius(style: &StrokeStyle) -> f32 {
    match style.tool {
        Tool::Pen => 0.5 * style.width * (MIN_WIDTH_FACTOR + PRESSURE_WIDTH_RANGE) * (1.0 + TILT_WIDTH_GAIN),
        Tool::Highlighter => 0.5 * style.width,
    }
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
        assert!(pen_width(2.0, 1.0, 0.0) <= 2.0 * max_radius(&StrokeStyle { tool: Tool::Pen, color: crate::model::Color(0), width: 2.0 }) + 1e-4);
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
