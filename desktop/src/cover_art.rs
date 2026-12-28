//! Covers the core does not draw: those with a motif when they are small, and the winch of
//! the theme Leonardo. The measures are those of `assets/calamo-v2/covers`.

use egui::{Color32, CornerRadius, Mesh, Painter, Pos2, Rect, Shape, Stroke, Vec2, vec2};
use notation_core::cover::{self, COVER_HEIGHT, COVER_WIDTH};
use notation_core::Cover;
use std::f32::consts::TAU;

/// Narrower than this, points, a motif has fewer and thicker lines, and no title.
const SMALL: f32 = 80.0;

const LINE: Color32 = Color32::from_rgb(0xFF, 0xF1, 0xCE);
const PARCHMENT: Color32 = Color32::from_rgb(0xF3, 0xE2, 0xBE);
/// Also of the title over the winch.
pub const SEPIA: Color32 = Color32::from_rgb(0x57, 0x34, 0x19);
const GUIDE: Color32 = Color32::from_rgb(0x85, 0x4F, 0x27);
const BRASS: Color32 = Color32::from_rgb(0xC4, 0x98, 0x4D);
const BRASS_BAND: Color32 = Color32::from_rgb(0x91, 0x66, 0x29);

pub fn is_small(width: f32) -> bool {
    width < SMALL
}

/// The corners of a cover this wide.
pub fn corners(width: f32) -> CornerRadius {
    if is_small(width) { CornerRadius { nw: 1, sw: 1, ne: 3, se: 3 } } else { CornerRadius { nw: 3, sw: 3, ne: 7, se: 7 } }
}

/// A missing color also means the first swatch on manually chosen covers.
/// Only an explicit automatic choice can be replaced by theme artwork.
pub fn is_given(c: &Cover) -> bool {
    c.automatic && c.label.is_empty() && c.asset.is_none() && cover::catalog().iter().any(|d| d.id == c.design)
}

/// Where things are on a cover.
struct Sheet<'a> {
    painter: &'a Painter,
    rect: Rect,
    /// Points in a unit of the core.
    unit: f32,
}

