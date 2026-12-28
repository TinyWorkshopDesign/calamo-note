//! The search bar of a notebook, and its results marked on the pages.

use crate::app::App;
use crate::icons::Icon;
use crate::lang::{tr, tr_args, tr_count};
use crate::search::{LIMIT, Place, Search};
use crate::texts;
use crate::ui::icon_button;
use egui::{Color32, Rect, RichText, Ui, pos2, vec2};
use notation_core::TextAlign;

/// Opens the search bar, or goes to its field.
pub fn open(app: &mut App) {
    let Some(c) = &mut app.canvas else { return };
    if !c.has_text() {
        return;
    }
    c.finish_text(app.time);
    c.clear_selection();
    c.search.get_or_insert_with(Search::new).focus_query = true;
}

pub fn close(app: &mut App) {
    if let Some(c) = &mut app.canvas {
        c.search = None;
    }
}

fn field() -> egui::Id {
    egui::Id::unique("search field")
}

/// Search commands still belong to the notebook while its query has focus.
/// In particular, leave word selection and ordinary typing to the text field.
pub fn shortcut(ctx: &egui::Context, modifiers: egui::Modifiers, key: egui::Key) -> bool {
    modifiers.ctrl && !modifiers.alt && (key == egui::Key::G || modifiers.shift && key == egui::Key::F)
        && ctx.memory(|m| m.has_focus(field()))
}

/// The line of the search under the bar.
pub fn bar(app: &mut App, ui: &mut Ui) {
    let Some(c) = &mut app.canvas else { return };
    let pages: Vec<String> = c.pages.iter().map(|p| p.id.clone()).collect();
    let Some(s) = &mut c.search else { return };
    let mut closes = false;
    ui.add_space(6.0);
    crate::icons::draw(ui.painter(), Rect::from_center_size(ui.cursor().min + vec2(10.0, 19.0), vec2(20.0, 20.0)), Icon::Search, ui.visuals().weak_text_color());
    ui.add_space(24.0);
    let before = s.query.clone();
    // In a narrow window the field is shorter.
    let window = ui.ctx().content_rect().width();
    let response = ui.add(egui::TextEdit::singleline(&mut s.query).id(field()).hint_text(tr("Search")).desired_width((window - 330.0).clamp(80.0, 200.0)).margin(egui::Margin::symmetric(4, 8)));
    // The first pass of a newly opened area only measures it and discards focus.
    if ui.is_visible() && std::mem::take(&mut s.focus_query) {
        response.request_focus();
    }
    if s.query != before {
        // Typing again starts from the first result.
        (s.dirty, s.current, s.chosen) = (true, None, false);
    }
    if response.lost_focus() {
        let (enter, shift, escape) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.modifiers.shift, i.key_pressed(egui::Key::Escape)));
        if escape {
            closes = true;
        } else if enter {
            s.step(!shift);
            response.request_focus();
        }
    }
    let status = if s.hits.is_empty() {
        if s.query.trim().is_empty() || s.dirty || s.reading() > 0 { String::new() } else { tr("Not found") }
    } else {
        let count = if s.hits.len() >= LIMIT { format!("{LIMIT}+") } else { s.hits.len().to_string() };
        match s.current {
            Some(i) => tr_args("%lld of %@", &[&(i + 1).to_string(), &count]),
            None => count,
        }
    };
    if s.reading() > 0 {
        ui.spinner();
    }
    ui.label(RichText::new(status).weak());
    if s.unread > 0 && s.reading() == 0 && !s.dirty {
        let count = if s.unread == 1 { tr("1 page not read yet") } else { tr_count("%lld pages not read yet", s.unread) };
        ui.label(RichText::new(count).weak().small()).on_hover_text(tr("Handwriting and scans are read by a Mac with Always Ready on, which shares their text through the folder of the notebooks."));
    }
    let some = !s.hits.is_empty();
    if icon_button(ui, Icon::Up, &tr("Previous Result"), some, false).clicked() {
        s.step(false);
    }
    if icon_button(ui, Icon::Down, &tr("Next Result"), some, false).clicked() {
        s.step(true);
    }
    let list = icon_button(ui, Icon::Pages, &tr("All Results"), some, false);
    egui::Popup::menu(&list).gap(12.0).show(|ui| {
        let width = 380.0_f32.min(window - 30.0);
        ui.set_width(width);
        egui::ScrollArea::vertical().max_height(420.0_f32.min(ui.ctx().content_rect().height() * 0.6)).show(ui, |ui| {
            for (i, hit) in s.hits.iter().enumerate() {
                let mut job = egui::text::LayoutJob::default();
                let weak = ui.visuals().weak_text_color();
                let strong = ui.visuals().strong_text_color();
                let font = egui::TextStyle::Body.resolve(ui.style());
                job.append(&hit.before, 0.0, egui::TextFormat::simple(font.clone(), weak));
                job.append(&hit.found, 0.0, egui::TextFormat::simple(egui::FontId::new(font.size, crate::fonts::bold()), strong));
                job.append(&hit.after, 0.0, egui::TextFormat::simple(font, weak));
                job.wrap.max_rows = 2;
                job.wrap.max_width = width - 20.0;
                let page = pages.iter().position(|p| *p == hit.page).map(|n| tr_args("Page %lld", &[&(n + 1).to_string()]));
                let chosen = s.current == Some(i);
                let r = ui
                    .scope(|ui| {
                        let r = ui.add(egui::Button::new(job).frame_when_inactive(chosen).selected(chosen).min_size(vec2(width - 20.0, 0.0)));
                        if let Some(page) = page {
                            ui.label(RichText::new(page).small().weak());
                        }
                        r
                    })
                    .inner;
                if r.clicked() {
                    s.current = Some(i);
                    (s.moved, s.chosen) = (true, true);
                    ui.close();
                }
            }
        });
    });
    let everywhere = icon_button(ui, Icon::Books, &tr("Search All Notebooks"), true, false).clicked();
    if ui.button(tr("Done")).clicked() {
        closes = true;
    }
    if everywhere {
        return app.search_everywhere();
    }
    if closes {
        close(app);
    }
}

