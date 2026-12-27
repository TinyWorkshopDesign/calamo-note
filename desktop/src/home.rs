//! The way into the notebooks: the page to go on writing on, the search of all of them,
//! and the name of the app over the places.

use crate::app::App;
use crate::covers::TALL;
use crate::desk::focus_ring;
use crate::icons::{self, Icon};
use crate::lang::{tr, tr_args, tr_count};
use crate::library::Entry;
use crate::library_search::Match;
use crate::theme::{self, CORNER, accent, on_accent};
use crate::ui::{icon_button, line, title};
use egui::{Align, Color32, FontId, Layout, Margin, Rect, RichText, Sense, Ui, Vec2, pos2, vec2};

/// The search opens notebooks at a page, and shows what was searched there.
const MARK: Color32 = Color32::from_rgb(0xFF, 0xE5, 0xA0);
const ON_MARK: Color32 = Color32::from_rgb(0x38, 0x26, 0x05);

/// The icon and the name of the app.
pub fn brand(app: &mut App, ui: &mut Ui) {
    const SIDE: usize = 128;
    let texture = app.brand.get_or_insert_with(|| {
        let pixels = crate::app_icon::picture(Default::default(), SIDE, &theme::now()).unwrap_or_else(|| vec![0; SIDE * SIDE * 4]);
        ui.ctx().load_texture("brand", egui::ColorImage::from_rgba_unmultiplied([SIDE, SIDE], &pixels), egui::TextureOptions::LINEAR)
    });
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::hover());
    let icon = Rect::from_center_size(rect.left_center() + vec2(22.0, 0.0), Vec2::splat(36.0));
    ui.painter().image(texture.id(), icon, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    line(ui, pos2(icon.right() + 10.0, rect.center().y - 10.0), rect.right() - icon.right() - 10.0, "Calamo Note", FontId::new(16.0, crate::fonts::title()), ui.visuals().text_color());
}

/// The page of a notebook, or its cover with a padlock when it is secure: nothing that is
/// written in those is shown outside them.
fn picture(app: &mut App, ui: &Ui, rect: Rect, e: &Entry, page: usize) {
    let jobs = app.jobs.clone();
    if app.covers.show_page(ui.painter(), rect, e, page, &jobs, &app.fonts.on_pages) {
        return;
    }
    ui.painter().rect_filled(rect, CORNER, theme::now().card);
    let tall = rect.height() - 20.0;
    let cover = Rect::from_center_size(rect.center(), vec2(tall / TALL, tall));
    app.covers.show(ui.painter(), cover, e, &title(e), &jobs, &app.fonts.on_pages);
    if e.vault.is_some() {
        padlock(ui, cover, e.locked);
    }
}

/// On the cover of a secure notebook.
pub fn padlock(ui: &Ui, cover: Rect, locked: bool) {
    let lock = Rect::from_center_size(cover.left_bottom() + vec2(20.0, -20.0), Vec2::splat(18.0));
    ui.painter().circle_filled(lock.center(), 15.0, Color32::from_black_alpha(140));
    icons::draw(ui.painter(), lock, if locked { Icon::Lock } else { Icon::LockOpen }, Color32::WHITE);
}

/// The notebook last used, at the page it was left at.
pub fn resume(app: &mut App, ui: &mut Ui) {
    let Some((e, page, when)) = app.to_resume() else { return };
    let narrow = ui.available_width() < 560.0;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), if narrow { 150.0 } else { 220.0 }), Sense::click());
    let name = title(&e);
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, CORNER, if response.hovered() { theme::now().hover } else { theme::now().sidebar });
        let part = Rect::from_min_size(rect.min, vec2(rect.width() * if narrow { 0.42 } else { 0.54 }, rect.height()));
        picture(app, ui, part, &e, page);
        focus_ring(ui, rect, &response);
        let left = part.right() + if narrow { 14.0 } else { 36.0 };
        let (width, middle) = (rect.right() - left - 12.0, rect.center().y);
        let (text, weak) = (ui.visuals().text_color(), theme::now().weak);
        line(ui, pos2(left, middle - 62.0), width, &tr("Continue Writing"), FontId::new(12.5, crate::fonts::bold()), weak);
        line(ui, pos2(left, middle - 36.0), width, &name, FontId::new(if narrow { 18.0 } else { 24.0 }, crate::fonts::title()), text);
        let place = if e.vault.is_some() { tr("Secure Notebook") } else { tr_args("Page %lld", &[&(page + 1).to_string()]) };
        line(ui, pos2(left, middle + 2.0), width, &format!("{place} · {}", App::ago(when)), FontId::proportional(12.5), weak);
        let go = ui.painter().layout_no_wrap(tr("Resume"), FontId::new(14.0, crate::fonts::bold()), accent());
        let at = pos2(left, middle + 36.0);
        let after = at + vec2(go.size().x + 16.0, go.size().y / 2.0);
        ui.painter().galley(at, go, accent());
        icons::draw(ui.painter(), Rect::from_center_size(after, Vec2::splat(16.0)), Icon::Chevron, accent());
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}: {name}", tr("Continue Writing"))));
    if response.clicked() {
        app.open_at(&e.dir, page);
    }
    ui.add_space(18.0);
}

