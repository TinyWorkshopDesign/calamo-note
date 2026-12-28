//! What is seen of tables besides what is drawn on the pages: the bar with the formula,
//! the options, the menus, and the marks on the cells in use.

use crate::app::App;
use crate::canvas::Canvas;
use crate::canvas::tables::{Ask, Dot, Losing, MenuKind, Open};
use crate::dialogs;
use crate::fonts;
use crate::icons::{self, Icon};
use crate::lang::{tr, tr_args, tr_count};
use crate::tables::{self, Area, At, Colors, Table, View, reference_color};
use crate::theme::{self, CORNER, accent, on_accent};
use crate::ui::{bubble, icon_button};
use egui::text::{LayoutJob, TextFormat};
use egui::{Align, Button, Color32, FontId, Frame, Galley, Layout, Margin, Painter, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use notation_core::formula;
use notation_core::sheet::look::{CellLook, Why};
use notation_core::table::{ErrorKind, Format, Role};
use notation_core::{Locale, TextAlign};
use std::sync::Arc;

/// Largest table chosen by its size.
const GRID: (usize, usize) = (6, 8);
/// The yellow of what is repeated.
const FILL: Color32 = tables::rgb(0xF5B400);

fn error_color() -> Color32 {
    if theme::now().dark { tables::rgb(0xFF8A80) } else { tables::rgb(0xB3261E) }
}

fn background(ui: &Ui) -> Painter {
    ui.ctx().layer_painter(egui::LayerId::background()).with_clip_rect(ui.ctx().content_rect())
}

fn colors_of(c: &Canvas, page: usize) -> Colors {
    Colors::on(crate::page_ui::screen_paper(&c.pages[page], theme::now().sepia).color)
}

/// What is written, with each reference in its color. `size` in points of the screen.
fn written(o: &Open, normal: FontId, strong: FontId, ink: Color32, back: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let letters: Vec<char> = o.draft.chars().collect();
    let mut references = o.references();
    references.sort_by_key(|r| r.0);
    let mut at = 0;
    let mut add = |from: usize, to: usize, font: &FontId, color: Color32| {
        if from < to {
            job.append(&letters[from..to].iter().collect::<String>(), 0.0, TextFormat::simple(font.clone(), color));
        }
    };
    for ((from, to), color, ..) in references {
        if from >= at && to <= letters.len() {
            add(at, from, &normal, ink);
            add(from, to, &strong, reference_color(color, back));
            at = to;
        }
    }
    add(at, letters.len(), &normal, ink);
    if letters.is_empty() {
        job.append("", 0.0, TextFormat::simple(normal, ink));
    }
    job
}

/// The text of a field with its cursor, or what is selected. `at`: its corner.
fn field_text(painter: &Painter, galley: &Arc<Galley>, at: egui::Pos2, caret: Option<(usize, usize)>, color: Color32) {
    if let Some((from, to)) = caret.filter(|c| c.0 != c.1) {
        for r in crate::search_ui::letters(galley, (from.min(to), from.max(to))) {
            painter.rect_filled(r.translate(at.to_vec2()), 1.0, color.gamma_multiply(0.3));
        }
    }
    painter.galley(at, galley.clone(), Color32::PLACEHOLDER);
    if let Some((_, to)) = caret {
        let r = galley.pos_from_cursor(egui::text::CCursor::new(to)).translate(at.to_vec2());
        painter.vline(r.left(), r.y_range(), (1.6, color));
    }
}

// MARK: - On the pages

/// Under the ink: the tables of the pages in sight.
pub fn tables(app: &mut App, ui: &mut Ui) {
    app.under.clear();
    let ctx = ui.ctx().clone();
    let window = ctx.content_rect();
    let Some(c) = &mut app.canvas else { return };
    if c.sheet.all.is_empty() && c.sheet.ghost.is_none() && c.sheet.open.is_none() {
        return;
    }
    measure(c, &ctx);
    // In the first frame of a table the bars over the pages are not known yet.
    let known = egui::Id::unique("table was open");
    let is_open = c.sheet.open.is_some();
    let was_open = ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<bool>(known), is_open));
    if c.sheet.reveal && is_open {
        if !was_open || c.reveal_cell() {
            ctx.request_repaint();
        }
    }
    c.place_chrome();
    for page in 0..c.pages.len() {
        let v = c.table_view(page);
        let paper = &c.pages[page].paper;
        let clip = Rect::from_min_size(v.origin, vec2(paper.width, paper.height) * v.k).intersect(window);
        if !clip.is_positive() {
            continue;
        }
        let colors = colors_of(c, page);
        for t in c.page_tables(page) {
            tables::draw(&t, &colors, c.seen(&t), &v, clip, 1.0, &ctx, &mut app.under);
        }
    }
}

/// How wide what is written around the table in use is.
fn measure(c: &mut Canvas, ctx: &egui::Context) {
    let Some(t) = c.open_table().cloned() else { return };
    let Some(page) = c.page_of(&t) else { return };
    let k = c.table_view(page).k;
    let wide = |text: String, font: FontId| ctx.fonts_mut(|f| f.layout_no_wrap(text, font, Color32::PLACEHOLDER)).size().x;
    c.sheet.name_width = wide(t.name.clone(), tables::font(13.0 * t.scale * k, true));
    let rest = if t.footer_rows() > 0 { wide(format!(" {}", tr("before the total")), tables::font(13.0, false)) } else { 0.0 };
    c.sheet.add_row_width = 34.0 + wide(tr("Add Row"), tables::font(13.0, true)) + rest;
}

/// Those of a page of All Pages. `at`: the corner of the page, `k` times as large.
#[allow(clippy::too_many_arguments)]
pub fn small(c: &Canvas, page: usize, at: egui::Pos2, k: f32, clip: Rect, ctx: &egui::Context, out: &mut Vec<egui::epaint::ClippedShape>) {
    let colors = colors_of(c, page);
    for t in c.page_tables(page) {
        tables::draw(&t, &colors, Default::default(), &View { origin: at, k }, clip, 1.0, ctx, out);
    }
}

