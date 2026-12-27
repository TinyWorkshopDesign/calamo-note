//! Notebook covers, drawn in code: papers, traditional patterns, bindings and
//! the paper the title is written on. The shell only adds the title's text.
//!
//! A cover is drawn on a 540 x 750 unit canvas at any resolution. The same
//! design, color and seed give the same picture on every device; the seed
//! (from the notebook id) moves fibres, creases and ink, as in handmade paper.

use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

pub const COVER_WIDTH: f64 = 540.0;
pub const COVER_HEIGHT: f64 = 750.0;

/// Cover of a notebook. An empty `design` shows the first page instead.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cover {
    /// Id in `catalog()`, or `photo`.
    pub design: String,
    /// The app chose this design and color. Older files give no such assurance.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub automatic: bool,
    /// `#rrggbb`, one of the design's colors; anything else means the first.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub color: String,
    /// How the title is shown, see `Label`; empty: as the design prefers.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// Package-relative path of the picture of a `photo` cover.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
}

pub const PHOTO: &str = "photo";

/// What carries the title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label {
    /// Tall pasted slip, title running down.
    Slip,
    /// Framed plate.
    Plate,
    /// Plain paper label.
    Label,
    /// Band around the cover.
    Band,
    /// Written on the cover itself.
    Plain,
    None,
}

/// Ending of the names of labels with rounded corners, as in `slip-round`.
const ROUND: &str = "-round";

impl Label {
    pub fn from_name(name: &str) -> Option<Label> {
        Some(match name.strip_suffix(ROUND).unwrap_or(name) {
            "slip" => Label::Slip,
            "plate" => Label::Plate,
            "label" => Label::Label,
            "band" => Label::Band,
            "plain" => Label::Plain,
            "none" => Label::None,
            _ => return None,
        })
    }
}

/// Where the shell writes the title, in cover units.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TitleArea {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Lines run down, from right to left.
    pub vertical: bool,
    pub centered: bool,
    /// 0xRRGGBBAA.
    pub color: u32,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Variant {
    pub name: &'static str,
    /// The swatch, and the name of the variant in files.
    #[serde(serialize_with = "hex_color")]
    pub color: u32,
    #[serde(skip)]
    inks: Inks,
}

/// Colors of a variant: paper, two pattern colors, thread, corner cloth (0 = none).
#[derive(Clone, Copy, Debug)]
struct Inks {
    ground: u32,
    a: u32,
    b: u32,
    thread: u32,
    corner: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Design {
    pub id: &'static str,
    pub name: &'static str,
    /// `simple`, `paper` or `pattern`.
    pub group: &'static str,
    /// Default way of showing the title.
    pub label: &'static str,
    pub variants: Vec<Variant>,
}

fn hex_color<S: serde::Serializer>(c: &u32, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&format!("#{c:06x}"))
}

fn variant(name: &'static str, color: u32, ground: u32, a: u32, b: u32, thread: u32, corner: u32) -> Variant {
    Variant { name, color, inks: Inks { ground, a, b, thread, corner } }
}

/// Lines of the motifs, and the title written under them.
const MOTIF_LINE: u32 = 0xfff1ce;
const MOTIF_TITLE: u32 = 0xfff4d7ff;

/// Designs with one line drawing on cloth, an elastic band and, unless there is a label, the
/// title below the drawing.
fn is_motif(id: &str) -> bool {
    matches!(id, "rosette" | "waves" | "orbit" | "leaf")
}

/// Every design, in the order shown to people.
pub fn catalog() -> Vec<Design> {
    let simple = || -> Vec<Variant> {
        [
            ("Navy", 0x234b6e), ("Green", 0x2b8a6b), ("Burgundy", 0x8c2f39), ("Periwinkle", 0x4d5a9c), ("Brick", 0xb5533c),
            ("Plum", 0x7a4a86), ("Mustard", 0xc9962e), ("Graphite", 0x3b3f46), ("Rose", 0xd08296), ("Sky", 0x4e8fb5),
        ]
        .into_iter()
        .map(|(n, c)| variant(n, c, c, 0, 0, 0, 0))
        .collect()
    };
    let motif = || -> Vec<Variant> {
        [
            ("Petrol", 0x135954), ("Terracotta", 0xb55334), ("Ultramarine", 0x283f65),
            ("Olive", 0x766539), ("Plum", 0x62364c), ("Walnut", 0x513120),
        ]
        .into_iter()
        .map(|(n, c)| variant(n, c, c, MOTIF_LINE, 0, 0, 0))
        .collect()
    };
    let v = variant;
    let d = |id, name, group, label, variants| Design { id, name, group, label, variants };
    vec![
        d("plain", "Plain", "simple", "label", simple()),
        d("stripes", "Stripes", "simple", "label", simple()),
        d("dots", "Dots", "simple", "band", simple()),
        d("arcs", "Arcs", "simple", "plain", simple()),
        d("rosette", "Rosette", "simple", "plain", motif()),
        d("waves", "Waves", "simple", "plain", motif()),
        d("orbit", "Orbit", "simple", "plain", motif()),
        d("leaf", "Leaf", "simple", "plain", motif()),
        d("kraft", "Kraft & Cloth", "simple", "plate", vec![
            v("Black", 0x24262c, 0xbe9a6b, 0x24262c, 0, 0, 0),
            v("Red", 0x8e2f2a, 0xbe9a6b, 0x8e2f2a, 0, 0, 0),
            v("Green", 0x2f5a43, 0xbe9a6b, 0x2f5a43, 0, 0, 0),
            v("Blue", 0x274872, 0xbe9a6b, 0x274872, 0, 0, 0),
        ]),
        d("kozo", "Kōzo", "paper", "slip", vec![
            v("Natural", 0xe9ddc2, 0xe9ddc2, 0, 0, 0x22334f, 0x2b4468),
            v("Rose", 0xe3c3b6, 0xe3c3b6, 0, 0, 0x7a2f35, 0x8c3a40),
            v("Sage", 0xc5cdae, 0xc5cdae, 0, 0, 0x3c4a2a, 0x4b5b35),
            v("Charcoal", 0x4b4a4b, 0x4b4a4b, 0, 0, 0xe9ddc2, 0),
        ]),
        d("unryu", "Unryū", "paper", "slip", vec![
            v("Mist", 0xc9d3d2, 0xc9d3d2, 0, 0, 0x8e2f35, 0),
            v("Cream", 0xe6d9ba, 0xe6d9ba, 0, 0, 0x22334f, 0),
            v("Pink", 0xdfb9ba, 0xdfb9ba, 0, 0, 0x5c3a6b, 0),
            v("Night", 0x34405a, 0x34405a, 0, 0, 0xefe6cf, 0),
        ]),
        d("momigami", "Momigami", "paper", "slip", vec![
            v("Persimmon", 0xa8623a, 0xa8623a, 0xe3b48a, 0, 0x3a2418, 0x3a2418),
            v("Moss", 0x5f6b43, 0x5f6b43, 0xb5be8f, 0, 0x262c18, 0x2c331d),
            v("Indigo", 0x33496e, 0x33496e, 0x93a8c8, 0, 0xefe6cf, 0x1b2a45),
            v("Wine", 0x7a3038, 0x7a3038, 0xd09a94, 0, 0xefe6cf, 0x471a20),
        ]),
        d("sunago", "Sunago", "paper", "slip", vec![
            v("Pine", 0x2e3a35, 0x2e3a35, 0x6b7d74, 0x141b18, 0xd9b45a, 0),
            v("Ink", 0x22242c, 0x22242c, 0x5d6272, 0x0d0e12, 0xd9b45a, 0),
            v("Vermilion", 0x8e2f28, 0x8e2f28, 0xc0675c, 0x4d130f, 0xe6c878, 0),
            v("Cream", 0xeadfc4, 0xeadfc4, 0xfffaec, 0xb79c6c, 0x8e2f28, 0),
        ]),
        d("suminagashi", "Suminagashi", "paper", "slip", vec![
            v("Ink", 0x23242a, 0xf3ede0, 0x23242a, 0x2b5590, 0x9b2f2a, 0),
            v("Indigo", 0x1f3f78, 0xf3ede0, 0x1f3f78, 0x5f9ac0, 0x1f3f78, 0),
            v("Vermilion", 0xb8402f, 0xf3ede0, 0x2a2425, 0xb8402f, 0x2a2425, 0),
            v("Pine", 0x2f6350, 0xf3ede0, 0x24453a, 0x5f9a78, 0x6b4a2a, 0),
        ]),
        d("aizome", "Aizome", "paper", "slip", vec![
            v("Indigo", 0x12264a, 0xefe7d4, 0x6fa0be, 0x12264a, 0xf2ead6, 0x16294b),
            v("Madder", 0x8a2a2c, 0xf1e6d3, 0xe0957c, 0x8a2a2c, 0xf2ead6, 0x5f1a1d),
            v("Tea", 0x2f4a2c, 0xf0ead2, 0xa5b676, 0x2f4a2c, 0xf2ead6, 0x243a22),
            v("Violet", 0x43285e, 0xf0e8dc, 0xb497c8, 0x43285e, 0xf2ead6, 0x321c48),
        ]),
        d("seigaiha", "Seigaiha", "pattern", "slip", vec![
            v("Indigo", 0x1f3f68, 0x1f3f68, 0xe9e1cc, 0, 0xefe6cf, 0xb9402f),
            v("Vermilion", 0xb03a2b, 0xb03a2b, 0xf3e3c8, 0, 0xf3e3c8, 0x22334f),
            v("Pine", 0x3a6552, 0x3a6552, 0xeae4cb, 0, 0xefe6cf, 0x24382f),
            v("Black & Gold", 0x23242b, 0x23242b, 0xc9a24b, 0, 0xc9a24b, 0),
        ]),
        d("asanoha", "Asanoha", "pattern", "slip", vec![
            v("Bengara", 0xa63a2b, 0xa63a2b, 0xf3e3c8, 0, 0xf3e3c8, 0),
            v("Indigo", 0x26436e, 0x26436e, 0xeae4d2, 0, 0xeae4d2, 0),
            v("Mustard", 0xb8872a, 0xb8872a, 0xf8edcf, 0, 0xf8edcf, 0),
            v("Ink", 0x2c2d33, 0x2c2d33, 0xd9d2c0, 0, 0xb9402f, 0),
        ]),
        d("shippo", "Shippō", "pattern", "slip", vec![
            v("Moss", 0x6e7f4f, 0x6e7f4f, 0x8d9c68, 0xf0e8cf, 0xf0e8cf, 0x3c4a2a),
            v("Rose", 0xad5a65, 0xad5a65, 0xc9808a, 0xf6e6dc, 0xf6e6dc, 0x6d2f3a),
            v("Teal", 0x2c696e, 0x2c696e, 0x4f8d8f, 0xeae6d2, 0xeae6d2, 0x173f43),
            v("Ink", 0x2b2c33, 0x2b2c33, 0x43454f, 0xc9a24b, 0xc9a24b, 0),
        ]),
        d("yagasuri", "Yagasuri", "pattern", "slip", vec![
            v("Purple", 0x5c3a6b, 0x5c3a6b, 0xe9dde6, 0xede3ea, 0xf3eaf0, 0x3e2549),
            v("Crimson", 0x9a2c34, 0x9a2c34, 0xf0ded8, 0xf5e8e2, 0xf5e8e2, 0x5f171e),
            v("Indigo", 0x274872, 0x274872, 0xdde4ea, 0xe8edf0, 0xe8edf0, 0x172c4a),
            v("Green", 0x3f6148, 0x3f6148, 0xe0e7d8, 0xebf0e3, 0xebf0e3, 0x263d2c),
        ]),
        d("chiyogami", "Chiyogami", "pattern", "slip", vec![
            v("Night", 0x23242b, 0x23242b, 0xc63d45, 0xf2e6da, 0xc63d45, 0),
            v("Crimson", 0x8a222e, 0x8a222e, 0xe9b9ae, 0xf6ead9, 0xe6c878, 0),
            v("Teal", 0x1f4f56, 0x1f4f56, 0xd0564f, 0xf2e6da, 0xe6c878, 0),
            v("Cream", 0xeee2c8, 0xeee2c8, 0xc63d45, 0x2f5d62, 0xb93a42, 0),
        ]),
    ]
}

