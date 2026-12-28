//! What is around the pages of an open notebook: the header, the cover and the pages at
//! the side, the tools on one of the four edges, and the keys at the bottom.

use crate::app::App;
use crate::config::{Desk, EDGES, Edge};
use crate::covers::TALL;
use crate::dialogs::Dialog;
use crate::icons::{self, Icon};
use crate::lang::{tr, tr_args};
use crate::library::Entry;
use crate::page_ui;
use crate::theme::{self, BIG_CORNER, CORNER, accent};
use crate::tools::{KINDS, Kind, PENS, Tools};
use crate::ui::{bubble, fitting, icon_button, line, more, name};
use egui::{Align, Align2, Color32, FontId, Frame, Layout, Margin, Pos2, Rect, Response, RichText, Sense, Ui, Vec2, pos2, vec2};

const HEADER: f32 = 54.0;
const RAIL: f32 = 166.0;
pub const FOOTER: f32 = 32.0;
/// The tools, across, and between them and the edge.
const DOCK: f32 = 52.0;
const GAP: f32 = 8.0;
/// What the options of tables add to them.
const OPTIONS: f32 = 47.0;

/// Where everything is in a window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Places {
    pub header: Rect,
    /// Beside the pages, or over them in a narrow window.
    pub rail: Option<Rect>,
    pub footer: Option<Rect>,
    /// Between all of them: the tools are on its edges.
    pub inside: Rect,
}

/// `over`: the pages at the side are open in a window too narrow to keep them there.
pub fn places(window: Rect, desk: &Desk, over: bool) -> Places {
    let footer = has_footer(window).then(|| Rect::from_min_max(pos2(window.left(), window.bottom() - FOOTER), window.max));
    let header = Rect::from_min_size(window.min, vec2(window.width(), HEADER));
    let bottom = footer.map_or(window.bottom(), |f| f.top());
    let side = Rect::from_min_max(pos2(window.left(), header.bottom()), pos2(window.left() + RAIL, bottom));
    let beside = desk.pages && !is_narrow(window);
    let left = if beside { side.right() } else { window.left() };
    Places { header, rail: (beside || over && is_narrow(window)).then_some(side), footer, inside: Rect::from_min_max(pos2(left, header.bottom()), pos2(window.right(), bottom)) }
}

/// Windows beside others are often half the screen: the pages go over what is written.
fn is_narrow(window: Rect) -> bool {
    window.width() < 720.0
}

/// The keys are for windows with room to spare.
pub fn has_footer(window: Rect) -> bool {
    window.width() >= 620.0 && window.height() >= 480.0
}

/// Taken from the pages on each side: left, top, right, bottom.
pub fn around(window: Rect, desk: &Desk) -> [f32; 4] {
    let inside = places(window, desk, false).inside;
    let mut sides = [inside.left() - window.left(), inside.top() - window.top(), window.right() - inside.right(), window.bottom() - inside.bottom()];
    let side = match desk.tools {
        Edge::Left => 0,
        Edge::Top => 1,
        Edge::Right => 2,
        Edge::Bottom => 3,
    };
    sides[side] += DOCK + 2.0 * GAP;
    sides
}

/// The edge the tools go to when they are let go at `at`.
pub fn nearest(at: Pos2, inside: Rect) -> Edge {
    let ways = [(Edge::Left, at.x - inside.left()), (Edge::Right, inside.right() - at.x), (Edge::Top, at.y - inside.top()), (Edge::Bottom, inside.bottom() - at.y)];
    ways.into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).map_or(Edge::Bottom, |w| w.0)
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let window = ui.ctx().content_rect();
    let p = places(window, &app.config.settings.desk, app.rail_over);
    let on_cover = matches!(app.dialog, Some(Dialog::Cover { .. }));
    let leaves = header(app, ui, p.header, on_cover);
    under_header(app, ui, p, on_cover);
    if let Some(at) = p.footer {
        footer(app, ui, at, on_cover);
    }
    if !on_cover {
        dock(app, ui, p.inside);
    }
    if let Some(at) = p.rail {
        rail(app, ui, at, on_cover);
    }
    if leaves {
        if on_cover { app.dialog = None } else { app.close(); }
    }
}