/// Over the ink: what is selected, the cells of the formula, and what can be touched.
pub fn marks(app: &mut App, ui: &mut Ui) {
    let Some(c) = &mut app.canvas else { return };
    c.sheet.editor = None;
    let painter = background(ui);
    if let Some(g) = &c.sheet.ghost {
        ghost(c, g, &painter);
    }
    let Some(open) = c.open_table().cloned() else { return };
    let Some(page) = c.page_of(&open) else { return };
    let (t, v, colors) = (c.shown_table(&open), c.table_view(page), colors_of(c, page));
    let Some(o) = &c.sheet.open else { return };
    // The cells the formula reads, also on other pages.
    for (_, i, table, area) in o.references() {
        let Some(other) = c.table(table) else { continue };
        let Some(page) = c.page_of(other) else { continue };
        let (other, v) = (c.shown_table(other), c.table_view(page));
        if area.rows.1 >= other.rows.len() || area.columns.1 >= other.columns.len() {
            continue;
        }
        let color = reference_color(i, colors_of(c, page).paper);
        painter.add(tables::filled(&other, &v, other.rect(area), color.gamma_multiply(0.13), [0.0; 4]));
        painter.add(tables::framed(&other, &v, other.rect(area), 1.6, color));
    }
    if let (Some(area), Some(place)) = (c.table_area(), c.table_place()) {
        if o.whole {
            painter.add(tables::framed(&t, &v, t.grid().expand(1.0 / v.k), 2.0, colors.accent));
        } else if o.fresh || area.count() > 1 {
            if area.count() > 1 {
                painter.add(tables::filled(&t, &v, t.rect(area), colors.accent.gamma_multiply(0.12), [0.0; 4]));
                painter.add(tables::framed(&t, &v, t.rect(area), 1.2, colors.accent));
            }
            painter.add(tables::framed(&t, &v, t.cell_rect(place).expand(1.0 / v.k), 2.0, colors.accent));
        }
        if let Some(filled) = o.filled.or(o.filling.then_some(area)) {
            painter.add(tables::framed(&t, &v, t.rect(filled).expand(1.0 / v.k), 2.4, FILL));
        }
    }
    chrome(c, &t, &colors, &painter);
    if let Some((columns, i)) = c.sheet.drop {
        let (size, heads) = (t.size(), t.heads());
        let ends = if columns { [pos2(t.left[i], -heads.y), pos2(t.left[i], size.y)] } else { [pos2(-heads.x, t.top[i]), pos2(size.x, t.top[i])] };
        painter.line_segment(ends.map(|p| v.point(&t, p)), (3.0, colors.accent));
    }
    for g in &c.sheet.guides {
        let ends = if g.down { [(g.at, g.from), (g.at, g.to)] } else { [(g.from, g.at), (g.to, g.at)] };
        painter.line_segment(ends.map(|(x, y)| v.origin + vec2(x, y) * v.k), (1.0, colors.accent));
    }
    if let Some(place) = c.table_place().filter(|_| !o.fresh && !o.whole) {
        let editor = in_cell(o, &t, place, &v, &colors, &painter);
        c.sheet.editor = Some(editor);
    }
}

/// What is being written, in its cell: as wide as it needs, up to the edge of the window.
fn in_cell(o: &Open, t: &Table, place: At, v: &View, colors: &Colors, painter: &Painter) -> (Rect, Arc<Galley>, egui::Pos2) {
    let size = (t.letters * v.k).max(9.0);
    let galley = painter.layout_job(written(o, tables::font(size, false), tables::font(size, true), colors.ink, colors.paper));
    let cell = v.rect(t, t.cell_rect(place));
    let pad = t.padding() * v.k;
    let most = (painter.clip_rect().right() - 8.0 - cell.left()).max(cell.width());
    let width = (galley.size().x + 2.0 * pad + 2.0).clamp(cell.width(), most);
    let r = Rect::from_min_size(cell.min, vec2(width, cell.height().max(galley.size().y + 4.0)));
    let caret = galley.pos_from_cursor(egui::text::CCursor::new(o.caret.1)).left();
    let hidden = (caret - (width - 2.0 * pad)).max(0.0);
    let at = pos2(r.left() + pad - hidden, r.center().y - galley.size().y / 2.0);
    painter.rect(r.expand(1.0), 2.0, colors.paper, Stroke::new(2.0, colors.accent), StrokeKind::Inside);
    field_text(&painter.with_clip_rect(r.shrink(1.0).intersect(painter.clip_rect())), &galley, at, Some(o.caret), colors.accent);
    (r, galley, at)
}

/// Where a new table goes.
fn ghost(c: &Canvas, g: &Table, painter: &Painter) {
    let Some(page) = c.page_of(g) else { return };
    let (v, color) = (c.table_view(page), colors_of(c, page).accent);
    let r = v.rect(g, g.grid());
    painter.rect_filled(r, 4.0, color.gamma_multiply(0.07));
    let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    painter.extend(Shape::dashed_line(&corners, Stroke::new(1.6, color), 4.0, 3.0));
    let thin = Stroke::new(1.0, color.gamma_multiply(0.4));
    for x in &g.left[1..g.left.len() - 1] {
        painter.vline(r.left() + x * v.k, r.y_range(), thin);
    }
    for y in &g.top[1..g.top.len() - 1] {
        painter.hline(r.x_range(), r.top() + y * v.k, thin);
    }
    let text = format!("{} × {}", g.columns.len(), g.rows.len());
    let galley = painter.layout_no_wrap(text, FontId::new(14.0, fonts::bold()), theme::now().on_accent);
    let label = Rect::from_center_size(r.center(), galley.size() + vec2(16.0, 8.0));
    painter.rect_filled(label, CORNER, accent());
    painter.galley(label.min + vec2(8.0, 4.0), galley, Color32::PLACEHOLDER);
}

