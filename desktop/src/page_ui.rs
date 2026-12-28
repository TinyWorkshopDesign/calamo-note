//! Over the pages of an open notebook: text boxes and the editor that writes in one,
//! the options of text, what can be done with a selection, the menu of a page, all
//! pages small, and the paper of a page.

use crate::app::App;
use crate::canvas::Canvas;
use crate::dialogs::{TEMPLATES, template_drawing};
use crate::fonts::DESIGNS;
use crate::icons::Icon;
use crate::lang::{tr, tr_count};
use crate::settings::sheet_frame;
use crate::texts::{self, Format};
use crate::tools::{Kind, SPACINGS, TEXT_COLORS, TEXT_SIZES, TextStyle};
use crate::theme::{accent, on_accent};
use crate::ui::{icon_button};
use egui::{Align, Align2, Color32, FontId, Frame, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2, pos2, vec2};
use notation_core::{Color, TextAlign, TextBox};
use std::collections::BTreeSet;

/// Paper sizes offered (portrait points), with their names in the catalog of texts.
const SIZES: [(&str, f32, f32); 5] = [("A4", 595.0, 842.0), ("A5", 420.0, 595.0), ("Letter", 612.0, 792.0), ("Legal", 612.0, 1008.0), ("Square", 595.0, 595.0)];
/// Paper colors, with their names.
const PAPERS: [(u32, &str); 6] = [(0xFFFFFFFF, "White"), (0xFBF6E9FF, "Cream"), (WARM, "Warm"), (0xF1F1F3FF, "Gray"), (0xEEF4FBFF, "Blue"), (0xF0F7EEFF, "Green")];

/// A paper swatch, also used to display white paper in Leonardo.
pub const WARM: u32 = 0xF8EACAFF;

/// Change only the copy sent to the screen renderer. Imported pages keep their paper.
pub fn screen_paper(page: &notation_core::notebook::PageInfo, sepia: bool) -> notation_core::Paper {
    let mut paper = page.paper;
    if sepia && page.background.is_none() && paper.color == Color(0xFFFFFFFF) {
        paper.color = Color(WARM);
    }
    paper
}

/// Names above, for the test of the catalog.
#[cfg(test)]
pub const NAMES: [&str; 9] = [SIZES[2].0, SIZES[3].0, SIZES[4].0, PAPERS[0].1, PAPERS[1].1, PAPERS[2].1, PAPERS[3].1, PAPERS[4].1, PAPERS[5].1];

/// A4 and A5 are the same in every language.
fn size_name(name: &str) -> String {
    if name.starts_with('A') { name.into() } else { tr(name) }
}