/// Shows or hides the pages at the side, or over the others in a narrow window.
pub fn toggle_rail(app: &mut App) {
    if is_narrow(app.ctx.content_rect()) {
        app.rail_over = !app.rail_over;
    } else {
        app.config.settings.desk.pages = !app.config.settings.desk.pages;
    }
}

/// The cover of the open notebook, to be changed.
pub fn open_cover(app: &mut App) {
    let time = app.time;
    let Some(c) = &mut app.canvas else { return };
    c.finish_text(time);
    c.clear_selection();
    let mut entry = entry_of(c);
    entry.info.pages = c.pages.clone();
    app.menu = None;
    app.dialog = Some(Dialog::cover(entry));
}

/// The open notebook as the list has it, with only what its cover is made of.
fn entry_of(c: &crate::canvas::Canvas) -> Entry {
    let mut entry = crate::dialogs::sample(&c.title);
    (entry.info.id, entry.info.cover, entry.dir) = (c.id.clone(), c.cover.clone(), c.notebook.dir().to_owned());
    entry
}

fn area(id: &str, at: Rect) -> egui::Area {
    egui::Area::new(egui::Id::unique(id)).fixed_pos(at.min).constrain(false).order(egui::Order::Middle)
}

/// Fills its place, and keeps what is under it from being written on.
fn fill(ui: &mut Ui, at: Rect, color: Color32) {
    ui.set_min_size(at.size());
    ui.set_max_size(at.size());
    ui.painter().rect_filled(at, 0.0, color);
}

// MARK: - Header

fn header(app: &mut App, ui: &mut Ui, at: Rect, on_cover: bool) -> bool {
    let mut leaves = false;
    area("header", at).show(ui.ctx(), |ui| {
        fill(ui, at, theme::now().panel);
        ui.painter().hline(at.x_range(), at.bottom() - 0.5, (1.0, theme::now().border));
        let width = at.width();
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(at.shrink2(vec2(if width < 500.0 { 6.0 } else { 14.0 }, 0.0))).layout(Layout::left_to_right(Align::Center)));
        let ui = &mut inner;
        ui.spacing_mut().item_spacing.x = 3.0;
        leaves = icon_button(ui, Icon::Back, &tr(if on_cover { "Pages" } else { "Notebooks" }), true, false).clicked();
        let shown = places(ui.ctx().content_rect(), &app.config.settings.desk, app.rail_over).rail.is_some();
        if icon_button(ui, Icon::Sidebar, &tr(if shown { "Hide Pages" } else { "Show Pages" }), true, false).clicked() {
            toggle_rail(app);
        }
        ui.add_space(6.0);
        if on_cover {
            ui.label(RichText::new(tr("Cover")).family(crate::fonts::title()));
            return;
        }
        let Some(c) = &app.canvas else { return };
        let (undo, redo) = (c.notebook.can_undo(), c.notebook.can_redo());
        let page = if width < 500.0 { format!("{}/{}", c.shown_page() + 1, c.pages.len()) } else { format!("{} / {}", c.shown_page() + 1, c.pages.len()) };
        let zoom = format!("{:.0}%", c.zoom() * 100.0);
        let finds = c.has_text();
        let searching = c.search.is_some();
        let time = app.time;
        let roomy = width > 760.0;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            more(app, ui, !roomy);
            if (roomy || width > 500.0) && icon_button(ui, Icon::Search, &tr("Search"), finds, searching).clicked() {
                if searching { crate::search_ui::close(app) } else { crate::search_ui::open(app) }
            }
            if roomy {
                if icon_button(ui, Icon::Pages, &tr("All Pages"), true, false).clicked() {
                    crate::ui::show_pages(app);
                }
                if icon_button(ui, Icon::AddPage, &tr("Add Page After"), true, false).clicked() {
                    crate::ui::add_page(app);
                }
            }
            for (icon, text, enabled, back) in [(Icon::Redo, "Redo", redo, false), (Icon::Undo, "Undo", undo, true)] {
                if icon_button(ui, icon, &tr(text), enabled, false).clicked() {
                    app.canvas.as_mut().into_iter().for_each(|c| c.undo(back, time));
                }
            }
            if width > 620.0 && ui.add(egui::Button::new(RichText::new(zoom).small()).frame_when_inactive(false)).on_hover_text(tr("Fit Width")).clicked() {
                app.canvas.as_mut().into_iter().for_each(|c| c.show_whole_width());
            }
            ui.label(RichText::new(page).small().family(crate::fonts::bold()));
            ui.add_space(4.0);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| name(app, ui));
        });
    });
    leaves
}