/// The handle, the dots, and what adds rows and columns.
fn chrome(c: &Canvas, t: &Table, colors: &Colors, painter: &Painter) {
    let (s, pointer) = (&c.sheet.chrome, painter.ctx().input(|i| i.pointer.latest_pos()));
    let is_over = |r: Rect| pointer.is_some_and(|p| r.contains(p));
    let line = Stroke::new(1.0, colors.strong_line);
    if let (Some(r), false) = (s.name, c.sheet.moving_table()) {
        // The sign of its menu.
        let (p, w) = (pos2(r.right() - 11.0, r.center().y + 1.0), 3.5);
        painter.line(vec![p + vec2(-w, -w / 2.0), p + vec2(0.0, w / 2.0), p + vec2(w, -w / 2.0)], Stroke::new(1.6, colors.accent));
    }
    if let Some((r, says)) = s.add_row {
        // On the paper, whose color it takes: it is read whatever is around.
        painter.rect(r, CORNER, if is_over(r) { colors.header } else { colors.paper }, line, StrokeKind::Inside);
        plus(painter, pos2(r.left() + 13.0, r.center().y), colors.accent);
        if says {
            let mut job = LayoutJob::default();
            job.append(&tr("Add Row"), 0.0, TextFormat::simple(tables::font(13.0, true), colors.accent));
            if t.footer_rows() > 0 {
                job.append(&format!(" {}", tr("before the total")), 0.0, TextFormat::simple(tables::font(13.0, false), colors.faint));
            }
            let galley = painter.layout_job(job);
            painter.galley(pos2(r.left() + 24.0, r.center().y - galley.size().y / 2.0), galley, Color32::PLACEHOLDER);
        }
    }
    if let Some(r) = s.add_column {
        painter.rect(r, CORNER, if is_over(r) { colors.header } else { colors.paper }, line, StrokeKind::Inside);
        plus(painter, r.center(), colors.accent);
    }
    let dot = |p: egui::Pos2, radius: f32, color: Color32| {
        painter.circle(p, radius, color, Stroke::new(1.6, colors.paper));
    };
    for (_, p) in &s.dots as &[(Dot, egui::Pos2)] {
        dot(*p, 6.0, colors.accent);
    }
    if let Some(p) = s.fill {
        dot(p, 5.0, FILL);
    }
    if let Some(p) = s.handle {
        let whole = c.sheet.open.as_ref().is_some_and(|o| o.whole);
        let (back, sign) = if whole { (accent(), on_accent()) } else { (theme::now().window, accent()) };
        painter.circle(p + vec2(0.0, 1.0), 16.0, Color32::from_black_alpha(30), Stroke::NONE);
        painter.circle(p, 15.0, back, Stroke::new(1.0, if whole { accent() } else { theme::now().border }));
        for d in [vec2(1.0, 0.0), vec2(-1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, -1.0)] {
            let (end, side) = (p + d * 8.0, d.rot90());
            painter.line_segment([p, end], (1.6, sign));
            painter.line(vec![end - d * 3.0 + side * 3.0, end, end - d * 3.0 - side * 3.0], Stroke::new(1.6, sign));
        }
    }
}

fn plus(painter: &Painter, at: egui::Pos2, color: Color32) {
    painter.hline(at.x - 5.0..=at.x + 5.0, at.y, (1.8, color));
    painter.vline(at.x, at.y - 5.0..=at.y + 5.0, (1.8, color));
}

// MARK: - The bar

/// The cell in use, what is written in it and what it gives.
pub fn bar(app: &mut App, ui: &mut Ui, room: f32) {
    let Some(c) = &mut app.canvas else { return };
    let Some(t) = c.open_table().cloned() else { return };
    let Some(o) = &c.sheet.open else { return };
    let whole = o.whole;
    let strong = |text: String| RichText::new(text).family(fonts::bold());
    ui.set_width(room);
    let narrow = room < 640.0;
    let mut taken = None;
    ui.horizontal(|ui| {
        ui.set_height(38.0);
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.add_space(4.0);
        if whole {
            ui.label(strong(t.name.clone()));
            ui.label(RichText::new(format!("{}, {}", tr_count("%lld rows", t.rows.len()), tr_count("%lld columns", t.columns.len()))).weak());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if icon_button(ui, Icon::Trash, &tr("Delete Table"), true, false).clicked() {
                    c.ask_to_lose(vec![t.id.clone()], Losing::Tables);
                }
                if icon_button(ui, Icon::Text, &tr("Rename…"), true, false).clicked() {
                    c.sheet.rename = Some((t.id.clone(), t.name.clone()));
                }
                if icon_button(ui, Icon::Duplicate, &tr("Duplicate"), true, false).clicked() {
                    c.duplicate_open_table();
                }
                let copy = icon_button(ui, Icon::Copy, &tr("Copy"), true, false).clicked();
                if copy || icon_button(ui, Icon::Scissors, &tr("Cut"), true, false).clicked() {
                    taken = c.copy_table(&t.id, !copy);
                }
            });
            return;
        }
        let address = c.table_address();
        let place = if narrow { address } else { format!("{} · {address}", shortened(&t.name)) };
        ui.label(strong(place).color(ui.visuals().weak_text_color()));
        functions(c, ui);
        let Some(o) = &c.sheet.open else { return };
        let (fresh, formula) = (o.fresh, o.is_formula());
        let look = o.look.clone();
        let error = look.as_ref().and_then(|l| l.error);
        let partial = error == Some(ErrorKind::Syntax) && !fresh;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !fresh && !narrow {
                ui.label(RichText::new(tr("Enter confirms · Esc cancels")).weak().small());
            }
            if formula && !partial {
                let (text, color) = match (error, &look) {
                    (Some(e), _) => (tr(title_of(e)), error_color()),
                    (_, Some(l)) => (l.result.clone(), accent()),
                    _ => Default::default(),
                };
                let label = ui.add(egui::Label::new(strong(shortened(&text)).color(color)).selectable(false));
                if let Some(l) = look.as_ref().filter(|_| error.is_some()) {
                    label.on_hover_text(explain(l));
                }
            }
            field(c, ui);
        });
    });
    app.copied(taken);
    let Some(c) = &mut app.canvas else { return };
    let away = c.away_from();
    if !c.can_pick() && away.is_none() {
        return;
    }
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        if c.can_pick() {
            ui.label(RichText::new(tr("Click a cell, or drag over several, on any page.")).weak().small());
        }
        if let Some(page) = away {
            let back = Button::new(strong(tr_count("Back to Page %lld", page + 1)).small().color(accent())).frame_when_inactive(false);
            if ui.add(back).clicked() {
                c.go_home();
            }
        }
    });
}

