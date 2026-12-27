//! Imported documents (PDF): their page sizes, pictures of their pages under the
//! ink, and their text for searching. The documents stay open in a thread of
//! their own, a few at a time, because reading one again is slow.

use hayro::hayro_interpret::font::Glyph;
use hayro::hayro_interpret::{TransformExt, BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, InterpreterSettings, SoftMask, interpret_page};
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::{Affine, BezPath, Point, Rect};
use hayro::vello_cpu::{Pixmap, RenderContext};
use hayro::{RenderCache, RenderSettings};
use notation_core::vault;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

/// Documents kept open.
const OPEN: usize = 3;
/// Pages whose text is kept.
const TEXTS: usize = 400;
/// The most pixels of a side of a picture.
pub const MOST: u32 = 4096;

/// A page of a document as a notebook shows it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PageKey {
    pub package: PathBuf,
    pub asset: String,
    pub page: u32,
    /// Clockwise quarter turns.
    pub turns: u32,
}

/// One letter of a page, with where it is: points from the top-left corner of the
/// page unturned, at its natural size.
#[derive(Clone, Debug)]
pub struct Letter {
    pub text: char,
    pub rect: [f32; 4],
}

#[derive(Clone, Debug, Default)]
pub struct PageText {
    pub letters: Vec<Letter>,
    /// Natural size of the page, unturned.
    pub size: (f32, f32),
}

impl PageText {
    pub fn text(&self) -> String {
        self.letters.iter().map(|l| l.text).collect()
    }
}

/// A picture of a page on paper `paper` (points), `size` pixels large; None if
/// the document is not there or can not be read.
pub struct Picture {
    pub key: PageKey,
    pub size: (u32, u32),
    /// RGBA, not premultiplied.
    pub pixels: Option<Vec<u8>>,
}

pub enum Job {
    Picture { key: PageKey, paper: (f32, f32), size: (u32, u32) },
    Text { key: PageKey },
    /// Forgets the documents, those of secure notebooks too.
    Close,
}

pub enum Done {
    Picture(Picture),
    Text { key: PageKey, text: Option<Arc<PageText>> },
}

// A close discards pending work from every earlier notebook.
fn discard_closed(waiting: &mut Vec<Job>) -> bool {
    let Some(last) = waiting.iter().rposition(|j| matches!(j, Job::Close)) else { return false };
    waiting.drain(..=last);
    true
}

#[test]
fn close_precedes_new_requests_and_discards_old_ones() {
    let text = |page| Job::Text { key: PageKey { package: PathBuf::new(), asset: String::new(), page, turns: 0 } };
    let mut jobs = vec![text(0), Job::Close, text(1), Job::Close, text(2)];
    assert!(discard_closed(&mut jobs));
    assert!(matches!(jobs.as_slice(), [Job::Text { key }] if key.page == 2));
    assert!(!discard_closed(&mut jobs));
}

/// Starts the thread. `wake` is called when something is done.
pub fn start(wake: impl Fn() + Send + 'static) -> (Sender<Job>, Receiver<Done>) {
    let (jobs, inbox) = channel::<Job>();
    let (outbox, done) = channel();
    std::thread::spawn(move || {
        let mut open = Open::default();
        while let Ok(job) = inbox.recv() {
            // Only the last picture asked for a page matters.
            let mut waiting = vec![job];
            waiting.extend(inbox.try_iter());
            if discard_closed(&mut waiting) {
                open = Open::default();
            }
            let mut seen = Vec::new();
            for job in waiting.into_iter().rev() {
                if let Job::Picture { key, .. } = &job {
                    if seen.contains(key) {
                        continue;
                    }
                    seen.push(key.clone());
                }
                let out = match job {
                    Job::Picture { key, paper, size } => {
                        let pixels = open.picture(&key, paper, size);
                        Done::Picture(Picture { key, size, pixels })
                    }
                    Job::Text { key } => {
                        let text = open.text(&key);
                        Done::Text { key, text }
                    }
                    Job::Close => {
                        open = Open::default();
                        continue;
                    }
                };
                if outbox.send(out).is_err() {
                    return;
                }
                wake();
            }
        }
    });
    (jobs, done)
}

#[derive(Default)]
struct Open {
    documents: VecDeque<((PathBuf, String), Arc<Pdf>)>,
    texts: HashMap<(PathBuf, String, u32), Arc<PageText>>,
    order: VecDeque<(PathBuf, String, u32)>,
}