/// The search and the options of text, over the pages, as long as they are in use.
fn under_header(app: &mut App, ui: &mut Ui, p: Places, on_cover: bool) {
    let searches = app.canvas.as_ref().is_some_and(|c| c.search.is_some());
    let writes = app.config.settings.tools.kind == Kind::Text;
    let top = app.config.settings.desk.tools == Edge::Top;
    let tables = app.config.settings.tools.kind == Kind::Table;
    let from = p.inside.top() + GAP + if top { DOCK + GAP + if tables { OPTIONS } else { 0.0 } } else { 0.0 };
    app.bar_height = if top { from - GAP } else { p.inside.top() };
    let ppp = ui.ctx().pixels_per_point();
    let opens = app.canvas.as_ref().is_some_and(|c| c.sheet.open.is_some());
    if let Some(c) = &mut app.canvas {
        c.sheet.covered_bottom = if tables && app.config.settings.desk.tools == Edge::Bottom { OPTIONS * ppp } else { 0.0 };
    }
    // Beside the pages there is no room for the options of tables.
    let beside = tables && app.config.settings.desk.tools.is_vertical();
    if on_cover || !searches && !writes && !beside && !(tables && opens) {
        return;
    }
    let bar = egui::Area::new(egui::Id::unique("bar")).fixed_pos(pos2(p.inside.center().x, from)).pivot(Align2::CENTER_TOP).order(egui::Order::Middle).show(ui.ctx(), |ui| {
        bubble(ui).show(ui, |ui| {
            let room = p.inside.width() - 2.0 * GAP - 22.0;
            if searches {
                fitting(ui, "search", room, |ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    crate::search_ui::bar(app, ui);
                });
            }
            if searches && writes {
                ui.separator();
            }
            if writes {
                fitting(ui, "text", room, |ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    page_ui::text_options(app, ui);
                });
            }
            if searches && (beside || tables && opens) {
                ui.separator();
            }
            if tables && opens {
                crate::table_ui::bar(app, ui, room);
            }
            if beside {
                if opens {
                    ui.separator();
                }
                fitting(ui, "table options", room, |ui| crate::table_ui::options(app, ui));
            }
        });
    });
    app.bar_height = bar.response.rect.bottom();
}

// MARK: - Cover and pages

