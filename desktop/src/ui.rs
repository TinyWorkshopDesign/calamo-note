//! What is on screen besides the pages: the list of notebooks, and the bar over one.

use crate::app::App;
use crate::config;
use crate::icons::{self, Icon};
use crate::lang::{tr, tr_args};
use crate::page_ui;
use crate::library::Entry;
use crate::settings;
use crate::theme::{BIG_CORNER, CORNER, accent, on_accent};
use egui::{Align2, Color32, FontId, Frame, Margin, Rect, Response, RichText, Sense, Ui, Vec2, pos2, vec2};
use std::path::PathBuf;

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
    if let Some(working) = app.working {
        egui::Modal::new(egui::Id::unique("working")).frame(settings::sheet_frame(ui.ctx())).show(ui.ctx(), |ui| {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr(working));
            });
        });
    }
    if let Some(error) = app.error.clone().or(app.canvas.as_ref().and_then(|c| c.error.clone())) {
        egui::Area::new(egui::Id::unique("error")).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -24.0)).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
            bubble(ui).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr(&error)); // Errors of the core come as they are in the code.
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

pub fn bubble(ui: &Ui) -> Frame {
    Frame::new()
        .fill(ui.visuals().window_fill)
        .stroke(ui.visuals().window_stroke)
        .shadow(egui::Shadow { offset: [0, 3], blur: 14, spread: 0, color: Color32::from_black_alpha(45) })
        .corner_radius(BIG_CORNER)
        .inner_margin(Margin::symmetric(10, 6))
}

/// A line of text, cut where the room ends.
pub fn line(ui: &Ui, at: egui::Pos2, width: f32, text: &str, font: FontId, color: Color32) {
    let mut job = egui::text::LayoutJob::simple(text.into(), font, color, width);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(at, galley, color);
}

/// A line of buttons as wide as they are, up to `width`: then it scrolls sideways.
pub fn fitting(ui: &mut Ui, id: &str, width: f32, add: impl FnOnce(&mut Ui)) {
    // Room of its own: what is around it is only as wide as it was in the last frame.
    let room = Rect::from_min_size(ui.cursor().min, vec2(width, ui.available_height()));
    ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| {
        egui::ScrollArea::horizontal().id_salt(id).max_width(width).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            ui.horizontal(add);
        });
    });
}

/// A square button with a drawing.
pub fn icon_button(ui: &mut Ui, icon: Icon, name: &str, enabled: bool, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(38.0), if enabled { Sense::click() } else { Sense::hover() });
    let color = if selected { on_accent() } else { ui.visuals().text_color() };
    if selected {
        ui.painter().rect_filled(rect, CORNER, accent());
    } else if enabled && response.hovered() {
        ui.painter().rect_filled(rect, CORNER, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    icons::draw(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(22.0)), icon, if enabled { color } else { color.gamma_multiply(0.3) });
    crate::desk::focus_ring(ui, rect, &response);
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
            ui.label(RichText::new("Calamo Note").heading().family(crate::fonts::bold()));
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
    u32::from_str_radix(hex.trim_start_matches('#'), 16).map_or(accent(), |c| Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8))
}

// MARK: - Notebook

fn notebook(app: &mut App, ui: &mut Ui) {
    if app.pages_shown {
        return page_ui::pages(app, ui);
    }
    if let Some(c) = &mut app.canvas {
        c.update_search();
    }
    crate::table_ui::tables(app, ui);
    page_ui::texts(app, ui);
    crate::table_ui::marks(app, ui);
    crate::search_ui::marks(app, ui);
    page_ui::editor(app, ui);
    crate::desk::show(app, ui);
    if app.canvas.is_none() || app.dialog.is_some() {
        return;
    }
    page_ui::selection_bar(app, ui);
    page_ui::page_menu(app, ui);
    page_ui::paper_sheet(app, ui);
    crate::table_ui::over(app, ui);
}

pub fn add_page(app: &mut App) {
    let time = app.time;
    app.canvas.as_mut().into_iter().for_each(|c| page_ui::add_page(c, time));
}

pub fn show_pages(app: &mut App) {
    let time = app.time;
    app.canvas.as_mut().into_iter().for_each(|c| {
        c.finish_text(time);
        c.close_table();
    });
    app.pages_shown = true;
}