/// The results on the pages in sight, the current one stronger.
pub fn marks(app: &App, ui: &Ui) {
    let Some(c) = &app.canvas else { return };
    let Some(s) = &c.search else { return };
    if s.hits.is_empty() {
        return;
    }
    let painter = ui.ctx().layer_painter(egui::LayerId::background());
    let ppp = ui.ctx().pixels_per_point();
    let k = c.view.scale / ppp;
    let origin = vec2(c.view.x, c.view.y) / ppp;
    let window = ui.ctx().content_rect();
    for (i, hit) in s.hits.iter().enumerate() {
        let Some(n) = c.pages.iter().position(|p| p.id == hit.page) else { continue };
        let f = c.frames[n];
        let page = (vec2(f.x, f.y) * k + origin).to_pos2();
        let rects: Vec<Rect> = match &hit.place {
            Place::Page { rects } => rects.iter().map(|r| Rect::from_min_size(page + vec2(r[0], r[1]) * k, vec2(r[2], r[3]) * k)).collect(),
            Place::Cell { table, row, column } => {
                let Some(t) = c.table(table) else { continue };
                vec![c.table_view(n).rect(t, t.cell_rect(crate::tables::At { row: *row, column: *column })).shrink(2.0)]
            }
            Place::Text { id, range } => {
                let Some(t) = c.pages[n].texts.iter().find(|t| &t.id == id) else { continue };
                if c.editing.as_ref().is_some_and(|e| e.text.id == t.id) {
                    continue;
                }
                let width = t.frame.width as f32 / 100.0;
                let galley = painter.layout_job(texts::job(&t.content, width, k, &app.fonts.on_pages));
                let shift = match t.content.align {
                    TextAlign::Left => 0.0,
                    TextAlign::Center => 0.5,
                    TextAlign::Right => 1.0,
                };
                let at = page + vec2(t.frame.x as f32 / 100.0 + width * shift, t.frame.y as f32 / 100.0) * k;
                letters(&galley, *range).into_iter().map(|r| r.translate(at.to_vec2())).collect()
            }
        };
        let current = s.current == Some(i);
        let fill = if current { Color32::from_rgba_unmultiplied(255, 149, 0, 110) } else { Color32::from_rgba_unmultiplied(255, 214, 10, 80) };
        for r in rects.into_iter().filter(|r| r.intersects(window)) {
            painter.rect_filled(r.expand(1.0), 2.0, fill);
        }
    }
}

/// Rectangles covering letters `range` of a text laid out, one per line.
pub(crate) fn letters(galley: &egui::Galley, range: (usize, usize)) -> Vec<Rect> {
    let mut out: Vec<Rect> = Vec::new();
    for i in range.0..range.1 {
        let a = galley.pos_from_cursor(egui::text::CCursor::new(i));
        let b = galley.pos_from_cursor(egui::text::CCursor::new(i + 1));
        if (a.min.y - b.min.y).abs() > 0.5 {
            continue;
        }
        let r = Rect::from_min_max(pos2(a.min.x, a.min.y), pos2(b.min.x, a.max.y));
        match out.last_mut() {
            Some(last) if (last.min.y - r.min.y).abs() < 0.5 => *last = last.union(r),
            _ => out.push(r),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Key, Modifiers};

    #[test]
    fn notebook_search_keeps_its_shortcuts_while_typing() {
        let ctx = egui::Context::default();
        let ctrl = Modifiers::CTRL;
        let both = ctrl | Modifiers::SHIFT;
        ctx.memory_mut(|m| m.request_focus(field()));
        assert!(ctx.egui_wants_keyboard_input());
        assert!(shortcut(&ctx, both, Key::F));
        assert!(shortcut(&ctx, ctrl, Key::G));
        assert!(shortcut(&ctx, both, Key::G));
        assert!(!shortcut(&ctx, Modifiers::NONE, Key::P));
        assert!(!shortcut(&ctx, both, Key::ArrowLeft));
        ctx.memory_mut(|m| m.request_focus(egui::Id::unique("library search")));
        assert!(!shortcut(&ctx, both, Key::F));
        assert!(!shortcut(&ctx, ctrl, Key::G));
    }
}