fn rgb(c: u32) -> Color32 {
    let [r, g, b, _] = c.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

fn red() -> Color32 {
    Color32::from_rgb(0xE5, 0x3B, 0x35)
}

// MARK: - Text boxes

/// A text box drawn on a page at `origin` (points of the screen), `k` points per page point.
pub fn draw_text(painter: &egui::Painter, t: &TextBox, origin: Pos2, k: f32, fonts: &BTreeSet<String>) {
    let (f, content) = (&t.frame, &t.content);
    let width = f.width as f32 / 100.0;
    let job = texts::job(content, width, k, fonts);
    let shift = match content.align {
        TextAlign::Left => 0.0,
        TextAlign::Center => 0.5,
        TextAlign::Right => 1.0,
    };
    let angle = (f.angle as f32 / 100.0).to_radians();
    let (sin, cos) = angle.sin_cos();
    let along = width * shift;
    let at = origin + vec2(f.x as f32 / 100.0 + along * cos, f.y as f32 / 100.0 + along * sin) * k;
    painter.add(egui::epaint::TextShape::new(at, painter.layout_job(job), Color32::BLACK).with_angle(angle));
}

/// Text boxes of the pages in sight, under the one being written; and what can not be shown yet.
pub fn texts(app: &App, ui: &Ui) {
    let Some(c) = &app.canvas else { return };
    let painter = ui.ctx().layer_painter(egui::LayerId::background());
    let ppp = ui.ctx().pixels_per_point();
    let k = c.view.scale / ppp;
    let origin = vec2(c.view.x, c.view.y) / ppp;
    let window = ui.ctx().content_rect();
    let editing = c.editing.as_ref().map(|e| e.text.id.as_str());
    let selected = c.notebook.selection_text_ids();
    for (page, f) in c.pages.iter().zip(&c.frames) {
        let rect = Rect::from_min_size((vec2(f.x, f.y) * k + origin).to_pos2(), vec2(f.width, f.height) * k);
        if !rect.intersects(window) {
            continue;
        }
        let painter = painter.with_clip_rect(rect.intersect(window));
        for t in page.texts.iter().filter(|t| Some(t.id.as_str()) != editing) {
            if selected.contains(&t.id) && !c.live.is_identity() {
                let moved = TextBox { frame: t.frame.transformed(c.live), content: t.content.scaled(c.live.scale()), ..t.clone() };
                draw_text(&painter, &moved, rect.min, k, &app.fonts.on_pages);
            } else {
                draw_text(&painter, t, rect.min, k, &app.fonts.on_pages);
            }
        }
    }
}

/// Writes in the box being edited, over the page.
pub fn editor(app: &mut App, ui: &mut Ui) {
    let time = app.time;
    let Some(c) = &mut app.canvas else { return };
    let Some(e) = &c.editing else { return };
    let Some(i) = c.pages.iter().position(|p| p.id == e.text.page) else {
        c.editing = None;
        return;
    };
    let ppp = ui.ctx().pixels_per_point();
    let k = c.view.scale / ppp;
    let f = c.frames[i];
    let page = (vec2(f.x, f.y) * k + vec2(c.view.x, c.view.y) / ppp).to_pos2();
    let frame = e.text.frame;
    let at = page + vec2(frame.x as f32, frame.y as f32) / 100.0 * k;
    // A new box is as wide as what is written in it, up to the edge of the page.
    let width = if e.fresh { e.room } else { frame.width as f32 / 100.0 };
    let id = egui::Id::unique("text editor");
    let fonts = app.fonts.on_pages.clone();
    let mut text = e.text.content.text.clone();
    let content = e.text.content.clone();
    let [r, g, b, _] = c.pages[i].paper.color.rgba();
    let paper = Color32::from_rgb(r, g, b);
    let format = |ui: &Ui, f: Format| ui.ctx().memory_mut(|m| m.data.insert_temp(egui::Id::unique("text format"), Some(f)));
    let mut finished = false;
    // The cursor, points of the screen, and where it is in the text.
    let mut cursor = None;
    egui::Area::new(egui::Id::unique("text area")).fixed_pos(at).order(egui::Order::Middle).show(ui.ctx(), |ui| {
        // Seen on the paper, whatever the colors around it are.
        ui.visuals_mut().text_cursor.stroke.color = crate::theme::ink_on(paper);
        ui.visuals_mut().selection.bg_fill = accent().gamma_multiply(0.35);
        // Keys of formats, before the editor takes them.
        for (key, f) in [(egui::Key::B, Format::Bold), (egui::Key::I, Format::Italic), (egui::Key::U, Format::Underline)] {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, key)) {
                format(ui, f);
            }
        }
        let mut layouter = |ui: &Ui, buf: &dyn egui::TextBuffer, _wrap: f32| {
            let shown = texts::retyped(&content, buf.as_str());
            ui.fonts_mut(|f| f.layout_job(texts::job(&shown, width, k, &fonts)))
        };
        let align = match content.align {
            TextAlign::Left => Align2::LEFT_TOP,
            TextAlign::Center => Align2::CENTER_TOP,
            TextAlign::Right => Align2::RIGHT_TOP,
        };
        let output = egui::TextEdit::multiline(&mut text)
            .id(id)
            .frame(Frame::NONE)
            .margin(Margin::ZERO)
            .desired_width((frame.width as f32 / 100.0).max(8.0) * k)
            .desired_rows(1)
            .align(align)
            .layouter(&mut layouter)
            .show(ui);
        let r = output.response.rect.expand(4.0);
        ui.painter().rect_stroke(r, 4.0, Stroke::new(1.0, accent().gamma_multiply(0.7)), egui::StrokeKind::Outside);
        if ui.memory(|m| m.focused().is_none()) && !output.response.lost_focus() {
            output.response.request_focus();
        }
        if output.response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            finished = true;
        }
        let range = output.cursor_range.map(|r| (r.secondary.index.0.min(r.primary.index.0), r.secondary.index.0.max(r.primary.index.0)));
        let rows = output.galley.rows.iter().map(|r| r.rect().width()).fold(0.0_f32, f32::max);
        let height = output.galley.rect.height();
        // A pass about to be discarded sees the same keys again in the next one.
        if ui.ctx().will_discard() {
            return;
        }
        if let Some(e) = &mut c.editing {
            if let Some(range) = range {
                e.range = range;
            }
            if let Some(r) = output.cursor_range {
                cursor = Some((output.galley.pos_from_cursor(r.primary).translate(output.galley_pos.to_vec2()), (r.primary.index.0, text.chars().count())));
            }
            if output.response.changed() {
                e.text.content = texts::retyped(&e.text.content, &text);
                e.changed = Some(time);
            }
            if e.fresh {
                e.text.frame.width = (((rows / k) + 4.0).min(e.room).max(8.0) * 100.0) as i32;
            }
            e.text.frame.height = ((height / k).max(1.0) * 100.0) as i32;
        }
    });
    if finished {
        c.finish_text(time);
    }
    // Not under the pointer that is choosing letters.
    if let Some((r, at)) = cursor.filter(|_| !ui.input(|i| i.pointer.any_down())) {
        if c.show_cursor([r.left(), r.top(), r.width(), r.height()].map(|v| v * ppp), at) {
            ui.ctx().request_repaint();
        }
    }
    let asked = ui.ctx().memory_mut(|m| m.data.remove_temp::<Option<Format>>(egui::Id::unique("text format"))).flatten();
    if let Some(f) = asked {
        apply(app, f);
    }
}

