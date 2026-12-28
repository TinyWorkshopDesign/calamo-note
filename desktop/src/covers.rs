//! Covers of the notebooks in the list: drawn by the core, with the title written
//! here, or the first page. Also pages shown small, to go on writing and in the search.

use crate::cover_art;
use crate::fonts;
use crate::gfx::{Draw, Gfx, Place};
use crate::library::{Entry, FirstPage, Job, Library};
use crate::tables::{self, Table, View};
use egui::{Align, Color32, ColorImage, FontFamily, FontId, Galley, Painter, Pos2, Rect, TextureHandle, TextureId, Vec2, pos2, vec2};
use notation_core::cover::{self, CoverImage, TitleArea};
use notation_core::Cover;
use notation_core::notebook::PageInfo;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::mpsc::Sender;

/// Height for a width of one.
pub const TALL: f32 = (cover::COVER_HEIGHT / cover::COVER_WIDTH) as f32;
/// Of a cover, for the core.
const WIDTH: f32 = cover::COVER_WIDTH as f32;
/// Distance between lines, in font sizes.
const LEADING: f32 = 1.22;

enum Picture {
    Asked,
    /// It could not be drawn.
    Missing,
    Cover { texture: TextureHandle, area: TitleArea },
    /// Width over height of the page; whether all that is on it was there.
    /// With tables, what is over them is another picture.
    Page { id: TextureId, shape: f32, is_complete: bool, tables: Vec<Table>, ink: Option<TextureId> },
}

struct Item {
    title: Option<Title>,
    picture: Picture,
    /// Of the fonts the title was laid out with.
    fonts: u64,
    /// Of a page that is not a cover: the notebook, and the page as it was.
    page: Option<(String, String)>,
}

/// A page with all that changes how it looks.
pub fn state(p: &PageInfo) -> String {
    let document = p.background.as_ref().map(|b| format!("{}:{}:{}", b.asset, b.page, p.rotation));
    format!("{} r{} t{} {:?} {} {}x{} {:?} {document:?}", p.id, p.revision ^ p.ink, p.tables_revision, p.template, p.stroke_count, p.paper.width, p.paper.height, crate::page_ui::screen_paper(p, crate::theme::now().sepia).color)
}

/// A page drawn small: all in one picture or, with tables, its ink in another over them.
pub fn page_pictures(gfx: &mut Gfx, renderer: &mut egui_wgpu::Renderer, size: (u32, u32), [mut below, ink]: [Vec<Draw>; 2], has_tables: bool) -> [Option<TextureId>; 2] {
    let mut make = |draws: &[Draw], transparent: bool| {
        let view = gfx.small_picture(size);
        if transparent { gfx.render_ink(&view, size, draws) } else { gfx.render(&view, size, [1.0; 3], draws, None) }
        renderer.register_native_texture(&gfx.device, &view, wgpu::FilterMode::Linear)
    };
    if !has_tables {
        below.extend(ink);
        return [Some(make(&below, false)), None];
    }
    [Some(make(&below, false)), (!ink.is_empty()).then(|| make(&ink, true))]
}

/// The tables of a page shown small, its corner at `origin`, `k` points for one of the page.
pub fn small_tables<'a>(painter: &Painter, tables: impl IntoIterator<Item = &'a Table>, page: &PageInfo, origin: Pos2, k: f32, clip: Rect) {
    let colors = tables::Colors::on(crate::page_ui::screen_paper(page, crate::theme::now().sepia).color);
    let mut shapes = Vec::new();
    for t in tables {
        tables::draw(t, &colors, Default::default(), &View { origin, k }, clip.intersect(painter.clip_rect()), 1.0, painter.ctx(), &mut shapes);
    }
    for s in shapes {
        painter.with_clip_rect(s.clip_rect).add(s.shape);
    }
}

#[derive(Default)]
pub struct Covers {
    items: HashMap<String, Item>,
    /// Counts the times fonts were given to egui: laid out text does not last longer.
    fonts: u64,
}

/// Only photos and designs of newer versions show the first page instead.
pub fn is_drawn(cover: &Cover) -> bool {
    cover::catalog().iter().any(|d| d.id == cover.design)
}

/// Whether the winch of the theme Leonardo is shown instead of this cover.
pub fn has_winch(c: &Cover) -> bool {
    crate::theme::now().sepia && cover_art::is_given(c)
}

fn key(e: &Entry, title: &str, width: usize) -> String {
    let c = &e.info.cover;
    if has_winch(c) {
        format!("{} winch {width} {title}", e.info.id)
    } else if is_drawn(c) {
        format!("{} {} {} {} {width} {title}", e.info.id, c.design, c.color, c.label)
    } else {
        let page = e.info.pages.first().map(state);
        format!("{} page {page:?} {width}", e.info.id)
    }
}