// MARK: - Noise

type Rgb = [f64; 3];

fn rgb(c: u32) -> Rgb {
    [(c >> 16 & 255) as f64 / 255.0, (c >> 8 & 255) as f64 / 255.0, (c & 255) as f64 / 255.0]
}

fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn times(c: Rgb, k: f64) -> Rgb {
    [c[0] * k, c[1] * k, c[2] * k]
}

fn luminance(c: u32) -> f64 {
    let c = rgb(c);
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let mut x = self.0;
        x ^= x >> 33;
        x = x.wrapping_mul(0xff51afd7ed558ccd);
        x ^= x >> 33;
        (x >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }
    fn index(&mut self, n: usize) -> usize {
        ((self.next() * n as f64) as usize).min(n - 1)
    }
}

/// 0...1 from integer coordinates.
fn hash(x: i64, y: i64, s: i64) -> f64 {
    let mut n = x
        .wrapping_mul(374761393)
        .wrapping_add(y.wrapping_mul(668265263))
        .wrapping_add(s.wrapping_mul(1274126177)) as u64;
    n ^= n >> 13;
    n = n.wrapping_mul(0xff51afd7ed558ccd);
    n ^= n >> 33;
    n = n.wrapping_mul(0xc4ceb9fe1a85ec53);
    n ^= n >> 29;
    (n & 0xffffff) as f64 / 0xffffff as f64
}

fn noise(x: f64, y: f64, s: i64) -> f64 {
    let (i, j) = (x.floor(), y.floor());
    let (u, v) = (x - i, y - j);
    let (u, v) = (u * u * (3.0 - 2.0 * u), v * v * (3.0 - 2.0 * v));
    let (a, b) = (i as i64, j as i64);
    let p = hash(a, b, s) * (1.0 - u) + hash(a + 1, b, s) * u;
    let q = hash(a, b + 1, s) * (1.0 - u) + hash(a + 1, b + 1, s) * u;
    p * (1.0 - v) + q * v
}

fn fbm(x: f64, y: f64, s: i64) -> f64 {
    let (mut t, mut a, mut f) = (0.0, 0.5, 1.0);
    for k in 0..4 {
        t += a * noise(x * f, y * f, s + k);
        a *= 0.5;
        f *= 2.0;
    }
    t / 0.9375
}

fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Distance to the edge of a random cell, and a value of the cell.
fn cells(x: f64, y: f64, s: i64) -> (f64, f64) {
    let (i, j) = (x.floor() as i64, y.floor() as i64);
    let (mut a, mut b, mut value) = (9.0, 9.0, 0.0);
    for c in i - 1..=i + 1 {
        for d in j - 1..=j + 1 {
            let e = (c as f64 + hash(c, d, s) - x).hypot(d as f64 + hash(c, d, s + 7) - y);
            if e < a {
                b = a;
                a = e;
                value = hash(c, d, s + 13);
            } else if e < b {
                b = e;
            }
        }
    }
    (b - a, value)
}

// MARK: - Canvas

struct Canvas {
    w: usize,
    h: usize,
    /// Pixels per unit.
    scale: f64,
    px: Vec<Rgb>,
    /// Coverage of the line being drawn, so that it does not darken where it overlaps itself.
    mask: Vec<f64>,
}

type Pt = (f64, f64);

/// Rectangle with corners of radius `r`.
#[derive(Clone, Copy)]
struct Panel {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    r: f64,
}

impl Panel {
    /// Signed distance from the edge, negative inside.
    fn distance(&self, p: Pt) -> f64 {
        let dx = (p.0 - self.x - self.w / 2.0).abs() - self.w / 2.0 + self.r;
        let dy = (p.1 - self.y - self.h / 2.0).abs() - self.h / 2.0 + self.r;
        dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - self.r
    }
}

fn segment_distance(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = dx * dx + dy * dy;
    let t = if l == 0.0 { 0.0 } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l).clamp(0.0, 1.0) };
    (p.0 - a.0 - dx * t).hypot(p.1 - a.1 - dy * t)
}

impl Canvas {
    fn new(w: usize, h: usize, ground: u32) -> Canvas {
        Canvas { w, h, scale: w as f64 / COVER_WIDTH, px: vec![rgb(ground); w * h], mask: vec![0.0; w * h] }
    }

    /// Pixel range covering `lo..hi` units.
    fn span(&self, lo: f64, hi: f64, n: usize) -> std::ops::Range<usize> {
        let a = ((lo * self.scale).floor() - 1.0).clamp(0.0, n as f64) as usize;
        let b = ((hi * self.scale).ceil() + 1.0).clamp(0.0, n as f64) as usize;
        a..b.max(a)
    }

    fn unit(&self, i: usize) -> f64 {
        (i as f64 + 0.5) / self.scale
    }