fn rail(app: &mut App, ui: &mut Ui, at: Rect, on_cover: bool) {
    let time = app.time;
    let mut go = None;
    let (mut opens_cover, mut adds) = (false, false);
    let shown = area("rail", at).show(ui.ctx(), |ui| {
        fill(ui, at, theme::now().sidebar);
        ui.painter().vline(at.right() - 0.5, at.y_range(), (1.0, theme::now().border));
        let App { canvas, thumbs, covers, gfx, renderer, fonts, jobs, .. } = app;
        let Some(c) = canvas else { return };
        thumbs.begin(c, renderer);
        let top = Rect::from_min_size(at.min + vec2(14.0, 6.0), vec2(at.width() - 20.0, 38.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(top), |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(RichText::new(tr("Pages")).size(16.0).family(crate::fonts::title()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| adds = icon_button(ui, Icon::Plus, &tr("Add Page"), true, false).clicked());
            });
        });
        let list = Rect::from_min_max(pos2(at.left() + 8.0, top.bottom() + 4.0), at.max - vec2(2.0, 0.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.set_max_width(at.width() - 18.0);
                let entry = entry_of(c);
                let (rect, response) = rail_row(ui, 72.0 * TALL, &tr("Cover"), on_cover);
                if ui.is_rect_visible(rect) {
                    let art = Rect::from_min_size(pos2(rect.center().x - 36.0, rect.top() + 8.0), vec2(72.0, 72.0 * TALL));
                    if crate::covers::is_drawn(&entry.info.cover) {
                        covers.show(ui.painter(), art, &entry, &crate::ui::title(&entry), jobs, &fonts.on_pages);
                    } else if let Some(first) = c.pages.first() {
                        // As in the list: the first page.
                        let size = (art.size() / vec2(first.paper.width, first.paper.height)).min_elem() * vec2(first.paper.width, first.paper.height);
                        thumbs.show(ui.painter(), Rect::from_center_size(art.center(), size), c, 0, gfx, renderer, &fonts.on_pages);
                    }
                }
                opens_cover = response.clicked();
                let current = c.shown_page();
                let moved = egui::Id::unique("rail page");
                let follows = ui.ctx().data_mut(|d| d.get_temp::<usize>(moved)) != Some(current);
                ui.ctx().data_mut(|d| d.insert_temp(moved, current));
                let pages = c.pages.clone();
                for (i, page) in pages.iter().enumerate() {
                    let size = crate::thumbs::rail_size(page);
                    let (rect, response) = rail_row(ui, size.y, &tr_args("Page %lld", &[&(i + 1).to_string()]), i == current && !on_cover);
                    if follows && i == current {
                        response.scroll_to_me(None);
                    }
                    if ui.is_rect_visible(rect) {
                        let art = Rect::from_min_size(pos2(rect.center().x - size.x / 2.0, rect.top() + 8.0), size);
                        thumbs.show(ui.painter(), art, c, i, gfx, renderer, &fonts.on_pages);
                    }
                    if response.clicked() {
                        go = Some(i);
                    }
                    response.context_menu(|ui| page_ui::page_actions(ui, c, i, time));
                }
                ui.add_space(8.0);
            });
        });
    });
    // Over the pages, it goes once it was used.
    let over = is_narrow(ui.ctx().content_rect());
    let outside = ui.input(|i| i.pointer.any_pressed()) && !shown.response.contains_pointer() && !egui::Popup::is_any_open(ui.ctx());
    let on_button = ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| p.y < at.top());
    if over && (go.is_some() || opens_cover || outside && !on_button) {
        app.rail_over = false;
    }
    if adds {
        app.canvas.as_mut().into_iter().for_each(|c| page_ui::add_page(c, time));
    }
    if let Some(i) = go {
        app.dialog = None;
        app.canvas.as_mut().into_iter().for_each(|c| c.show_page(i));
    }
    if opens_cover && !on_cover {
        open_cover(app);
    }
}

fn rail_row(ui: &mut Ui, art: f32, name: &str, selected: bool) -> (Rect, Response) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), art + 36.0), Sense::click());
    if selected || response.hovered() || response.context_menu_opened() {
        ui.painter().rect_filled(rect, CORNER, if selected { theme::now().tint } else { theme::now().hover });
    }
    focus_ring(ui, rect, &response);
    let (family, color) = if selected { (crate::fonts::bold(), accent()) } else { (egui::FontFamily::Proportional, ui.visuals().text_color()) };
    ui.painter().text(pos2(rect.center().x, rect.bottom() - 14.0), Align2::CENTER_CENTER, name, FontId::new(13.0, family), color);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, name));
    (rect, response)
}

/// What the keyboard is on.
pub fn focus_ring(ui: &Ui, rect: Rect, response: &Response) {
    if response.has_focus() {
        ui.painter().rect_stroke(rect, CORNER, (2.0, accent()), egui::StrokeKind::Inside);
    }
}

// MARK: - Tools

/// Another edge, from the menu or with the keys.
pub fn move_tools(app: &mut App, edge: Edge) {
    app.config.settings.desk.tools = edge;
    app.dock_drag = None;
}