fn shortened(s: &str) -> String {
    if s.chars().count() <= 26 { s.to_owned() } else { s.chars().take(25).chain(['…']).collect() }
}

/// Where the formula is written: the same as in the cell.
fn field(c: &mut Canvas, ui: &mut Ui) {
    let Some(o) = &c.sheet.open else { return };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width().max(60.0), 34.0), Sense::click_and_drag());
    let (theme, size) = (theme::now(), 16.0);
    let active = !o.fresh;
    ui.painter().rect(rect, CORNER, theme.field, Stroke::new(if active { 2.0 } else { 1.0 }, if active { accent() } else { theme.border }), StrokeKind::Inside);
    let normal = FontId::new(size, egui::FontFamily::Proportional);
    let galley = ui.painter().layout_job(written(o, normal, FontId::new(size, fonts::bold()), theme.text, theme.field));
    let inside = rect.shrink2(vec2(10.0, 3.0));
    let caret = galley.pos_from_cursor(egui::text::CCursor::new(o.caret.1)).left();
    let hidden = if active { (caret + 2.0 - inside.width()).max(0.0) } else { 0.0 };
    let at = pos2(inside.left() - hidden, rect.center().y - galley.size().y / 2.0);
    field_text(&ui.painter().with_clip_rect(inside.expand(2.0).intersect(ui.clip_rect())), &galley, at, active.then_some(o.caret), accent());
    let shown = if o.is_formula() || active { o.draft.clone() } else { o.look.as_ref().map(|l| l.result.clone()).unwrap_or_default() };
    let name = tr("Formula or value");
    response.widget_info(|| egui::WidgetInfo::text_edit(true, "", &shown, &name));
    let pressed = response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed());
    if response.double_clicked() {
        c.set_caret(0, false);
        c.set_caret(usize::MAX, true);
    } else if let Some(p) = response.interact_pointer_pos().filter(|_| pressed || response.dragged() || response.clicked()) {
        let letter = galley.cursor_from_pos(p - at).index.0;
        let extends = response.dragged() && !pressed || ui.input(|i| i.modifiers.shift);
        c.set_caret(letter, extends);
    }
    response.on_hover_cursor(egui::CursorIcon::Text);
}

/// All of them, each with what it does.
fn functions(c: &mut Canvas, ui: &mut Ui) {
    let button = ui.add(Button::new(RichText::new("ƒx").family(fonts::bold())).frame_when_inactive(false).min_size(vec2(34.0, 34.0))).on_hover_text(tr("Functions"));
    let is_italian = c.sheet.locale.is_italian();
    let mut chosen = None;
    egui::Popup::menu(&button).gap(12.0).show(|ui| {
        let width = 380.0_f32.min(ui.ctx().content_rect().width() - 40.0);
        ui.set_width(width);
        egui::ScrollArea::vertical().max_height(ui.ctx().content_rect().height() * 0.7).show(ui, |ui| {
            for (i, f) in formula::FUNCTIONS.iter().enumerate() {
                let (rect, response) = ui.allocate_exact_size(vec2(width - 8.0, 28.0), Sense::click());
                if response.hovered() || response.has_focus() {
                    ui.painter().rect_filled(rect, CORNER, theme::now().hover);
                }
                let name = if is_italian { f.2 } else { f.1 };
                let left = rect.left_center() + vec2(8.0, 0.0);
                ui.painter().text(left, egui::Align2::LEFT_CENTER, name, FontId::new(14.0, fonts::bold()), accent());
                let at = rect.min + vec2(130.0, 6.0);
                crate::ui::line(ui, at, rect.right() - at.x - 4.0, &about(f.1), FontId::proportional(13.0), theme::now().weak);
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{name}, {}", about(f.1))));
                if response.clicked() {
                    chosen = Some(i);
                    ui.close();
                }
            }
        });
    });
    if let Some(i) = chosen {
        c.insert_function(i);
    }
}

/// Of a function, by its English name.
fn about(function: &str) -> String {
    match function {
        "SUM" => tr("Adds numbers"),
        "AVERAGE" => tr("Average of numbers"),
        "MIN" => tr("The smallest number"),
        "MAX" => tr("The largest number"),
        "COUNT" => tr("How many numbers there are"),
        "IF" => tr("One value or another, by a condition"),
        "ROUND" => tr("Rounds to some decimals"),
        "SUMIF" => tr("Adds the numbers that meet a condition"),
        "COUNTIF" => tr("How many cells meet a condition"),
        "SQRT" => tr("Square root"),
        "ABS" => tr("Without the sign"),
        "PI" => tr("3.14159…"),
        "SIN" => tr("Sine of an angle in degrees"),
        "COS" => tr("Cosine of an angle in degrees"),
        "TAN" => tr("Tangent of an angle in degrees"),
        _ => String::new(),
    }
}