/// The edge of the pages, that shows under a cover, and its shadow.
fn pages_under(painter: &Painter, rect: Rect) {
    let edge = rect.width() / 75.0;
    painter.rect_filled(rect.translate(vec2(0.0, 2.0 * edge)), cover_art::corners(rect.width()), Color32::from_black_alpha(70));
    painter.rect_filled(rect.translate(vec2(0.0, 1.4 * edge)), cover_art::corners(rect.width()), Color32::from_rgb(0xFF, 0xF7, 0xE0));
}

impl Covers {
    /// Shows the cover of a notebook in `rect`; asks for it if it is not there yet.
    /// `on_pages`: the families text boxes can be written in.
    pub fn show(&mut self, painter: &Painter, rect: Rect, e: &Entry, title: &str, jobs: &Sender<Job>, on_pages: &BTreeSet<String>) {
        // Check before looking in the cache, even when the snapshot still has pages.
        if (e.locked || e.vault.is_some()) && !is_drawn(&e.info.cover) {
            painter.rect_filled(rect, 0.0, Color32::WHITE);
            painter.rect_stroke(rect, 0.0, (1.0, Color32::from_black_alpha(40)), egui::StrokeKind::Outside);
            return;
        }
        let winch = has_winch(&e.info.cover);
        if cover_art::is_small(rect.width()) && (winch || crate::actions::MOTIFS.contains(&e.info.cover.design.as_str())) {
            pages_under(painter, rect);
            if winch {
                cover_art::winch(painter, rect);
            } else {
                cover_art::small_motif(painter, rect, &e.info.cover);
            }
            return;
        }
        // The title goes over the winch where it is under a motif.
        let cover = if winch { Cover { design: crate::actions::MOTIFS[0].into(), ..Default::default() } } else { e.info.cover.clone() };
        let width = (rect.width() * painter.pixels_per_point()).round() as usize;
        let key = key(e, title, width);
        let fonts = self.fonts;
        let item = self.items.entry(key.clone()).or_insert_with(|| {
            if is_drawn(&cover) {
                let cover = cover.clone();
                let title = Title::fit(painter, title, &cover, rect.width());
                let job = Job::Cover { key, cover, notebook: e.info.id.clone(), width, title: title.as_ref().map(Title::units) };
                let _ = jobs.send(job);
                Item { title, picture: Picture::Asked, fonts, page: None }
            } else {
                let job = match e.info.pages.first() {
                    Some(p) if e.dir.as_os_str().is_empty() => Job::NewPage { key, template: p.template, paper: crate::page_ui::screen_paper(p, crate::theme::now().sepia), width },
                    _ => Job::FirstPage { key, dir: e.dir.clone(), sepia: crate::theme::now().sepia, width },
                };
                let _ = jobs.send(job);
                Item { title: None, picture: Picture::Asked, fonts, page: None }
            }
        });
        // The same fonts, but their glyphs are elsewhere now.
        if item.fonts != fonts {
            item.fonts = fonts;
            if item.title.is_some() {
                item.title = Title::fit(painter, title, &cover, rect.width());
            }
        }
        let all = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        match &item.picture {
            Picture::Asked | Picture::Missing => {
                painter.rect_filled(rect, 4.0, crate::theme::now().button);
            }
            Picture::Cover { texture, area } => {
                pages_under(painter, rect);
                let mut area = *area;
                if winch {
                    cover_art::winch(painter, rect);
                    area.color = u32::from_be_bytes(cover_art::SEPIA.to_array());
                } else {
                    painter.add(egui::epaint::RectShape::filled(rect, cover_art::corners(rect.width()), Color32::WHITE).with_texture(texture.id(), all));
                }
                if let Some(t) = &item.title {
                    t.draw(painter, rect, &area);
                }
            }
            Picture::Page { id, shape, tables, ink, .. } => {
                let size = if rect.width() / shape <= rect.height() { vec2(rect.width(), rect.width() / shape) } else { vec2(rect.height() * shape, rect.height()) };
                let page = Rect::from_min_size(pos2(rect.center().x - size.x / 2.0, rect.bottom() - size.y), size);
                painter.image(*id, page, all, Color32::WHITE);
                if let Some(first) = e.info.pages.first() {
                    small_tables(painter, tables, first, page.min, page.width() / first.paper.width, page);
                }
                if let Some(ink) = ink {
                    painter.image(*ink, page, all, Color32::WHITE);
                }
                // Over the ink, as on the page when it is open.
                if let Some(first) = e.info.pages.first() {
                    let painter = painter.with_clip_rect(page.intersect(painter.clip_rect()));
                    for t in &first.texts {
                        crate::page_ui::draw_text(&painter, t, page.min, page.width() / first.paper.width, on_pages);
                    }
                }
                painter.rect_stroke(page, 0.0, (1.0, Color32::from_black_alpha(40)), egui::StrokeKind::Outside);
            }
        }
    }