fn dock(app: &mut App, ui: &mut Ui, inside: Rect) {
    let edge = app.config.settings.desk.tools;
    let vertical = edge.is_vertical();
    let (at, pivot) = match edge {
        Edge::Left => (inside.left_center() + vec2(GAP, 0.0), Align2::LEFT_CENTER),
        Edge::Right => (inside.right_center() - vec2(GAP, 0.0), Align2::RIGHT_CENTER),
        Edge::Top => (inside.center_top() + vec2(0.0, GAP), Align2::CENTER_TOP),
        Edge::Bottom => (inside.center_bottom() - vec2(0.0, GAP), Align2::CENTER_BOTTOM),
    };
    let drag = app.dock_drag;
    let pointer = ui.input(|i| i.pointer.interact_pos());
    if let (Some(_), Some(p)) = (drag, pointer) {
        // Where they would go.
        let to = nearest(p, inside);
        let mut strip = inside;
        match to {
            Edge::Left => strip.set_width(5.0),
            Edge::Right => strip.min.x = strip.right() - 5.0,
            Edge::Top => strip.set_height(5.0),
            Edge::Bottom => strip.min.y = strip.bottom() - 5.0,
        }
        ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::unique("dock edge"))).rect_filled(strip, 0.0, accent());
    }
    // Edges have areas of their own, for the size of one not to place another.
    let area = egui::Area::new(egui::Id::unique(("tools", vertical))).fixed_pos(at + drag.unwrap_or_default()).pivot(pivot).constrain(drag.is_none()).order(egui::Order::Middle);
    let mut grip = None;
    area.show(ui.ctx(), |ui| {
        bubble(ui).corner_radius(BIG_CORNER).inner_margin(Margin::same(6)).show(ui, |ui| {
            let room = if vertical { inside.height() } else { inside.width() } - 2.0 * GAP - 14.0;
            // Colors and sizes are in the tool itself where they do not fit.
            let wide = room > 610.0;
            let layout = if vertical { Layout::top_down(Align::Center) } else { Layout::left_to_right(Align::Center) };
            let mut row = |app: &mut App, ui: &mut Ui| {
                if vertical {
                    ui.set_width(40.0);
                } else {
                    ui.set_height(40.0);
                }
                ui.with_layout(layout, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(2.0);
                    grip = Some(grip_button(app, ui, vertical));
                    let id = ui.scope_id().with("scroll");
                    let hidden = egui::scroll_area::ScrollBarVisibility::AlwaysHidden;
                    let most = room - 26.0;
                    let area = if vertical { egui::ScrollArea::vertical().max_height(most).min_scrolled_height(most) } else { egui::ScrollArea::horizontal().max_width(most).min_scrolled_width(most) };
                    area.id_salt(id).scroll_bar_visibility(hidden).show(ui, |ui| ui.with_layout(layout, |ui| tools(app, ui, edge, wide, !vertical && room > 740.0)));
                });
            };
            if vertical || app.config.settings.tools.kind != Kind::Table {
                return row(app, ui);
            }
            // The options of tables are towards the pages, over or under the tools.
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                let id = egui::Id::unique("table options width");
                let line = |ui: &mut Ui, width: f32| {
                    let (r, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
                    ui.painter().hline(r.x_range(), r.center().y, (1.0, theme::now().border));
                };
                // Each in the middle of the other, as wide as they were.
                let (first, second): (f32, f32) = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();
                let width = first.max(second);
                let mut now = (0.0, 0.0);
                let options = |app: &mut App, ui: &mut Ui| {
                    let r = ui.horizontal(|ui| {
                        ui.add_space((width - first) / 2.0);
                        ui.scope(|ui| fitting(ui, "table options", room, |ui| crate::table_ui::options(app, ui))).response.rect.width()
                    });
                    r.inner
                };
                let mut tools = |app: &mut App, ui: &mut Ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space((width - second) / 2.0);
                        ui.scope(|ui| row(app, ui)).response.rect.width()
                    }).inner
                };
                if edge == Edge::Bottom {
                    now.0 = options(app, ui);
                    line(ui, width);
                    now.1 = tools(app, ui);
                } else {
                    now.1 = tools(app, ui);
                    line(ui, width);
                    now.0 = options(app, ui);
                }
                if now != (first, second) {
                    ui.ctx().data_mut(|d| d.insert_temp(id, now));
                    ui.ctx().request_repaint();
                }
            });
        });
    });
    let Some(grip) = grip else { return };
    if grip.drag_started() {
        app.dock_drag = Some(Vec2::ZERO);
    }
    if let (true, Some(by)) = (grip.dragged(), &mut app.dock_drag) {
        *by += grip.drag_delta();
    }
    if grip.drag_stopped() {
        if let (Some(_), Some(p)) = (app.dock_drag.take(), pointer) {
            move_tools(app, nearest(p, inside));
        }
    }
    // Taken away by the system.
    if app.dock_drag.is_some() && !grip.dragged() && !grip.drag_started() {
        app.dock_drag = None;
    }
}