fn title_of(e: ErrorKind) -> &'static str {
    match e {
        ErrorKind::Syntax => "Incomplete Formula",
        ErrorKind::Name => "Unknown Name",
        ErrorKind::Reference => "Missing Cell",
        ErrorKind::Value => "Not a Number",
        ErrorKind::Division => "Division by Zero",
        ErrorKind::Number => "Impossible Number",
        ErrorKind::Cycle => "Circular Formula",
    }
}

fn explain(look: &CellLook) -> String {
    let why = look.cause.as_ref().map(|c| c.why);
    let name = look.cause.as_ref().map(|c| c.name.as_str()).unwrap_or_default();
    match (look.error, why) {
        (None, _) => String::new(),
        (Some(ErrorKind::Division), Some(Why::Empty)) => tr_args("%@ is empty, so it counts as zero. The rest of the table goes on calculating.", &[name]),
        (Some(ErrorKind::Division), Some(Why::Zero)) => tr_args("%@ is zero. The rest of the table goes on calculating.", &[name]),
        (Some(ErrorKind::Value), Some(Why::Text)) => tr_args("%@ has text where a number is needed.", &[name]),
        (_, Some(Why::Error)) => tr_args("The error comes from %@.", &[name]),
        (Some(ErrorKind::Division), _) => tr("The formula divides by zero. The rest of the table goes on calculating."),
        (Some(ErrorKind::Value), _) => tr("There is text where a number is needed."),
        (Some(ErrorKind::Reference), _) => tr("A table or a cell it uses was deleted. Undo brings it back."),
        (Some(ErrorKind::Name), _) => tr("There is no function or table with this name."),
        (Some(ErrorKind::Cycle), _) => tr("The formula depends on its own result."),
        (Some(ErrorKind::Number), _) => tr("There is no such number, or it is too large."),
        (Some(ErrorKind::Syntax), _) => tr("Something is missing or out of place in the formula."),
    }
}

// MARK: - Options

/// Formats of the cells in use, rows and columns; without a table, a new one.
pub fn options(app: &mut App, ui: &mut Ui) {
    let Some(c) = &mut app.canvas else { return };
    ui.spacing_mut().item_spacing.x = 2.0;
    let Some(t) = c.open_table().cloned() else { return new_table(c, ui) };
    let style = c.table_style();
    let format = match style.format {
        Format::Auto => c.sheet.open.as_ref().and_then(|o| o.look.as_ref()).map_or(Format::Auto, |l| l.shown),
        f => f,
    };
    for (text, name, f) in [("123", "Number", Format::Number), ("€", "Euro", Format::Currency), ("%", "Percentage", Format::Percent), ("", "Date", Format::Date), ("Abc", "Text", Format::Text)] {
        let icon = text.is_empty().then_some(Icon::Calendar);
        if choice(ui, text, icon, &tr(name), format == f).clicked() {
            c.toggle_format(f);
        }
    }
    divider(ui);
    let decimal = c.sheet.locale.decimal;
    let button = choice(ui, &format!("{decimal}00"), None, &tr("Decimals"), style.decimals.is_some());
    egui::Popup::menu(&button).gap(12.0).show(|ui| {
        ui.set_min_width(120.0);
        for n in std::iter::once(None).chain((0..7).map(Some)) {
            let text = match n {
                None => tr("Automatic"),
                Some(0) => "0".into(),
                Some(n) => format!("0{decimal}{}", "0".repeat(n as usize)),
            };
            if ui.selectable_label(style.decimals == n, text).clicked() {
                c.style_cells(|s| s.decimals = n);
                ui.close();
            }
        }
    });
    if choice(ui, "B", None, &tr("Bold"), style.bold).clicked() {
        c.style_cells(|s| s.bold = !style.bold);
    }
    let sign = match style.align {
        Some(TextAlign::Left) => Icon::AlignLeft,
        Some(TextAlign::Center) => Icon::AlignCenter,
        _ => Icon::AlignRight,
    };
    let button = choice(ui, "", Some(sign), &tr("Alignment"), style.align.is_some());
    egui::Popup::menu(&button).gap(12.0).show(|ui| {
        ui.set_min_width(130.0);
        for (align, name) in [(None, "Automatic"), (Some(TextAlign::Left), "Left"), (Some(TextAlign::Center), "Center"), (Some(TextAlign::Right), "Right")] {
            if ui.selectable_label(style.align == align, tr(name)).clicked() {
                c.style_cells(|s| s.align = align);
                ui.close();
            }
        }
    });
    divider(ui);
    if choice(ui, "", Some(Icon::AddRow), &tr("Add Row Below"), false).clicked() {
        c.insert_line(false, true, None);
    }
    if choice(ui, "", Some(Icon::AddColumn), &tr("Add Column After"), false).clicked() {
        c.insert_line(true, true, None);
    }
    let button = choice(ui, "", Some(Icon::Ellipsis), &tr("More"), false);
    egui::Popup::menu(&button).gap(12.0).show(|ui| {
        ui.set_min_width(220.0);
        let Some(area) = c.table_area() else { return };
        let mut done = false;
        let mut run = |ui: &mut Ui, text: &str, run: &mut dyn FnMut()| {
            if ui.add(Button::new(tr(text)).frame_when_inactive(false)).clicked() {
                run();
                done = true;
            }
        };
        run(ui, "Add Row Above", &mut || c.insert_line(false, false, None));
        run(ui, "Add Column Before", &mut || c.insert_line(true, false, None));
        run(ui, "Fill with First Cell", &mut || c.fill_with_first());
        ui.separator();
        done |= sections(c, &t, area, ui);
        ui.separator();
        done |= delete_lines(c, area, ui);
        if done {
            ui.close();
        }
    });
}

fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, 38.0), Sense::hover());
    ui.painter().vline(rect.center().x, rect.shrink2(vec2(0.0, 7.0)).y_range(), (1.0, theme::now().border));
}

