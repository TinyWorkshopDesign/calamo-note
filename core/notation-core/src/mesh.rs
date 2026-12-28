//! Triangle meshes for strokes, page templates and overlays.
//!
//! Platform shells only upload and draw these. Coordinates are page points.
//! `z` is a depth value: strokes are drawn with a depth test (less) so a stroke
//! never blends over itself where its triangles overlap (translucent highlighter),
//! while every later stroke still draws over earlier ones.

use crate::ink;
use crate::model::{Color, Dash, InkPoint, PageTemplate, StrokeStyle};

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// RGBA8, r in the lowest byte (little-endian memory order r, g, b, a).
    pub color: u32,
    /// Surface for the fragment shader: 0 = solid, 1 = graphite grain.
    pub material: u32,
    /// Position across the stroke: 0 on the centre line, ±1 at the edges
    /// (interpolated; the shader uses |edge| for soft graphite edges).
    pub edge: f32,
    /// Size of texture detail relative to the default (pencil grain follows
    /// the stroke width, so fine strokes drawn zoomed in get fine grain).
    pub texture_scale: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// Draw order layers. Highlighters sit under pen ink.
pub const LAYER_HIGHLIGHTER: u32 = 0;
pub const LAYER_ACTIVE_HIGHLIGHTER: u32 = (1 << 20) - 1;
pub const LAYER_PEN: u32 = 1 << 20;
pub const LAYER_ACTIVE_PEN: u32 = (1 << 22) - 2 - SOFT_LAYERS;

/// Depths a pencil stroke takes, instead of one: its centre line is nearer than its edges. Where
/// the stroke meets itself the darker part is what stays; with one depth the first part drawn
/// would keep the others off its edges too, that are nearly transparent, and leave a halo.
pub const SOFT_LAYERS: u32 = 64;

/// Depth for a draw ordinal: later ordinals are nearer (smaller depth).
pub fn layer_depth(ordinal: u32) -> f32 {
    1.0 - (ordinal as f32 + 1.0) / (1u32 << 22) as f32
}

fn set_layers(vertices: &mut [Vertex], ordinal: u32, soft: u32) {
    let (far, near) = (layer_depth(ordinal), layer_depth(ordinal + soft - 1));
    for v in vertices {
        v.z = if v.material == 1 { near + (far - near) * v.edge.abs() } else { far };
    }
}

impl Mesh {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    fn push(&mut self, x: f32, y: f32, color: u32) -> u32 {
        self.push_edge(x, y, color, 0.0)
    }

    fn push_edge(&mut self, x: f32, y: f32, color: u32, edge: f32) -> u32 {
        self.vertices.push(Vertex { x, y, z: 0.0, color, material: 0, edge, texture_scale: 1.0 });
        (self.vertices.len() - 1) as u32
    }

    fn tri(&mut self, a: u32, b: u32, c: u32) {
        self.indices.extend_from_slice(&[a, b, c]);
    }

    /// Appends `other` with every vertex set to depth `z`.
    pub fn append(&mut self, other: &Mesh, z: f32) {
        let base = self.vertices.len() as u32;
        self.vertices.extend(other.vertices.iter().map(|v| Vertex { z, ..*v }));
        self.indices.extend(other.indices.iter().map(|i| i + base));
    }

    pub fn set_material(&mut self, material: u32, texture_scale: f32) {
        for v in &mut self.vertices {
            v.material = material;
            v.texture_scale = texture_scale;
        }
    }

    /// Appends a stroke at a draw ordinal; a pencil's takes `soft` of them (see `SOFT_LAYERS`).
    pub fn append_layer(&mut self, other: &Mesh, ordinal: u32, soft: u32) {
        let first = self.vertices.len();
        self.append(other, 0.0);
        set_layers(&mut self.vertices[first..], ordinal, soft);
    }

    pub fn set_layer(&mut self, ordinal: u32) {
        set_layers(&mut self.vertices, ordinal, SOFT_LAYERS);
    }

    pub fn set_depth(&mut self, z: f32) {
        for v in &mut self.vertices {
            v.z = z;
        }
    }