/// How the text being written, else the text selected, else what is written next looks.
fn shown_look(app: &App) -> (TextStyle, bool) {
    if let Some(c) = &app.canvas {
        if let Some(e) = &c.editing {
            let range = (e.range.0 != e.range.1).then_some(e.range);
            return (texts::look(&e.text.content, range.or(Some(e.range))), true);
        }
        if let Some(t) = c.selected_texts().first() {
            return (texts::look(&t.content, None), true);
        }
    }
    (app.config.settings.tools.text.clone(), false)
}

/// Changes the text being written (the letters selected, or all of it), else the
/// text boxes selected, else the look of what is written next.
pub fn apply(app: &mut App, format: Format) {
    let time = app.time;
    if let Format::Font(family) = &format {
        if app.fonts.use_family(family) {
            app.fonts_given = None;
        }
    }
    let tools = &mut app.config.settings.tools;
    let Some(c) = &mut app.canvas else { return };
    if let Some(e) = &mut c.editing {
        let range = (e.range.0 != e.range.1).then_some(e.range);
        e.text.content = texts::formatted(&e.text.content, range, &format);
        e.changed = Some(time);
        // In an empty box, what is written next looks so too.
        if e.text.content.text.is_empty() {
            tools.text = TextStyle::of(&e.text.content);
        }
        return;
    }
    if !c.selected_texts().is_empty() {
        c.update_texts(|t| TextBox { content: texts::formatted(&t.content, None, &format), ..t.clone() }, time);
        return;
    }
    let mut content = tools.text.content();
    content = texts::formatted(&content, None, &format);
    tools.text = TextStyle::of(&content);
}

fn toggle_button(ui: &mut Ui, text: RichText, name: &str, on: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(30.0, 38.0), Sense::click());
    let fill = if on { ui.visuals().widgets.active.weak_bg_fill } else if response.hovered() { ui.visuals().widgets.hovered.weak_bg_fill } else { Color32::TRANSPARENT };
    ui.painter().rect_filled(rect.shrink2(vec2(1.0, 5.0)), 8.0, fill);
    let galley = ui.painter().layout_no_wrap(text.text().to_owned(), FontId::proportional(16.0), ui.visuals().text_color());
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, ui.visuals().text_color());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
    response.on_hover_text(name).clicked()
}

fn font_name(font: &str) -> String {
    DESIGNS.iter().find(|d| d.0 == font).map_or_else(|| if font == "rounded" { tr("System") } else { font.to_owned() }, |d| tr(d.1))
}