/// A sign or some letters; on, it is in the accent.
fn choice(ui: &mut Ui, text: &str, icon: Option<Icon>, name: &str, on: bool) -> Response {
    let color = if on { accent() } else { ui.visuals().text_color() };
    let label = icon.is_none().then(|| ui.painter().layout_no_wrap(text.to_owned(), FontId::new(15.0, fonts::bold()), color));
    let width = label.as_ref().map_or(36.0, |l| (l.size().x + 14.0).max(36.0));
    let (rect, response) = ui.allocate_exact_size(vec2(width, 38.0), Sense::click());
    if on || response.hovered() {
        ui.painter().rect_filled(rect.shrink2(vec2(0.0, 2.0)), CORNER, if on { theme::now().tint } else { theme::now().hover });
    }
    crate::desk::focus_ring(ui, rect, &response);
    if let Some(icon) = icon {
        icons::draw(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(20.0)), icon, color);
    }
    if let Some(l) = label {
        ui.painter().galley(rect.center() - l.size() / 2.0, l, color);
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
    response.on_hover_text(name)
}

fn new_table(c: &mut Canvas, ui: &mut Ui) {
    let button = ui.add(Button::new(RichText::new(format!("+ {}", tr("New Table"))).family(fonts::bold()).color(accent())).frame_when_inactive(false).min_size(vec2(0.0, 38.0)));
    let shown = egui::Popup::menu(&button).gap(12.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        if let Some((rows, columns)) = size_grid(c, ui) {
            let like = c.place_for_table(rows, columns);
            c.new_table(like);
            ui.close();
        }
    });
    // Nothing is shown on the page once it is closed.
    let id = egui::Id::unique("table size open");
    let was = ui.ctx().data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<bool>(id), shown.is_some()));
    if was && shown.is_none() && !c.is_busy() {
        c.sheet.ghost = None;
    }
    ui.label(RichText::new(tr("or drag on the page. Click a cell to write in it.")).weak().small());
}

/// Rows and columns of a new table, by pointing at them or with the arrows.
fn size_grid(c: &mut Canvas, ui: &mut Ui) -> Option<(usize, usize)> {
    let (cell, gap) = (vec2(26.0, 22.0), 4.0);
    let id = egui::Id::unique("table size");
    let mut size: (usize, usize) = ui.ctx().data(|d| d.get_temp(id)).unwrap_or((4, 4));
    let (rect, response) = ui.allocate_exact_size(vec2(GRID.1 as f32 * (cell.x + gap) - gap, GRID.0 as f32 * (cell.y + gap) - gap), Sense::click_and_drag());
    if let Some(p) = response.hover_pos().or(response.interact_pointer_pos()) {
        let d = p - rect.min;
        size = (((d.y / (cell.y + gap)) as usize + 1).clamp(1, GRID.0), ((d.x / (cell.x + gap)) as usize + 1).clamp(1, GRID.1));
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, size));
    let theme = theme::now();
    for row in 0..GRID.0 {
        for column in 0..GRID.1 {
            let r = Rect::from_min_size(rect.min + vec2(column as f32 * (cell.x + gap), row as f32 * (cell.y + gap)), cell);
            let inside = row < size.0 && column < size.1;
            ui.painter().rect(r, 3.0, if inside { theme.tint } else { theme.field }, Stroke::new(1.0, if inside { accent() } else { theme.border }), StrokeKind::Inside);
        }
    }
    let text = format!("{} × {}", tr_count("%lld columns", size.1), tr_count("%lld rows", size.0));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &text));
    ui.add_space(4.0);
    ui.label(RichText::new(&text).family(fonts::bold()).small());
    let ghost = c.place_for_table(size.0, size.1);
    let same = |g: &Table| ghost.as_ref().is_some_and(|n| (n.rows.len(), n.columns.len(), n.origin) == (g.rows.len(), g.columns.len(), g.origin));
    if !c.sheet.ghost.as_ref().is_some_and(same) {
        c.sheet.ghost = ghost;
        ui.ctx().request_repaint();
    }
    (response.clicked() || response.drag_stopped()).then_some(size)
}

// MARK: - Menus

fn item(ui: &mut Ui, text: &str, keys: &str, enabled: bool) -> bool {
    ui.add_enabled(enabled, Button::new(tr(text)).shortcut_text(RichText::new(keys).small().weak()).frame_when_inactive(false)).clicked()
}

fn checked(ui: &mut Ui, text: &str, on: bool) -> bool {
    let response = ui.add(Button::selectable(false, tr(text)).shortcut_text(if on { "✓" } else { "" }).frame_when_inactive(false));
    response.clicked()
}

/// Headers and totals.
fn sections(c: &mut Canvas, t: &Table, a: Area, ui: &mut Ui) -> bool {
    let mut done = false;
    for (columns, name, count) in [(false, "Header Row", t.header_rows()), (true, "Header Column", t.header_columns())] {
        if checked(ui, name, count > 0) {
            c.toggle_headers(columns);
            done = true;
        }
    }
    done | totals(c, t, a, ui)
}

fn totals(c: &mut Canvas, t: &Table, a: Area, ui: &mut Ui) -> bool {
    let first = a.rows.0;
    let chosen = first >= t.header_rows() && first < t.rows.len() && checked(ui, "Totals from Here Down", t.rows[first].role == Role::Footer);
    if chosen {
        c.toggle_totals();
    }
    chosen
}

fn delete_lines(c: &mut Canvas, a: Area, ui: &mut Ui) -> bool {
    let mut done = false;
    for (columns, n) in [(false, a.height()), (true, a.width())] {
        done |= delete_line(c, columns, n, ui);
    }
    if red(ui, tr("Delete Table")) {
        if let Some(id) = c.open_table().map(|t| t.id.clone()) {
            c.ask_to_lose(vec![id], Losing::Tables);
        }
        done = true;
    }
    done
}