    pub fn rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, color: u32) {
        let a = self.push(x0, y0, color);
        let b = self.push(x1, y0, color);
        let c = self.push(x1, y1, color);
        let d = self.push(x0, y1, color);
        self.tri(a, b, c);
        self.tri(a, c, d);
    }

    pub fn disc(&mut self, cx: f32, cy: f32, r: f32, color: u32) {
        let n = circle_segments(r);
        let c = self.push(cx, cy, color);
        let first = self.vertices.len() as u32;
        for i in 0..n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            self.push_edge(cx + r * a.cos(), cy + r * a.sin(), color, 1.0);
        }
        for i in 0..n as u32 {
            self.tri(c, first + i, first + (i + 1) % n as u32);
        }
    }

    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, width: f32, color: u32) {
        let n = circle_segments(r).max(24);
        let first = self.vertices.len() as u32;
        let (ri, ro) = ((r - width * 0.5).max(0.0), r + width * 0.5);
        for i in 0..n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            let (s, c) = a.sin_cos();
            self.push(cx + ri * c, cy + ri * s, color);
            self.push(cx + ro * c, cy + ro * s, color);
        }
        let n = n as u32;
        for i in 0..n {
            let j = (i + 1) % n;
            let (a, b, c, d) = (first + 2 * i, first + 2 * i + 1, first + 2 * j, first + 2 * j + 1);
            self.tri(a, b, d);
            self.tri(a, d, c);
        }
    }
}

impl Mesh {
    /// Dashed polyline of constant width (`dash` = 0: solid).
    pub fn dashed_polyline(&mut self, points: &[(f32, f32)], width: f32, dash: f32, gap: f32, color: u32) {
        let h = width * 0.5;
        let mut on = true;
        let mut left = if dash > 0.0 { dash } else { f32::INFINITY };
        for w in points.windows(2) {
            let (mut a, b) = (w[0], w[1]);
            loop {
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let len = (dx * dx + dy * dy).sqrt();
                if len < 1e-6 {
                    break;
                }
                let step = len.min(left);
                let e = (a.0 + dx / len * step, a.1 + dy / len * step);
                if on {
                    let (nx, ny) = (-dy / len * h, dx / len * h);
                    let i = self.push(a.0 + nx, a.1 + ny, color);
                    self.push(a.0 - nx, a.1 - ny, color);
                    self.push(e.0 - nx, e.1 - ny, color);
                    self.push(e.0 + nx, e.1 + ny, color);
                    self.tri(i, i + 1, i + 2);
                    self.tri(i, i + 2, i + 3);
                }
                left -= step;
                if left <= 0.0 {
                    on = !on;
                    left = if on { dash } else { gap };
                }
                if step >= len {
                    break;
                }
                a = e;
            }
        }
    }
}

fn circle_segments(r: f32) -> usize {
    ((8.0 + r * 3.0).ceil() as usize).clamp(8, 48)
}

/// Minimum distance between tessellated points; denser input is decimated.
const MIN_SPACING: f32 = 0.35;
/// Joins sharper than this (cosine of the turn angle) get a round join.
const SHARP_TURN_COS: f32 = 0.5;

/// Tessellates a stroke as a variable-width ribbon with round caps and round
/// joins at sharp turns. Vertices have depth 0 (set when assembling a page).
pub fn tessellate_stroke(points: &[InkPoint], style: &StrokeStyle) -> Mesh {
    let [r, g, b, a] = style.color.rgba();
    let pts: Vec<(f32, f32, f32, u32)> = ink::profile(points, style)
        .into_iter()
        .map(|(x, y, rad, opacity)| {
            let alpha = (a as f32 * opacity.clamp(0.0, 1.0)).round() as u8;
            (x, y, rad, u32::from_le_bytes([r, g, b, alpha]))
        })
        .collect();
    let mut mesh = match style.dash {
        Dash::Solid => tessellate_ribbon(&pts, ink::material(style) == 1),
        Dash::Dashed | Dash::Dotted => tessellate_pattern(&pts, style.dash),
    };
    mesh.set_material(ink::material(style), ink::texture_scale(style));
    mesh
}