/// The options of the text tool, on a line.
pub fn text_options(app: &mut App, ui: &mut Ui) {
    let (look, _) = shown_look(app);
    let mut chosen: Option<Format> = None;
    // Font.
    let name = font_name(&look.font);
    let short: String = if name.chars().count() > 14 { name.chars().take(13).chain(['…']).collect() } else { name };
    let button = ui.add(egui::Button::new(short).frame_when_inactive(false)).on_hover_text(tr("Font"));
    egui::Popup::menu(&button).gap(12.0).show(|ui| {
        ui.set_min_width(220.0);
        for (id, n) in DESIGNS {
            if ui.selectable_label(look.font == id, tr(n)).clicked() {
                chosen = Some(Format::Font(id.into()));
            }
        }
        ui.separator();
        // Written in themselves from the next frame on.
        let ready = app.fonts.has_samples();
        app.lists_fonts = true;
        egui::ScrollArea::vertical().max_height(360.0_f32.min(ui.ctx().content_rect().height() * 0.5)).show(ui, |ui| {
            ui.set_min_width(220.0);
            for (kind, families) in app.fonts.groups() {
                ui.label(RichText::new(tr(kind)).small().weak());
                for f in families {
                    let family = if ready { crate::fonts::sample(f) } else { egui::FontFamily::Proportional };
                    if ui.selectable_label(look.font == *f, RichText::new(f).family(family)).clicked() {
                        chosen = Some(Format::Font(f.clone()));
                    }
                }
            }
        });
    });
    ui.separator();
    // Size.
    if icon_button(ui, Icon::Minus, &tr("Smaller"), true, false).clicked() {
        chosen = Some(Format::Smaller);
    }
    let size = egui::Button::new(RichText::new(format!("{}", (look.size * 10.0).round() / 10.0)).monospace()).frame_when_inactive(false);
    let size = ui.add(size).on_hover_text(tr("Size"));
    egui::Popup::menu(&size).gap(12.0).show(|ui| {
        ui.set_min_width(80.0);
        for s in TEXT_SIZES {
            if ui.selectable_label((look.size - s).abs() < 0.01, format!("{s}")).clicked() {
                chosen = Some(Format::Size(s));
            }
        }
    });
    if icon_button(ui, Icon::Plus, &tr("Bigger"), true, false).clicked() {
        chosen = Some(Format::Bigger);
    }
    ui.separator();
    // Style.
    for (letter, name, on, f) in [
        (RichText::new("B").strong(), "Bold", look.bold, Format::Bold),
        (RichText::new("I").italics(), "Italic", look.italic, Format::Italic),
        (RichText::new("U").underline(), "Underline", look.underline, Format::Underline),
        (RichText::new("S").strikethrough(), "Strikethrough", look.strike, Format::Strike),
    ] {
        if toggle_button(ui, letter, &tr(name), on) {
            chosen = Some(f);
        }
    }
    ui.separator();
    // Color.
    let (rect, color) = ui.allocate_exact_size(vec2(34.0, 38.0), Sense::click());
    ui.painter().circle(rect.center(), 10.0, rgb(look.color), (1.0, ui.visuals().text_color().gamma_multiply(0.25)));
    let color = color.on_hover_text(tr("Color"));
    egui::Popup::menu(&color).gap(12.0).show(|ui| {
        ui.set_min_width(170.0);
        for (c, n) in TEXT_COLORS {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 8.0, rgb(c));
                if ui.selectable_label(look.color & 0xFFFFFF00 == c & 0xFFFFFF00, tr(n)).clicked() {
                    chosen = Some(Format::Color(c));
                }
            });
        }
    });
    // Alignment and spacing.
    let icon = match look.align {
        TextAlign::Left => Icon::AlignLeft,
        TextAlign::Center => Icon::AlignCenter,
        TextAlign::Right => Icon::AlignRight,
    };
    let align = icon_button(ui, icon, &tr("Alignment"), true, false);
    egui::Popup::menu(&align).gap(12.0).show(|ui| {
        ui.set_min_width(160.0);
        ui.label(RichText::new(tr("Alignment")).small().weak());
        for (a, n) in [(TextAlign::Left, "Left"), (TextAlign::Center, "Center"), (TextAlign::Right, "Right")] {
            if ui.selectable_label(look.align == a, tr(n)).clicked() {
                chosen = Some(Format::Align(a));
            }
        }
        ui.separator();
        ui.label(RichText::new(tr("Line Spacing")).small().weak());
        for s in SPACINGS {
            let name = if s == 1.0 { tr("Single") } else if s == 2.0 { tr("Double") } else { format!("{s}") };
            if ui.selectable_label((look.spacing - s).abs() < 0.005, name).clicked() {
                chosen = Some(Format::Spacing(s));
            }
        }
    });
    if let Some(f) = chosen {
        apply(app, f);
    }
}

// MARK: - Selection

fn rect_of(px: [f32; 4], ppp: f32) -> Rect {
    Rect::from_min_size(pos2(px[0], px[1]) / ppp, vec2(px[2], px[3]) / ppp)
}