/// Six dots: dragged they take the tools along, clicked they ask for an edge.
fn grip_button(app: &mut App, ui: &mut Ui, vertical: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(if vertical { vec2(38.0, 24.0) } else { vec2(24.0, 38.0) }, Sense::click_and_drag());
    if response.hovered() || response.dragged() {
        ui.painter().rect_filled(rect, CORNER, theme::now().hover);
    }
    focus_ring(ui, rect, &response);
    icons::draw(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(20.0)), Icon::Grip, theme::now().weak);
    let label = tr("Move Tools");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    let by_key = response.clicked() && response.has_focus();
    egui::Popup::menu(&response).gap(12.0).show(|ui| {
        ui.set_min_width(150.0);
        ui.label(RichText::new(tr("Position")).small().weak());
        edges(app, ui, by_key);
    });
    let cursor = if response.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab };
    response.on_hover_cursor(cursor).on_hover_text(label)
}

/// The four edges to choose from.
pub fn edges(app: &mut App, ui: &mut Ui, focuses: bool) {
    let now = app.config.settings.desk.tools;
    for (edge, name) in EDGES {
        let choice = ui.selectable_label(now == edge, tr(name));
        if focuses && now == edge {
            choice.request_focus();
        }
        if choice.clicked() {
            move_tools(app, edge);
            ui.close();
        }
    }
}

fn separator(ui: &mut Ui, vertical: bool) {
    let (rect, _) = ui.allocate_exact_size(if vertical { vec2(38.0, 9.0) } else { vec2(9.0, 38.0) }, Sense::hover());
    let stroke = (1.0, theme::now().border);
    if vertical { ui.painter().hline(rect.shrink(5.0).x_range(), rect.center().y, stroke) } else { ui.painter().vline(rect.center().x, rect.shrink2(vec2(0.0, 7.0)).y_range(), stroke) };
}

fn tools(app: &mut App, ui: &mut Ui, edge: Edge, wide: bool, named: bool) {
    let (time, vertical) = (app.time, edge.is_vertical());
    let tools = &mut app.config.settings.tools;
    ui.spacing_mut().item_spacing = Vec2::splat(2.0);
    for kind in KINDS {
        let icon = match kind {
            Kind::Pen => Icon::Pen,
            Kind::Pencil => Icon::Pencil,
            Kind::Highlighter => Icon::Highlighter,
            Kind::Eraser => Icon::Eraser,
            Kind::Lasso => Icon::Lasso,
            Kind::Text => Icon::Text,
            Kind::Table => Icon::Table,
        };
        let was = tools.kind == kind;
        let button = tool_button(ui, icon, &tr(kind.name()), was, named && was);
        if button.clicked() {
            tools.choose(kind);
            app.canvas.as_mut().into_iter().for_each(|c| c.tool_changed(kind, time));
        }
        // Touched again, it shows what else there is.
        if (matches!(kind, Kind::Pen | Kind::Eraser) || !wide && !matches!(kind, Kind::Lasso | Kind::Text | Kind::Table)) && was {
            let beside = match edge {
                Edge::Left => egui::RectAlign::RIGHT_START,
                Edge::Right => egui::RectAlign::LEFT_START,
                Edge::Top => egui::RectAlign::BOTTOM_START,
                Edge::Bottom => egui::RectAlign::TOP_START,
            };
            egui::Popup::menu(&button).align(beside).gap(12.0).show(|ui| {
                ui.set_min_width(150.0);
                match kind {
                    Kind::Pen => PENS.iter().enumerate().for_each(|(i, (_, name))| {
                        ui.selectable_value(&mut tools.pen, i, tr(name));
                    }),
                    Kind::Eraser => {
                        ui.selectable_value(&mut tools.partial, true, tr("Partial"));
                        ui.selectable_value(&mut tools.partial, false, tr("Whole Strokes"));
                    }
                    _ => {}
                }
                if !wide {
                    ui.horizontal(|ui| colors(tools, ui));
                    ui.horizontal(|ui| sizes(tools, ui));
                }
            });
        }
    }
    if wide && !matches!(tools.kind, Kind::Lasso | Kind::Text | Kind::Table) {
        separator(ui, vertical);
        colors(tools, ui);
        if !tools.kind.colors(tools.sepia).is_empty() {
            separator(ui, vertical);
        }
        sizes(tools, ui);
    }
}