    fn map(&mut self, f: impl Fn(f64, f64, Rgb) -> Rgb) {
        for j in 0..self.h {
            let y = self.unit(j);
            for i in 0..self.w {
                let k = j * self.w + i;
                self.px[k] = f(self.unit(i), y, self.px[k]);
            }
        }
    }

    /// Blends `color` where the signed distance (units, negative inside) says.
    fn shape(&mut self, lo: Pt, hi: Pt, color: u32, alpha: f64, distance: impl Fn(Pt) -> f64) {
        let c = rgb(color);
        for j in self.span(lo.1, hi.1, self.h) {
            for i in self.span(lo.0, hi.0, self.w) {
                let cover = (0.5 - distance((self.unit(i), self.unit(j))) * self.scale).clamp(0.0, 1.0);
                if cover > 0.0 {
                    let k = j * self.w + i;
                    self.px[k] = mix(self.px[k], c, cover * alpha);
                }
            }
        }
    }

    fn dot(&mut self, c: Pt, r: f64, color: u32, alpha: f64) {
        self.shape((c.0 - r, c.1 - r), (c.0 + r, c.1 + r), color, alpha, |p| (p.0 - c.0).hypot(p.1 - c.1) - r);
    }

    fn line(&mut self, a: Pt, b: Pt, width: f64, color: u32, alpha: f64) {
        self.polyline(&[a, b], width, color, alpha);
    }

    fn polyline(&mut self, p: &[Pt], width: f64, color: u32, alpha: f64) {
        let r = width / 2.0;
        // Thinner than a pixel: a pixel wide and fainter.
        let (r, alpha) = if r * self.scale < 0.5 { (0.5 / self.scale, alpha * r * self.scale * 2.0) } else { (r, alpha) };
        let bounds = |a: Pt, b: Pt| ((a.0.min(b.0) - r, a.1.min(b.1) - r), (a.0.max(b.0) + r, a.1.max(b.1) + r));
        for s in p.windows(2) {
            let (lo, hi) = bounds(s[0], s[1]);
            for j in self.span(lo.1, hi.1, self.h) {
                for i in self.span(lo.0, hi.0, self.w) {
                    let d = segment_distance((self.unit(i), self.unit(j)), s[0], s[1]) - r;
                    let k = j * self.w + i;
                    self.mask[k] = self.mask[k].max((0.5 - d * self.scale).clamp(0.0, 1.0));
                }
            }
        }
        let c = rgb(color);
        for s in p.windows(2) {
            let (lo, hi) = bounds(s[0], s[1]);
            for j in self.span(lo.1, hi.1, self.h) {
                for i in self.span(lo.0, hi.0, self.w) {
                    let k = j * self.w + i;
                    if self.mask[k] > 0.0 {
                        self.px[k] = mix(self.px[k], c, self.mask[k] * alpha);
                        self.mask[k] = 0.0;
                    }
                }
            }
        }
    }

    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, color: u32, alpha: f64) {
        self.panel(Panel { x, y, w, h, r: 0.0 }, color, alpha);
    }

    fn panel(&mut self, p: Panel, color: u32, alpha: f64) {
        self.shape((p.x, p.y), (p.x + p.w, p.y + p.h), color, alpha, |q| p.distance(q));
    }

    /// Outline `width` thick, `inset` from the edge of the panel.
    fn frame(&mut self, p: Panel, inset: f64, width: f64, color: u32) {
        // Thinner than a pixel: a pixel wide and fainter.
        let half = (width / 2.0).max(0.5 / self.scale);
        let alpha = width / 2.0 / half;
        let p = Panel { x: p.x + inset, y: p.y + inset, w: p.w - 2.0 * inset, h: p.h - 2.0 * inset, r: (p.r - inset).max(0.0) };
        let (lo, hi) = ((p.x - half, p.y - half), (p.x + p.w + half, p.y + p.h + half));
        self.shape(lo, hi, color, alpha, |q| p.distance(q).abs() - half);
    }

    /// Soft shadow around a panel.
    fn shadow(&mut self, p: Panel, blur: f64, alpha: f64) {
        for j in self.span(p.y - blur, p.y + p.h + blur, self.h) {
            for i in self.span(p.x - blur, p.x + p.w + blur, self.w) {
                let d = p.distance((self.unit(i), self.unit(j)));
                let k = j * self.w + i;
                self.px[k] = times(self.px[k], 1.0 - alpha * (1.0 - smooth(0.0, blur, d)));
            }
        }
    }

    /// Convex polygon, any winding.
    fn polygon(&mut self, p: &[Pt], color: u32, alpha: f64) {
        let area: f64 = (0..p.len()).map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            a.0 * b.1 - b.0 * a.1
        }).sum();
        let sign = if area < 0.0 { -1.0 } else { 1.0 };
        let fold = |f: fn(f64, f64) -> f64, g: fn(&Pt) -> f64| p.iter().map(g).fold(g(&p[0]), f);
        let lo = (fold(f64::min, |q| q.0), fold(f64::min, |q| q.1));
        let hi = (fold(f64::max, |q| q.0), fold(f64::max, |q| q.1));
        self.shape(lo, hi, color, alpha, |q| {
            (0..p.len()).map(|i| {
                let (a, b) = (p[i], p[(i + 1) % p.len()]);
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                sign * (dy * (q.0 - a.0) - dx * (q.1 - a.1)) / dx.hypot(dy).max(1e-9)
            }).fold(f64::MIN, f64::max)
        });
    }

    /// Soft clouds and the tooth of the paper.
    fn tooth(&mut self, s: i64, cloud: f64, grain: f64) {
        self.map(|x, y, c| {
            let k = 1.0
                + cloud * (fbm(x / 90.0, y / 90.0, s) - 0.5) * 2.0
                + grain * (noise(x / 1.6, y / 1.6, s + 40) - 0.5) * 2.0
                + grain * 0.7 * (noise(x / 5.0, y / 3.0, s + 60) - 0.5) * 2.0;
            times(c, k)
        });
    }

    fn fibres(&mut self, s: i64, f: Fibres) {
        let mut r = Rng((s as u64).wrapping_mul(977).wrapping_add(3));
        for _ in 0..f.count {
            let (mut x, mut y) = (r.range(-20.0, COVER_WIDTH + 20.0), r.range(-20.0, COVER_HEIGHT + 20.0));
            let (mut a, mut k) = (r.range(0.0, TAU), r.range(-f.curl, f.curl));
            let length = r.range(f.length.0, f.length.1);
            let mut p = vec![(x, y)];
            let mut d = 0.0;
            while d < length {
                a += k * 0.25;
                k = (k + r.range(-f.curl, f.curl) * 0.35) * 0.93;
                x += a.cos() * 6.0;
                y += a.sin() * 6.0;
                p.push((x, y));
                d += 6.0;
            }
            let (color, alpha) = f.colors[r.index(f.colors.len())];
            let alpha = alpha * r.range(0.4, 1.0);
            self.polyline(&p, r.range(f.width.0, f.width.1), color, alpha);
        }
    }

    /// Final light from the top left, and a slightly worn edge.
    fn finish(self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.w * self.h * 4);
        for j in 0..self.h {
            for i in 0..self.w {
                let (x, y) = (self.unit(i), self.unit(j));
                let edge = x.min(y).min(COVER_WIDTH - x).min(COVER_HEIGHT - y);
                let bevel = 1.0 - smooth(0.0, 4.0, edge);
                let lit = x.min(y) <= (COVER_WIDTH - x).min(COVER_HEIGHT - y);
                let k = (1.03 - 0.035 * (x / COVER_WIDTH + y / COVER_HEIGHT)) * (1.0 - 0.26 * bevel);
                let c = times(self.px[j * self.w + i], k);
                let c = if lit { mix(c, [1.0; 3], 0.21 * bevel) } else { c };
                for v in c {
                    out.push((v.clamp(0.0, 1.0) * 255.0).round() as u8);
                }
                out.push(255);
            }
        }
        out
    }
}

struct Fibres<'a> {
    count: usize,
    length: (f64, f64),
    width: (f64, f64),
    colors: &'a [(u32, f64)],
    curl: f64,
}

/// Faint fibres of printed paper.
fn printed_fibres(count: usize, dark: &[(u32, f64)]) -> Fibres<'_> {
    Fibres { count, length: (20.0, 90.0), width: (0.5, 1.2), colors: dark, curl: 0.25 }
}

// MARK: - Bindings and labels

#[derive(Clone, Copy, PartialEq)]
enum Stitch {
    FourHole,
    Tortoise,
    HempLeaf,
}

