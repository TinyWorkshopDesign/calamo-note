//! What is on screen besides the pages: the list of notebooks, and the bar over one.

use crate::app::App;
use crate::config;
use crate::icons::{self, Icon};
use crate::lang::tr;
use crate::library::Entry;
use crate::settings;
use crate::tools::{KINDS, Kind, PENS, Tools};
use egui::{Align2, Color32, FontId, Frame, Margin, Rect, Response, RichText, Sense, Stroke, Ui, Vec2, pos2, vec2};
use notation_core::text::TextAlign;
use std::path::PathBuf;

pub const ACCENT: Color32 = Color32::from_rgb(0x0A, 0x84, 0xFF);
/// Width of a cover, points.

pub fn set_style(ctx: &egui::Context) {
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        ctx.style_mut_of(theme, |s| {
            for (style, size) in [(egui::TextStyle::Body, 15.0), (egui::TextStyle::Button, 15.0), (egui::TextStyle::Small, 12.0), (egui::TextStyle::Heading, 26.0)] {
                s.text_styles.insert(style, FontId::proportional(size));
            }
            s.spacing.item_spacing = vec2(8.0, 6.0);
            s.spacing.button_padding = vec2(12.0, 7.0);
            s.spacing.interact_size.y = 32.0;
            s.interaction.selectable_labels = false;
            let v = &mut s.visuals;
            let text = Color32::from_gray(if theme == egui::Theme::Dark { 235 } else { 25 });
            for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
                w.fg_stroke.color = text;
            }
            v.widgets.active.weak_bg_fill = Color32::from_gray(if theme == egui::Theme::Dark { 62 } else { 212 });
            v.selection.bg_fill = ACCENT;
            v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
            for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
                w.corner_radius = 9.into();
                w.expansion = 0.0;
            }
        });
    }
}

pub fn title(e: &Entry) -> String {
    if e.info.title.is_empty() { tr("Untitled") } else { e.info.title.clone() }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    if app.canvas.is_some() {
        notebook(app, ui);
    } else if app.config.settings.library.is_none() {
        welcome(app, ui);
    } else {
        crate::library_ui::show(app, ui);
    }
    crate::dialogs::show(app, ui.ctx());
    settings::show(app, ui);
    if let Some(error) = app.error.clone().or(app.canvas.as_ref().and_then(|c| c.error.clone())) {
        egui::Area::new(egui::Id::unique("error")).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -24.0)).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
            bubble(ui).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(error);
                    if ui.button(tr("OK")).clicked() {
                        app.error = None;
                        if let Some(c) = &mut app.canvas {
                            c.error = None;
                        }
                    }
                });
            });
        });
    }
}

fn bubble(ui: &Ui) -> Frame {
    Frame::new()
        .fill(ui.visuals().window_fill)
        .stroke(ui.visuals().window_stroke)
        .shadow(egui::Shadow { offset: [0, 3], blur: 14, spread: 0, color: Color32::from_black_alpha(45) })
        .corner_radius(16)
        .inner_margin(Margin::symmetric(10, 6))
}

/// A line of text, cut where the room ends.
pub fn line(ui: &Ui, at: egui::Pos2, width: f32, text: &str, font: FontId, color: Color32) {
    let mut job = egui::text::LayoutJob::simple(text.into(), font, color, width);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(at, galley, color);
}

/// A square button with a drawing.
pub fn icon_button(ui: &mut Ui, icon: Icon, name: &str, enabled: bool, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(38.0), if enabled { Sense::click() } else { Sense::hover() });
    let color = if selected { Color32::WHITE } else { ui.visuals().text_color() };
    if selected {
        ui.painter().rect_filled(rect, 10.0, ACCENT);
    } else if enabled && response.hovered() {
        ui.painter().rect_filled(rect, 10.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    icons::draw(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(22.0)), icon, if enabled { color } else { color.gamma_multiply(0.3) });
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    response.on_hover_text(name)
}

// MARK: - Where the notebooks are

pub fn typed_path(text: &str) -> PathBuf {
    match text.trim().strip_prefix("~/") {
        Some(rest) => config::home().join(rest),
        None => PathBuf::from(text.trim()),
    }
}