impl Open {
    fn document(&mut self, package: &Path, asset: &str) -> Option<Arc<Pdf>> {
        let id = (package.to_path_buf(), asset.to_string());
        if let Some(i) = self.documents.iter().position(|d| d.0 == id) {
            let d = self.documents.remove(i)?;
            self.documents.push_front(d);
            return Some(self.documents[0].1.clone());
        }
        let bytes = vault::read_asset(package, asset).ok()?;
        let pdf = Arc::new(Pdf::new(bytes).ok()?);
        self.documents.push_front((id, pdf.clone()));
        self.documents.truncate(OPEN);
        Some(pdf)
    }

    fn picture(&mut self, key: &PageKey, paper: (f32, f32), size: (u32, u32)) -> Option<Vec<u8>> {
        let pdf = self.document(&key.package, &key.asset)?;
        let page = pdf.pages().get(key.page as usize)?;
        Some(draw(page, key.turns, paper, size))
    }

    fn text(&mut self, key: &PageKey) -> Option<Arc<PageText>> {
        let id = (key.package.clone(), key.asset.clone(), key.page);
        if let Some(t) = self.texts.get(&id) {
            return Some(t.clone());
        }
        let pdf = self.document(&key.package, &key.asset)?;
        let page = pdf.pages().get(key.page as usize)?;
        let text = Arc::new(read_text(page));
        self.texts.insert(id.clone(), text.clone());
        self.order.push_back(id);
        if self.order.len() > TEXTS {
            if let Some(old) = self.order.pop_front() {
                self.texts.remove(&old);
            }
        }
        Some(text)
    }
}

/// Sizes of the pages (points, crop box, turned as the document says), one per page.
pub fn page_sizes(bytes: Vec<u8>) -> Result<Vec<(f32, f32)>, String> {
    let pdf = Pdf::new(bytes).map_err(|e| match e {
        hayro::hayro_syntax::LoadPdfError::Decryption(_) => "This PDF is protected with a password.",
        _ => "This file is not a readable PDF.",
    })?;
    let pages = pdf.pages();
    if pages.is_empty() {
        return Err("This PDF has no pages.".into());
    }
    Ok(pages
        .iter()
        .map(|p| {
            let (w, h) = p.render_dimensions();
            // A4 for a page without a size.
            if w > 0.0 && h > 0.0 { (w, h) } else { (595.0, 842.0) }
        })
        .collect())
}

/// The first page of a document as a picture `size` pixels large.
pub fn first_page(bytes: Vec<u8>, size: (u32, u32)) -> Option<Vec<u8>> {
    let pdf = Pdf::new(bytes).ok()?;
    let page = pdf.pages().first()?;
    Some(draw(page, 0, page.render_dimensions(), size))
}

/// A page of a document that is not kept open, turned and on its paper (see `Picture`).
pub fn page_picture(bytes: Vec<u8>, page: u32, turns: u32, paper: (f32, f32), size: (u32, u32)) -> Option<Vec<u8>> {
    let pdf = Pdf::new(bytes).ok()?;
    let page = pdf.pages().get(page as usize)?;
    Some(draw(page, turns, paper, size))
}

/// The whole text of each page of a document, for searching many notebooks.
pub fn texts(bytes: Vec<u8>) -> Option<Vec<String>> {
    let pdf = Pdf::new(bytes).ok()?;
    Some(pdf.pages().iter().map(|p| read_text(p).text()).collect())
}

/// From the page as the document shows it (top-left origin, `render_dimensions`)
/// to the page turned and fitted in `paper`, centered.
pub fn placement(natural: (f32, f32), turns: u32, paper: (f32, f32)) -> Affine {
    let (w, h) = (natural.0 as f64, natural.1 as f64);
    let (turned, rotate) = match turns % 4 {
        1 => ((h, w), Affine::new([0.0, 1.0, -1.0, 0.0, h, 0.0])),
        2 => ((w, h), Affine::new([-1.0, 0.0, 0.0, -1.0, w, h])),
        3 => ((h, w), Affine::new([0.0, -1.0, 1.0, 0.0, 0.0, w])),
        _ => ((w, h), Affine::IDENTITY),
    };
    let (pw, ph) = (paper.0 as f64, paper.1 as f64);
    let scale = (pw / turned.0).min(ph / turned.1);
    Affine::translate(((pw - turned.0 * scale) / 2.0, (ph - turned.1 * scale) / 2.0)) * Affine::scale(scale) * rotate
}

/// Where a point of the page unturned (`size` large) is on paper `paper`, turned.
pub fn on_paper(size: (f32, f32), turns: u32, paper: (f32, f32), r: [f32; 4]) -> [f32; 4] {
    let a = placement(size, turns, paper);
    let rect = a.transform_rect_bbox(Rect::new(r[0] as f64, r[1] as f64, (r[0] + r[2]) as f64, (r[1] + r[3]) as f64));
    [rect.x0 as f32, rect.y0 as f32, rect.width() as f32, rect.height() as f32]
}