/// The one in use is in the accent, with a line under it.
fn tool_button(ui: &mut Ui, icon: Icon, name: &str, selected: bool, named: bool) -> Response {
    let font = FontId::new(14.0, crate::fonts::bold());
    let label = named.then(|| ui.painter().layout_no_wrap(name.to_owned(), font, accent()));
    let width = 38.0 + label.as_ref().map_or(0.0, |l| l.size().x + 8.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 38.0), Sense::click());
    if selected {
        ui.painter().rect_filled(rect, CORNER, theme::now().tint);
        ui.painter().hline(rect.shrink(2.0).x_range(), rect.bottom() - 1.5, (3.0, accent()));
    } else if response.hovered() {
        ui.painter().rect_filled(rect, CORNER, theme::now().hover);
    }
    focus_ring(ui, rect, &response);
    icons::draw(ui.painter(), Rect::from_center_size(rect.left_center() + vec2(19.0, 0.0), Vec2::splat(22.0)), icon, if selected { accent() } else { ui.visuals().text_color() });
    if let Some(l) = label {
        ui.painter().galley(pos2(rect.left() + 36.0, rect.center().y - l.size().y / 2.0), l, accent());
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, name));
    response.on_hover_text(name)
}

fn colors(tools: &mut Tools, ui: &mut Ui) {
    let kind = tools.kind;
    for (i, c) in kind.colors(tools.sepia).iter().enumerate() {
        let selected = tools.choice(kind).color == i;
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(31.0), Sense::click());
        let [r, g, b, _] = c.to_be_bytes();
        ui.painter().circle(rect.center(), 9.5, Color32::from_rgb(r, g, b), (1.0, ui.visuals().text_color().gamma_multiply(0.45)));
        if selected {
            ui.painter().circle_stroke(rect.center(), 13.5, (2.0, accent()));
        }
        focus_ring(ui, rect, &response);
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, format!("{} {}", tr("Color"), i + 1)));
        if response.clicked() {
            tools.choice(kind).color = i;
        }
    }
}

fn sizes(tools: &mut Tools, ui: &mut Ui) {
    let kind = tools.kind;
    for i in 0..3 {
        let selected = tools.choice(kind).size == i;
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(31.0), Sense::click());
        if selected {
            ui.painter().rect_filled(rect, CORNER, theme::now().tint);
        }
        if selected || response.hovered() {
            ui.painter().rect_stroke(rect, CORNER, (if selected { 2.0 } else { 1.0 }, accent()), egui::StrokeKind::Inside);
        }
        focus_ring(ui, rect, &response);
        let name = format!("{} · {} pt", tr("Size"), kind.sizes()[i]);
        ui.painter().circle_filled(rect.center(), 2.5 + 2.6 * i as f32, ui.visuals().text_color());
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, &name));
        if response.on_hover_text(name).clicked() {
            tools.choice(kind).size = i;
        }
    }
}

// MARK: - Keys

fn footer(app: &App, ui: &mut Ui, at: Rect, on_cover: bool) {
    area("keys", at).show(ui.ctx(), |ui| {
        fill(ui, at, theme::now().sidebar);
        if on_cover {
            keys(app, ui, at, &[("Enter", "Save"), ("Esc", "Pages")]);
            return;
        }
        keys(app, ui, at, &[("Ctrl F", "Search"), ("P", "Pen"), ("H", "Highlighter"), ("E", "Eraser"), ("Ctrl Z", "Undo"), ("F9", "Pages"), ("Esc", "Back")]);
    });
}