fn welcome(app: &mut App, ui: &mut Ui) {
    egui::CentralPanel::default().show(ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.25);
            ui.label(RichText::new("Notation").heading().family(crate::fonts::bold()));
            ui.add_space(12.0);
            ui.label(tr("Where are your notebooks?"));
            ui.label(RichText::new(tr("Choose the folder they are kept in on your other devices, or a new one.")).small().weak());
            ui.add_space(12.0);
            let field = ui.add(egui::TextEdit::singleline(&mut app.typed_library).desired_width(360.0).margin(Margin::symmetric(10, 8)));
            ui.add_space(12.0);
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let path = typed_path(&app.typed_library);
            if ui.add_enabled(path.is_absolute(), egui::Button::selectable(true, tr("Use This Folder"))).clicked() || enter && path.is_absolute() {
                app.use_library(&path);
            }
            if cfg!(target_os = "linux") && ui.button(tr("Choose Folder…")).clicked() {
                pick_folder(app, ui);
            }
        });
    });
}

/// Opens the dialog of the system, on those where it can be opened beside the window.
pub fn pick_folder(app: &App, ui: &Ui) {
    #[cfg(target_os = "linux")]
    {
        let (chosen, ctx) = (app.chosen.0.clone(), ui.ctx().clone());
        std::thread::spawn(move || {
            if let Some(path) = rfd::FileDialog::new().pick_folder() {
                let _ = chosen.send(path);
                ctx.request_repaint();
            }
        });
    }
    #[cfg(not(target_os = "linux"))]
    let _ = app;
}

// MARK: - List

pub fn color_of(hex: &str) -> Color32 {
    u32::from_str_radix(hex.trim_start_matches('#'), 16).map_or(ACCENT, |c| Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8))
}

// MARK: - Notebook

fn notebook(app: &mut App, ui: &mut Ui) {
    texts(app, ui);
    let mut leaves = false;
    let window = ui.ctx().content_rect();
    let bar = egui::Area::new(egui::Id::unique("bar")).anchor(Align2::CENTER_TOP, vec2(0.0, 10.0)).order(egui::Order::Middle).show(ui.ctx(), |ui| {
        bubble(ui).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                leaves = icon_button(ui, Icon::Back, &tr("Notebooks"), true, false).clicked();
                name(app, ui);
                ui.separator();
                tools(app, ui, window.width() > 700.0);
                ui.separator();
                let (undo, redo) = app.canvas.as_ref().map_or((false, false), |c| (c.notebook.can_undo(), c.notebook.can_redo()));
                let time = app.time;
                for (icon, text, enabled, back) in [(Icon::Undo, "Undo", undo, true), (Icon::Redo, "Redo", redo, false)] {
                    if icon_button(ui, icon, &tr(text), enabled, false).clicked() {
                        app.canvas.as_mut().into_iter().for_each(|c| c.undo(back, time));
                    }
                }
                ui.separator();
                more(app, ui);
            });
        });
    });
    app.bar_height = bar.response.rect.bottom();
    status(app, ui);
    page_menu(app, ui);
    if leaves {
        app.close();
    }
}

/// The menu of the notebook: renaming it, and how pens, the mouse and fingers write.
fn more(app: &mut App, ui: &mut Ui) {
    let button = icon_button(ui, Icon::Ellipsis, &tr("More"), true, false);
    let mut renames = false;
    egui::Popup::menu(&button).gap(12.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_width(300.0);
        if ui.add(egui::Button::new(tr("Rename…")).frame_when_inactive(false)).clicked() {
            renames = true;
            ui.close();
        }
        ui.separator();
        ui.label(RichText::new(tr("Drawing")).small().weak());
        let d = &mut app.config.settings.drawing;
        for (on, name, note) in [
            (&mut d.shapes, "Shape Recognition", "Hold the pointer still to straighten lines and shapes"),
            (&mut d.hover, "Hover Preview", "Show the tool tip under the pointer"),
            (&mut d.finger_draws, "Draw with Finger", "Scroll and zoom with two fingers"),
            (&mut d.auto_deselect_eraser, "Auto-Deselect Eraser", "Back to the last pen after erasing"),
        ] {
            toggle(ui, on, &tr(name), &tr(note));
        }
    });
    if renames {
        app.renaming = app.canvas.as_ref().map(|c| c.title.clone());
        ui.ctx().memory_mut(|m| m.data.insert_temp(egui::Id::unique("rename now"), true));
    }
}