fn draw(page: &hayro::hayro_syntax::page::Page, turns: u32, paper: (f32, f32), size: (u32, u32)) -> Vec<u8> {
    let (w, h) = (size.0.clamp(1, MOST) as u16, size.1.clamp(1, MOST) as u16);
    let mut ctx = RenderContext::new(w, h);
    let transform = Affine::scale_non_uniform(w as f64 / paper.0 as f64, h as f64 / paper.1 as f64)
        * placement(page.render_dimensions(), turns, paper)
        * page.initial_transform(true).to_kurbo();
    let cache = RenderCache::new();
    hayro::render_into(page, &cache, &InterpreterSettings::default(), &RenderSettings::default(), &mut ctx, transform);
    ctx.flush();
    let mut pixmap = Pixmap::new(w, h);
    ctx.render_with(
        &mut pixmap,
        &mut hayro::vello_cpu::Resources::default(),
        hayro::vello_cpu::RasterizerSettings { target_init: hayro::vello_cpu::TargetInit::Clear(hayro::vello_cpu::color::palette::css::TRANSPARENT), ..Default::default() },
    );
    let mut pixels = pixmap.data_as_u8_slice().to_vec();
    // Not premultiplied, as the other pictures.
    for p in pixels.chunks_mut(4) {
        let a = p[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    pixels
}

fn read_text(page: &hayro::hayro_syntax::page::Page) -> PageText {
    let size = page.render_dimensions();
    let transform = page.initial_transform(true).to_kurbo();
    let cache = hayro::hayro_interpret::InterpreterCache::new();
    let bbox = Rect::new(0.0, 0.0, size.0 as f64, size.1 as f64);
    let mut ctx = Context::new(transform, bbox, &cache, page.xref(), InterpreterSettings::default());
    let mut reader = Reader { letters: Vec::new(), last: None };
    interpret_page(page, &mut ctx, &mut reader);
    PageText { letters: reader.letters, size }
}

/// Collects the letters a page shows.
struct Reader {
    letters: Vec<Letter>,
    /// Where the last letter ends and its height: a gap or another line makes a space.
    last: Option<(Point, f64)>,
}

impl Reader {
    fn add(&mut self, text: &str, glyph_box: Rect) {
        let (start, height) = (Point::new(glyph_box.x0, glyph_box.y1), glyph_box.height().max(1.0));
        if let Some((end, h)) = self.last {
            let other_line = (start.y - end.y).abs() > h * 0.5;
            let gap = start.x - end.x > h * 0.25 || start.x < end.x - h;
            if (other_line || gap) && !self.letters.last().is_some_and(|l| l.text.is_whitespace()) && !text.starts_with(char::is_whitespace) {
                let r = if other_line { [end.x as f32, (end.y - h) as f32, 0.0, h as f32] } else { [end.x as f32, (end.y - h) as f32, (start.x - end.x) as f32, h as f32] };
                self.letters.push(Letter { text: if other_line { '\n' } else { ' ' }, rect: r });
            }
        }
        let chars: Vec<char> = text.chars().collect();
        let n = chars.len().max(1) as f64;
        for (i, c) in chars.into_iter().enumerate() {
            let x = glyph_box.x0 + glyph_box.width() * i as f64 / n;
            self.letters.push(Letter { text: c, rect: [x as f32, glyph_box.y0 as f32, (glyph_box.width() / n) as f32, glyph_box.height() as f32] });
        }
        self.last = Some((Point::new(glyph_box.x1, glyph_box.y1), height));
    }
}

impl<'a> Device<'a> for Reader {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {}
    fn draw_glyph_run(&mut self, run: &hayro::hayro_interpret::font::GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for g in run.glyphs() {
            let Some(text) = g.as_unicode() else { continue };
            let text = match text {
                hayro::hayro_interpret::hayro_cmap::BfString::Char(c) => c.to_string(),
                hayro::hayro_interpret::hayro_cmap::BfString::String(s) => s,
            };
            if text.is_empty() {
                continue;
            }
            let advance = match &**g {
                Glyph::Outline(o) => o.advance_width().unwrap_or(500.0),
                Glyph::Type3(t) => t.advance_width().unwrap_or(500.0),
            } as f64;
            // Glyph space: 1000 units to the em, y up.
            let glyph_box = (props.transform * g.transform()).transform_rect_bbox(Rect::new(0.0, -200.0, advance.max(1.0), 800.0));
            self.add(&text, glyph_box);
        }
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: hayro::hayro_interpret::ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}