fn delete_line(c: &mut Canvas, columns: bool, n: usize, ui: &mut Ui) -> bool {
    let text = match (columns, n) {
        (false, 1) => tr("Delete Row"),
        (true, 1) => tr("Delete Column"),
        (false, n) => tr_count("Delete %lld Rows", n),
        (true, n) => tr_count("Delete %lld Columns", n),
    };
    let chosen = red(ui, text);
    if chosen {
        c.remove_lines(columns);
    }
    chosen
}

fn red(ui: &mut Ui, text: String) -> bool {
    ui.add(Button::new(RichText::new(text).color(error_color())).frame_when_inactive(false)).clicked()
}

/// Dialogs, the menu and the error of a cell, over everything of the notebook.
pub fn over(app: &mut App, ui: &mut Ui) {
    menu(app, ui);
    rename(app, ui.ctx());
    warning(app, ui.ctx());
    error_card(app, ui);
}

fn menu(app: &mut App, ui: &mut Ui) {
    let can_paste = app.cells.is_some() || app.letters.is_some();
    let can_paste_table = app.clipboard.is_some();
    let Some(c) = &mut app.canvas else { return };
    let Some(menu) = c.sheet.menu else { return };
    let (Some(t), Some(a)) = (c.open_table().cloned(), c.table_area()) else {
        c.sheet.menu = None;
        return;
    };
    let (mut close, mut next, mut copy, mut paste) = (false, None, None, None);
    let area = egui::Area::new(egui::Id::unique(("table menu", menu.kind as u8))).fixed_pos(menu.at).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
        bubble(ui).inner_margin(Margin::same(6)).show(ui, |ui| {
            ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                ui.set_max_width(if menu.kind == MenuKind::Cell { 280.0 } else { 270.0 });
                match menu.kind {
                    MenuKind::Cell => {
                        if item(ui, "Cut", "Ctrl X", true) {
                            copy = Some(true);
                        }
                        if item(ui, "Copy", "Ctrl C", true) {
                            copy = Some(false);
                        }
                        if item(ui, "Paste", "Ctrl V", can_paste) {
                            paste = Some(false);
                        }
                        if item(ui, "Paste Values", "Ctrl Shift V", can_paste) {
                            paste = Some(true);
                        }
                        ui.separator();
                        if item(ui, "Autofill Cells", "", true) {
                            c.start_filling();
                            close = true;
                        }
                        if item(ui, "Fill with First Cell", "", a.count() > 1) {
                            c.fill_with_first();
                            close = true;
                        }
                        ui.separator();
                        for (name, kind) in [("Row", MenuKind::Rows), ("Column", MenuKind::Columns), ("Table", MenuKind::Table)] {
                            if item(ui, name, "›", true) {
                                next = Some(kind);
                            }
                        }
                    }
                    MenuKind::Rows | MenuKind::Columns => {
                        let columns = menu.kind == MenuKind::Columns;
                        let names = if columns { ["Add Column Before", "Add Column After", "Move Left", "Move Right"] } else { ["Add Row Above", "Add Row Below", "Move Up", "Move Down"] };
                        for (name, after) in [(names[0], false), (names[1], true)] {
                            if item(ui, name, "", true) {
                                c.insert_line(columns, after, None);
                                close = true;
                            }
                        }
                        ui.separator();
                        let (first, last) = if columns { a.columns } else { a.rows };
                        let count = t.lines(columns).len();
                        if item(ui, names[2], "", first == last && first > 0) {
                            c.move_line(columns, first, first - 1);
                            close = true;
                        }
                        if item(ui, names[3], "", first == last && first + 1 < count) {
                            c.move_line(columns, first, first + 1);
                            close = true;
                        }
                        if item(ui, if columns { "Fit Width to Contents" } else { "Fit Height to Contents" }, "", true) {
                            c.fit_lines(columns, None);
                            close = true;
                        }
                        if !columns && first >= t.header_rows() {
                            ui.separator();
                            close |= totals(c, &t, a, ui);
                        }
                        ui.separator();
                        close |= delete_line(c, columns, last - first + 1, ui);
                    }
                    MenuKind::Table => {
                        if item(ui, "Rename…", "", true) {
                            c.sheet.rename = Some((t.id.clone(), t.name.clone()));
                            close = true;
                        }
                        if item(ui, "Move or Resize", "", true) {
                            c.select_whole_table();
                            close = true;
                        }
                        ui.separator();
                        for (name, cut) in [("Cut", true), ("Copy", false)] {
                            if item(ui, name, "", true) {
                                c.select_whole_table();
                                copy = Some(cut);
                            }
                        }
                        if item(ui, "Paste", "", can_paste_table) {
                            paste = Some(false);
                            c.select_whole_table();
                        }
                        if item(ui, "Duplicate", "", true) {
                            c.duplicate_open_table();
                            close = true;
                        }
                        ui.separator();
                        close |= sections(c, &t, a, ui);
                        ui.separator();
                        if red(ui, tr("Delete Table")) {
                            c.ask_to_lose(vec![t.id.clone()], Losing::Tables);
                            close = true;
                        }
                    }
                }
            });
        });
    });
    let outside = ui.input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer();
    if close || outside || copy.is_some() || paste.is_some() {
        c.sheet.menu = None;
    } else if let (Some(kind), Some(m)) = (next, &mut c.sheet.menu) {
        m.kind = kind;
    }
    if let Some(cut) = copy {
        app.copy_cells(cut);
    }
    if let Some(values) = paste {
        if menu.kind == MenuKind::Table {
            let ppp = ui.ctx().pixels_per_point();
            app.paste(Some((menu.at.x * ppp, menu.at.y * ppp)));
        } else {
            app.paste_in_cells(values);
        }
    }
}