/// The menu of the notebook: renaming it, and how pens, the mouse and fingers write.
/// `pages`: with what has no button in a narrow window.
pub fn more(app: &mut App, ui: &mut Ui, pages: bool) {
    let button = icon_button(ui, Icon::Ellipsis, &tr("More"), true, false);
    let (mut renames, mut covers) = (false, false);
    let mut adds = false;
    let mut shows = false;
    let mut finds = false;
    // None: insert a document; else export the notebook, or a page.
    let mut files: Option<Option<Option<usize>>> = None;
    egui::Popup::menu(&button).gap(12.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_width(300.0_f32.min(ui.ctx().content_rect().width() - 30.0));
        // As tall as the window at most.
        let height = (ui.ctx().content_rect().height() - app.bar_height - 40.0).max(120.0);
        egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).show(ui, |ui| {
            let time = app.time;
            if let Some(c) = &mut app.canvas {
                let i = c.shown_page().min(c.pages.len().saturating_sub(1));
                if let Some(page) = c.pages.get(i).cloned() {
                    ui.label(RichText::new(tr_args("Page %lld of %lld", &[&(i + 1).to_string(), &c.pages.len().to_string()])).small().weak());
                    if pages {
                        let finds = if c.has_text() { Some(&mut finds) } else { None };
                        for (text, asked) in [("Add Page After", Some(&mut adds)), ("All Pages", Some(&mut shows)), ("Find…", finds)] {
                            let Some(asked) = asked else { continue };
                            if ui.add(egui::Button::new(tr(text)).frame_when_inactive(false)).clicked() {
                                *asked = true;
                                ui.close();
                            }
                        }
                    }
                    let mut changed = false;
                    ui.menu_button(tr("Template"), |ui| {
                        for (t, name) in crate::dialogs::TEMPLATES {
                            if ui.selectable_label(page.template == t, tr(name)).clicked() {
                                changed = c.notebook.set_page_template(&page.id, t);
                                ui.close();
                            }
                        }
                    });
                    if ui.add(egui::Button::new(tr("Paper…")).frame_when_inactive(false)).clicked() {
                        app.paper_sheet = Some(page.id.clone());
                        ui.close();
                    }
                    if page.background.is_some() {
                        ui.menu_button(tr("Rotate"), |ui| {
                            if ui.button(tr("Rotate Right")).clicked() {
                                changed = c.notebook.rotate_page(&page.id, 1, false);
                                ui.close();
                            }
                            if ui.button(tr("Rotate Left")).clicked() {
                                changed = c.notebook.rotate_page(&page.id, -1, false);
                                ui.close();
                            }
                        });
                    }
                    if ui.add(egui::Button::new(tr("Duplicate Page")).frame_when_inactive(false)).clicked() {
                        if c.notebook.duplicate_page(&page.id).is_some() {
                            c.edited(time);
                            c.show_page(i + 1);
                        }
                        ui.close();
                    }
                    if c.pages.len() > 1 && ui.add(egui::Button::new(RichText::new(tr("Delete Page")).color(Color32::from_rgb(0xE5, 0x3B, 0x35))).frame_when_inactive(false)).clicked() {
                        c.delete_page(&page.id);
                        ui.close();
                    }
                    if changed {
                        c.edited(time);
                    }
                    ui.separator();
                }
            }
            ui.label(RichText::new(tr("Notebook")).small().weak());
            if ui.add(egui::Button::new(tr("Rename…")).frame_when_inactive(false)).clicked() {
                renames = true;
                ui.close();
            }
            if ui.add(egui::Button::new(tr("Cover…")).frame_when_inactive(false)).clicked() {
                covers = true;
                ui.close();
            }
            ui.menu_button(tr("Move Tools"), |ui| crate::desk::edges(app, ui, false));
            if cfg!(target_os = "linux") {
                let shown = app.canvas.as_ref().map_or(0, |c| c.shown_page());
                if ui.add(egui::Button::new(tr("Insert PDF…")).frame_when_inactive(false)).clicked() {
                    files = Some(None);
                    ui.close();
                }
                if ui.add(egui::Button::new(tr("Export PDF (All Pages)")).frame_when_inactive(false)).clicked() {
                    files = Some(Some(None));
                    ui.close();
                }
                if ui.add(egui::Button::new(tr_args("Export Page %lld as Image", &[&(shown + 1).to_string()])).frame_when_inactive(false)).clicked() {
                    files = Some(Some(Some(shown)));
                    ui.close();
                }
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
            ui.add(egui::Label::new(RichText::new(tr("Two-finger tap: undo · Three-finger tap: redo")).small().weak()).halign(egui::Align::Min));
        });
    });
    if renames {
        app.renaming = app.canvas.as_ref().map(|c| c.title.clone());
        ui.ctx().memory_mut(|m| m.data.insert_temp(egui::Id::unique("rename now"), true));
    }
    if covers {
        crate::desk::open_cover(app);
    }
    match files {
        Some(None) => app.ask_insert(),
        Some(Some(page)) => app.ask_export(page),
        None => {}
    }
    if finds {
        crate::search_ui::open(app);
    }
    if adds {
        add_page(app);
    }
    if shows {
        show_pages(app);
    }
}

/// A choice that is on or off, with what it does under its name.
fn toggle(ui: &mut Ui, on: &mut bool, name: &str, note: &str) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, CORNER, ui.visuals().widgets.hovered.weak_bg_fill.gamma_multiply(0.6));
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
    ui.painter().rect_filled(track, 10.0, egui::lerp(egui::Rgba::from(off)..=egui::Rgba::from(accent()), t));
    ui.painter().circle_filled(pos2(egui::lerp(track.left() + 10.0..=track.right() - 10.0, t), track.center().y), 8.0, Color32::WHITE);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, name));
}

/// The title, cut where the room ends.
pub fn name(app: &mut App, ui: &mut Ui) {
    let Some(c) = &mut app.canvas else { return };
    let shown = if c.title.is_empty() { tr("Untitled") } else { c.title.clone() };
    let button = ui.add(egui::Button::new(RichText::new(shown).family(crate::fonts::title())).frame(false).truncate()).on_hover_text(tr("Rename"));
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