/// A button for what is done most, filled with the accent.
pub fn primary(ui: &mut Ui, icon: Icon, name: &str) -> bool {
    pill(ui, icon, name, true)
}

/// A button with a drawing and its name.
pub fn pill(ui: &mut Ui, icon: Icon, name: &str, filled: bool) -> bool {
    let font = FontId::new(14.0, if filled { crate::fonts::bold() } else { egui::FontFamily::Proportional });
    let color = if filled { on_accent() } else { ui.visuals().text_color() };
    let text = ui.painter().layout_no_wrap(name.to_owned(), font, color);
    let (rect, response) = ui.allocate_exact_size(vec2(text.size().x + 48.0, 38.0), Sense::click());
    let fill = match (filled, response.hovered()) {
        (true, false) => accent(),
        (true, true) => theme::mix(accent(), theme::now().text, 0.15),
        (false, false) => theme::now().button,
        (false, true) => theme::now().hover,
    };
    ui.painter().rect_filled(rect, CORNER, fill);
    if response.has_focus() {
        ui.painter().rect_stroke(rect, CORNER, (2.0, theme::now().text), egui::StrokeKind::Outside);
    }
    icons::draw(ui.painter(), Rect::from_center_size(rect.left_center() + vec2(21.0, 0.0), Vec2::splat(18.0)), icon, color);
    ui.painter().galley(pos2(rect.left() + 36.0, rect.center().y - text.size().y / 2.0), text, color);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    response.clicked()
}

// MARK: - Search

/// What is shown of a page that has what is searched, or of a notebook with it in its title.
struct Row<'a> {
    found: &'a crate::library_search::Found,
    /// The first there, and how many.
    first: Option<(&'a Match, usize)>,
}

/// One for each page, in the order they were found.
fn rows(found: &[crate::library_search::Found]) -> Vec<Row<'_>> {
    let mut out = Vec::new();
    for n in found {
        if n.matches.is_empty() {
            out.push(Row { found: n, first: None });
        }
        for on_page in n.matches.chunk_by(|a, b| a.page == b.page) {
            out.push(Row { found: n, first: Some((&on_page[0], on_page.len())) });
        }
    }
    out
}

/// The search of all notebooks, in the place of the list.
pub fn search(app: &mut App, ui: &mut Ui) {
    let Some(mut f) = app.finding.take() else { return };
    let mut close = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Search")).heading().family(crate::fonts::title()));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| close = icon_button(ui, Icon::Close, &tr("Close"), true, false).clicked());
    });
    ui.add_space(8.0);
    let mut enter = false;
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(24.0, 40.0), Sense::hover());
        icons::draw(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(20.0)), Icon::Search, theme::now().weak);
        let id = egui::Id::unique("library search");
        let field = egui::TextEdit::singleline(&mut f.query).id(id).hint_text(tr("Titles and contents")).desired_width((ui.available_width() - 50.0).max(60.0)).margin(Margin::symmetric(12, 10));
        let response = ui.add(field);
        if response.lost_focus() {
            let (escape, enters) = ui.input(|i| (i.key_pressed(egui::Key::Escape), i.key_pressed(egui::Key::Enter)));
            (close, enter) = (close || escape, enters);
        }
        if icon_button(ui, Icon::Close, &tr("Clear"), !f.query.is_empty(), false).clicked() {
            f.query.clear();
            ui.ctx().memory_mut(|m| m.request_focus(id));
        }
    });
    ui.add_space(14.0);
    let rows = rows(&f.found);
    let mut open: Option<(std::path::PathBuf, Option<usize>)> = None;
    if !f.query.trim().is_empty() {
        let count = f.found.iter().map(|n| n.matches.len().max(1)).sum::<usize>();
        ui.horizontal(|ui| {
            if f.progress.is_some() {
                ui.spinner();
            }
            let text = match (count, f.progress) {
                (0, Some(_)) => tr("Searching notebooks…"),
                (0, None) => tr_args("No Results for \"%@\"", &[f.query.trim()]),
                (1, _) => tr("1 result"),
                (n, _) => tr_count("%lld results", n),
            };
            ui.label(RichText::new(text).size(17.0).family(crate::fonts::title()));
            if ui.available_width() > 170.0 {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(tr("All Notebooks")).small().weak()));
            }
        });
        ui.add_space(6.0);
        if enter {
            open = rows.first().map(|r| (r.found.dir.clone(), r.first.map(|m| m.0.page)));
        }
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for r in &rows {
                if row(app, ui, r) {
                    open = Some((r.found.dir.clone(), r.first.map(|m| m.0.page)));
                }
            }
        });
    }
    // Taken again: what is opened asks it for the words.
    app.finding = if close { None } else { Some(f) };
    if let Some((dir, page)) = open {
        app.open_found(&dir, page);
    }
}