/// Cut, copy, duplicate, delete and colors, above what is selected.
pub fn selection_bar(app: &mut App, ui: &mut Ui) {
    let time = app.time;
    let Some(c) = &app.canvas else { return };
    if c.is_busy() || app.menu.is_some() {
        return;
    }
    let Some(frame) = c.selection_frame() else { return };
    let has_text = !c.selected_texts().is_empty();
    let ppp = ui.ctx().pixels_per_point();
    let r = rect_of(frame, ppp);
    let window = ui.ctx().content_rect();
    let width = (if has_text { 420.0_f32 } else { 380.0 }).min(window.width() - 16.0);
    let x = r.center().x.min(window.right() - width / 2.0 - 8.0).max(window.left() + width / 2.0 + 8.0);
    // Above the handle that turns the selection, else below the selection.
    let y = if r.top() > app.bar_height + 110.0 { r.top() - 94.0 } else { (r.bottom() + 10.0).min(window.bottom() - 54.0) };
    let mut action: Option<&str> = None;
    let mut color = None;
    egui::Area::new(egui::Id::unique("selection bar")).fixed_pos(pos2(x - width / 2.0, y)).order(egui::Order::Middle).show(ui.ctx(), |ui| {
        bubble(ui).show(ui, |ui| {
            crate::ui::fitting(ui, "selection", width - 20.0, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (icon, name, id) in [(Icon::Scissors, "Cut", "cut"), (Icon::Copy, "Copy", "copy"), (Icon::Duplicate, "Duplicate", "duplicate"), (Icon::Trash, "Delete", "delete")] {
                    if icon_button(ui, icon, &tr(name), true, false).clicked() {
                        action = Some(id);
                    }
                }
                ui.separator();
                for &c in Kind::Pen.colors(false) {
                    let (rect, response) = ui.allocate_exact_size(vec2(28.0, 38.0), Sense::click());
                    ui.painter().circle(rect.center(), 9.0, rgb(c), (1.0, ui.visuals().text_color().gamma_multiply(0.25)));
                    if response.on_hover_text(tr("Recolor")).clicked() {
                        color = Some(c);
                    }
                }
                if has_text {
                    ui.separator();
                    let button = ui.add(egui::Button::new(RichText::new("Aa").size(16.0)).frame_when_inactive(false)).on_hover_text(tr("Text Format"));
                    egui::Popup::menu(&button).gap(12.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                        ui.horizontal(|ui| text_options(app, ui));
                    });
                }
            });
        });
    });
    let Some(c) = &mut app.canvas else { return };
    if let Some(color) = color {
        c.recolor(color, time);
    }
    match action {
        Some("cut") => {
            let json = c.copy();
            c.delete_selection(time, true);
            app.copied(json);
        }
        Some("copy") => {
            let json = c.copy();
            app.copied(json);
        }
        Some("duplicate") => c.duplicate(time),
        Some("delete") => c.delete_selection(time, false),
        _ => {}
    }
}

fn bubble(ui: &Ui) -> Frame {
    Frame::new()
        .fill(ui.visuals().window_fill)
        .stroke(ui.visuals().window_stroke)
        .shadow(egui::Shadow { offset: [0, 3], blur: 14, spread: 0, color: Color32::from_black_alpha(45) })
        .corner_radius(crate::theme::BIG_CORNER)
        .inner_margin(Margin::symmetric(10, 4))
}

// MARK: - Menu of a page

pub fn page_menu(app: &mut App, ui: &mut Ui) {
    let time = app.time;
    let (Some(menu), Some(c)) = (&app.menu, &mut app.canvas) else { return };
    let Some(page) = c.pages.get(menu.page).map(|p| p.id.clone()) else { return };
    let (at, selection) = (menu.at, menu.selection);
    let ppp = ui.ctx().pixels_per_point();
    let mut done = false;
    let mut close = false;
    let can_paste = app.clipboard.is_some() || app.cells.is_some();
    let mut pastes = false;
    let mut copied = None;
    let background = c.pages[menu.page].background.is_some();
    let count = c.pages.len();
    let one_text = c.selected_texts().len() == 1 && c.notebook.selection_count() == 1;
    let area = egui::Area::new(egui::Id::unique("page menu")).fixed_pos(at).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
        bubble(ui).inner_margin(Margin::same(6)).show(ui, |ui| {
            ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                ui.set_max_width(210.0);
                let item = |ui: &mut Ui, text: &str, enabled: bool| ui.add_enabled(enabled, egui::Button::new(tr(text)).frame_when_inactive(false)).clicked();
                if selection {
                    if item(ui, "Cut", true) {
                        copied = c.copy();
                        c.delete_selection(time, true);
                        close = true;
                    }
                    if item(ui, "Copy", true) {
                        copied = c.copy();
                        close = true;
                    }
                    if item(ui, "Duplicate", true) {
                        c.duplicate(time);
                        close = true;
                    }
                    if ui.add(egui::Button::new(RichText::new(tr("Delete")).color(red())).frame_when_inactive(false)).clicked() {
                        c.delete_selection(time, false);
                        close = true;
                    }
                    if let Some(t) = c.selected_table().cloned() {
                        ui.separator();
                        if item(ui, "Edit Table", true) {
                            c.open_table_at(at.x * ppp, at.y * ppp);
                            close = true;
                        }
                        if item(ui, "Rename…", true) {
                            c.sheet.rename = Some((t.id.clone(), t.name.clone()));
                            close = true;
                        }
                    }
                    if one_text {
                        ui.separator();
                        if item(ui, "Edit Text", true) {
                            if let Some(t) = c.selected_texts().pop() {
                                c.open_text(t);
                            }
                            close = true;
                        }
                    }
                    return;
                }
                if can_paste {
                    if item(ui, "Paste", true) {
                        pastes = true;
                        close = true;
                    }
                    ui.separator();
                }
                if background {
                    if item(ui, "Rotate Left", true) {
                        done = c.notebook.rotate_page(&page, -1, false);
                    }
                    if item(ui, "Rotate Right", true) {
                        done = c.notebook.rotate_page(&page, 1, false);
                    }
                }
                if item(ui, "Add Page After", true) {
                    c.notebook.add_page_after(Some(&page), None);
                    done = true;
                }
                if item(ui, "Duplicate Page", true) {
                    done = c.notebook.duplicate_page(&page).is_some();
                }
                if item(ui, "Delete Page", count > 1) {
                    c.delete_page(&page);
                    close = true;
                }
            });
        });
    });
    if selection && copied.is_some() {
        app.copied(copied.take());
    }
    // Taken there and then, it does not count as a click outside.
    let outside = ui.input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer();
    let Some(c) = &mut app.canvas else { return };
    if done {
        c.edited(time);
    }
    if done || close || outside {
        app.menu = None;
    }
    if pastes {
        app.paste(Some((at.x * ppp, at.y * ppp)));
    }
}

