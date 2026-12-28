//! Pages as a document (PDF) or a picture (PNG). Imported pages stay as they were
//! in their document, text boxes stay text, and the ink goes over them as a
//! picture as sharp as print.

use crate::canvas::Canvas;
use crate::fonts::FontBook;
use crate::gfx::{Draw, Gfx, Place};
use crate::pdf;
use crate::tables::{self, Colors, Piece, Table};
use crate::texts;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect, Size, Transform};
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, Stroke};
use krilla::pdf::PdfDocument;
use krilla::surface::Surface;
use krilla::text::{Font, TextDirection};
use krilla::{Data, Document};
use notation_core::notebook::PageInfo;
use notation_core::{Color, TextBox, mesh, vault};
use std::collections::HashMap;
use std::sync::Arc;

/// Of exported pages.
const DPI: f32 = 250.0;

type Documents = HashMap<String, (PdfDocument, Vec<(f32, f32)>)>;

/// An unavailable imported page must never turn into blank paper.
fn document_page(documents: &mut Documents, dir: &std::path::Path, asset: &str, index: usize) -> Result<(PdfDocument, (f32, f32), usize), String> {
    if !documents.contains_key(asset) {
        let bytes = vault::read_asset(dir, asset).map_err(|e| e.to_string())?;
        let sizes = pdf::page_sizes(bytes.clone())?;
        let pdf = krilla::pdf::Pdf::new(bytes).map_err(|_| "Export failed")?;
        documents.insert(asset.to_owned(), (PdfDocument::new(Arc::new(pdf)), sizes));
    }
    let (doc, sizes) = &documents[asset];
    Ok((doc.clone(), *sizes.get(index).ok_or("Export failed")?, index))
}

/// The pages `pages` (indices) of the notebook open, as a PDF.
pub fn document(c: &mut Canvas, gfx: &mut Gfx, ctx: &egui::Context, fonts: &mut FontBook, pages: &[usize]) -> Result<Vec<u8>, String> {
    // Selected strokes are not in the meshes of their page.
    c.clear_selection();
    // Tables as they are, with what was being written in them.
    c.close_table();
    let mut doc = Document::new();
    doc.set_metadata(Metadata::new().title(c.title.clone()).creator("Calamo Note".into()));
    let mut documents = Documents::new();
    let mut faces: HashMap<(String, bool), Option<Font>> = HashMap::new();
    for &i in pages {
        let page = c.pages.get(i).cloned().ok_or("Export failed")?;
        let paper = (page.paper.width, page.paper.height);
        let most = gfx.device.limits().max_texture_dimension_2d as f32;
        let k = (DPI / 72.0).min(most / paper.0).min(most / paper.1);
        let pixels = ((paper.0 * k).round().max(1.0) as u32, (paper.1 * k).round().max(1.0) as u32);
        let size = Size::from_wh(paper.0, paper.1).ok_or("Export failed")?;
        let background = page.background.as_ref().map(|bg| {
            document_page(&mut documents, c.notebook.dir(), &bg.asset, bg.page as usize)
        }).transpose()?;
        let mut p = doc.start_page_with(PageSettings::new(size));
        let mut surface = p.surface();
        let place = Place { scale: k, x: 0.0, y: 0.0 };
        let tables: Vec<Arc<Table>> = c.page_tables(i).collect();
        let is_one = page.texts.is_empty() && tables.is_empty();
        let ink = (page.stroke_count > 0).then(|| c.page_mesh(&page.id, gfx)).flatten();
        if let Some((d, natural, index)) = background {
            fill_rect(&mut surface, [0.0, 0.0, paper.0, paper.1], page.paper.color);
            let a = pdf::placement(natural, page.rotation / 90 % 4, paper).as_coeffs();
            surface.push_transform(&Transform::from_row(a[0] as f32, a[1] as f32, a[2] as f32, a[3] as f32, a[4] as f32, a[5] as f32));
            surface.draw_pdf_page(&d, Size::from_wh(natural.0, natural.1).ok_or("Export failed")?, index);
            surface.pop();
        } else {
            let paper_mesh = gfx.upload(&mesh::paper_mesh(page.template, &page.paper));
            let mut draws: Vec<Draw> = paper_mesh.into_iter().map(|mesh| Draw { mesh, place, ink: false, clip: None }).collect();
            // Without text and tables, paper and ink are one picture.
            if is_one {
                draws.extend(ink.clone().map(|mesh| Draw { mesh, place, ink: true, clip: None }));
            }
            let picture = gfx.draw_picture(pixels, &draws, false)?;
            surface.draw_image(Image::from_rgba8(picture, pixels.0, pixels.1), size);
            if is_one {
                surface.finish();
                p.finish();
                continue;
            }
        }
        for t in &tables {
            draw_table(&mut surface, t, page.paper.color, ctx, fonts, &mut faces);
        }
        for t in &page.texts {
            draw_text(&mut surface, t, ctx, fonts, &mut faces);
        }
        if let Some(mesh) = ink {
            let picture = gfx.draw_picture(pixels, &[Draw { mesh, place, ink: true, clip: None }], true)?;
            surface.draw_image(Image::from_rgba8(picture, pixels.0, pixels.1), size);
        }
        surface.finish();
        p.finish();
    }
    doc.finish().map_err(|e| format!("{e:?}"))
}