/// Shade across the grain of a rolled spine. Work only on its narrow strip.
fn spine_relief(g: &mut Canvas, fold: f64, depth: f64) {
    for i in g.span(0.0, fold + 16.0, g.w) {
        let x = g.unit(i);
        let ridge = |center: f64, width: f64| 1.0 - smooth(0.0, width, (x - center).abs());
        let shade = 0.38 * ridge(0.0, 9.0) + 0.1 * ridge(fold - 9.0, 21.0) + 0.28 * ridge(fold, 6.0);
        let light = 0.17 * ridge(12.0, 14.0) + 0.12 * ridge(fold + 6.0, 8.0);
        for j in 0..g.h {
            let c = &mut g.px[j * g.w + i];
            *c = mix(times(*c, 1.0 - depth * shade), [1.0; 3], depth * light);
        }
    }
}

/// A strand has a rounded cross section. Its shadow falls to the lower right,
/// disappearing where the cord dives into the paper.
fn strand(g: &mut Canvas, a: Pt, b: Pt, thread: u32) {
    let length = (b.0 - a.0).hypot(b.1 - a.1);
    let (u, v) = ((b.0 - a.0) / length, (b.1 - a.1) / length);
    let dye = rgb(thread);
    // Fade out individual plies below the resolution of a thumbnail.
    let detail = smooth(0.32, 0.9, g.scale);
    for j in g.span(a.1.min(b.1) - 10.0, a.1.max(b.1) + 10.0, g.h) {
        let y = g.unit(j) - a.1;
        // Bound each row to the cord, even for long diagonal stitches.
        let mut xs = g.span(a.0.min(b.0) - 10.0, a.0.max(b.0) + 10.0, g.w);
        if v.abs() > 0.25 {
            let center = a.0 + y * u / v;
            let radius = 10.0 / v.abs();
            xs = g.span(center - radius, center + radius, g.w);
        }
        for i in xs {
            let x = g.unit(i) - a.0;
            let along = x * u + y * v;
            let side = y * u - x * v;
            let end = along.min(length - along);
            if end < -5.0 || side.abs() > 10.0 { continue; }
            let lift = smooth(0.0, 10.0, end);
            let d = side.hypot((-end).max(0.0));
            let twist = detail * ((along + side * 0.72) * TAU / 5.2).cos();
            let radius = 3.15 + 0.55 * lift + 0.18 * twist;
            let coverage = (0.5 + (radius - d) * g.scale).clamp(0.0, 1.0);
            let shadow = (side - (2.7 * u - 1.8 * v) * lift).abs();
            let c = &mut g.px[j * g.w + i];
            *c = times(*c, 1.0 - 0.46 * lift * (1.0 - smooth(2.0, 7.0, shadow)));
            if coverage == 0.0 { continue; }
            let normal = (side / radius).clamp(-1.0, 1.0);
            let light = (1.0 - normal * normal).sqrt() * 0.8 + (0.38 * v - 0.48 * u) * normal;
            let diffuse = 0.53 + 0.5 * light + 0.12 * twist;
            let sheen = smooth(0.54, 0.98, light + 0.14 * twist) * 0.36;
            let fiber = mix(times(dye, diffuse), [1.0, 0.98, 0.92], sheen);
            *c = mix(*c, times(fiber, 0.64 + 0.36 * lift), coverage);
        }
    }
}

/// Side binding with twisted thread; `corner`: cloth at both ends of the spine (0 = none).
fn binding(g: &mut Canvas, thread: u32, corner: u32, stitch: Stitch) {
    let x0 = 52.0;
    let holes = [66.0, 272.0, 478.0, 684.0];
    if corner != 0 {
        for (y, h) in [(0.0, holes[0]), (holes[3], COVER_HEIGHT - holes[3])] {
            let cloth = Panel { x: 0.0, y, w: x0, h, r: 0.0 };
            g.shadow(cloth, 4.0, 0.3);
            woven_cloth(g, cloth, corner);
        }
    }
    spine_relief(g, x0 + 16.0, 0.76);
    let mut lines = Vec::new();
    let mut punctures = Vec::new();
    let mut vertical = vec![0.0];
    for y in holes {
        vertical.push(y);
        lines.push(((x0, y), (-10.0, y)));
        if stitch == Stitch::Tortoise {
            for d in [-26.0, 26.0] {
                lines.push(((x0, y), (26.0, y + d)));
                punctures.push((26.0, y + d));
                lines.push(((26.0, y + d), (-10.0, y + d)));
            }
        }
    }
    if stitch == Stitch::HempLeaf {
        for p in holes.windows(2) {
            let m = (p[0] + p[1]) / 2.0;
            vertical.push(m);
            for (a, b) in [(p[0], m), (p[1], m), (m, m), (m, p[0]), (m, p[1])] {
                // Carry the thread around the edge instead of ending it on the face.
                lines.push(((x0, a), (-10.0, b + (b - a) * 10.0 / x0)));
            }
        }
    }
    vertical.sort_by(f64::total_cmp);
    punctures.extend(vertical.iter().skip(1).map(|&y| (x0, y)));
    vertical[0] = -10.0;
    vertical.push(COVER_HEIGHT + 10.0);
    for (x, y) in punctures {
        // Compressed paper, a raised lip on the lit edge and the dark hole.
        g.dot((x, y), 10.0, 0, 0.10);
        g.dot((x, y + 1.3), 7.6, 0xfff4da, 0.55);
        g.dot((x, y), 7.1, 0x23170e, 0.69);
        g.dot((x, y), 5.5, 0x100b08, 0.94);
    }
    for pair in vertical.windows(2) {
        strand(g, (x0, pair[0]), (x0, pair[1]), thread);
    }
    for (a, b) in lines {
        strand(g, a, b, thread);
    }
}

const LABEL_PAPER: u32 = 0xf6efdd;
const LABEL_INK: u32 = 0x26221eee;

/// Sizes of a label's title block.
struct LabelBox {
    /// Without a title to fit, and before getting larger.
    usual: Pt,
    min: Pt,
    max: Pt,
    /// Paper around the title: left, top, right, bottom.
    margins: [f64; 4],
}

/// `motif`: of a cover with a line drawing, that leaves room only below it.
fn label_box(label: Label, spine: f64, motif: bool) -> Option<LabelBox> {
    Some(match label {
        Label::Plain if motif => LabelBox { usual: (380.0, 48.0), min: (380.0, 48.0), max: (380.0, 118.0), margins: [0.0; 4] },
        Label::None => return None,
        // Slips are long whatever is written on them.
        Label::Slip => LabelBox { usual: (62.0, 342.0), min: (62.0, 342.0), max: (190.0, 520.0), margins: [15.0, 28.0, 15.0, 20.0] },
        Label::Plate => LabelBox { usual: (252.0, 122.0), min: (150.0, 70.0), max: (340.0, 330.0), margins: [24.0; 4] },
        Label::Label => LabelBox { usual: (320.0, 112.0), min: (150.0, 62.0), max: (350.0, 330.0), margins: [18.0, 12.0, 18.0, 12.0] },
        Label::Band => {
            let w = COVER_WIDTH - spine - 60.0;
            LabelBox { usual: (w, 92.0), min: (w, 72.0), max: (w, 250.0), margins: [34.0, 12.0, 26.0, 12.0] }
        }
        Label::Plain => {
            let w = COVER_WIDTH - spine - 90.0;
            LabelBox { usual: (w, 190.0), min: (w, 190.0), max: (w, 420.0), margins: [0.0; 4] }
        }
    })
}

