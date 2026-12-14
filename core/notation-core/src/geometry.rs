//! Small 2D helpers.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
}

impl Rect {
    pub fn empty() -> Rect {
        Rect { min_x: f32::INFINITY, min_y: f32::INFINITY, max_x: f32::NEG_INFINITY, max_y: f32::NEG_INFINITY }
    }
    pub fn include(&mut self, x: f32, y: f32) {
        self.min_x = self.min_x.min(x);
        self.min_y = self.min_y.min(y);
        self.max_x = self.max_x.max(x);
        self.max_y = self.max_y.max(y);
    }
    pub fn outset(self, d: f32) -> Rect {
        Rect { min_x: self.min_x - d, min_y: self.min_y - d, max_x: self.max_x + d, max_y: self.max_y + d }
    }
    pub fn intersects(&self, o: &Rect) -> bool {
        self.min_x <= o.max_x && o.min_x <= self.max_x && self.min_y <= o.max_y && o.min_y <= self.max_y
    }
    pub fn is_empty(&self) -> bool {
        self.min_x > self.max_x || self.min_y > self.max_y
    }
}

pub type V2 = (f32, f32);

#[inline]
pub fn sub(a: V2, b: V2) -> V2 {
    (a.0 - b.0, a.1 - b.1)
}
#[inline]
pub fn dot(a: V2, b: V2) -> f32 {
    a.0 * b.0 + a.1 * b.1
}
#[inline]
pub fn len(a: V2) -> f32 {
    dot(a, a).sqrt()
}

/// Distance from point p to segment ab.
pub fn point_segment_distance(p: V2, a: V2, b: V2) -> f32 {
    let ab = sub(b, a);
    let ap = sub(p, a);
    let l2 = dot(ab, ab);
    let t = if l2 > 1e-12 { (dot(ap, ab) / l2).clamp(0.0, 1.0) } else { 0.0 };
    len(sub(ap, (ab.0 * t, ab.1 * t)))
}

fn cross(a: V2, b: V2) -> f32 {
    a.0 * b.1 - a.1 * b.0
}

/// Distance between segments ab and cd (0 when they cross).
pub fn segment_segment_distance(a: V2, b: V2, c: V2, d: V2) -> f32 {
    let r = sub(b, a);
    let s = sub(d, c);
    let denom = cross(r, s);
    if denom.abs() > 1e-12 {
        let t = cross(sub(c, a), s) / denom;
        let u = cross(sub(c, a), r) / denom;
        if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
            return 0.0;
        }
    }
    point_segment_distance(a, c, d)
        .min(point_segment_distance(b, c, d))
        .min(point_segment_distance(c, a, b))
        .min(point_segment_distance(d, a, b))
}

/// Even-odd point-in-polygon test.
pub fn point_in_polygon(p: V2, poly: &[V2]) -> bool {
    let mut inside = false;
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// 2D affine transform (same layout as CGAffineTransform):
/// x' = a·x + c·y + tx, y' = b·x + d·y + ty.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Affine {
    pub const IDENTITY: Affine = Affine { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: 0.0, ty: 0.0 };

    pub fn translation(x: f32, y: f32) -> Affine {
        Affine { tx: x, ty: y, ..Affine::IDENTITY }
    }

    pub fn apply(&self, p: V2) -> V2 {
        (self.a * p.0 + self.c * p.1 + self.tx, self.b * p.0 + self.d * p.1 + self.ty)
    }

    /// Mean linear scale (for stroke widths).
    pub fn scale(&self) -> f32 {
        (self.a * self.d - self.b * self.c).abs().sqrt()
    }

    pub fn rotation(&self) -> f32 {
        self.b.atan2(self.a)
    }

    pub fn is_identity(&self) -> bool {
        *self == Affine::IDENTITY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances() {
        assert!((point_segment_distance((0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)) - 1.0).abs() < 1e-6);
        assert!((point_segment_distance((3.0, 0.0), (-1.0, 0.0), (1.0, 0.0)) - 2.0).abs() < 1e-6);
        assert_eq!(segment_segment_distance((0.0, -1.0), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)), 0.0);
        assert!((segment_segment_distance((0.0, 0.0), (1.0, 0.0), (0.0, 2.0), (1.0, 2.0)) - 2.0).abs() < 1e-6);
    }

    #[test]
    fn polygon_and_affine() {
        let sq = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        assert!(point_in_polygon((5.0, 5.0), &sq));
        assert!(!point_in_polygon((15.0, 5.0), &sq));
        let r = Affine { a: 0.0, b: 2.0, c: -2.0, d: 0.0, tx: 1.0, ty: 0.0 }; // rotate 90°, scale 2
        assert_eq!(r.apply((1.0, 0.0)), (1.0, 2.0));
        assert!((r.scale() - 2.0).abs() < 1e-6);
    }
}