    /// Shows the top of a page, as wide as `rect`. Of a secure notebook nothing is shown,
    /// and false is returned.
    pub fn show_page(&mut self, painter: &Painter, rect: Rect, e: &Entry, index: usize, jobs: &Sender<Job>, on_pages: &BTreeSet<String>) -> bool {
        let Some(p) = e.info.pages.get(index).filter(|_| e.vault.is_none() && !e.locked) else { return false };
        // As wide as the page has to be to fill it.
        let wide = rect.width().max(rect.height() * p.paper.width / p.paper.height.max(1.0));
        let width = (wide * painter.pixels_per_point()).round() as usize;
        let state = state(p);
        let key = format!("small {} {state} {width}", e.info.id);
        let item = self.items.entry(key.clone()).or_insert_with(|| {
            let _ = jobs.send(Job::Page { key, dir: e.dir.clone(), page: p.id.clone(), sepia: crate::theme::now().sepia, width });
            Item { title: None, picture: Picture::Asked, fonts: 0, page: Some((e.info.id.clone(), state)) }
        });
        let Picture::Page { id, tables, ink, .. } = &item.picture else {
            painter.rect_filled(rect, crate::theme::CORNER, crate::theme::now().button);
            return true;
        };
        let tall = wide * p.paper.height / p.paper.width;
        let (across, down) = (rect.width() / wide, rect.height() / tall);
        let part = Rect::from_min_max(pos2((1.0 - across) / 2.0, 0.0), pos2((1.0 + across) / 2.0, down));
        let corner = pos2(rect.center().x - wide / 2.0, rect.top());
        let picture = |id| egui::epaint::RectShape::filled(rect, crate::theme::CORNER, Color32::WHITE).with_texture(id, part);
        painter.add(picture(*id));
        small_tables(painter, tables, p, corner, wide / p.paper.width, rect);
        ink.iter().for_each(|ink| { painter.add(picture(*ink)); });
        let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
        for t in &p.texts {
            crate::page_ui::draw_text(&painter, t, corner, wide / p.paper.width, on_pages);
        }
        painter.rect_stroke(rect, crate::theme::CORNER, (1.0, Color32::from_black_alpha(40)), egui::StrokeKind::Inside);
        true
    }

    pub fn drawn(&mut self, ctx: &egui::Context, key: &str, image: Option<CoverImage>) {
        let Some(item) = self.items.get_mut(key) else { return };
        item.picture = match image {
            Some(i) => {
                let picture = ColorImage::from_rgba_unmultiplied([i.width, i.height], &i.pixels);
                Picture::Cover { texture: ctx.load_texture("cover", picture, egui::TextureOptions::LINEAR), area: i.title }
            }
            None => Picture::Missing,
        };
    }

    pub fn page_drawn(&mut self, gfx: &mut Gfx, renderer: &mut egui_wgpu::Renderer, key: &str, page: Option<FirstPage>) {
        let Some(item) = self.items.get_mut(key) else { return };
        let Some(page) = page else {
            item.picture = Picture::Missing;
            return;
        };
        let size = page.pixels;
        let place = Place { scale: size.0 as f32 / page.size.0, x: 0.0, y: 0.0 };
        let document = page.document.as_ref().and_then(|d| gfx.upload_image(d, size, [0.0, 0.0, page.size.0, page.size.1]));
        let below = [gfx.upload(&page.paper), document].into_iter().flatten().map(|mesh| Draw { mesh, place, ink: false, clip: None }).collect();
        let ink = gfx.upload(&page.ink).map(|mesh| Draw { mesh, place, ink: true, clip: None }).into_iter().collect();
        let [id, ink] = page_pictures(gfx, renderer, size, [below, ink], !page.tables.is_empty());
        let Some(id) = id else { return };
        item.picture = Picture::Page { id, shape: page.size.0 / page.size.1, is_complete: page.is_complete, tables: page.tables, ink };
    }

    /// Fonts were given to egui again.
    pub fn fonts_changed(&mut self) {
        self.fonts += 1;
    }