/// Draws the label, as large as a title block of size `text` needs.
#[allow(clippy::too_many_arguments)]
fn draw_label(g: &mut Canvas, label: Label, round: bool, frame: Option<u32>, ground: u32, spine: f64, motif: bool, text: Option<Pt>) -> TitleArea {
    let paper = |g: &mut Canvas, p: Panel| {
        let Panel { x, y, w, h, .. } = p;
        g.shadow(Panel { x: x + 1.0, y: y + 2.0, ..p }, 6.0, 0.38);
        g.panel(p, LABEL_PAPER, 1.0);
        g.frame(p, 1.4, 1.4, 0xfffdf5);
        let mut r = Rng(99);
        for _ in 0..(w * h / 600.0) as usize {
            let (a, b) = (r.range(x + 10.0, x + w - 10.0), r.range(y + 10.0, y + h - 10.0));
            let to = (a + r.range(-9.0, 9.0), b + r.range(-9.0, 9.0));
            let alpha = r.range(0.08, 0.3);
            g.line((a, b), to, 0.9, 0x9a8662, alpha);
        }
    };
    let Some(b) = label_box(label, spine, motif) else { return TitleArea::default() };
    let (tw, th) = text.map_or(b.usual, |t| (t.0.clamp(b.min.0, b.max.0), t.1.clamp(b.min.1, b.max.1)));
    let [left, top, right, bottom] = b.margins;
    let (w, h) = (tw + left + right, th + top + bottom);
    // Labels grow from the middle of their usual place.
    let (x, y) = match label {
        Label::Slip => (104.0, 52.0),
        Label::Plate => (spine + 228.0 - w / 2.0, (235.0 - h / 2.0).max(90.0)),
        Label::Label => (spine + 240.0 - w / 2.0, (200.0 - h / 2.0).max(80.0)),
        Label::Band => (spine, 598.0 - h / 2.0),
        // From the bottom up, under the middle of the drawing.
        Label::Plain if motif => (MOTIF_CENTER - w / 2.0, 718.0 - h),
        Label::Plain | Label::None => (spine + 50.0, 84.0),
    };
    let panel = |r: f64| Panel { x, y, w, h, r: if round { r } else { 0.0 } };
    match label {
        Label::Slip => {
            let p = panel(26.0);
            paper(g, p);
            if let Some(c) = frame {
                g.frame(p, 7.0, 2.4, c);
                g.frame(p, 11.0, 0.9, c);
            }
        }
        Label::Plate => {
            let p = panel(38.0);
            paper(g, p);
            let c = frame.unwrap_or(0x24262c);
            g.frame(p, 9.0, 3.0, c);
            g.frame(p, 14.0, 1.0, c);
        }
        Label::Label => paper(g, panel(34.0)),
        // It goes around the cover: no corners to round.
        Label::Band => paper(g, Panel { x, y, w: w + 20.0, h, r: 0.0 }),
        Label::Plain | Label::None => {}
    }
    TitleArea {
        x: (x + left) as f32,
        y: (y + top) as f32,
        width: tw as f32,
        height: th as f32,
        vertical: label == Label::Slip,
        centered: matches!(label, Label::Plate | Label::Label) || motif && label == Label::Plain,
        color: if motif && label == Label::Plain { MOTIF_TITLE } else if label == Label::Plain && luminance(ground) <= 0.62 { 0xfffffff2 } else { LABEL_INK },
    }
}

/// Room for the title on a cover.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TitleRoom {
    /// Size of the title block before the label gets larger, and at most.
    pub usual: (f32, f32),
    pub max: (f32, f32),
    pub vertical: bool,
}

/// To lay out the title before drawing: its size then goes to `render`.
/// None if there is no title or the design is not known here.
pub fn title_room(cover: &Cover) -> Option<TitleRoom> {
    let (label, spine) = if cover.design == PHOTO {
        (photo_label(cover), PHOTO_SPINE)
    } else {
        let designs = catalog();
        let design = designs.iter().find(|d| d.id == cover.design)?;
        (design_label(cover, design), spine_width(design))
    };
    let b = label_box(label, spine, is_motif(&cover.design))?;
    let f = |p: Pt| (p.0 as f32, p.1 as f32);
    Some(TitleRoom { usual: f(b.usual), max: f(b.max), vertical: label == Label::Slip })
}

fn design_label(cover: &Cover, design: &Design) -> Label {
    Label::from_name(&cover.label).or(Label::from_name(design.label)).unwrap_or(Label::None)
}

fn photo_label(cover: &Cover) -> Label {
    Label::from_name(&cover.label).unwrap_or(Label::Label)
}

const PHOTO_SPINE: f64 = 59.0;

fn spine_width(design: &Design) -> f64 {
    match design.id {
        "kraft" => 84.0,
        id if is_motif(id) => 54.0,
        _ if design.group == "simple" => 59.0,
        _ => 74.0,
    }
}

// MARK: - Drawing

pub struct CoverImage {
    pub width: usize,
    pub height: usize,
    /// Opaque RGBA, rows from the top.
    pub pixels: Vec<u8>,
    pub title: TitleArea,
}

/// Seed of a notebook's cover.
pub fn seed_of(id: &str) -> u64 {
    // FNV-1a.
    id.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

/// Draws a cover `width` pixels wide; seed 0 is the sample shown when choosing.
/// `text`: size of the title block, in cover units, which the label adapts to.
/// None if the design is not known here (or is `photo`, see `render_photo`).
pub fn render(cover: &Cover, seed: u64, width: usize, text: Option<(f32, f32)>) -> Option<CoverImage> {
    let designs = catalog();
    let design = designs.iter().find(|d| d.id == cover.design)?;
    let v = design.variants.iter().find(|v| cover.color.eq_ignore_ascii_case(&format!("#{:06x}", v.color))).unwrap_or(&design.variants[0]);
    let width = width.clamp(16, 2160);
    let height = (width as f64 * COVER_HEIGHT / COVER_WIDTH).round() as usize;
    let mut g = Canvas::new(width, height, v.inks.ground);
    // Small multiples, so that the parts of a design never share noise.
    let s = (seed % 100_003) as i64 * 1009;
    draw(&mut g, design.id, v, s);

    let simple = design.group == "simple";
    let spine = spine_width(design);
    if design.id == "kraft" {
        cloth_spine(&mut g, spine, v.inks.a);
    } else if is_motif(design.id) {
        notebook_cloth(&mut g, spine);
    } else if simple {
        g.rect(0.0, 0.0, spine, COVER_HEIGHT, 0, 0.18);
        spine_relief(&mut g, spine, 1.0);
    } else {
        let stitch = match design.id {
            "unryu" => Stitch::Tortoise,
            "asanoha" => Stitch::HempLeaf,
            _ => Stitch::FourHole,
        };
        binding(&mut g, v.inks.thread, v.inks.corner, stitch);
    }
    let label = design_label(cover, design);
    let frame = match design.group {
        "pattern" if design.id == "chiyogami" => Some(v.inks.thread),
        "pattern" => Some(v.color),
        _ if design.id == "kraft" => Some(v.color),
        _ => None,
    };
    let title = draw_label(&mut g, label, cover.label.ends_with(ROUND), frame, v.inks.ground, spine, is_motif(design.id), text.map(|t| (t.0 as f64, t.1 as f64)));
    Some(CoverImage { width, height, pixels: g.finish(), title })
}

/// The label of a photo cover, drawn over `pixels` (opaque RGBA of a cover-shaped picture).
pub fn render_photo(cover: &Cover, pixels: &[u8], width: usize, text: Option<(f32, f32)>) -> Option<CoverImage> {
    let height = pixels.len() / 4 / width.max(1);
    if width == 0 || height == 0 || pixels.len() != width * height * 4 {
        return None;
    }
    let mut g = Canvas::new(width, height, 0);
    for (c, p) in g.px.iter_mut().zip(pixels.chunks_exact(4)) {
        *c = [p[0] as f64 / 255.0, p[1] as f64 / 255.0, p[2] as f64 / 255.0];
    }
    let spine = PHOTO_SPINE;
    g.rect(0.0, 0.0, spine, COVER_HEIGHT, 0, 0.18);
    spine_relief(&mut g, spine, 1.0);
    let label = photo_label(cover);
    let title = draw_label(&mut g, label, cover.label.ends_with(ROUND), None, 0, spine, false, text.map(|t| (t.0 as f64, t.1 as f64)));
    Some(CoverImage { width, height, pixels: g.finish(), title })
}

/// Stagger the warp and weft, leaving only the wider variations in small previews.
fn woven_cloth(g: &mut Canvas, panel: Panel, color: u32) {
    g.panel(panel, color, 1.0);
    let detail = smooth(0.35, 0.95, g.scale);
    for j in g.span(panel.y, panel.y + panel.h, g.h) {
        let y = g.unit(j);
        if y < panel.y || y >= panel.y + panel.h { continue; }
        for i in g.span(panel.x, panel.x + panel.w, g.w) {
            let x = g.unit(i);
            if x < panel.x || x >= panel.x + panel.w { continue; }
            let weave = (x * 1.6).sin() * (y * 1.6).cos();
            let nap = noise(x / 2.5, y / 5.0, 113);
            let c = &mut g.px[j * g.w + i];
            *c = mix(times(*c, 0.8 + 0.24 * nap), [1.0; 3], 0.045 + detail * 0.043 * weave);
        }
    }
}

/// Cloth tape over the spine.
fn cloth_spine(g: &mut Canvas, width: f64, color: u32) {
    let tape = Panel { x: 0.0, y: 0.0, w: width, h: COVER_HEIGHT, r: 0.0 };
    g.shadow(tape, 7.0, 0.38);
    woven_cloth(g, tape, color);
    spine_relief(g, width - 11.0, 1.0);
    g.rect(width - 2.0, 0.0, 1.5, COVER_HEIGHT, 0xffffff, 0.16);
}

/// Middle of the line drawings, between the spine and the elastic band.
const MOTIF_CENTER: f64 = 264.0;

/// One line drawing, on a sheet of 180 x 230 that fills the cover.
fn motif(g: &mut Canvas, id: &str, color: u32) {
    let at = |x: f64, y: f64| (x * 3.0, y * 3.0 + 30.0);
    let turn = |p: Pt, c: Pt, degrees: f64| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        (c.0 + (p.0 - c.0) * cos - (p.1 - c.1) * sin, c.1 + (p.0 - c.0) * sin + (p.1 - c.1) * cos)
    };
    let curve = |a: Pt, b: Pt, c: Pt, out: &mut Vec<Pt>| {
        for i in 0..=40 {
            let t = i as f64 / 40.0;
            let u = 1.0 - t;
            let (p, q, r) = (u * u, 2.0 * u * t, t * t);
            out.push(at(a.0 * p + b.0 * q + c.0 * r, a.1 * p + b.1 * q + c.1 * r));
        }
    };
    for j in 0..15 {
        let k = j as f64;
        let mut line = Vec::new();
        match id {
            "rosette" => {
                for i in 0..=96 {
                    let (sin, cos) = (i as f64 * TAU / 96.0).sin_cos();
                    let p = turn((88.0 + 60.0 * cos, 114.0 + 25.0 * sin), (88.0, 114.0), k * 12.0);
                    line.push(at(p.0, p.1));
                }
            }
            "waves" => {
                let y = 65.0 + k * 7.0;
                curve((25.0, y), (60.0, y - 62.0), (87.0, y - 8.0), &mut line);
                curve((87.0, y - 8.0), (114.0, y + 46.0), (155.0, y - 18.0), &mut line);
            }
            "orbit" => {
                for p in [(45.0, 71.0), (132.0, 71.0), (132.0, 158.0), (45.0, 158.0), (45.0, 71.0)] {
                    let p = turn(p, (89.0, 114.0), k * 4.0);
                    line.push(at(p.0, p.1));
                }
            }
            _ => {
                curve((89.0, 184.0), (15.0 + k * 10.0, 120.0), (90.0, 40.0), &mut line);
                curve((90.0, 40.0), (170.0 - k * 9.0, 100.0), (89.0, 184.0), &mut line);
            }
        }
        g.polyline(&line, 2.55, color, 0.96);
    }
}