impl Sheet<'_> {
    fn new(painter: &Painter, rect: Rect) -> Sheet<'_> {
        Sheet { painter, rect, unit: rect.width() / COVER_WIDTH as f32 }
    }

    /// From the grid the drawings are made on, a third of the cover.
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.rect.min + vec2(3.0 * x, 3.0 * y + 30.0) * self.unit
    }

    fn line(&self, points: Vec<Pos2>, width: f32, color: Color32) {
        self.painter.add(Shape::line(points, Stroke::new(width * self.unit, color)));
    }

    /// From one side to the other, clear of the round corners.
    fn column(&self, from: f32, to: f32, color: Color32) {
        let x = |v: f32| self.rect.left() + v * self.unit;
        self.painter.rect_filled(Rect::from_x_y_ranges(x(from)..=x(to), self.rect.y_range()), 0.0, color);
    }

    fn ground(&self, color: Color32) {
        let corners = corners(self.rect.width());
        self.painter.rect_filled(self.rect, corners, color);
        // The fold of the spine.
        let shades = [(0.0, 0, 0.27), (0.04, 0, 0.0), (0.07, 0, 0.2), (0.08, 255, 0.13), (0.11, 255, 0.0)];
        let mut mesh = Mesh::default();
        for (i, (x, white, strength)) in shades.into_iter().enumerate() {
            let x = x * self.rect.width();
            // Not outside the round corners.
            let top = (f32::from(corners.nw) - x).max(0.0);
            let color = Color32::from_rgba_unmultiplied(white, white, white, (strength * 255.0_f32).round() as u8);
            mesh.colored_vertex(self.rect.min + vec2(x, top), color);
            mesh.colored_vertex(self.rect.left_bottom() + vec2(x, -top), color);
            if i > 0 {
                let n = 2 * i as u32;
                mesh.add_triangle(n - 2, n - 1, n);
                mesh.add_triangle(n - 1, n, n + 1);
            }
        }
        self.painter.add(mesh);
    }

    fn band(&self, color: Color32) {
        self.column(461.0, 494.0, Color32::from_black_alpha(31));
        self.column(464.0, 491.0, color);
    }

    /// Threads both ways, and the seam along the spine.
    fn cloth(&self) {
        let (light, dark) = (Color32::from_white_alpha(20), Color32::from_black_alpha(23));
        let (w, h) = (COVER_WIDTH as f32, COVER_HEIGHT as f32);
        let to = |x: f32, y: f32| self.rect.min + vec2(x, y) * self.unit;
        for i in 1..(h / 7.0) as usize {
            let y = 7.0 * i as f32 + 1.0;
            self.line(vec![to(0.0, y), to(w, y)], 1.0, light);
        }
        for i in 1..(w / 7.0) as usize {
            let x = 7.0 * i as f32 + 2.0;
            self.line(vec![to(x, 0.0), to(x, h)], 1.0, dark);
        }
        let mut y = 5.0;
        while y < h - 6.0 {
            self.line(vec![to(27.0, y), to(27.0, y + 6.0)], 3.0, Color32::from_rgba_unmultiplied(0x19, 0x13, 0x0F, 89));
            self.line(vec![to(27.0, y), to(27.0, y + 6.0)], 1.5, Color32::from_white_alpha(128));
            y += 11.0;
        }
    }

    /// `radius` on the grid; its parts are drawn in hundredths of it.
    fn wheel(&self, middle: (f32, f32), radius: f32, teeth: usize, small: bool) {
        let middle = self.at(middle.0, middle.1);
        let part = radius / 100.0 * 3.0 * self.unit;
        let edge = Stroke::new(if small { 5.0 } else { 2.0 } * part, SEPIA);
        let turned = |x: f32, y: f32, turn: f32| {
            let (sin, cos) = (turn * TAU).sin_cos();
            middle + vec2(x * cos - y * sin, x * sin + y * cos) * part
        };
        let shape = |points: [(f32, f32); 4], turn: f32| {
            let points = points.map(|(x, y)| turned(x, y, turn)).to_vec();
            self.painter.add(Shape::convex_polygon(points, BRASS, edge));
        };
        for i in 0..teeth {
            shape([(-5.0, -96.0), (-4.0, -108.0), (4.0, -108.0), (5.0, -96.0)], i as f32 / teeth as f32);
        }
        self.painter.circle(middle, 98.0 * part, BRASS, edge);
        self.painter.circle(middle, 76.0 * part, PARCHMENT, edge);
        if !small {
            for i in 0..90 {
                let turn = i as f32 / 90.0;
                self.painter.line_segment([turned(0.0, -82.0, turn), turned(4.0, -90.0, turn)], edge);
            }
        }
        for i in 0..8 {
            shape([(-8.0, -14.0), (-5.0, -77.0), (5.0, -77.0), (8.0, -14.0)], i as f32 / 8.0);
        }
        self.painter.circle(middle, 19.0 * part, BRASS, edge);
        self.painter.circle(middle, 7.0 * part, SEPIA, edge);
    }
}

/// The winch, as on the cover of a notebook. Its title is not drawn here.
pub fn winch(painter: &Painter, rect: Rect) {
    let small = is_small(rect.width());
    let sheet = Sheet::new(painter, rect);
    sheet.ground(PARCHMENT);
    if !small {
        sheet.cloth();
        let path = |points: &[(f32, f32)], width: f32, color: Color32| sheet.line(points.iter().map(|p| sheet.at(p.0, p.1)).collect(), width, color);
        for guide in [[(24.0, 128.0), (152.0, 128.0)], [(24.0, 69.0), (152.0, 69.0)], [(65.0, 38.0), (65.0, 186.0)], [(125.0, 38.0), (125.0, 186.0)], [(32.0, 149.0), (151.0, 47.0)]] {
            path(&guide, 2.4, GUIDE);
        }
        path(&[(39.0, 170.0), (62.0, 127.0), (85.0, 170.0)], 2.55, SEPIA);
        path(&[(110.0, 170.0), (125.0, 69.0), (141.0, 170.0)], 2.55, SEPIA);
        path(&[(29.0, 170.0), (151.0, 170.0), (151.0, 176.0), (29.0, 176.0), (29.0, 170.0)], 2.55, SEPIA);
    }
    sheet.wheel((65.0, 128.0), 40.0, if small { 12 } else { 24 }, small);
    sheet.wheel((125.0, 69.0), 23.0, if small { 8 } else { 14 }, small);
    sheet.band(BRASS_BAND.gamma_multiply(0.95));
}