fn rename(app: &mut App, ctx: &egui::Context) {
    let Some(c) = &mut app.canvas else { return };
    let Some((id, mut name)) = c.sheet.rename.clone() else { return };
    let (mut cancel, mut done) = (false, false);
    let modal = egui::Modal::new(egui::Id::unique("rename table")).frame(crate::settings::sheet_frame(ctx)).show(ctx, |ui| {
        ui.set_width(380.0_f32.min(ctx.content_rect().width() - 40.0));
        let ready = !name.trim().is_empty();
        done = dialogs::header(ui, &tr("Rename Table"), &tr("Rename"), ready, &mut cancel);
        let field = ui.add(egui::TextEdit::singleline(&mut name).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8)));
        done |= ready && field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if !done && !field.has_focus() && ui.ctx().memory(|m| m.focused().is_none()) {
            field.request_focus();
        }
        ui.add_space(6.0);
        ui.label(RichText::new(tr("Formulas that use it follow the new name.")).small().weak());
    });
    if done {
        c.sheet.rename = None;
        c.rename_table(&id, name.trim());
    } else if cancel || modal.should_close() {
        c.sheet.rename = None;
    } else {
        c.sheet.rename = Some((id, name));
    }
}

/// What the warning says.
fn warned(c: &Canvas, ask: &Ask, locale: &Locale) -> (String, String) {
    let title = match (&ask.what, ask.tables.as_slice()) {
        (Losing::Page(_), _) => tr("Delete Page"),
        (_, [id]) => tr_args("Delete “%@”?", &[c.table(id).map_or("", |t| &t.name)]),
        (_, all) => tr_count("Delete %lld Tables?", all.len()),
    };
    let error = ErrorKind::Reference.label(locale);
    let message = match ask.readers {
        1 => tr_args("A formula in another table uses it: it will show %@. Undo brings everything back.", &[&error]),
        n => tr_args("%lld formulas in other tables use it: they will show %@. Undo brings everything back.", &[&n.to_string(), &error]),
    };
    (title, message)
}

fn warning(app: &mut App, ctx: &egui::Context) {
    let Some(c) = &mut app.canvas else { return };
    let Some(ask) = c.sheet.ask.clone() else { return };
    let (title, message) = warned(c, &ask, &c.sheet.locale);
    if let Some(answer) = dialogs::ask(ctx, &title, &message, &[(&tr("Delete"), true)]) {
        c.sheet.ask = None;
        if answer.is_some() {
            c.lose(&ask);
        }
    }
}

/// Beside a cell that has no result: why, and what to do.
fn error_card(app: &mut App, ui: &mut Ui) {
    let top = app.bar_height;
    let Some(c) = &mut app.canvas else { return };
    if c.sheet.menu.is_some() || c.sheet.ask.is_some() || c.sheet.rename.is_some() || c.is_busy() {
        return;
    }
    let Some(o) = c.sheet.open.as_ref().filter(|o| o.fresh && !o.whole && !o.filling && !o.hides_error) else { return };
    let Some(look) = o.look.clone() else { return };
    let (Some(error), Some(t), Some(place), Some(a)) = (look.error, c.open_table().cloned(), c.table_place(), c.table_area()) else { return };
    let Some(page) = c.page_of(&t).filter(|_| a.count() == 1) else { return };
    let cell = c.table_view(page).rect(&t, t.cell_rect(place));
    let window = ui.ctx().content_rect();
    if !cell.intersects(Rect::from_min_max(pos2(window.left(), top), window.max)) {
        return;
    }
    let formula = written(o, FontId::proportional(15.0), FontId::new(15.0, fonts::bold()), theme::now().text, theme::now().field);
    let width = 330.0_f32.min(window.width() - 24.0);
    let id = egui::Id::unique("table error");
    let height = ui.ctx().memory(|m| m.area_rect(id)).map_or(190.0, |r| r.height());
    let y = if cell.bottom() + 8.0 + height < window.bottom() - 150.0 { cell.bottom() + 8.0 } else { (cell.top() - 8.0 - height).max(top + 8.0) };
    let x = (cell.left() - 30.0).min(window.right() - width - 12.0).max(12.0);
    let elsewhere = look.cause.as_ref().and_then(|k| {
        let at = c.table(&k.table)?.place(&k.row, &k.column)?;
        (k.table != t.id || at != place).then(|| (k.table.clone(), at, k.name.clone()))
    });
    let (mut hides, mut edits, mut goes) = (false, false, false);
    egui::Area::new(id).fixed_pos(pos2(x, y)).order(egui::Order::Middle).show(ui.ctx(), |ui| {
        bubble(ui).inner_margin(Margin::same(14)).show(ui, |ui| {
            ui.set_width(width - 28.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr(title_of(error))).family(fonts::bold()).size(16.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| hides = icon_button(ui, Icon::Close, &tr("Close"), true, false).clicked());
            });
            ui.label(RichText::new(explain(&look)).color(theme::now().weak));
            ui.add_space(6.0);
            Frame::new().fill(theme::now().field).corner_radius(CORNER).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let mut job = formula;
                job.wrap = egui::text::TextWrapping { max_width: ui.available_width(), max_rows: 3, break_anywhere: true, ..Default::default() };
                ui.label(job);
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let main = |text: String| Button::new(RichText::new(text).color(on_accent()).family(fonts::bold())).fill(accent()).min_size(vec2(0.0, 34.0));
                if let Some((.., name)) = &elsewhere {
                    goes = ui.add(main(tr_args("Go to %@", &[name]))).clicked();
                    edits = ui.add(Button::new(tr("Edit Formula")).min_size(vec2(0.0, 34.0))).clicked();
                } else {
                    edits = ui.add(main(tr("Edit Formula"))).clicked();
                }
            });
        });
    });
    if hides {
        c.sheet.open.as_mut().unwrap().hides_error = true;
    } else if edits {
        c.edit_cell();
    } else if let Some((table, at, _)) = elsewhere.filter(|_| goes) {
        c.open_cell(&table, at);
    }
}