/// Of the covers with a motif: the fold of the spine with its seam, and the elastic band.
fn notebook_cloth(g: &mut Canvas, spine: f64) {
    g.map(|x, _, c| {
        let edge = 0.27 * (1.0 - smooth(0.0, 22.0, x));
        let fold = 0.2 * smooth(22.0, 38.0, x) * (1.0 - smooth(38.0, 43.0, x));
        let light = 0.13 * smooth(38.0, 43.0, x) * (1.0 - smooth(43.0, spine, x));
        mix(times(c, 1.0 - edge - fold), [1.0; 3], light)
    });
    let mut y = 5.0;
    while y < COVER_HEIGHT {
        g.line((27.0, y), (27.0, y + 6.0), 1.5, 0xffffff, 0.5);
        y += 11.0;
    }
    let band = Panel { x: 464.0, y: -20.0, w: 27.0, h: COVER_HEIGHT + 40.0, r: 0.0 };
    g.shadow(band, 5.0, 0.3);
    g.panel(band, 0x141718, 0.36);
}

fn draw(g: &mut Canvas, id: &str, v: &Variant, s: i64) {
    let Inks { ground, a, b, .. } = v.inks;
    let (base, ia, ib) = (rgb(ground), rgb(a), rgb(b));
    // Light and dark fibres showing through the ink of printed papers.
    let printed = [(0xffffff, 0.22), (0x0b0e14, 0.20)];
    match id {
        "plain" => g.tooth(s + 5, 0.03, 0.025),
        "stripes" => {
            g.map(|x, y, c| {
                let f = ((x + y) / 56.0).rem_euclid(1.0);
                let edge = 0.5 / 28.0;
                let k = smooth(0.0, edge, f) * (1.0 - smooth(0.5, 0.5 + edge, f));
                mix(c, [1.0; 3], 0.16 * k)
            });
            g.tooth(s + 5, 0.03, 0.025);
        }
        "dots" => {
            g.map(|x, y, c| {
                let (p, q) = ((x / 34.0).rem_euclid(1.0) - 0.5, (y / 34.0).rem_euclid(1.0) - 0.5);
                mix(c, [1.0; 3], 0.45 * (1.0 - smooth(4.6, 5.8, p.hypot(q) * 34.0)))
            });
            g.tooth(s + 5, 0.03, 0.025);
        }
        "arcs" => {
            g.map(|x, y, c| {
                let d = (COVER_WIDTH - x).hypot(COVER_HEIGHT - y);
                let k = [(690.0, 0.10), (485.0, 0.13), (280.0, 0.22)].iter().fold(0.0, |k: f64, (r, a)| {
                    k + (1.0 - k) * a * (1.0 - smooth(r - 0.7, r + 0.7, d))
                });
                mix(c, [1.0; 3], k)
            });
            g.tooth(s + 5, 0.03, 0.025);
        }
        "rosette" | "waves" | "orbit" | "leaf" => {
            // Diagonal cloth.
            g.map(|x, y, c| {
                let f = ((x + y) / 9.0).rem_euclid(1.0);
                mix(c, [1.0; 3], 0.07 * (1.0 - smooth(0.18, 0.4, (f - 0.5).abs())))
            });
            g.tooth(s + 5, 0.03, 0.025);
            motif(g, id, a);
        }
        "kraft" => {
            g.fibres(s + 111, Fibres {
                count: 1500, length: (5.0, 22.0), width: (0.5, 1.3), curl: 0.25,
                colors: &[(0x8a6a40, 0.5), (0xe3c89c, 0.55), (0x5f4526, 0.35)],
            });
            g.tooth(s + 112, 0.04, 0.05);
        }
        "kozo" => {
            g.fibres(s + 1, Fibres {
                count: 900, length: (20.0, 90.0), width: (0.6, 1.6), curl: 0.25,
                colors: &[(0xfffaec, 0.8), (0xb79c6c, 0.45), (0xcdb88e, 0.6)],
            });
            g.fibres(s + 2, Fibres { count: 60, length: (10.0, 34.0), width: (1.4, 3.0), curl: 0.25, colors: &[(0x7a5a34, 0.55)] });
            g.tooth(s + 3, 0.07, 0.05);
        }
        "unryu" => {
            g.fibres(s + 11, Fibres {
                count: 130, length: (200.0, 620.0), width: (0.8, 3.4), curl: 0.16,
                colors: &[(0xffffff, 0.8), (0xf4f7f4, 0.6)],
            });
            g.fibres(s + 12, Fibres {
                count: 300, length: (30.0, 120.0), width: (0.5, 1.2), curl: 0.25,
                colors: &[(0xffffff, 0.6), (0x93a5a5, 0.5)],
            });
            g.tooth(s + 13, 0.07, 0.05);
        }
        "momigami" => {
            g.map(|x, y, c| {
                let wx = 60.0 * (noise(x / 70.0, y / 70.0, s + 101) - 0.5) + 14.0 * (noise(x / 14.0, y / 14.0, s + 102) - 0.5);
                let wy = 60.0 * (noise(x / 70.0, y / 70.0, s + 103) - 0.5) + 14.0 * (noise(x / 14.0, y / 14.0, s + 104) - 0.5);
                let (mut relief, mut crease) = (0.0, 0.0);
                for (i, (k, strength, height)) in [(150.0, 0.42, 0.05), (78.0, 0.36, 0.05), (40.0, 0.28, 0.05), (21.0, 0.2, 0.04)].into_iter().enumerate() {
                    let o = i as f64;
                    let (edge, value) = cells((x + wx) / k + o * 7.0, (y + wy) / k * 0.9, s + 105 + i as i64);
                    let fade = smooth(0.25, 0.7, noise(x / 60.0 + o * 9.0, y / 60.0, s + 120 + i as i64));
                    crease += (1.0 - smooth(0.0, 2.38 / k, edge)) * fade * strength;
                    relief += (value - 0.5) * height;
                }
                mix(times(c, 1.0 + relief), ia, crease.min(0.6))
            });
            g.fibres(s + 108, printed_fibres(350, &[(a, 0.3), (0x2a160c, 0.3)]));
            g.tooth(s + 109, 0.12, 0.05);
        }
        "sunago" => {
            g.fibres(s + 91, Fibres { count: 420, length: (20.0, 110.0), width: (0.5, 1.3), curl: 0.25, colors: &[(a, 0.5), (b, 0.4)] });
            g.tooth(s + 92, 0.07, 0.05);
            gold_flakes(g, s);
        }
        "suminagashi" => {
            // Rings of ink on water, drawn out by slow currents.
            g.map(|x, y, c| {
                let flow = |n: i64, k: f64| noise(x / k, y / k, s + n) - 0.5;
                let px = x + 210.0 * flow(31, 230.0) + 70.0 * flow(33, 95.0);
                let py = y + 250.0 * flow(35, 210.0) + 80.0 * flow(37, 88.0);
                let mut c = c;
                for (i, (cx, cy, r)) in [(150.0, 170.0, 330.0), (430.0, 470.0, 400.0), (90.0, 700.0, 270.0)].into_iter().enumerate() {
                    let i = i as i64;
                    let d = (px - cx as f64).hypot((py - cy) * 0.8);
                    let n = d / 17.0 + 0.8 * noise(d / 50.0, 3.0, s + 39 + i);
                    let (k, f) = (n.floor() as i64, n - n.floor());
                    let w = 0.10 + 0.30 * hash(k, i, s + 5) * noise(px / 90.0, py / 90.0, s + 44);
                    let line = smooth(0.02, 0.10, f) * (1.0 - smooth(w + 0.05, w + 0.30, f));
                    let tone = line * (0.35 + 0.6 * hash(k, i, s + 8)) * (1.0 - smooth(r * 0.55, r, d));
                    c = mix(c, if (k + i) % 4 == 1 { ib } else { ia }, tone);
                }
                c
            });
            g.fibres(s + 38, Fibres {
                count: 300, length: (20.0, 80.0), width: (0.5, 1.2), curl: 0.25,
                colors: &[(0xffffff, 0.35), (0xb79c6c, 0.3)],
            });
            g.tooth(s + 39, 0.04, 0.05);
        }
        "aizome" => {
            g.map(|x, y, _| {
                let wander = 0.10 * (fbm(x / 120.0, y / 60.0, s + 21) - 0.5) + 0.03 * (noise(x / 9.0, y / 40.0, s + 22) - 0.5);
                let t = smooth(0.12, 0.98, y / COVER_HEIGHT + wander);
                if t < 0.45 { mix(base, ia, t / 0.45) } else { mix(ia, ib, (t - 0.45) / 0.55) }
            });
            g.fibres(s + 23, printed_fibres(500, &printed));
            g.tooth(s + 24, 0.07, 0.05);
        }
        "seigaiha" => {
            let r = 54.0;
            let aa = 0.5 / g.scale;
            g.map(|x, y, mut c| {
                // Scales overlap downwards: paint those over this point from the top row.
                let first = ((y - r - r * 0.6) / (r * 0.5)).floor() as i64;
                for row in first..=first + 5 {
                    let shift = if row.rem_euclid(2) == 0 { 0.0 } else { r };
                    let cx = ((x - shift) / (2.0 * r)).round() * 2.0 * r + shift;
                    let d = (x - cx).hypot(y - (row as f64 * r * 0.5 + r * 0.6));
                    let inside = 1.0 - smooth(r - aa, r + aa, d);
                    if inside > 0.0 {
                        let line = [1.0, 0.6, 0.2].iter().map(|k| {
                            smooth(r * k - 3.2 - aa, r * k - 3.2 + aa, d) * (1.0 - smooth(r * k - aa, r * k + aa, d))
                        }).fold(0.0, f64::max);
                        // The rim's outer side is the edge of the scale itself.
                        let line = if d > r - 3.2 { smooth(r - 3.2 - aa, r - 3.2 + aa, d) } else { line };
                        c = mix(c, mix(base, ia, line), inside);
                    }
                }
                c
            });
            g.fibres(s + 41, printed_fibres(420, &printed));
            g.tooth(s + 42, 0.07, 0.05);
        }
        "asanoha" => {
            let side = 92.0;
            let height = side * 3f64.sqrt() / 2.0;
            for j in -1..=10 {
                for i in -2..=8 {
                    let (x, y) = (i as f64 * side + if j % 2 == 0 { 0.0 } else { side / 2.0 }, j as f64 * height);
                    let p = [(x, y), (x + side, y), (x + side / 2.0, y + height), (x + 1.5 * side, y + height)];
                    for t in [[p[0], p[1], p[2]], [p[1], p[3], p[2]]] {
                        let m = ((t[0].0 + t[1].0 + t[2].0) / 3.0, (t[0].1 + t[1].1 + t[2].1) / 3.0);
                        for k in 0..3 {
                            g.line(t[k], t[(k + 1) % 3], 2.6, a, 0.92);
                            g.line(t[k], m, 2.6, a, 0.92);
                        }
                    }
                }
            }
            g.fibres(s + 51, printed_fibres(380, &printed));
            g.tooth(s + 52, 0.07, 0.05);
        }
        "shippo" => {
            let r = 56.0;
            g.map(|x, y, c| {
                let (i, j) = ((x / r).floor() as i64, (y / r).floor() as i64);
                let (mut inside, mut edge) = (0, 9.0f64);
                for p in i - 1..=i + 2 {
                    for q in j - 1..=j + 2 {
                        if (p + q).rem_euclid(2) == 0 {
                            let d = (x - p as f64 * r).hypot(y - q as f64 * r);
                            inside += (d < r) as i32;
                            edge = edge.min((d - r).abs());
                        }
                    }
                }
                mix(if inside >= 2 { ia } else { c }, ib, 1.0 - smooth(1.2, 2.4, edge))
            });
            g.fibres(s + 61, printed_fibres(420, &printed));
            g.tooth(s + 62, 0.07, 0.05);
        }
        "yagasuri" => {
            let (column, length) = (78.0, 190.0);
            g.map(|x, y, c| {
                let k = (x / column).floor();
                let u = (x / column - k - 0.5).abs();
                let up = k.rem_euclid(2.0) == 0.0;
                // Threads slip a little where the color changes.
                let slip = 5.0 * (noise(x / 2.4, k, s + 71) - 0.5);
                let y = y + if up { 1.0 } else { -1.0 } * u * column * 1.25 + if up { 0.0 } else { length / 2.0 } + slip;
                let f = (y / length).rem_euclid(1.0) * length;
                let light = smooth(length / 2.0 - 0.8, length / 2.0 + 0.8, f) * (1.0 - smooth(length - 0.8, length + 0.8, f));
                let c = mix(c, ia, light);
                let line = (1.0 - smooth(1.2, 2.3, u * column)).max(smooth(37.1, 38.2, u * column));
                mix(c, ib, line)
            });
            g.tooth(s + 72, 0.05, 0.09);
        }
        "chiyogami" => plum_blossoms(g, ground, a, b, s),
        _ => {}
    }
}