type ProfilePoint = (f32, f32, f32, u32);

fn lerp_profile(a: &ProfilePoint, b: &ProfilePoint, t: f32) -> ProfilePoint {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t, if t < 0.5 { a.3 } else { b.3 })
}

/// Dashed: ribbon pieces with gaps. Dotted: round dots. Lengths follow the
/// stroke's mean width so patterns look the same at any size.
fn tessellate_pattern(pts: &[ProfilePoint], dash: Dash) -> Mesh {
    let mut mesh = Mesh::new();
    if pts.len() < 2 {
        return tessellate_ribbon(pts, false);
    }
    let width = 2.0 * pts.iter().map(|p| p.2).sum::<f32>() / pts.len() as f32;
    let (on, off) = match dash {
        Dash::Dotted => (0.0, (width * 2.2).max(1.5)),
        _ => (width * 3.0 + 2.0, width * 2.0 + 1.5),
    };
    // Walk along the path, alternating on/off lengths.
    let mut piece: Vec<ProfilePoint> = vec![pts[0]];
    let mut drawing = true;
    let mut left = on;
    if dash == Dash::Dotted {
        mesh.disc(pts[0].0, pts[0].1, pts[0].2, pts[0].3);
        drawing = false;
        left = off;
    }
    for w in pts.windows(2) {
        let (mut a, b) = (w[0], w[1]);
        loop {
            let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
            if len <= left || len < 1e-6 {
                left -= len;
                if drawing {
                    piece.push(b);
                }
                break;
            }
            let cut = lerp_profile(&a, &b, left / len);
            if drawing {
                piece.push(cut);
                mesh.append(&tessellate_ribbon(&piece, false), 0.0);
                piece.clear();
            } else if dash == Dash::Dotted {
                mesh.disc(cut.0, cut.1, cut.2, cut.3);
            } else {
                piece = vec![cut];
            }
            if dash != Dash::Dotted {
                drawing = !drawing;
                left = if drawing { on } else { off };
            } else {
                left = off;
            }
            a = cut;
        }
    }
    if drawing && piece.len() > 1 {
        mesh.append(&tessellate_ribbon(&piece, false), 0.0);
    }
    mesh
}