    /// Forgets those of notebooks that changed or are no longer there, but not of the `open`
    /// one (its id): what changes in it is not in the list yet.
    pub fn keep(&mut self, library: &Library, open: Option<&str>, title: impl Fn(&Entry) -> String, renderer: &mut egui_wgpu::Renderer) {
        let keys: Vec<String> = library.listed().map(|e| key(e, &title(e), 0)).collect();
        // Whatever their width.
        let plain = |k: &str| -> String { k.split(' ').filter(|p| p.parse::<usize>().is_err()).collect::<Vec<_>>().join(" ") };
        let keys: std::collections::HashSet<String> = keys.iter().map(|k| plain(k)).collect();
        self.items.retain(|k, item| {
            // One without its document is drawn again: it may be there now.
            let there = match &item.page {
                None => keys.contains(&plain(k)) || open.is_some_and(|id| k.starts_with(id)),
                // Not those of notebooks made secure meanwhile.
                Some((id, now)) => library.notebooks.iter().filter(|e| &e.info.id == id).any(|e| e.info.pages.iter().any(|p| state(p) == *now)),
            };
            let stays = there && !matches!(item.picture, Picture::Page { is_complete: false, .. });
            if let (false, Picture::Page { id, ink, .. }) = (stays, &item.picture) {
                renderer.free_texture(id);
                ink.iter().for_each(|ink| renderer.free_texture(ink));
            }
            stays
        });
    }

    pub fn is_waiting(&self) -> bool {
        self.items.values().any(|i| matches!(i.picture, Picture::Asked))
    }
}

enum Lines {
    Flat(Arc<Galley>),
    /// Running down, turned.
    Turned(Arc<Galley>),
    /// Characters one under the other, columns from the right: where the middle of each is.
    Stacked(Vec<(Vec2, Arc<Galley>)>),
}

/// A title in lines, as large as looks well: first in the usual room of its label,
/// then letting the label grow, and only then in smaller letters.
struct Title {
    lines: Lines,
    /// Room it takes on the cover, points.
    size: Vec2,
    cover: Vec2,
}

impl Title {
    /// None if the cover shows no title. `width`: of the cover, in points.
    fn fit(painter: &Painter, text: &str, cover: &Cover, width: f32) -> Option<Title> {
        let room = cover::title_room(cover)?;
        let designs = cover::catalog();
        let design = designs.iter().find(|d| d.id == cover.design)?;
        let label = if cover.label.is_empty() { design.label } else { cover.label.trim_end_matches("-round") };
        let motif = crate::actions::MOTIFS.contains(&design.id);
        let family = if design.group == "simple" && !motif && !matches!(label, "slip" | "plate") { fonts::sans_bold() } else { fonts::serif_bold() };
        let cover = vec2(width, width * TALL);
        let unit = width / WIDTH;
        let sides = |(w, h): (f32, f32)| {
            let (w, h) = (w * unit, h * unit);
            if room.vertical { (h, w) } else { (w, h) }
        };
        let (usual, most) = (sides(room.usual), sides(room.max));
        let (largest, comfortable) = if room.vertical { (46.0, 32.0) } else { (58.0, 36.0) };
        let smallest = 19.0;
        let steps = |from: f32, to: f32| std::iter::successors(Some(from), move |s| (*s > to).then(|| (s * 0.93).max(to)));
        let attempt = |size: f32, text: &str, room_: (f32, f32), breaks: bool| {
            Title::lay(painter, text, &family, size * unit, room_, room.vertical, breaks, cover)
        };
        steps(largest, comfortable)
            .find_map(|s| attempt(s, text, usual, false))
            .or_else(|| steps(comfortable, smallest).find_map(|s| attempt(s, text, most, false)))
            .or_else(|| steps(28.0, smallest).find_map(|s| attempt(s, text, most, true)))
            .or_else(|| {
                let letters: Vec<char> = text.chars().collect();
                (1..letters.len()).rev().find_map(|n| {
                    let cut: String = letters[..n].iter().collect();
                    attempt(smallest, &format!("{}…", cut.trim_end()), most, true)
                })
            })
    }