/// Gold dust and torn leaf, in slanting drifts.
fn gold_flakes(g: &mut Canvas, s: i64) {
    let mut r = Rng(5150 + s as u64);
    for _ in 0..2600 {
        let (x, y) = (r.range(0.0, COVER_WIDTH), r.range(0.0, COVER_HEIGHT));
        let drift = 0.5 + 0.5 * ((x + y * 0.8) / 105.0 + (s % 7) as f64).sin();
        if r.next() >= (1.0 - drift).powf(2.2) {
            continue;
        }
        let size = if r.next() < 0.07 { r.range(5.0, 13.0) } else { r.range(0.8, 3.0) };
        let color = [0xd9b45a, 0xf0d58a, 0xb98e3a][r.index(3)];
        let turn = r.range(0.0, PI);
        let alpha = r.range(0.7, 1.0);
        let shape = if size > 4.0 {
            [(-1.0, -r.range(0.4, 1.0)), (r.range(0.4, 1.0), -1.0), (1.0, r.range(0.3, 1.0)), (-r.range(0.3, 1.0), 0.8)]
        } else {
            [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)]
        };
        let (sin, cos) = turn.sin_cos();
        let p = shape.map(|(u, v): Pt| (x + size * (u * cos - v * sin), y + size * (u * sin + v * cos)));
        g.polygon(&p, color, alpha);
    }
}