// MARK: - All pages

/// Thumbnails: a click goes there, the right button has the rest.
pub fn pages(app: &mut App, ui: &mut Ui) {
    let time = app.time;
    let ppp = ui.ctx().pixels_per_point();
    let window = ui.ctx().content_rect();
    let Some(c) = &mut app.canvas else { return };
    let current = c.shown_page();
    c.thumbnails.clear();
    app.under.clear();
    let mut go = None;
    let mut close = false;
    let mut add = false;
    egui::Area::new(egui::Id::unique("pages")).fixed_pos(window.min).order(egui::Order::Middle).show(ui.ctx(), |ui| {
        ui.set_min_size(window.size());
        ui.set_max_size(window.size());
        // Under the thumbnails, which are drawn first: the desk shows through.
        let header = Rect::from_min_size(window.min, vec2(window.width(), 58.0));
        ui.painter().rect_filled(header, 0.0, ui.visuals().panel_fill);
        ui.painter().line_segment([header.left_bottom(), header.right_bottom()], ui.visuals().widgets.noninteractive.bg_stroke);
        ui.scope_builder(egui::UiBuilder::new().max_rect(header.shrink2(vec2(16.0, 10.0))), |ui| {
            ui.horizontal_centered(|ui| {
                if ui.button(tr("Add Page")).clicked() {
                    add = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new(tr("Done")).color(on_accent())).fill(accent())).clicked() {
                        close = true;
                    }
                    ui.centered_and_justified(|ui| ui.label(RichText::new(tr("Pages")).family(crate::fonts::bold()).size(16.0)));
                });
            });
        });
        let body = Rect::from_min_max(pos2(window.left(), header.bottom()), window.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                let clip = ui.clip_rect();
                ui.add_space(20.0);
                let gap = 20.0;
                let cell = vec2(160.0, 230.0);
                let columns = (((ui.available_width() - 40.0 + gap) / (cell.x + gap)) as usize).max(1);
                let pages = c.pages.clone();
                for (row, chunk) in pages.chunks(columns).enumerate() {
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        ui.spacing_mut().item_spacing.x = gap;
                        for (j, page) in chunk.iter().enumerate() {
                            let i = row * columns + j;
                            let (rect, response) = ui.allocate_exact_size(cell, Sense::click());
                            let aspect = page.paper.width / page.paper.height.max(1.0);
                            let size = if aspect > cell.x / 200.0 { vec2(cell.x, cell.x / aspect) } else { vec2(200.0 * aspect, 200.0) };
                            let thumb = Rect::from_center_size(pos2(rect.center().x, rect.top() + 100.0), size);
                            if thumb.intersects(clip) {
                                let seen = thumb.intersect(clip);
                                c.thumbnails.push((i, [thumb.left() * ppp, thumb.top() * ppp, thumb.width() * ppp, thumb.height() * ppp], [
                                    seen.left() * ppp,
                                    seen.top() * ppp,
                                    seen.width() * ppp,
                                    seen.height() * ppp,
                                ]));
                                let k = thumb.width() / page.paper.width;
                                crate::table_ui::small(c, i, thumb.min, k, seen, ui.ctx(), &mut app.under);
                                let painter = ui.painter().with_clip_rect(seen);
                                for t in &page.texts {
                                    draw_text(&painter, t, thumb.min, k, &app.fonts.on_pages);
                                }
                            }
                            let (width, color) = if i == current { (3.0, accent()) } else { (1.0, Color32::from_gray(170)) };
                            ui.painter().rect_stroke(thumb, 4.0, (width, color), egui::StrokeKind::Outside);
                            ui.painter().text(pos2(rect.center().x, rect.bottom() - 12.0), Align2::CENTER_CENTER, i + 1, FontId::proportional(12.0), ui.visuals().weak_text_color());
                            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, (i + 1).to_string()));
                            if response.clicked() {
                                go = Some(i);
                            }
                            response.context_menu(|ui| page_actions(ui, c, i, time));
                        }
                    });
                    ui.add_space(gap);
                }
            });
        });
    });
    if add {
        let last = c.pages.last().map(|p| p.id.clone());
        c.notebook.add_page_after(last.as_deref(), None);
        c.edited(time);
    }
    if let Some(i) = go {
        c.show_page(i);
        close = true;
    }
    if close {
        c.thumbnails.clear();
        app.pages_shown = false;
    }
}