/// A choice that is on or off, with what it does under its name.
fn toggle(ui: &mut Ui, on: &mut bool, name: &str, note: &str) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 8.0, ui.visuals().widgets.hovered.weak_bg_fill.gamma_multiply(0.6));
    }
    if response.clicked() {
        *on = !*on;
    }
    let text = ui.visuals().text_color();
    ui.painter().text(rect.left_center() + vec2(8.0, -1.0), Align2::LEFT_BOTTOM, name, FontId::proportional(15.0), text);
    line(ui, rect.left_center() + vec2(8.0, 2.0), rect.width() - 70.0, note, FontId::proportional(11.5), text.gamma_multiply(0.55));
    // A switch.
    let track = Rect::from_center_size(pos2(rect.right() - 28.0, rect.center().y), vec2(36.0, 20.0));
    let t = ui.ctx().animate_bool(response.id, *on);
    let off = ui.visuals().widgets.inactive.bg_fill;
    ui.painter().rect_filled(track, 10.0, egui::lerp(egui::Rgba::from(off)..=egui::Rgba::from(ACCENT), t));
    ui.painter().circle_filled(pos2(egui::lerp(track.left() + 10.0..=track.right() - 10.0, t), track.center().y), 8.0, Color32::WHITE);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, name));
}

fn name(app: &mut App, ui: &mut Ui) {
    let Some(c) = &mut app.canvas else { return };
    let shown = if c.title.is_empty() { tr("Untitled") } else { c.title.clone() };
    let short: String = if shown.chars().count() > 22 { shown.chars().take(21).chain(['…']).collect() } else { shown };
    let button = ui.add(egui::Button::new(RichText::new(short).family(crate::fonts::bold())).frame(false)).on_hover_text(tr("Rename"));
    // From the menu of the notebook.
    let asked = ui.ctx().memory_mut(|m| m.data.remove_temp::<bool>(egui::Id::unique("rename now"))).unwrap_or(false);
    if asked {
        egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&button));
    }
    if button.clicked() {
        app.renaming = Some(c.title.clone());
    }
    egui::Popup::menu(&button).gap(12.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        let text = app.renaming.get_or_insert_default();
        let field = ui.add(egui::TextEdit::singleline(text).hint_text(tr("Title")).desired_width(260.0).margin(Margin::symmetric(10, 8)));
        if button.clicked() || asked {
            field.request_focus();
        }
        if field.changed() {
            c.notebook.set_title(text.trim());
            c.edited(app.time);
        }
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            ui.close();
        }
    });
}

/// In narrow windows (not `wide`) colors and sizes are in the menu of the tool.
fn tools(app: &mut App, ui: &mut Ui, wide: bool) {
    let tools = &mut app.config.settings.tools;
    for kind in KINDS {
        let icon = match kind {
            Kind::Pen => Icon::Pen,
            Kind::Pencil => Icon::Pencil,
            Kind::Highlighter => Icon::Highlighter,
            Kind::Eraser => Icon::Eraser,
        };
        let was = tools.kind == kind;
        let button = icon_button(ui, icon, &tr(kind.name()), true, was);
        if button.clicked() {
            tools.choose(kind);
        }
        // Touched again, it shows what else there is.
        if (matches!(kind, Kind::Pen | Kind::Eraser) || !wide) && was {
            egui::Popup::menu(&button).gap(12.0).show(|ui| {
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
    if wide {
        ui.separator();
        colors(tools, ui);
        if !tools.kind.colors().is_empty() {
            ui.separator();
        }
        sizes(tools, ui);
    }
}

fn colors(tools: &mut Tools, ui: &mut Ui) {
    let kind = tools.kind;
    for (i, c) in kind.colors().iter().enumerate() {
        let selected = tools.choice(kind).color == i;
        let (rect, response) = ui.allocate_exact_size(vec2(30.0, 38.0), Sense::click());
        let [r, g, b, _] = c.to_be_bytes();
        ui.painter().circle(rect.center(), 10.0, Color32::from_rgb(r, g, b), (1.0, ui.visuals().text_color().gamma_multiply(0.25)));
        if selected {
            ui.painter().circle_stroke(rect.center(), 13.5, (2.0, ACCENT));
        }
        if response.clicked() {
            tools.choice(kind).color = i;
        }
    }
}

fn sizes(tools: &mut Tools, ui: &mut Ui) {
    let kind = tools.kind;
    for i in 0..3 {
        let selected = tools.choice(kind).size == i;
        let (rect, response) = ui.allocate_exact_size(vec2(32.0, 38.0), Sense::click());
        if selected {
            ui.painter().rect_filled(rect.shrink2(vec2(1.0, 3.0)), 9.0, ACCENT.gamma_multiply(0.22));
        }
        ui.painter().circle_filled(rect.center(), 2.5 + 2.6 * i as f32, ui.visuals().text_color());
        if response.clicked() {
            tools.choice(kind).size = i;
        }
    }
}

/// Page and zoom, in a corner.
fn status(app: &mut App, ui: &mut Ui) {
    let Some(c) = &mut app.canvas else { return };
    egui::Area::new(egui::Id::unique("status")).anchor(Align2::RIGHT_BOTTOM, vec2(-14.0, -14.0)).order(egui::Order::Middle).show(ui.ctx(), |ui| {
        bubble(ui).inner_margin(Margin::symmetric(4, 0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.label(RichText::new(format!("  {} / {}   ", c.shown_page() + 1, c.pages.len())).small());
                let zoom = RichText::new(format!("{:.0}%", c.zoom() * 100.0)).small();
                if ui.add(egui::Button::new(zoom).frame(false)).clicked() {
                    c.show_whole_width();
                }
            });
        });
    });
}

fn page_menu(app: &mut App, ui: &mut Ui) {
    let (Some(menu), Some(c)) = (&app.menu, &mut app.canvas) else { return };
    let Some(page) = c.pages.get(menu.page).map(|p| p.id.clone()) else { return };
    let mut done = false;
    egui::Area::new(egui::Id::unique("page menu")).fixed_pos(menu.at).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
        bubble(ui).show(ui, |ui| {
            ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                ui.set_max_width(210.0);
                let mut item = |text: &str, enabled: bool| ui.add_enabled(enabled, egui::Button::new(tr(text)).frame_when_inactive(false)).clicked();
                if item("Rotate Left", true) {
                    done = c.notebook.rotate_page(&page, -1, false);
                }
                if item("Rotate Right", true) {
                    done = c.notebook.rotate_page(&page, 1, false);
                }
                if item("Add Page After", true) {
                    c.notebook.add_page_after(Some(&page), None);
                    done = true;
                }
                if item("Delete Page", c.pages.len() > 1) {
                    done = c.notebook.delete_page(&page);
                }
            });
        });
    });
    if done {
        c.edited(app.time);
        app.menu = None;
    }
}