fn plum_blossoms(g: &mut Canvas, ground: u32, a: u32, b: u32, s: i64) {
    const GOLD: u32 = 0xc9a24b;
    let mut r = Rng(812 + s as u64);
    let mut placed: Vec<(Pt, f64)> = Vec::new();
    for _ in 0..900 {
        let q = r.range(20.0, 44.0);
        let p = (r.range(0.0, COVER_WIDTH), r.range(0.0, COVER_HEIGHT));
        if placed.iter().all(|(o, size)| (o.0 - p.0).hypot(o.1 - p.1) > size + q + 6.0) {
            placed.push((p, q));
        }
    }
    for k in 0..9 {
        let y = k as f64 * 92.0;
        let c = [(-10.0, y), (170.0, y + 120.0), (350.0, y - 80.0), (COVER_WIDTH + 10.0, y + 50.0)];
        let wave: Vec<Pt> = (0..=60).map(|i| {
            let t = i as f64 / 60.0;
            let u = 1.0 - t;
            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            ((0..4).map(|n| c[n].0 * w[n]).sum(), (0..4).map(|n| c[n].1 * w[n]).sum())
        }).collect();
        g.polyline(&wave, 1.6, GOLD, 0.8);
    }
    for (i, (p, q)) in placed.into_iter().enumerate() {
        let petal = [a, b, 0xe79aa0, GOLD][i % 4];
        let turn = r.range(0.0, TAU);
        let at = |angle: f64, d: f64| (p.0 + angle.cos() * d, p.1 + angle.sin() * d);
        for (size, color) in [(0.46, ground), (0.42, petal)] {
            for k in 0..5 {
                g.dot(at(turn + k as f64 * TAU / 5.0, q * 0.5), q * size, color, 1.0);
            }
        }
        let stamen = if petal == GOLD { 0x23242b } else { GOLD };
        for k in 0..10 {
            let end = at(turn + k as f64 * PI / 5.0, q * 0.38);
            g.line(p, end, 1.5, stamen, 1.0);
            g.dot(end, 2.0, stamen, 1.0);
        }
        g.dot(p, q * 0.12, stamen, 1.0);
    }
    g.tooth(s + 82, 0.07, 0.05);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cover(design: &str) -> Cover {
        Cover { design: design.into(), ..Default::default() }
    }

    #[test]
    fn every_design_draws_and_depends_on_the_seed() {
        for d in catalog() {
            let one = render(&cover(d.id), 0, 90, None).unwrap();
            assert_eq!((one.width, one.height, one.pixels.len()), (90, 125, 90 * 125 * 4), "{}", d.id);
            assert!(one.title.width > 0.0);
            assert_eq!(one.pixels, render(&cover(d.id), 0, 90, None).unwrap().pixels, "{} is not repeatable", d.id);
            assert_ne!(one.pixels, render(&cover(d.id), seed_of("x"), 90, None).unwrap().pixels, "{} ignores the seed", d.id);
            assert!(Label::from_name(d.label).is_some());
        }
    }

    #[test]
    fn variants_differ_and_unknown_ones_fall_back() {
        for d in catalog() {
            let pictures: Vec<_> = d.variants.iter().map(|v| {
                render(&Cover { color: format!("#{:06X}", v.color), ..cover(d.id) }, 0, 40, None).unwrap().pixels
            }).collect();
            for i in 1..pictures.len() {
                assert!(!pictures[..i].contains(&pictures[i]), "{} {}", d.id, d.variants[i].name);
            }
            let unknown = Cover { color: "#123456".into(), label: "future".into(), ..cover(d.id) };
            assert_eq!(render(&unknown, 0, 40, None).unwrap().pixels, pictures[0]);
        }
        assert!(render(&cover("fromTheFuture"), 0, 40, None).is_none());
        assert!(render(&cover(""), 0, 40, None).is_none());
    }

    #[test]
    fn labels() {
        for name in ["slip", "plate", "label", "band", "plain"] {
            let t = render(&Cover { label: name.into(), ..cover("kozo") }, 0, 40, None).unwrap().title;
            assert!(t.x >= 0.0 && t.x + t.width <= COVER_WIDTH as f32 && t.y + t.height <= COVER_HEIGHT as f32, "{name}");
            assert_eq!(t.vertical, name == "slip");
        }
        assert_eq!(render(&Cover { label: "none".into(), ..cover("kozo") }, 0, 40, None).unwrap().title, TitleArea::default());
        // Rounded corners change the paper, not the place of the title.
        for name in ["slip", "plate", "label"] {
            let [square, round] = [name.to_string(), format!("{name}-round")]
                .map(|label| render(&Cover { label, ..cover("asanoha") }, 0, 90, None).unwrap());
            assert_eq!(square.title, round.title);
            assert_ne!(square.pixels, round.pixels);
        }
    }

    #[test]
    fn motifs_keep_the_title_below_the_drawing() {
        let ids: Vec<_> = catalog().into_iter().filter(|d| is_motif(d.id)).map(|d| (d.id, d.group, d.label, d.variants.len())).collect();
        assert_eq!(ids, ["rosette", "waves", "orbit", "leaf"].map(|id| (id, "simple", "plain", 6)));
        for (id, ..) in ids {
            let room = title_room(&cover(id)).unwrap();
            for (asked, size) in [((1.0, 1.0), room.usual), (room.max, room.max), ((9999.0, 9999.0), room.max)] {
                let t = render(&cover(id), 0, 90, Some(asked)).unwrap().title;
                assert_eq!((t.width, t.height), size, "{id}");
                assert!(t.centered && !t.vertical && t.y >= 590.0 && t.y + t.height <= 720.0 && t.x > 54.0 && t.x + t.width < 464.0, "{id}");
                assert_eq!(t.color, MOTIF_TITLE);
            }
            // With a label, and without a title, as for the others.
            let label = render(&Cover { label: "label".into(), ..cover(id) }, 0, 90, None).unwrap().title;
            assert!(label.y < 300.0 && label.color == LABEL_INK);
            assert!(title_room(&Cover { label: "none".into(), ..cover(id) }).is_none());
        }
    }

    #[test]
    fn labels_fit_the_title() {
        for name in ["slip", "plate", "label", "band", "plain"] {
            for design in ["kozo", "kraft", "plain"] {
                let c = Cover { label: name.into(), ..cover(design) };
                let room = title_room(&c).unwrap();
                let usual = render(&c, 0, 40, None).unwrap().title;
                assert_eq!((usual.width, usual.height), room.usual);
                // More than there is: as large as it can be, and still on the cover.
                let large = render(&c, 0, 40, Some((9999.0, 9999.0))).unwrap().title;
                assert_eq!((large.width, large.height), room.max);
                assert!(large.height > usual.height && large.x >= 74.0 && large.x + large.width <= COVER_WIDTH as f32 - 20.0, "{name}");
                assert!(large.y >= 50.0 && large.y + large.height <= COVER_HEIGHT as f32 - 20.0, "{name}");
                let small = render(&c, 0, 40, Some((1.0, 1.0))).unwrap().title;
                assert!(small.width >= 60.0 && small.height <= usual.height);
            }
        }
        assert!(title_room(&Cover { label: "none".into(), ..cover("kozo") }).is_none());
        assert!(title_room(&cover("?")).is_none() && title_room(&cover(PHOTO)).is_some());
    }

    #[test]
    fn bindings_stay_on_the_spine_at_thumbnail_and_full_size() {
        for width in [90, 540] {
            for stitch in [Stitch::FourHole, Stitch::Tortoise, Stitch::HempLeaf] {
                let mut g = Canvas::new(width, width * 750 / 540, 0xeeeeee);
                binding(&mut g, 0x98232e, 0x343a64, stitch);
                let left = (52.0 * g.scale) as usize;
                let right = (90.0 * g.scale) as usize;
                for row in g.px.chunks_exact(width) {
                    assert!(row[right..].iter().all(|&p| p == rgb(0xeeeeee)));
                    assert!(row[left][0] > row[left][2], "thread missing at width {width}");
                }
            }
        }
    }

    #[test]
    fn photo() {
        let picture = vec![200u8; 54 * 75 * 4];
        let c = render_photo(&cover(PHOTO), &picture, 54, None).unwrap();
        assert_eq!(c.pixels.len(), picture.len());
        assert!(render_photo(&cover(PHOTO), &picture[1..], 54, None).is_none());
        assert!(render_photo(&cover(PHOTO), &[], 0, None).is_none());
    }
}