/// Keys with what they do, and the theme in use. True: that was clicked.
pub fn keys(app: &App, ui: &mut Ui, at: Rect, keys: &[(&str, &str)]) -> bool {
    let look = app.config.settings.look.appearance;
    let mut theme_name = tr(theme::APPEARANCES.iter().find(|a| a.0 == look).map_or("System", |a| a.1));
    if app.desktop.theme.is_some() {
        theme_name = format!("Omarchy · {theme_name}");
    }
    let (font, weak) = (FontId::proportional(12.0), theme::now().weak);
    let name = ui.painter().layout_no_wrap(theme_name.clone(), font.clone(), weak);
    let place = Rect::from_min_max(pos2(at.right() - name.size().x - 26.0, at.top()), at.max);
    let theme = ui.interact(place, ui.scope_id().with("theme"), Sense::click());
    let mut x = at.left() + 16.0;
    for (key, does) in keys {
        let key = ui.painter().layout_no_wrap((*key).into(), FontId::new(12.0, crate::fonts::bold()), accent());
        let does = ui.painter().layout_no_wrap(tr(does), font.clone(), ui.visuals().text_color());
        if x + key.size().x + does.size().x + 20.0 > place.left() {
            break;
        }
        let y = at.center().y;
        let (wide, tall) = (key.size().x, key.size().y);
        ui.painter().galley(pos2(x, y - tall / 2.0), key, accent());
        x += wide + 6.0;
        let (wide, tall) = (does.size().x, does.size().y);
        ui.painter().galley(pos2(x, y - tall / 2.0), does, weak);
        x += wide + 14.0;
    }
    let color = if theme.hovered() { accent() } else { weak };
    line(ui, pos2(place.left() + 10.0, at.center().y - name.size().y / 2.0), name.size().x + 2.0, &theme_name, font, color);
    theme.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &theme_name));
    theme.clicked()
}

/// The cover, in the place of the pages.
pub fn cover_screen(ctx: &egui::Context, desk: &Desk, add: impl FnOnce(&mut Ui)) {
    let at = places(ctx.content_rect(), desk, false).inside;
    area("cover", at).show(ctx, |ui| {
        fill(ui, at, theme::now().back);
        Frame::new().inner_margin(Margin::same(if at.width() < 500.0 { 14 } else { 28 })).show(ui, |ui| {
            ui.set_max_size(ui.available_size());
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, add);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(w: f32, h: f32) -> Rect {
        Rect::from_min_size(Pos2::ZERO, vec2(w, h))
    }

    #[test]
    fn tools_go_to_the_nearest_edge() {
        let inside = places(window(1200.0, 800.0), &Desk::default(), false).inside;
        for (at, edge) in [((200.0, 400.0), Edge::Left), ((1190.0, 300.0), Edge::Right), ((600.0, 90.0), Edge::Top), ((700.0, 730.0), Edge::Bottom), ((-50.0, 400.0), Edge::Left), ((600.0, 2000.0), Edge::Bottom)] {
            assert_eq!(nearest(pos2(at.0, at.1), inside), if at.1 > 800.0 { Edge::Bottom } else { edge }, "{at:?}");
        }
    }

    #[test]
    fn pages_have_room_in_any_window_and_with_the_tools_anywhere() {
        for (w, h) in [(420.0, 320.0), (680.0, 890.0), (450.0, 800.0), (960.0, 1000.0), (1920.0, 540.0), (2560.0, 1440.0)] {
            for (tools, _) in EDGES {
                for pages in [true, false] {
                    let [left, top, right, bottom] = around(window(w, h), &Desk { tools, pages });
                    assert!(w - left - right >= 340.0, "{w}x{h} {tools:?} {left} {right}");
                    assert!(h - top - bottom >= 190.0, "{w}x{h} {tools:?} {top} {bottom}");
                }
            }
        }
    }

    #[test]
    fn a_narrow_window_has_the_pages_over_the_others() {
        let (narrow, desk) = (window(680.0, 890.0), Desk { tools: Edge::Left, pages: true });
        assert_eq!(places(narrow, &desk, false).rail, None);
        let over = places(narrow, &desk, true);
        assert!(over.rail.is_some());
        assert_eq!(over.inside, places(narrow, &desk, false).inside);
        // Kept hidden in a large one too.
        assert_eq!(places(window(1200.0, 800.0), &Desk { pages: false, ..desk }, false).rail, None);
    }
}