/// What can be done with page `i`, from its small picture.
pub fn page_actions(ui: &mut Ui, c: &mut Canvas, i: usize, time: f64) {
    ui.set_min_width(190.0);
    let count = c.pages.len();
    let Some(page) = c.pages.get(i) else { return };
    let (id, turns) = (page.id.clone(), page.background.is_some());
    let mut changed = false;
    if ui.button(tr("Insert Page After")).clicked() {
        c.notebook.add_page_after(Some(&id), None);
        changed = true;
    }
    if ui.button(tr("Duplicate")).clicked() {
        changed = c.notebook.duplicate_page(&id).is_some();
    }
    if turns {
        ui.menu_button(tr("Rotate"), |ui| {
            if ui.button(tr("Rotate Right")).clicked() {
                changed = c.notebook.rotate_page(&id, 1, false);
            }
            if ui.button(tr("Rotate Left")).clicked() {
                changed = c.notebook.rotate_page(&id, -1, false);
            }
        });
    }
    if i > 0 && ui.button(tr("Move Earlier")).clicked() {
        changed = c.notebook.move_page(&id, i - 1);
    }
    if i + 1 < count && ui.button(tr("Move Later")).clicked() {
        changed = c.notebook.move_page(&id, i + 1);
    }
    if count > 1 && ui.button(RichText::new(tr("Delete")).color(red())).clicked() {
        c.delete_page(&id);
        ui.close();
    }
    if changed {
        c.edited(time);
        ui.close();
    }
}

/// Adds a page after the one in the middle of the window, and goes there.
pub fn add_page(c: &mut Canvas, time: f64) {
    let i = c.shown_page();
    let after = c.pages.get(i).map(|p| p.id.clone());
    c.notebook.add_page_after(after.as_deref(), None);
    c.edited(time);
    c.show_page(i + 1);
}

// MARK: - Paper

fn default_spacing(template: notation_core::PageTemplate, landscape: bool) -> f32 {
    use notation_core::PageTemplate as T;
    match template {
        T::Lined => 26.0,
        // About twenty squares a column, whatever the paper.
        T::Genkoyoshi => {
            if landscape {
                25.0
            } else {
                38.0
            }
        }
        T::Vertical => 34.0,
        _ => 20.0,
    }
}