/// Ribbon through (x, y, radius, packed color) points; `soft`: with vertices along the centre
/// line too, for what changes from there to the edges.
pub fn tessellate_ribbon(input: &[(f32, f32, f32, u32)], soft: bool) -> Mesh {
    let mut mesh = Mesh::new();
    if input.is_empty() {
        return mesh;
    }
    // Decimate: keep points at least MIN_SPACING apart, always keep the last one.
    let mut q: Vec<(f32, f32, f32, u32)> = Vec::with_capacity(input.len());
    for (i, &p) in input.iter().enumerate() {
        match q.last_mut() {
            None => q.push(p),
            Some(last) => {
                let d = ((p.0 - last.0).powi(2) + (p.1 - last.1).powi(2)).sqrt();
                if d >= MIN_SPACING {
                    q.push(p);
                } else if i == input.len() - 1 {
                    if q.len() > 1 && d > 1e-4 {
                        q.push(p);
                    } else if q.len() > 1 {
                        *q.last_mut().unwrap() = p;
                    } else if d > 1e-4 {
                        q.push(p);
                    }
                }
            }
        }
    }
    if q.len() == 1 {
        let (x, y, r, color) = q[0];
        mesh.disc(x, y, r.max(0.05), color);
        return mesh;
    }

    let n = q.len();
    let dir = |i: usize| -> (f32, f32) {
        let (dx, dy) = (q[i + 1].0 - q[i].0, q[i + 1].1 - q[i].1);
        let l = (dx * dx + dy * dy).sqrt().max(1e-6);
        (dx / l, dy / l)
    };
    let normal = |d: (f32, f32)| (-d.1, d.0);

    // Left edge, centre and right edge; without a centre it is the left one again.
    let mut prev: Option<(u32, u32, u32)> = None;
    let station = |mesh: &mut Mesh, (x, y, _, color): ProfilePoint, dx: f32, dy: f32| {
        let l = mesh.push_edge(x + dx, y + dy, color, 1.0);
        let r = mesh.push_edge(x - dx, y - dy, color, -1.0);
        (l, if soft { mesh.push_edge(x, y, color, 0.0) } else { l }, r)
    };
    let connect = |mesh: &mut Mesh, prev: &mut Option<(u32, u32, u32)>, (l, c, r): (u32, u32, u32)| {
        if let Some((pl, pc, pr)) = *prev {
            mesh.tri(pc, pr, r);
            mesh.tri(pc, r, c);
            if soft {
                mesh.tri(pl, pc, c);
                mesh.tri(pl, c, l);
            }
        }
        *prev = Some((l, c, r));
    };

    for i in 0..n {
        let (x, y, r, color) = q[i];
        if i == 0 || i == n - 1 {
            let d = if i == 0 { dir(0) } else { dir(n - 2) };
            let nm = normal(d);
            let s = station(&mut mesh, q[i], nm.0 * r, nm.1 * r);
            connect(&mut mesh, &mut prev, s);
            mesh.disc(x, y, r, color);
            continue;
        }
        let d0 = dir(i - 1);
        let d1 = dir(i);
        let n0 = normal(d0);
        let n1 = normal(d1);
        let cos = d0.0 * d1.0 + d0.1 * d1.1;
        if cos > SHARP_TURN_COS {
            let (mx, my) = (n0.0 + n1.0, n0.1 + n1.1);
            let ml = (mx * mx + my * my).sqrt().max(1e-6);
            let m = (mx / ml, my / ml);
            let s = r / (m.0 * n0.0 + m.1 * n0.1).max(0.5);
            let s = station(&mut mesh, q[i], m.0 * s, m.1 * s);
            connect(&mut mesh, &mut prev, s);
        } else {
            // Sharp turn: end the incoming ribbon, round join, start the outgoing one.
            let s = station(&mut mesh, q[i], n0.0 * r, n0.1 * r);
            connect(&mut mesh, &mut prev, s);
            mesh.disc(x, y, r, color);
            prev = Some(station(&mut mesh, q[i], n1.0 * r, n1.1 * r));
        }
    }
    mesh
}

pub const TEMPLATE_LINE_COLOR: Color = Color(0xc5d0dcff);
pub const TEMPLATE_GRID_COLOR: Color = Color(0xd6dee6ff);
pub const TEMPLATE_DOT_COLOR: Color = Color(0xa9b4c0ff);
/// Reddish brown of printed manuscript and letter paper.
pub const TEMPLATE_JAPANESE_COLOR: Color = Color(0xd6a08cff);
pub const PAGE_COLOR: Color = Color(0xffffffff);
pub const PAGE_EDGE_COLOR: Color = Color(0x00000022);

/// Spacing of ruled lines, grid squares and dots, in points.
pub const LINE_SPACING: f32 = 26.0;
pub const GRID_SPACING: f32 = 20.0;
pub const DOT_SPACING: f32 = 20.0;
pub const VERTICAL_SPACING: f32 = 34.0;

/// Page background on white paper with the default spacing.
pub fn template_mesh(template: PageTemplate, width: f32, height: f32) -> Mesh {
    paper_mesh(template, &crate::model::Paper { width, height, ..Default::default() })
}

