//! The pages of the open notebook, small: drawn once, and again when they change.

use crate::canvas::Canvas;
use crate::gfx::Gfx;
use egui::{Color32, Painter, Rect, TextureId, pos2};
use std::collections::{BTreeSet, HashMap};

struct Small {
    /// What it was drawn from.
    state: String,
    texture: TextureId,
    /// With tables, what is over them.
    ink: Option<TextureId>,
    /// The picture of its document was there.
    is_complete: bool,
}

impl Small {
    fn free(&self, renderer: &mut egui_wgpu::Renderer) {
        renderer.free_texture(&self.texture);
        self.ink.iter().for_each(|ink| renderer.free_texture(ink));
    }
}

#[derive(Default)]
pub struct Thumbs {
    pages: HashMap<String, Small>,
    /// Drawn in this frame: a few at a time, for the others not to wait.
    drawn: usize,
}

const EACH_FRAME: usize = 2;

pub fn rail_size(page: &notation_core::notebook::PageInfo) -> egui::Vec2 {
    let shape = egui::vec2(page.paper.width, page.paper.height);
    shape * (egui::vec2(108.0, 150.0) / shape).min_elem()
}

impl Thumbs {
    /// Before those of a frame. Forgets the pages that are no longer there.
    pub fn begin(&mut self, c: &Canvas, renderer: &mut egui_wgpu::Renderer) {
        self.drawn = 0;
        self.pages.retain(|id, small| {
            let stays = c.pages.iter().any(|p| &p.id == id);
            if !stays {
                small.free(renderer);
            }
            stays
        });
    }

    /// When the notebook is closed, for nothing of it to be left.
    pub fn clear(&mut self, renderer: &mut egui_wgpu::Renderer) {
        self.pages.drain().for_each(|(_, small)| small.free(renderer));
    }

    /// Page `i` in `rect`, which has its shape.
    #[allow(clippy::too_many_arguments)]
    pub fn show(&mut self, painter: &Painter, rect: Rect, c: &mut Canvas, i: usize, gfx: &mut Gfx, renderer: &mut egui_wgpu::Renderer, on_pages: &BTreeSet<String>) {
        let page = c.pages[i].clone();
        // The cover and first page can be shown in the same frame. Share the
        // larger texture so the second row never frees the first row's texture.
        let width = (rail_size(&page).x * painter.pixels_per_point()).round().max(1.0);
        let state = format!("{} {width}", crate::covers::state(&page));
        let before = self.pages.get(&page.id).map(|s| (s.state == state, s.is_complete));
        if before != Some((true, true)) {
            if self.drawn < EACH_FRAME {
                let scale = width / page.paper.width;
                let (draws, is_complete) = c.small(i, gfx, scale);
                // One that waits for its document is not drawn again just the same.
                if is_complete || before.is_none_or(|b| !b.0) {
                    self.drawn += 1;
                    let size = (width as u32, (page.paper.height * scale).round().clamp(1.0, 4096.0) as u32);
                    if let [Some(texture), ink] = crate::covers::page_pictures(gfx, renderer, size, draws, !page.tables.is_empty()) {
                        if let Some(old) = self.pages.insert(page.id.clone(), Small { state, texture, ink, is_complete }) {
                            old.free(renderer);
                        }
                    }
                }
            } else {
                painter.ctx().request_repaint();
            }
        }
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let color = crate::page_ui::screen_paper(&page, crate::theme::now().sepia).color;
        match self.pages.get(&page.id) {
            Some(small) => painter.image(small.texture, rect, whole, Color32::WHITE),
            None => painter.rect_filled(rect, 2.0, Color32::from_rgb((color.0 >> 24) as u8, (color.0 >> 16) as u8, (color.0 >> 8) as u8)),
        };
        if !page.tables.is_empty() {
            let tables = c.sheet.all.iter().filter(|t| t.page == page.id).map(|t| &**t);
            crate::covers::small_tables(painter, tables, &page, rect.min, rect.width() / page.paper.width, rect);
            if let Some(ink) = self.pages.get(&page.id).and_then(|s| s.ink) {
                painter.image(ink, rect, whole, Color32::WHITE);
            }
        }
        let inside = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
        for t in &page.texts {
            crate::page_ui::draw_text(&inside, t, rect.min, rect.width() / page.paper.width, on_pages);
        }
        painter.rect_stroke(rect, 2.0, (1.0, Color32::from_black_alpha(40)), egui::StrokeKind::Outside);
    }
}