/// Page `i` as a PNG.
pub fn picture(c: &mut Canvas, gfx: &mut Gfx, ctx: &egui::Context, fonts: &mut FontBook, i: usize) -> Result<Vec<u8>, String> {
    let page: &PageInfo = c.pages.get(i).ok_or("Export failed")?;
    let k = DPI / 72.0;
    let size = ((page.paper.width * k).round() as u32, (page.paper.height * k).round() as u32);
    let one = document(c, gfx, ctx, fonts, &[i])?;
    let pixels = pdf::first_page(one, size).ok_or("Export failed")?;
    let size = (size.0.clamp(1, pdf::MOST), size.1.clamp(1, pdf::MOST));
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, size.0, size.1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&pixels).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

fn fill(color: Color) -> Fill {
    let [r, g, b, a] = color.0.to_be_bytes();
    Fill { paint: rgb::Color::new(r, g, b).into(), opacity: NormalizedF32::new(a as f32 / 255.0).unwrap_or(NormalizedF32::ONE), rule: FillRule::NonZero }
}

fn fill_rect(surface: &mut Surface, r: [f32; 4], color: Color) {
    let Some(rect) = Rect::from_xywh(r[0], r[1], r[2], r[3]) else { return };
    let mut path = PathBuilder::new();
    path.push_rect(rect);
    if let Some(path) = path.finish() {
        surface.set_fill(Some(fill(color)));
        surface.draw_path(&path);
    }
}

/// A table with lines and fills that stay sharp, and text that stays text.
fn draw_table(surface: &mut Surface, t: &Table, paper: Color, ctx: &egui::Context, fonts: &mut FontBook, faces: &mut HashMap<(String, bool), Option<Font>>) {
    let color = |c: egui::Color32| {
        let [r, g, b, a] = c.to_srgba_unmultiplied();
        Color(u32::from_be_bytes([r, g, b, a]))
    };
    let everything = t.on_page(t.outline(true)).expand(100.0);
    // Letters are laid out large, for their widths not to be rounded much.
    let k = 4.0;
    let pieces = tables::pieces(t, &Colors::on(paper), Default::default(), everything, k, &mut |job| ctx.fonts_mut(|f| f.layout_job(job)));
    surface.push_transform(&Transform::from_translate(t.origin.0, t.origin.1));
    surface.push_transform(&Transform::from_rotate(t.angle.to_degrees()));
    for piece in pieces {
        match piece {
            Piece::Fill(r, c, radii) => {
                if let Some(path) = rounded(r, radii) {
                    surface.set_fill(Some(fill(color(c))));
                    surface.set_stroke(None);
                    surface.draw_path(&path);
                }
            }
            Piece::Line(a, b, width, c) => {
                let r = egui::Rect::from_two_pos(a, b);
                let r = if (a.y - b.y).abs() < (a.x - b.x).abs() { r.expand2(egui::vec2(0.0, width / 2.0)) } else { r.expand2(egui::vec2(width / 2.0, 0.0)) };
                fill_rect(surface, [r.left(), r.top(), r.width(), r.height()], color(c));
            }
            Piece::Border(r, round, width, c) => {
                if let Some(path) = rounded(r, [round; 4]) {
                    surface.set_fill(None);
                    surface.set_stroke(Some(Stroke { paint: fill(color(c)).paint, width, ..Default::default() }));
                    surface.draw_path(&path);
                    surface.set_stroke(None);
                }
            }
            Piece::Text { at, galley, bold, size, color: c, .. } => {
                let Some(face) = faces.entry((String::new(), bold)).or_insert_with(|| face(fonts, "", bold)).clone() else { continue };
                surface.set_fill(Some(fill(color(c))));
                for row in &galley.rows {
                    let text: String = row.row.glyphs.iter().map(|g| g.chr).collect();
                    let Some(first) = row.row.glyphs.first().filter(|_| !text.trim().is_empty()) else { continue };
                    let p = at + (row.pos.to_vec2() + first.pos.to_vec2()) / k;
                    surface.draw_text(Point::from_xy(p.x, p.y), face.clone(), size, &text, false, TextDirection::Auto);
                }
            }
        }
    }
    surface.pop();
    surface.pop();
}