/// Page background: a thin edge, the paper and the template pattern, in
/// drawing order (draw without depth test).
pub fn paper_mesh(template: PageTemplate, paper: &crate::model::Paper) -> Mesh {
    let (width, height) = (paper.width, paper.height);
    let spacing = |default: f32| if paper.spacing > 0.0 { paper.spacing } else { default };
    let line_spacing = spacing(LINE_SPACING);
    let grid_spacing = spacing(GRID_SPACING);
    let dot_spacing = spacing(DOT_SPACING);
    let mut m = Mesh::new();
    let edge = PAGE_EDGE_COLOR.packed_le();
    m.rect(-1.0, -1.0, width + 1.0, height + 1.0, edge);
    m.rect(-0.5, -0.5, width + 0.5, height + 0.5, edge);
    m.rect(0.0, 0.0, width, height, Color(paper.color.0 | 0xFF).packed_le());
    let lw = 0.6;
    match template {
        PageTemplate::Blank => {}
        PageTemplate::Lined => {
            let c = TEMPLATE_LINE_COLOR.packed_le();
            let mut y = 3.0 * line_spacing;
            while y < height - line_spacing {
                m.rect(0.0, y - lw / 2.0, width, y + lw / 2.0, c);
                y += line_spacing;
            }
        }
        PageTemplate::Grid => {
            let c = TEMPLATE_GRID_COLOR.packed_le();
            let ox = (width % grid_spacing) / 2.0;
            let oy = (height % grid_spacing) / 2.0;
            let mut x = ox;
            while x <= width {
                m.rect(x - lw / 2.0, 0.0, x + lw / 2.0, height, c);
                x += grid_spacing;
            }
            let mut y = oy;
            while y <= height {
                m.rect(0.0, y - lw / 2.0, width, y + lw / 2.0, c);
                y += grid_spacing;
            }
        }
        PageTemplate::Dotted => {
            let c = TEMPLATE_DOT_COLOR.packed_le();
            let ox = (width % dot_spacing) / 2.0 + dot_spacing / 2.0;
            let oy = (height % dot_spacing) / 2.0 + dot_spacing / 2.0;
            let mut y = oy;
            while y < height {
                let mut x = ox;
                while x < width {
                    // Small octagon: cheap and round enough at any zoom we allow.
                    let first = m.vertices.len() as u32;
                    for k in 0..8 {
                        let a = k as f32 / 8.0 * std::f32::consts::TAU;
                        m.push(x + 0.9 * a.cos(), y + 0.9 * a.sin(), c);
                    }
                    for k in 1..7 {
                        m.tri(first, first + k, first + k + 1);
                    }
                    x += dot_spacing;
                }
                y += dot_spacing;
            }
        }
        PageTemplate::Genkoyoshi => genkoyoshi(&mut m, width, height, paper.spacing),
        PageTemplate::Vertical => {
            let c = TEMPLATE_JAPANESE_COLOR.packed_le();
            let pitch = spacing(VERTICAL_SPACING);
            let columns = (((width - 60.0) / pitch).floor()).max(1.0);
            let (w, top, bottom) = (columns * pitch, 56.0_f32.min(height * 0.2), height - 44.0_f32.min(height * 0.1));
            let left = (width - w) / 2.0;
            for i in 1..columns as usize {
                let x = left + i as f32 * pitch;
                m.rect(x - lw / 2.0, top, x + lw / 2.0, bottom, c);
            }
            frame(&mut m, left, top, left + w, bottom, lw, c);
            frame(&mut m, left - 4.0, top - 4.0, left + w + 4.0, bottom + 4.0, 1.6, c);
        }
    }
    m
}

/// Outline of a rectangle, `w` wide, centred on its sides.
fn frame(m: &mut Mesh, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, c: u32) {
    let h = w / 2.0;
    m.rect(x0 - h, y0 - h, x1 + h, y0 + h, c);
    m.rect(x0 - h, y1 - h, x1 + h, y1 + h, c);
    m.rect(x0 - h, y0 + h, x0 + h, y1 - h, c);
    m.rect(x1 - h, y0 + h, x1 + h, y1 - h, c);
}