fn row(app: &mut App, ui: &mut Ui, r: &Row) -> bool {
    let narrow = ui.available_width() < 560.0;
    let tall = if narrow { 92.0 } else { 134.0 };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), tall + 24.0), Sense::click());
    let name = if r.found.title.is_empty() { tr("Untitled") } else { r.found.title.clone() };
    if ui.is_rect_visible(rect) {
        if response.hovered() {
            ui.painter().rect_filled(rect, CORNER, theme::now().sidebar);
        }
        ui.painter().hline(rect.x_range(), rect.bottom(), (1.0, theme::now().border));
        focus_ring(ui, rect, &response);
        let art = Rect::from_min_size(rect.min + vec2(0.0, 12.0), vec2((rect.width() * 0.27).clamp(96.0, 270.0), tall));
        let entry = app.library.listed().find(|e| e.dir == r.found.dir).cloned();
        if let Some(e) = &entry {
            picture(app, ui, art, e, r.first.map_or(0, |m| m.0.page));
        }
        let (text, weak) = (ui.visuals().text_color(), theme::now().weak);
        let left = art.right() + if narrow { 12.0 } else { 24.0 };
        let width = rect.right() - left - 34.0;
        let middle = rect.center().y;
        line(ui, pos2(left, middle - 42.0), width, &name, FontId::new(16.0, crate::fonts::title()), text);
        if let Some((m, _)) = r.first {
            let font = FontId::proportional(14.5);
            let mut job = egui::text::LayoutJob::default();
            job.append(&m.before, 0.0, egui::TextFormat::simple(font.clone(), text));
            job.append(&m.found, 0.0, egui::TextFormat { background: MARK, ..egui::TextFormat::simple(font.clone(), ON_MARK) });
            job.append(&m.after, 0.0, egui::TextFormat::simple(font, text));
            job.wrap = egui::text::TextWrapping::truncate_at_width(width);
            let galley = ui.painter().layout_job(job);
            ui.painter().galley(pos2(left, middle - 12.0), galley, text);
        }
        let mut parts: Vec<String> = entry.iter().map(|e| crate::folders::name(&e.info.folder).to_owned()).filter(|f| !f.is_empty()).collect();
        if let Some((m, count)) = r.first {
            parts.push(tr_args("Page %lld", &[&(m.page + 1).to_string()]));
            if count > 1 {
                parts.push(tr_count("%lld results", count));
            }
        } else if entry.is_some_and(|e| e.vault.is_some()) {
            parts.push(tr("Secure Notebook"));
        }
        line(ui, pos2(left, middle + 18.0), width, &parts.join(" · "), FontId::proportional(12.5), weak);
        icons::draw(ui.painter(), Rect::from_center_size(rect.right_center() - vec2(14.0, 0.0), Vec2::splat(18.0)), Icon::Chevron, text);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    response.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library_search::Found;

    #[test]
    fn results_are_gathered_by_page() {
        let on = |page| Match { page, before: String::new(), found: "x".into(), after: String::new() };
        let found = [
            Found { dir: "a".into(), title: "A".into(), matches: vec![on(0), on(0), on(3)] },
            Found { dir: "b".into(), title: "X".into(), matches: Vec::new() },
        ];
        let shown: Vec<_> = rows(&found).iter().map(|r| (r.found.title.clone(), r.first.map(|f| (f.0.page, f.1)))).collect();
        assert_eq!(shown, [("A".into(), Some((0, 2))), ("A".into(), Some((3, 1))), ("X".into(), None)]);
    }
}