/// With round corners: top left, top right, bottom right, bottom left.
fn rounded(r: egui::Rect, radii: [f32; 4]) -> Option<krilla::geom::Path> {
    // Of a quarter of a circle, for a curve.
    const ROUND: f32 = 0.5523;
    let mut path = PathBuilder::new();
    let corners = [(r.left_top(), (0.0, 1.0), (1.0, 0.0)), (r.right_top(), (-1.0, 0.0), (0.0, 1.0)), (r.right_bottom(), (0.0, -1.0), (-1.0, 0.0)), (r.left_bottom(), (1.0, 0.0), (0.0, -1.0))];
    for (i, ((p, from, to), q)) in corners.into_iter().zip(radii).enumerate() {
        let at = |d: (f32, f32), by: f32| (p.x + d.0 * by, p.y + d.1 * by);
        let (a, b) = (at(from, q), at(to, q));
        if i == 0 { path.move_to(a.0, a.1) } else { path.line_to(a.0, a.1) }
        if q > 0.0 {
            let (c, d) = (at(from, q * (1.0 - ROUND)), at(to, q * (1.0 - ROUND)));
            path.cubic_to(c.0, c.1, d.0, d.1, b.0, b.1);
        }
    }
    path.close();
    path.finish()
}

fn face(fonts: &mut FontBook, font: &str, bold: bool) -> Option<Font> {
    let data = fonts.face_of_text(font, bold)?;
    let bytes: Data = data.font.clone().into();
    Font::new(bytes, data.index)
}

/// A text box as text: laid out as on the screen, each piece of a line that looks
/// the same written with its font.
fn draw_text(surface: &mut Surface, t: &TextBox, ctx: &egui::Context, fonts: &mut FontBook, faces: &mut HashMap<(String, bool), Option<Font>>) {
    let c = &t.content;
    let width = t.frame.width as f32 / 100.0;
    let galley = ctx.fonts_mut(|f| f.layout_job(texts::job(c, width, 1.0, &fonts.on_pages)));
    let looks = texts::letters(c);
    let chars: Vec<char> = c.text.chars().collect();
    let shift = match c.align {
        notation_core::TextAlign::Left => 0.0,
        notation_core::TextAlign::Center => 0.5,
        notation_core::TextAlign::Right => 1.0,
    };
    let (x, y) = (t.frame.x as f32 / 100.0, t.frame.y as f32 / 100.0);
    let angle = t.frame.angle as f32 / 100.0;
    surface.push_transform(&Transform::from_rotate_at(angle, x, y));
    let mut at = 0;
    for row in &galley.rows {
        // Pieces of glyphs one after the other that look the same.
        let mut pieces: Vec<(usize, Vec<&egui::epaint::text::Glyph>)> = Vec::new();
        for g in &row.row.glyphs {
            while at < chars.len() && chars[at] != g.chr {
                at += 1;
            }
            let look = at.min(looks.len().saturating_sub(1));
            at += 1;
            match pieces.last_mut() {
                Some((l, gs)) if looks.get(*l) == looks.get(look) => gs.push(g),
                _ => pieces.push((look, vec![g])),
            }
        }
        for (look, glyphs) in pieces {
            let Some(r) = looks.get(look) else { continue };
            let text: String = glyphs.iter().map(|g| g.chr).collect();
            if text.trim().is_empty() {
                continue;
            }
            let font = r.font.clone().unwrap_or_else(|| c.font.clone());
            let bold = r.bold.unwrap_or(c.bold);
            let Some(face) = faces
                .entry((font.clone(), bold))
                .or_insert_with(|| face(fonts, &font, bold))
                .clone()
            else {
                continue;
            };
            let size = r.size.unwrap_or(c.size) as f32 / 100.0;
            let color = r.color.unwrap_or(c.color);
            let first = glyphs[0];
            let last = glyphs[glyphs.len() - 1];
            let left = x + width * shift + row.pos.x + first.pos.x;
            let base = y + row.pos.y + first.pos.y;
            let right = x + width * shift + row.pos.x + last.pos.x + last.advance_width;
            surface.set_fill(Some(fill(color)));
            let italic = r.italic.unwrap_or(c.italic);
            if italic {
                surface.push_transform(&Transform::from_row(1.0, 0.0, -0.2, 1.0, 0.2 * base, 0.0));
            }
            surface.draw_text(Point::from_xy(left, base), face, size, &text, false, TextDirection::Auto);
            if italic {
                surface.pop();
            }
            let line = (size / 14.0).max(0.5);
            if r.underline.unwrap_or(c.underline) {
                fill_rect(surface, [left, base + size * 0.12, right - left, line], color);
            }
            if r.strike.unwrap_or(c.strike) {
                fill_rect(surface, [left, base - size * 0.3, right - left, line], color);
            }
        }
    }
    surface.pop();
}

#[test]
fn unavailable_import_is_an_export_error() {
    let dir = std::env::temp_dir().join(format!("notation-missing-{}.notation", std::process::id()));
    let _book = notation_core::Notebook::create(&dir, "test", "book", "", notation_core::PageTemplate::Blank).unwrap();
    let mut docs = Documents::new();
    assert!(document_page(&mut docs, &dir, "assets/missing.pdf", 0).is_err());
    std::fs::create_dir(dir.join("assets")).unwrap();
    std::fs::write(dir.join("assets/missing.pdf"), b"incomplete").unwrap();
    assert!(document_page(&mut docs, &dir, "assets/missing.pdf", 0).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}