/// Text boxes, to be read; and what can not be shown yet.
fn texts(app: &App, ui: &Ui) {
    let Some(c) = &app.canvas else { return };
    let painter = ui.ctx().layer_painter(egui::LayerId::background());
    let k = c.view.scale / ui.ctx().pixels_per_point();
    let origin = vec2(c.view.x, c.view.y) / ui.ctx().pixels_per_point();
    let window = ui.ctx().content_rect();
    for (page, f) in c.pages.iter().zip(&c.frames) {
        let rect = Rect::from_min_size((vec2(f.x, f.y) * k + origin).to_pos2(), vec2(f.width, f.height) * k);
        if !rect.intersects(window) {
            continue;
        }
        let painter = painter.with_clip_rect(rect.intersect(window));
        if page.background.is_some() {
            painter.text(rect.center_top() + vec2(0.0, 14.0 * k), Align2::CENTER_CENTER, tr("The document under this page is not shown here yet."), FontId::proportional(11.0 * k), Color32::GRAY);
        }
        for t in &page.texts {
            let (f, text) = (&t.frame, &t.content);
            let family = match text.font.as_str() {
                "serif" => crate::fonts::serif(),
                "monospaced" => egui::FontFamily::Monospace,
                _ if text.bold => crate::fonts::sans_bold(),
                _ => crate::fonts::sans(),
            };
            let [r, g, b, a] = text.color.rgba();
            let size = text.size as f32 / 100.0 * k;
            let mut job = egui::text::LayoutJob::simple(text.text.clone(), FontId::new(size, family), Color32::from_rgba_unmultiplied(r, g, b, a), f.width as f32 / 100.0 * k);
            let (align, shift) = match text.align {
                TextAlign::Left => (egui::Align::Min, 0.0),
                TextAlign::Center => (egui::Align::Center, 0.5),
                TextAlign::Right => (egui::Align::Max, 1.0),
            };
            job.halign = align;
            let angle = (f.angle as f32 / 100.0).to_radians();
            let (sin, cos) = angle.sin_cos();
            let along = f.width as f32 / 100.0 * shift;
            let at = rect.min + vec2(f.x as f32 / 100.0 + along * cos, f.y as f32 / 100.0 + along * sin) * k;
            painter.add(egui::epaint::TextShape::new(at, painter.layout_job(job), Color32::BLACK).with_angle(angle));
        }
    }
}