/// Template, size, orientation, color and ruling of a page, or of all of them.
pub fn paper_sheet(app: &mut App, ui: &mut Ui) {
    let time = app.time;
    let Some(id) = app.paper_sheet.clone() else { return };
    let Some(c) = &mut app.canvas else { return };
    let Some(page) = c.pages.iter().find(|p| p.id == id).cloned() else {
        app.paper_sheet = None;
        return;
    };
    let ctx = ui.ctx().clone();
    let paper = page.paper;
    let landscape = paper.width > paper.height;
    let mut new = paper;
    let mut template = page.template;
    let mut close = false;
    let mut all = false;
    let modal = egui::Modal::new(egui::Id::unique("paper")).frame(sheet_frame(&ctx)).show(&ctx, |ui| {
        ui.set_width(520.0_f32.min(ctx.content_rect().width() - 40.0));
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(egui::Button::new(RichText::new(tr("Done")).color(on_accent())).fill(accent())).clicked() {
                    close = true;
                }
                ui.centered_and_justified(|ui| ui.label(RichText::new(tr("Paper")).family(crate::fonts::bold())));
            });
        });
        ui.add_space(8.0);
        crate::settings::sheet_body(ui, |ui| {
            ui.label(RichText::new(tr("Template")).small().weak());
            egui::ScrollArea::horizontal().id_salt("templates").show(ui, |ui| ui.horizontal(|ui| {
                for (t, name) in TEMPLATES {
                    let (rect, response) = ui.allocate_exact_size(vec2(78.0, 128.0), Sense::click());
                    let r = Rect::from_min_size(rect.min + vec2(4.0, 4.0), vec2(70.0, 99.0));
                    ui.painter().rect_filled(r, 3.0, rgb(screen_paper(&page, crate::theme::now().sepia).color.0));
                    template_drawing(ui, r, t);
                    let (w, color) = if template == t { (3.0, accent()) } else { (1.0, Color32::from_gray(190)) };
                    ui.painter().rect_stroke(r, 4.0, (w, color), egui::StrokeKind::Outside);
                    ui.painter().text(pos2(rect.center().x, r.bottom() + 14.0), Align2::CENTER_CENTER, tr(name), FontId::proportional(11.0), ui.visuals().text_color());
                    if response.clicked() {
                        template = t;
                    }
                }
            }));
            let default = default_spacing(template, landscape);
            ui.add_enabled_ui(template != notation_core::PageTemplate::Blank, |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("Spacing"));
                    let mut v = if paper.spacing == 0.0 { default } else { paper.spacing };
                    let label = if paper.spacing == 0.0 { tr("Default") } else { tr_count("%lld pt", paper.spacing as usize) };
                    if ui.add(egui::Slider::new(&mut v, 8.0..=60.0).show_value(false)).changed() {
                        new.spacing = if (v - default).abs() < 0.5 { 0.0 } else { v.round() };
                    }
                    ui.label(RichText::new(label).small().weak());
                });
            });
            ui.add_space(8.0);
            ui.label(RichText::new(tr("Size")).small().weak());
            ui.horizontal(|ui| {
                let (short, long) = (paper.width.min(paper.height), paper.width.max(paper.height));
                let matching = SIZES.iter().find(|s| (s.1 - short).abs() < 1.0 && (s.2 - long).abs() < 1.0);
                let shown = matching.map_or_else(|| format!("{} × {} pt", paper.width as i32, paper.height as i32), |s| size_name(s.0));
                egui::ComboBox::from_id_salt("paper size").selected_text(shown).show_ui(ui, |ui| {
                    for (name, w, h) in SIZES {
                        if ui.selectable_label(matching.is_some_and(|m| m.0 == name), size_name(name)).clicked() {
                            (new.width, new.height) = if landscape { (h, w) } else { (w, h) };
                        }
                    }
                });
                ui.add_space(12.0);
                for (wide, name) in [(false, "Portrait"), (true, "Landscape")] {
                    if ui.selectable_label(landscape == wide, tr(name)).clicked() && landscape != wide {
                        (new.width, new.height) = (paper.height, paper.width);
                    }
                }
            });
            ui.add_space(8.0);
            ui.label(RichText::new(tr("Color")).small().weak());
            ui.horizontal(|ui| {
                for (c, name) in PAPERS {
                    let (rect, response) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
                    ui.painter().circle_filled(rect.center(), 15.0, rgb(c));
                    let on = paper.color.0 == c;
                    ui.painter().circle_stroke(rect.center(), 15.0, if on { (3.0, accent()) } else { (1.0, Color32::from_gray(160)) });
                    if response.on_hover_text(tr(name)).clicked() {
                        new.color = Color(c);
                    }
                }
            });
            ui.add_space(12.0);
            if ui.button(tr("Apply to All Pages")).clicked() {
                all = true;
            }
        });
    });
    let mut changed = false;
    if template != page.template {
        changed |= c.notebook.set_page_template(&id, template);
    }
    if new != paper {
        changed |= c.notebook.set_paper(Some(&id), new);
    }
    if all {
        c.notebook.begin_group();
        changed |= c.notebook.set_paper(None, paper);
        for p in c.pages.clone() {
            changed |= c.notebook.set_page_template(&p.id, page.template);
        }
        c.notebook.end_group();
    }
    if changed {
        c.edited(time);
    }
    if close || modal.should_close() {
        app.paper_sheet = None;
    }
}