    /// None if it does not fit. `room`: how long lines can be, and how deep all of them.
    #[allow(clippy::too_many_arguments)]
    fn lay(painter: &Painter, text: &str, family: &FontFamily, size: f32, room: (f32, f32), vertical: bool, breaks: bool, cover: Vec2) -> Option<Title> {
        let font = FontId::new(size, family.clone());
        let slack = 4.0 * cover.x / WIDTH;
        let most = room.0 - slack;
        let white = Color32::PLACEHOLDER;
        if vertical && text.chars().any(|c| c as u32 >= 0x2E80) {
            let rows = ((most / size) as usize).max(1);
            let letters: Vec<char> = text.chars().collect();
            let columns = letters.len().div_ceil(rows);
            let across = columns as f32 * size * LEADING;
            if across > room.1 + 0.5 {
                return None;
            }
            let place = |i: usize| vec2(across - ((i / rows) as f32 + 0.5) * size * LEADING, ((i % rows) as f32 + 0.5) * size);
            let glyphs = letters.iter().enumerate().map(|(i, c)| (place(i), painter.layout_no_wrap(c.to_string(), font.clone(), white))).collect();
            return Some(Title { lines: Lines::Stacked(glyphs), size: vec2(across, letters.len().min(rows) as f32 * size + slack), cover });
        }
        if !breaks && text.split_whitespace().any(|w| w.is_ascii() && painter.layout_no_wrap(w.into(), font.clone(), white).size().x > most) {
            return None;
        }
        let mut job = egui::text::LayoutJob::simple(text.into(), font, white, most);
        job.sections[0].format.line_height = Some(size * LEADING);
        if !vertical {
            job.halign = Align::Center;
        }
        let galley = painter.layout_job(job);
        let size = galley.size() + vec2(slack, 0.0);
        if size.y > room.1 + 0.5 {
            return None;
        }
        Some(if vertical { Title { lines: Lines::Turned(galley), size: size.yx(), cover } } else { Title { lines: Lines::Flat(galley), size, cover } })
    }

    /// Room it takes, as the core measures covers.
    fn units(&self) -> (f32, f32) {
        let unit = self.cover.x / WIDTH;
        (self.size.x / unit, self.size.y / unit)
    }

    fn draw(&self, painter: &Painter, cover: Rect, area: &TitleArea) {
        let at = |x: f32, y: f32| cover.min + vec2(x, y) * (cover.width() / WIDTH);
        let room = Rect::from_min_max(at(area.x, area.y), at(area.x + area.width, area.y + area.height));
        let [r, g, b, a] = area.color.to_be_bytes();
        let color = Color32::from_rgba_unmultiplied(r, g, b, a);
        match &self.lines {
            Lines::Flat(galley) => {
                // Lines are centered on where they are put.
                let x = if area.centered { room.center().x } else { room.left() + galley.size().x / 2.0 };
                painter.galley(pos2(x, room.center().y - galley.size().y / 2.0), galley.clone(), color);
            }
            Lines::Turned(galley) => {
                let corner: Pos2 = pos2(room.center().x + galley.size().y / 2.0, room.top());
                painter.add(egui::epaint::TextShape::new(corner, galley.clone(), color).with_angle(std::f32::consts::FRAC_PI_2));
            }
            Lines::Stacked(letters) => {
                let corner = pos2(room.center().x - self.size.x / 2.0, room.top());
                for (middle, g) in letters {
                    painter.galley(corner + *middle - g.size() / 2.0, g.clone(), color);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{self, Appearance, Desktop};

    #[test]
    fn secure_covers_cannot_fall_back_to_a_cached_or_requested_page() {
        let ctx = egui::Context::default();
        let mut covers = Covers::default();
        let (jobs, requests) = std::sync::mpsc::channel();
        let mut entry = crate::dialogs::sample("Study");
        entry.vault = Some("vault".into());
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let rect = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 100.0 * TALL));
            for locked in [false, true] {
                entry.locked = locked;
                for design in ["", cover::PHOTO, "future"] {
                    entry.info.cover.design = design.into();
                    covers.show(ui.painter(), rect, &entry, "Study", &jobs, &BTreeSet::new());
                }
            }
        });
        output.textures_delta.clear();
        assert!(requests.try_recv().is_err());
        assert!(covers.items.is_empty());
    }

    #[test]
    fn only_automatic_covers_change_with_the_theme() {
        let ctx = egui::Context::default();
        let before = theme::now();
        let mut entry = crate::dialogs::sample("Study");
        entry.info.cover = Cover { design: "waves".into(), automatic: true, color: "#283f65".into(), ..Default::default() };
        let original = entry.info.cover.clone();
        let switch = |appearance| theme::wear(&ctx, Desktop::default().palette(appearance));
        switch(Appearance::Light);
        let ordinary = key(&entry, "Study", 240);
        switch(Appearance::Leonardo);
        assert!(has_winch(&entry.info.cover));
        assert_ne!(key(&entry, "Study", 240), ordinary);
        switch(Appearance::Dark);
        assert_eq!(key(&entry, "Study", 240), ordinary);
        assert_eq!(entry.info.cover, original);
        entry.info.cover.automatic = false;
        switch(Appearance::Leonardo);
        assert_eq!(key(&entry, "Study", 240), ordinary);
        theme::wear(&ctx, before);
    }
}