/// Manuscript paper: columns of squares, each with a narrow strip on its right
/// for readings. By default 20 squares a column, in 10 columns upright (half a
/// sheet) or 20 sideways, with the fold and its mark in the middle; with a set
/// square size, as many as fit.
fn genkoyoshi(m: &mut Mesh, width: f32, height: f32, square: f32) {
    let c = TEMPLATE_JAPANESE_COLOR.packed_le();
    let lw = 0.6;
    let fold = width > height;
    const STRIP: f32 = 0.36;
    let (room_x, room_y) = ((width - 48.0).max(20.0), (height - 84.0).max(20.0));
    let gutter = |s: f32| if fold { s * 1.3 } else { 0.0 };
    let (s, columns, rows) = if square > 0.0 {
        let n = ((room_x - gutter(square)) / (square * (1.0 + STRIP))).floor().max(1.0);
        (square, if fold { ((n / 2.0).floor() * 2.0).max(2.0) } else { n }, (room_y / square).floor().max(1.0))
    } else {
        let n: f32 = if fold { 20.0 } else { 10.0 };
        ((room_y / 20.0).min(room_x / (n * (1.0 + STRIP) + gutter(1.0))), n, 20.0)
    };
    let pitch = s * (1.0 + STRIP);
    let (w, h) = (columns * pitch + gutter(s), rows * s);
    let (left, top) = ((width - w) / 2.0, (height - h) / 2.0 + 6.0);
    for i in 0..columns as usize {
        let x = left + i as f32 * pitch + if fold && i as f32 >= columns / 2.0 { gutter(s) } else { 0.0 };
        for edge in [x, x + s, x + pitch] {
            m.rect(edge - lw / 2.0, top, edge + lw / 2.0, top + h, c);
        }
        for j in 1..rows as usize {
            let y = top + j as f32 * s;
            m.rect(x, y - lw / 2.0, x + s, y + lw / 2.0, c);
        }
    }
    if fold {
        // The "fish tail" that guides the fold.
        let (x0, x1, y) = (left + columns / 2.0 * pitch, left + columns / 2.0 * pitch + gutter(s), top + h * 0.24);
        let first = m.vertices.len() as u32;
        let (mid, d) = ((x0 + x1) / 2.0, gutter(s) * 0.45);
        for (x, y) in [(x0, y), (x1, y), (x1, y + d * 2.0), (mid, y + d), (x0, y + d * 2.0)] {
            m.push(x, y, c);
        }
        m.tri(first, first + 1, first + 3);
        m.tri(first + 1, first + 2, first + 3);
        m.tri(first, first + 3, first + 4);
        m.rect(x0, y - 5.0, x1, y - 4.2, c);
    }
    frame(m, left, top, left + w, top + h, 1.4, c);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Color, Tool};

    fn valid(m: &Mesh) -> bool {
        m.indices.len() % 3 == 0 && m.indices.iter().all(|&i| (i as usize) < m.vertices.len())
    }

    #[test]
    fn dot_and_line() {
        let style = StrokeStyle::new(Tool::Pen, Color(0x000000ff), 2.0);
        let dot = tessellate_stroke(&[InkPoint::new(5.0, 5.0, 0.2)], &style);
        assert!(valid(&dot) && !dot.is_empty());
        let pts: Vec<InkPoint> = (0..100).map(|i| InkPoint::new(i as f32 * 0.1, 0.0, 0.2)).collect();
        let line = tessellate_stroke(&pts, &style);
        assert!(valid(&line));
        // Decimation: 10 pt at 0.35 spacing is about 29 ribbon points, not 100.
        assert!(line.vertices.len() < 2 * 40 + 2 * 40);
        // Ribbon stays within the stroke radius around the line.
        let rmax = ink::max_radius(&style) + 1e-3;
        assert!(line.vertices.iter().all(|v| v.y.abs() <= rmax));
    }

    #[test]
    fn sharp_turn_gets_round_join() {
        let style = StrokeStyle::new(Tool::Highlighter, Color(0xffff0080), 10.0);
        let pts = [InkPoint::new(0.0, 0.0, 0.5), InkPoint::new(10.0, 0.0, 0.5), InkPoint::new(0.0, 1.0, 0.5)];
        let m = tessellate_stroke(&pts, &style);
        assert!(valid(&m));
        // Two caps plus one join.
        let discs = m.vertices.iter().filter(|v| v.x == 10.0 && v.y == 0.0).count();
        assert_eq!(discs, 1);
    }

    #[test]
    fn dashed_and_dotted() {
        let pts: Vec<InkPoint> = (0..=100).map(|i| InkPoint::new(i as f32, 0.0, 0.2)).collect();
        let mut style = StrokeStyle::new(Tool::Pen, Color(0x000000ff), 2.0);
        let solid = tessellate_stroke(&pts, &style);
        style.dash = Dash::Dashed;
        let dashed = tessellate_stroke(&pts, &style);
        assert!(valid(&dashed));
        // Gaps: some x ranges have no vertices at all.
        let covered = |m: &Mesh, x: f32| m.vertices.iter().any(|v| (v.x - x).abs() < 1.0);
        assert!((0..100).any(|x| !covered(&dashed, x as f32)));
        assert!((0..100).all(|x| covered(&solid, x as f32)));
        style.dash = Dash::Dotted;
        let dotted = tessellate_stroke(&pts, &style);
        assert!(valid(&dotted) && !dotted.is_empty());
        // About one dot every 2.2 widths.
        let centers = dotted.vertices.iter().filter(|v| v.edge == 0.0).count();
        assert!(centers > 10 && centers < 40, "{centers}");
    }

    #[test]
    fn templates() {
        for i in 0..6 {
            let t = PageTemplate::from_index(i);
            assert_eq!(t.index(), i);
            // Upright, sideways and the extremes of paper and spacing.
            for (width, height) in [(595.0, 842.0), (842.0, 595.0), (100.0, 100.0), (4000.0, 100.0)] {
                for spacing in [0.0, 8.0, 200.0] {
                    let m = paper_mesh(t, &crate::model::Paper { width, height, spacing, ..Default::default() });
                    assert!(valid(&m));
                    let inside = |v: &Vertex| v.x >= -1.0 && v.y >= -1.0 && v.x <= width + 1.0 && v.y <= height + 1.0;
                    // One square or column larger than the paper may stick out.
                    assert!(spacing > 100.0 || m.vertices.iter().all(inside), "{t:?} {width}x{height} {spacing}");
                }
            }
        }
        assert!(template_mesh(PageTemplate::Dotted, 595.0, 842.0).indices.len() > template_mesh(PageTemplate::Lined, 595.0, 842.0).indices.len());
    }

    #[test]
    fn pencil_is_nearest_along_its_centre() {
        let style = StrokeStyle::new(Tool::Pencil, Color(0x38383cff), 2.4);
        let pts: Vec<InkPoint> = (0..40).map(|i| InkPoint::new(i as f32, (i as f32 * 0.4).sin() * 5.0, 0.2)).collect();
        let m = tessellate_stroke(&pts, &style);
        assert!(valid(&m));
        let mut page = Mesh::new();
        let pen = tessellate_stroke(&pts, &StrokeStyle::new(Tool::Pen, Color(0x000000ff), 2.0));
        page.append_layer(&m, LAYER_PEN, SOFT_LAYERS);
        page.append_layer(&pen, LAYER_PEN + SOFT_LAYERS, SOFT_LAYERS);
        let (pencil, pen) = page.vertices.split_at(m.vertices.len());
        let edges: Vec<f32> = pencil.iter().filter(|v| v.edge != 0.0).map(|v| v.z).collect();
        let centre: Vec<f32> = pencil.iter().filter(|v| v.edge == 0.0).map(|v| v.z).collect();
        assert!(centre.len() > 30 && edges.iter().all(|&e| e == layer_depth(LAYER_PEN)));
        assert!(centre.iter().all(|&c| c < edges[0] - 1e-5));
        // All of what comes later is over all of it.
        assert!(pen.iter().all(|v| v.z == pen[0].z && v.z < centre[0]));
        assert!(layer_depth(LAYER_ACTIVE_PEN + SOFT_LAYERS) > 0.0);
    }

    #[test]
    fn depth_order() {
        assert!(layer_depth(LAYER_PEN) < layer_depth(LAYER_ACTIVE_HIGHLIGHTER));
        assert!(layer_depth(LAYER_ACTIVE_PEN) < layer_depth(LAYER_PEN + 100_000));
        assert!(layer_depth(LAYER_ACTIVE_PEN) > 0.0);
        assert!(layer_depth(1) < layer_depth(0));
    }
}