/// A small cover with a motif. False if it has none: the core draws it.
pub fn small_motif(painter: &Painter, rect: Rect, c: &Cover) -> bool {
    let designs = cover::catalog();
    let Some(design) = designs.iter().find(|d| d.id == c.design && crate::actions::MOTIFS.contains(&d.id)) else { return false };
    let color = design.variants.iter().find(|v| c.color.eq_ignore_ascii_case(&format!("#{:06x}", v.color))).unwrap_or(&design.variants[0]).color;
    let sheet = Sheet::new(painter, rect);
    let [_, r, g, b] = color.to_be_bytes();
    sheet.ground(Color32::from_rgb(r, g, b));
    for line in motif(design.id) {
        sheet.line(line.into_iter().map(|p| sheet.at(p.x, p.y)).collect(), 8.4, LINE.gamma_multiply(0.96));
    }
    sheet.band(Color32::from_rgba_unmultiplied(0x14, 0x17, 0x18, 92));
    true
}

/// Every third line of a motif, on its grid.
fn motif(id: &str) -> Vec<Vec<Vec2>> {
    let turn = |p: Vec2, c: Vec2, degrees: f32| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let d = p - c;
        c + vec2(d.x * cos - d.y * sin, d.x * sin + d.y * cos)
    };
    let curve = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| {
        (0..=20).map(move |i| {
            let t = i as f32 / 20.0;
            let (p, q, r) = ((1.0 - t) * (1.0 - t), 2.0 * (1.0 - t) * t, t * t);
            vec2(a.0 * p + b.0 * q + c.0 * r, a.1 * p + b.1 * q + c.1 * r)
        })
    };
    (0..15).step_by(3).map(|j| {
        let k = j as f32;
        match id {
            "rosette" => {
                let c = vec2(88.0, 114.0);
                (0..=48).map(|i| {
                    let (sin, cos) = (i as f32 * TAU / 48.0).sin_cos();
                    turn(c + vec2(60.0 * cos, 25.0 * sin), c, 12.0 * k)
                }).collect()
            }
            "waves" => {
                let y = 65.0 + 7.0 * k;
                curve((25.0, y), (60.0, y - 62.0), (87.0, y - 8.0))
                    .chain(curve((87.0, y - 8.0), (114.0, y + 46.0), (155.0, y - 18.0)).skip(1))
                    .collect()
            }
            "orbit" => [(45.0, 71.0), (132.0, 71.0), (132.0, 158.0), (45.0, 158.0), (45.0, 71.0)]
                .map(|(x, y)| turn(vec2(x, y), vec2(89.0, 114.0), 4.0 * k))
                .to_vec(),
            _ => curve((89.0, 184.0), (15.0 + 10.0 * k, 120.0), (90.0, 40.0))
                .chain(curve((90.0, 40.0), (170.0 - 9.0 * k, 100.0), (89.0, 184.0)).skip(1))
                .collect(),
        }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chosen_cover_is_never_taken_for_a_given_one() {
        for d in cover::catalog() {
            let legacy: Cover = serde_json::from_value(serde_json::json!({"design": d.id})).unwrap();
            assert!(!is_given(&legacy), "{}", d.id);
        }
        let given = Cover { design: "kozo".into(), automatic: true, ..Default::default() };
        assert!(is_given(&given));
        assert!(is_given(&Cover { color: "#e9ddc2".into(), ..given.clone() }));
        assert!(!is_given(&Cover { label: "none".into(), ..given.clone() }));
        assert!(!is_given(&Cover { asset: Some("assets/a.jpg".into()), ..given }));
        // The first page, a photo, and a design of a newer version.
        for design in ["", cover::PHOTO, "fromTheFuture"] {
            assert!(!is_given(&Cover { design: design.into(), automatic: true, ..Default::default() }), "{design}");
        }
    }

    #[test]
    fn small_motifs_stay_on_the_cover() {
        for id in crate::actions::MOTIFS {
            let lines = motif(id);
            assert_eq!(lines.len(), 5, "{id}");
            // Left of the band, and over the place of the title.
            assert!(lines.iter().flatten().all(|p| p.x > 14.0 && p.x < 156.0 && p.y > 0.0 && p.y < 215.0), "{id}");
        }
    }
}
