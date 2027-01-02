//! The window of the settings, opened from the list of notebooks: where the notebooks
//! are, the password of secure notes, and the fonts. Also the questions those ask.

use crate::app::App;
use crate::config::{self, AUTO_LOCK, SAME_AS_INTERFACE};
use crate::fonts::{self, DESIGNS};
use crate::icons::{self, Icon};
use crate::lang::{tr, tr_args, tr_count};
use crate::secure::{SHORTEST, State};
use crate::theme::{self, APPEARANCES, Appearance, accent, on_accent};
use crate::app_icon::{AppIcon, DRAWINGS, LOOKS};
use crate::ui::{icon_button, typed_path};
use egui::{Align, Align2, Color32, FontFamily, FontId, Frame, Layout, Margin, Rect, Response, RichText, Sense, Ui, Vec2, pos2, vec2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Screen {
    Folder,
    Secure,
    InterfaceFont,
    FolderFont,
    Icon,
    Theme,
    Updates,
}

/// What the window shows: the list of settings, or one of them on top.
#[derive(Default)]
pub struct View {
    pub stack: Vec<Screen>,
    query: String,
    typed: String,
}

impl View {
    pub fn on(screen: Screen) -> View {
        View { stack: vec![screen], ..Default::default() }
    }

    pub fn shows_secure(&self) -> bool {
        self.stack.last() == Some(&Screen::Secure)
    }

    pub fn lists_fonts(&self) -> bool {
        matches!(self.stack.last(), Some(Screen::InterfaceFont | Screen::FolderFont))
    }
}

/// Typed in the forms of secure notes.
#[derive(Default)]
pub struct PasswordForm {
    pub old: String,
    pub password: String,
    pub again: String,
    pub problem: Option<String>,
}

impl PasswordForm {
    pub fn is_ready(&self, change: bool) -> bool {
        self.password.chars().count() >= SHORTEST && self.password == self.again && (!change || !self.old.is_empty())
    }
}

pub fn show(app: &mut App, ui: &Ui) {
    let ctx = ui.ctx().clone();
    if let Some(mut view) = app.settings.take() {
        if window(app, &ctx, &mut view) {
            app.settings = Some(view);
        }
    }
    password_sheet(app, &ctx);
    unlock_sheet(app, &ctx);
    moving(app, &ctx);
}

/// A name of a font as the settings keep it.
fn font_name(choice: &str) -> String {
    match choice {
        SAME_AS_INTERFACE => tr("Same as Interface"),
        _ => DESIGNS.iter().find(|d| d.0 == choice).map_or_else(|| choice.to_owned(), |d| tr(d.1)),
    }
}

fn red() -> Color32 {
    Color32::from_rgb(0xE5, 0x3B, 0x35)
}

// MARK: - Parts

/// Rows on a card, with a title over it and a note under it.
fn section(ui: &mut Ui, header: Option<&str>, footer: Option<&str>, add: impl FnOnce(&mut Ui)) {
    if let Some(h) = header {
        ui.add_space(4.0);
        ui.label(RichText::new(h).small().weak());
    }
    Frame::new().fill(theme::now().card).corner_radius(crate::theme::BIG_CORNER).inner_margin(Margin::symmetric(6, 4)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.with_layout(Layout::top_down_justified(Align::Min), add);
    });
    if let Some(f) = footer {
        ui.add_space(2.0);
        ui.label(RichText::new(f).small().weak());
    }
    ui.add_space(14.0);
}

/// A line that can be clicked: a name, and on the right what it is set to.
fn row(ui: &mut Ui, name: &str, value: &str, family: FontFamily, chevron: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, crate::theme::CORNER, ui.visuals().widgets.hovered.weak_bg_fill.gamma_multiply(0.6));
    }
    let text = ui.visuals().text_color();
    let named = ui.painter().text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, name, FontId::proportional(15.0), text);
    let mut right = rect.right() - 10.0;
    if chevron {
        icons::draw(ui.painter(), Rect::from_center_size(pos2(right - 6.0, rect.center().y), Vec2::splat(14.0)), Icon::Chevron, text.gamma_multiply(0.4));
        right -= 20.0;
    }
    let color = text.gamma_multiply(0.6);
    let mut job = egui::text::LayoutJob::simple_singleline(value.into(), FontId::new(15.0, family), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width((right - named.right() - 12.0).max(0.0));
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(pos2(right - galley.size().x, rect.center().y - galley.size().y / 2.0), galley, color);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    response
}

/// A line with a checkmark when it is the one chosen.
fn choice_row(ui: &mut Ui, name: &str, family: FontFamily, selected: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, crate::theme::CORNER, ui.visuals().widgets.hovered.weak_bg_fill.gamma_multiply(0.6));
    }
    let text = ui.visuals().text_color();
    let mut job = egui::text::LayoutJob::simple_singleline(name.into(), FontId::new(16.0, family), text);
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 50.0);
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(pos2(rect.left() + 10.0, rect.center().y - galley.size().y / 2.0), galley, text);
    if selected {
        icons::draw(ui.painter(), Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), Vec2::splat(18.0)), Icon::Check, accent());
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, name));
    response.clicked()
}

/// A button as wide as the card, in the color of actions.
fn action(ui: &mut Ui, name: &str, enabled: bool) -> bool {
    let button = egui::Button::new(RichText::new(name).color(if enabled { accent() } else { ui.visuals().weak_text_color() })).frame_when_inactive(false);
    ui.add_enabled(enabled, button.min_size(vec2(0.0, 38.0))).clicked()
}

fn password_field(ui: &mut Ui, text: &mut String, hint: &str) -> Response {
    ui.add(egui::TextEdit::singleline(text).password(true).hint_text(hint).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8)))
}

fn primary(ui: &mut Ui, name: &str, enabled: bool) -> bool {
    let button = egui::Button::new(RichText::new(name).color(on_accent())).fill(accent());
    ui.add_enabled(enabled, button).clicked()
}

// MARK: - The window

/// False once it is closed.
fn window(app: &mut App, ctx: &egui::Context, view: &mut View) -> bool {
    let mut open = true;
    let height = (ctx.content_rect().height() - 110.0).clamp(80.0, 640.0);
    let modal = egui::Modal::new(egui::Id::unique("settings")).frame(sheet_frame(ctx)).show(ctx, |ui| {
        ui.set_width(460.0_f32.min(ctx.content_rect().width() - 40.0));
        let title = match view.stack.last() {
            None => tr("Settings"),
            Some(Screen::Folder) => tr("Notebooks Folder"),
            Some(Screen::Secure) => tr("Secure Notes"),
            Some(Screen::InterfaceFont) => tr("Interface Font"),
            Some(Screen::FolderFont) => tr("Folder Font"),
            Some(Screen::Icon) => tr("App Icon"),
            Some(Screen::Theme) => tr("Theme"),
            Some(Screen::Updates) => tr("Updates"),
        };
        ui.horizontal(|ui| {
            ui.set_height(38.0);
            let busy = app.copying.is_some();
            if !view.stack.is_empty() && icon_button(ui, Icon::Back, &tr("Settings"), !busy, false).clicked() {
                view.stack.pop();
                view.query.clear();
            }
            let rest = ui.available_rect_before_wrap();
            ui.painter().text(rest.center() - vec2((rest.left() - ui.min_rect().left()) / 2.0, 0.0), Align2::CENTER_CENTER, &title, FontId::new(16.0, fonts::bold()), ui.visuals().text_color());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add_enabled(!busy, egui::Button::new(RichText::new(tr("Done")).family(fonts::bold()).color(accent())).frame_when_inactive(false)).clicked() {
                    open = false;
                }
            });
        });
        ui.add_space(8.0);
        egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).auto_shrink([false, true]).show(ui, |ui| match view.stack.last().copied() {
            None => main(app, ui, view),
            Some(Screen::Folder) => folder(app, ui, view),
            Some(Screen::Secure) => secure_screen(app, ui),
            Some(Screen::InterfaceFont) => font_list(app, ui, view, false),
            Some(Screen::FolderFont) => font_list(app, ui, view, true),
            Some(Screen::Icon) => icon_list(app, ui),
            Some(Screen::Theme) => themes(app, ui),
            Some(Screen::Updates) => updates_screen(app, ui),
        });
    });
    let others = app.password_sheet.is_some() || app.unlock_sheet || app.moving_to.is_some() || app.copying.is_some();
    open && !(modal.should_close() && !others)
}

/// What is under the header of a sheet: it scrolls where the window is too short for it.
pub fn sheet_body(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let height = (ui.ctx().content_rect().height() - 110.0).max(80.0);
    egui::ScrollArea::vertical().id_salt("sheet").max_height(height).min_scrolled_height(height).auto_shrink([false, true]).show(ui, add);
}

pub fn sheet_frame(ctx: &egui::Context) -> Frame {
    let v = ctx.global_style().visuals.clone();
    Frame::new().fill(v.window_fill).stroke(v.window_stroke).corner_radius(crate::theme::BIG_CORNER).inner_margin(Margin::same(16)).shadow(egui::Shadow {
        offset: [0, 8],
        blur: 30,
        spread: 0,
        color: Color32::from_black_alpha(60),
    })
}

fn main(app: &mut App, ui: &mut Ui, view: &mut View) {
    let place = app.config.settings.library.as_deref().map(config::short).unwrap_or_default();
    let state = match app.secure_state() {
        State::None => tr("No password"),
        State::Locked => tr("Locked"),
        State::Unlocked => tr("Unlocked"),
    };
    section(ui, None, None, |ui| {
        if row(ui, &tr("Notebooks"), &place, FontFamily::Proportional, true).clicked() {
            view.stack.push(Screen::Folder);
        }
        if row(ui, &tr("Secure Notes"), &state, FontFamily::Proportional, true).clicked() {
            view.stack.push(Screen::Secure);
        }
    });
    section(ui, Some(&tr("Appearance")), None, |ui| {
        let look = app.config.settings.look.clone();
        let theme = APPEARANCES.iter().find(|a| a.0 == look.appearance).map_or_else(String::new, |a| tr(a.1));
        if row(ui, &tr("Theme"), &theme, FontFamily::Proportional, true).clicked() {
            view.stack.push(Screen::Theme);
        }
        let icon = look.icon;
        let name = DRAWINGS.iter().find(|d| d.0 == icon.drawing).map_or_else(String::new, |d| tr(d.1));
        if row(ui, &tr("App Icon"), &name, FontFamily::Proportional, true).clicked() {
            view.stack.push(Screen::Icon);
        }
    });
    let f = app.config.settings.fonts.clone();
    section(ui, Some(&tr("Fonts")), Some(&tr("Titles on covers have their own.")), |ui| {
        sample(ui);
        if row(ui, &tr("Interface"), &font_name(&f.interface), FontFamily::Proportional, true).clicked() {
            view.stack.push(Screen::InterfaceFont);
        }
        if row(ui, &tr("Folders"), &font_name(&f.folders), fonts::folders(), true).clicked() {
            view.stack.push(Screen::FolderFont);
        }
    });
    section(ui, None, None, |ui| {
        let value = match &app.updates.available {
            Some(rel) => tr_args("Version %@", &[&rel.version]),
            None => crate::updates::CURRENT.to_owned(),
        };
        if row(ui, &tr("Updates"), &value, FontFamily::Proportional, true).clicked() {
            view.stack.push(Screen::Updates);
        }
    });
}

/// Automatic and manual update checks.
fn updates_screen(app: &mut App, ui: &mut Ui) {
    let available = app.updates.available.clone();
    let checking = app.updates.checking;
    let error = app.updates.error.clone();
    let checked = app.config.settings.updates.last_checked > 0;
    section(ui, None, None, |ui| {
        row(ui, &tr("Current Version"), crate::updates::CURRENT, FontFamily::Proportional, false);
        ui.horizontal(|ui| {
            ui.set_height(40.0);
            ui.add_space(10.0);
            ui.label(tr("Status"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(10.0);
                if checking {
                    ui.label(tr("Checking…"));
                    ui.spinner();
                } else if let Some(rel) = &available {
                    ui.label(RichText::new(tr_args("Version %@ is available", &[&rel.version])).color(accent()));
                } else if let Some(err) = &error {
                    ui.label(RichText::new(tr(err)).color(red()));
                } else if checked {
                    ui.label(RichText::new(tr("Up to date")).color(Color32::from_rgb(0x2E, 0x9E, 0x5B)));
                } else {
                    ui.label(RichText::new("—").weak());
                }
            });
        });
        if let Some(rel) = &available {
            if action(ui, &tr("View Release"), true) {
                crate::updates::open_release(&rel.url);
            }
        }
        if action(ui, &tr("Check Now"), !checking) {
            app.check_updates(true);
        }
    });
    let note = tr("Checks GitHub once a day for a newer version. Only the version check uses the network; your notebooks stay on your devices.");
    section(ui, None, Some(&note), |ui| {
        toggle_row(ui, &tr("Check Automatically"), &mut app.config.settings.updates.automatic);
    });
}

fn toggle_row(ui: &mut Ui, name: &str, on: &mut bool) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, crate::theme::CORNER, ui.visuals().widgets.hovered.weak_bg_fill.gamma_multiply(0.6));
    }
    if response.clicked() {
        *on = !*on;
    }
    let text = ui.visuals().text_color();
    ui.painter().text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, name, FontId::proportional(15.0), text);
    let track = Rect::from_center_size(pos2(rect.right() - 28.0, rect.center().y), vec2(36.0, 20.0));
    let t = ui.ctx().animate_bool(response.id, *on);
    let off = ui.visuals().widgets.inactive.bg_fill;
    ui.painter().rect_filled(track, 10.0, egui::lerp(egui::Rgba::from(off)..=egui::Rgba::from(accent()), t));
    ui.painter().circle_filled(pos2(egui::lerp(track.left() + 10.0..=track.right() - 10.0, t), track.center().y), 8.0, Color32::WHITE);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, name));
}

/// The themes, each in its own colors.
fn themes(app: &mut App, ui: &mut Ui) {
    let columns = ((ui.available_width() / 140.0) as usize).clamp(2, 3);
    let gap = 10.0;
    let cell = vec2((ui.available_width() - gap * (columns - 1) as f32) / columns as f32, 104.0);
    ui.spacing_mut().item_spacing = Vec2::splat(gap);
    for line in APPEARANCES.chunks(columns) {
        ui.horizontal(|ui| {
            for (appearance, name) in line {
                let p = app.desktop.palette(*appearance);
                let (rect, response) = ui.allocate_exact_size(cell, Sense::click());
                let on = app.config.settings.look.appearance == *appearance;
                let card = Rect::from_min_size(rect.min, vec2(rect.width(), 78.0));
                let painter = ui.painter();
                painter.rect_filled(card, theme::BIG_CORNER, p.panel);
                let side = Rect::from_min_size(card.min, vec2(card.width() * 0.3, card.height()));
                painter.rect_filled(side, egui::CornerRadius { nw: theme::BIG_CORNER, sw: theme::BIG_CORNER, ..Default::default() }, p.sidebar);
                for (i, color) in [p.accent, p.weak, p.weak].into_iter().enumerate() {
                    painter.hline(egui::Rangef::new(side.left() + 8.0, side.right() - 8.0), side.top() + 18.0 + 12.0 * i as f32, (3.0, color));
                }
                let family = if p.sepia { fonts::serif_bold() } else { fonts::bold() };
                painter.text(pos2(side.right() + 12.0, card.top() + 12.0), Align2::LEFT_TOP, "Aa", FontId::new(20.0, family), p.text);
                if p.sepia {
                    let size = vec2(34.0, 34.0 * crate::covers::TALL);
                    crate::cover_art::winch(painter, Rect::from_min_size(card.right_center() - vec2(size.x + 10.0, size.y / 2.0), size));
                }
                painter.rect_filled(Rect::from_min_size(pos2(side.right() + 12.0, card.bottom() - 26.0), vec2(card.width() * 0.4, 14.0)), 3.0, p.accent);
                let (width, color) = if on { (3.0, accent()) } else { (1.0, if response.hovered() { accent() } else { theme::now().border }) };
                painter.rect_stroke(card, theme::BIG_CORNER, (width, color), egui::StrokeKind::Inside);
                crate::desk::focus_ring(ui, rect, &response);
                let family = if on { fonts::bold() } else { FontFamily::Proportional };
                ui.painter().text(pos2(rect.center().x, rect.bottom() - 12.0), Align2::CENTER_CENTER, tr(name), FontId::new(13.0, family), ui.visuals().text_color());
                response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, tr(name)));
                if response.clicked() {
                    app.config.settings.look.appearance = *appearance;
                }
            }
        });
    }
    ui.add_space(4.0);
    let note = match app.config.settings.look.appearance {
        Appearance::Desktop if app.desktop.theme.is_some() => tr("As the desktop, with the colors of the Omarchy theme in use."),
        Appearance::Desktop => tr("As the desktop, light or dark."),
        Appearance::Leonardo => tr("Themes change the app, not your notebooks. With Leonardo white paper looks warm on this device; exports stay white."),
        _ => String::new(),
    };
    ui.label(RichText::new(note).small().weak());
}

/// One of a few, side by side.
fn segments<T: Copy + PartialEq>(ui: &mut Ui, all: &[(T, &str)], chosen: &mut T) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
    let track = rect.shrink2(vec2(4.0, 5.0));
    ui.painter().rect_filled(track, crate::theme::CORNER, theme::now().button);
    let width = track.width() / all.len() as f32;
    for (i, (value, name)) in all.iter().enumerate() {
        let part = Rect::from_min_size(track.min + vec2(width * i as f32, 0.0), vec2(width, track.height()));
        let response = ui.interact(part, ui.scope_id().with(name), Sense::click());
        let on = *chosen == *value;
        if on {
            ui.painter().rect_filled(part.shrink(2.0), crate::theme::CORNER, accent());
        } else if response.hovered() {
            ui.painter().rect_filled(part.shrink(2.0), crate::theme::CORNER, theme::now().hover);
        }
        let name = tr(name);
        let color = if on { on_accent() } else { ui.visuals().text_color() };
        let galley = |size: f32| ui.painter().layout_no_wrap(name.clone(), FontId::proportional(size), color);
        let mut shown = galley(14.0);
        if shown.size().x > width - 12.0 {
            shown = galley((14.0 * (width - 12.0) / shown.size().x).max(9.0));
        }
        ui.painter().galley(part.center() - shown.size() / 2.0, shown, color);
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, &name));
        if response.clicked() {
            *chosen = *value;
        }
    }
}

/// The icons as they were last drawn, with what they were drawn for.
#[derive(Default)]
pub struct IconPictures {
    of: Option<(crate::app_icon::Look, theme::Palette)>,
    all: Vec<egui::TextureHandle>,
}

/// The drawings of the icon, in the look chosen.
fn icon_list(app: &mut App, ui: &mut Ui) {
    let colors = theme::now();
    let icon = &mut app.config.settings.look.icon;
    section(ui, None, None, |ui| segments(ui, &LOOKS, &mut icon.look));
    const SIDE: usize = 256;
    if app.icon_pictures.of != Some((icon.look, colors)) {
        let draw = |(drawing, name): &(_, &str)| {
            let pixels = crate::app_icon::picture(AppIcon { drawing: *drawing, look: icon.look }, SIDE, &colors).unwrap_or_else(|| vec![0; SIDE * SIDE * 4]);
            ui.ctx().load_texture(*name, egui::ColorImage::from_rgba_unmultiplied([SIDE, SIDE], &pixels), egui::TextureOptions::LINEAR)
        };
        app.icon_pictures = IconPictures { of: Some((icon.look, colors)), all: DRAWINGS.iter().map(draw).collect() };
    }
    let columns = ((ui.available_width() / 130.0) as usize).clamp(2, 4);
    let cell = vec2(ui.available_width() / columns as f32, 142.0);
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    for (row, line) in DRAWINGS.chunks(columns).enumerate() {
        ui.horizontal(|ui| {
            for (i, (drawing, name)) in line.iter().enumerate() {
                let (rect, response) = ui.allocate_exact_size(cell, Sense::click());
                let on = icon.drawing == *drawing;
                let picture = Rect::from_center_size(rect.center_top() + vec2(0.0, 56.0), Vec2::splat(92.0));
                if on || response.hovered() {
                    let color = if on { accent() } else { theme::now().border };
                    ui.painter().rect_stroke(picture.expand(5.0), 25.0, (3.0, color), egui::StrokeKind::Middle);
                }
                let texture = &app.icon_pictures.all[row * columns + i];
                ui.painter().image(texture.id(), picture, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                let name = tr(name);
                let family = if on { fonts::bold() } else { FontFamily::Proportional };
                ui.painter().text(rect.center_top() + vec2(0.0, 120.0), Align2::CENTER_CENTER, &name, FontId::new(13.0, family), ui.visuals().text_color());
                response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, &name));
                if response.clicked() {
                    icon.drawing = *drawing;
                }
            }
        });
    }
}

/// A folder as it looks in the list.
fn sample(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::hover());
    let icon = Rect::from_center_size(pos2(rect.left() + 30.0, rect.center().y), Vec2::splat(36.0));
    icons::folder(ui.painter(), icon, Color32::from_rgb(0x4a, 0x55, 0xc0), icons::FolderState::Closed);
    let text = ui.visuals().text_color();
    ui.painter().text(pos2(rect.left() + 60.0, rect.center().y - 1.0), Align2::LEFT_BOTTOM, tr("School"), FontId::new(16.0, fonts::folders_bold()), text);
    ui.painter().text(pos2(rect.left() + 60.0, rect.center().y + 3.0), Align2::LEFT_TOP, tr("2 folders · 12 notebooks"), FontId::proportional(12.0), text.gamma_multiply(0.6));
}

// MARK: - Where the notebooks are

fn folder(app: &mut App, ui: &mut Ui, view: &mut View) {
    let busy = app.copying.is_some();
    let footer = tr("Choose the same folder on your other devices, in a place that is kept in sync, to have the same notebooks on all of them.");
    section(ui, None, Some(&footer), |ui| {
        if let Some(root) = app.config.settings.library.clone() {
            let name = if root.is_dir() { config::short(&root) } else { tr_args("%@ (not available)", &[&config::short(&root)]) };
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
            let text = ui.visuals().text_color();
            icons::folder(ui.painter(), Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), Vec2::splat(20.0)), accent(), icons::FolderState::Closed);
            ui.painter().text(pos2(rect.left() + 40.0, rect.center().y), Align2::LEFT_CENTER, name, FontId::proportional(15.0), text);
            icons::draw(ui.painter(), Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), Vec2::splat(18.0)), Icon::Check, accent());
        }
        if cfg!(target_os = "linux") && action(ui, &tr("Choose Another Folder…"), !busy) {
            crate::ui::pick_folder(app, ui);
        }
    });
    section(ui, None, None, |ui| {
        if view.typed.is_empty() {
            view.typed = app.config.settings.library.as_deref().map(config::short).unwrap_or_default();
        }
        let field = ui.add_enabled(!busy, egui::TextEdit::singleline(&mut view.typed).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8)));
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let path = typed_path(&view.typed);
        if (action(ui, &tr("Use This Folder"), path.is_absolute() && !busy) || enter) && path.is_absolute() {
            app.choose_library(&path);
        }
    });
    if let Some((done, count)) = app.copying {
        section(ui, None, None, |ui| {
            ui.label(tr_args("Notebook %lld of %lld…", &[&(done + 1).min(count).to_string(), &count.to_string()]));
            ui.add(egui::ProgressBar::new(done as f32 / count.max(1) as f32).desired_height(6.0));
        });
    }
}

/// Copy the notebooks to the folder just chosen?
fn moving(app: &mut App, ctx: &egui::Context) {
    let Some((to, count)) = app.moving_to.clone() else { return };
    let name = to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| config::short(&to));

    let mut answer: Option<Option<bool>> = None;
    let modal = egui::Modal::new(egui::Id::unique("moving")).frame(sheet_frame(ctx)).show(ctx, |ui| {
        ui.set_width(360.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(tr_args("Use “%@”?", &[&name])).family(fonts::bold()).size(17.0));
            ui.add_space(6.0);
            if count.is_none() {
                ui.colored_label(ui.visuals().error_fg_color, tr("They could not be reached."));
            }
            ui.label(RichText::new(tr("A notebook that is there already is joined with yours. Those you leave stay where they are, and are shown again when you go back there.")).small());
            ui.add_space(12.0);
        });
        ui.with_layout(Layout::top_down_justified(Align::Center), |ui| {
            if let Some(n) = count {
                let notebooks = if n == 1 { tr("1 Notebook") } else { tr_count("%lld Notebooks", n) };
                if primary(ui, &tr_args("Copy %@ There", &[&notebooks]), true) {
                    answer = Some(Some(true));
                }
            }
            if ui.button(tr("Leave Them Where They Are")).clicked() {
                answer = Some(Some(false));
            }
            if ui.button(tr("Cancel")).clicked() {
                answer = Some(None);
            }
        });
    });
    match answer {
        Some(Some(copies)) => app.move_library(copies),
        Some(None) => app.moving_to = None,
        None if modal.should_close() => app.moving_to = None,
        None => {}
    }
}

// MARK: - Secure notes

fn secure_screen(app: &mut App, ui: &mut Ui) {
    match app.secure_state() {
        State::None => section(ui, None, Some(&tr("Notebooks in Secure Notes are encrypted with it, on all your devices.")), |ui| {
            if action(ui, &tr("Choose a Password…"), true) {
                app.form = Default::default();
                app.password_sheet = Some(false);
            }
        }),
        State::Locked => section(ui, None, None, |ui| unlock_form(app, ui)),
        State::Unlocked => {
            section(ui, None, None, |ui| {
                if action(ui, &tr("Change Password…"), true) {
                    app.form = Default::default();
                    app.password_sheet = Some(true);
                }
            });
            section(ui, None, None, |ui| {
                if action(ui, &tr("Lock Now"), true) {
                    app.lock();
                }
            });
        }
    }
    let clear = tr("Title, folder and cover of a secure notebook can be read also while it is locked. What is inside is encrypted, and searches do not find it.");
    let old = tr("The service that syncs your notebooks can keep the version from before a notebook was made secure, not encrypted, among the files it lets you recover: usually for 30 days.");
    let footer = clear + "\n\n" + &old + "\n\n" + &tr("Secure notes stay unlocked while you are in their list, and lock when you leave it. One opened from another place locks when you close it. With one open, the time counts from when you use another app.");
    section(ui, None, Some(&footer), |ui| {
        ui.horizontal(|ui| {
            ui.set_height(40.0);
            ui.add_space(10.0);
            ui.label(tr("Lock When Leaving the App"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let auto = &mut app.config.settings.secure.auto_lock;
                let now = AUTO_LOCK.iter().find(|a| a.0 == *auto).map_or_else(String::new, |a| tr(a.1));
                egui::ComboBox::from_id_salt("auto lock").selected_text(now).show_ui(ui, |ui| {
                    for (seconds, name) in AUTO_LOCK {
                        ui.selectable_value(auto, seconds, tr(name));
                    }
                });
            });
        });
    });
}

/// Asks for the password of the secure notes.
pub fn unlock_form(app: &mut App, ui: &mut Ui) {
    ui.vertical_centered(|ui| {
        ui.add_space(14.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::hover());
        icons::draw(ui.painter(), rect, Icon::Lock, ui.visuals().weak_text_color());
        ui.add_space(6.0);
        let count = app.library.locked.len();
        let one = app.after_unlock.as_ref().and_then(|a| app.library.closed().find(|e| e.dir == a.dir())).map(crate::ui::title);
        let what = match count {
            _ if one.is_some() => one.clone().unwrap_or_default(),
            0 => tr("No secure notebooks yet"),
            1 => tr("1 secure notebook"),
            n => tr_count("%lld secure notebooks", n),
        };
        ui.label(RichText::new(what).family(fonts::bold()));
        if matches!(app.dialog, Some(crate::dialogs::Dialog::Protect(_))) {
            ui.add_space(4.0);
            ui.label(RichText::new(tr("Give the password of your secure notes this once. From then on, this device makes notebooks secure without asking for it.")).weak());
        }
        ui.add_space(10.0);
        ui.allocate_ui_with_layout(vec2(340.0_f32.min(ui.available_width()), 36.0), Layout::right_to_left(Align::Center), |ui| {
            let ready = !app.form.password.is_empty() && !app.busy;
            let clicked = primary(ui, &tr("Unlock"), ready);
            let field = ui.add_enabled(!app.busy, egui::TextEdit::singleline(&mut app.form.password).password(true).hint_text(tr("Password")).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8)));
            if !app.busy && app.form.problem.is_none() && app.form.password.is_empty() && !ui.ctx().memory(|m| m.focused().is_some()) {
                field.request_focus();
            }
            if clicked || field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                app.unlock();
            }
        });
        if app.busy {
            ui.spinner();
        }
        if let Some(problem) = &app.form.problem {
            ui.label(RichText::new(problem).color(red()));
        }
        if count == 0 && one.is_none() && ui.add(egui::Button::new(RichText::new(tr("Choose Another Password")).small().color(accent())).frame(false)).clicked() {
            app.forget_unused_vault();
        }
        ui.add_space(14.0);
    });
}

/// Chooses the password of the secure notes, or another one.
fn password_sheet(app: &mut App, ctx: &egui::Context) {
    let Some(change) = app.password_sheet else { return };
    let mut done = None;
    let modal = egui::Modal::new(egui::Id::unique("password")).frame(sheet_frame(ctx)).show(ctx, |ui| {
        ui.set_width(400.0_f32.min(ctx.content_rect().width() - 40.0));
        ui.add_enabled_ui(!app.busy, |ui| {
            ui.horizontal(|ui| {
                if ui.button(tr("Cancel")).clicked() {
                    done = Some(false);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary(ui, &tr(if change { "Change" } else { "Set" }), app.form.is_ready(change)) {
                        done = Some(true);
                    }
                    let title = tr(if change { "Change Password" } else { "Password for Secure Notes" });
                    ui.centered_and_justified(|ui| ui.label(RichText::new(title).family(fonts::bold())));
                });
            });
            ui.add_space(12.0);
            let form = &mut app.form;
            if change {
                section(ui, None, None, |ui| {
                    password_field(ui, &mut form.old, &tr("Current Password"));
                });
            }
            let mut notes = Vec::new();
            if !form.password.is_empty() && form.password.chars().count() < SHORTEST {
                notes.push((tr_count("At least %lld characters. A few words are easier to remember, and safer.", SHORTEST), false));
            } else if !form.again.is_empty() && form.password != form.again {
                notes.push((tr("The two are not the same."), true));
            }
            section(ui, None, None, |ui| {
                password_field(ui, &mut form.password, &tr("Password"));
                password_field(ui, &mut form.again, &tr("Repeat Password"));
            });
            for (note, bad) in notes {
                ui.label(RichText::new(note).small().color(if bad { red() } else { ui.visuals().weak_text_color() }));
            }
            ui.label(RichText::new(tr("If you forget it, nobody can open your secure notes again: it is not kept anywhere, and there is no way around it.")).small().weak());
            if !change {
                ui.label(RichText::new(tr("It is asked for only to open them: notebooks are made secure with it at once.")).small().weak());
            }
            if let Some(problem) = &form.problem {
                ui.add_space(6.0);
                ui.label(RichText::new(problem).color(red()));
            }
            if app.busy {
                ui.vertical_centered(|ui| ui.spinner());
            }
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) && app.form.is_ready(change) {
                done = Some(true);
            }
        });
    });
    match done {
        Some(true) => app.set_password(change),
        Some(false) => {
            app.password_sheet = None;
            app.form = Default::default();
        }
        None if modal.should_close() && !app.busy => {
            app.password_sheet = None;
            app.form = Default::default();
        }
        None => {}
    }
}

/// Unlocks notebooks of another password, while those of this one are unlocked.
fn unlock_sheet(app: &mut App, ctx: &egui::Context) {
    if !app.unlock_sheet {
        return;
    }
    let mut cancel = false;
    let modal = egui::Modal::new(egui::Id::unique("unlock")).frame(sheet_frame(ctx)).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.horizontal(|ui| {
            cancel = ui.button(tr("Cancel")).clicked();
            ui.centered_and_justified(|ui| ui.label(RichText::new(tr("Unlock Secure Notes")).family(fonts::bold())));
        });
        unlock_form(app, ui);
    });
    if cancel || modal.should_close() && !app.busy {
        (app.unlock_sheet, app.after_unlock) = (false, None);
        app.form = Default::default();
    }
}

// MARK: - Fonts

enum Item {
    Header(String),
    Font(String),
}

/// The typefaces to choose from, each written in itself.
fn font_list(app: &mut App, ui: &mut Ui, view: &mut View, for_folders: bool) {
    ui.add(egui::TextEdit::singleline(&mut view.query).hint_text(tr("Search Fonts")).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8)));
    ui.add_space(8.0);
    let query = view.query.to_lowercase();
    let fits = |name: &str| query.is_empty() || name.to_lowercase().contains(&query);
    let mut items = Vec::new();
    if for_folders && query.is_empty() {
        items.push(Item::Font(SAME_AS_INTERFACE.into()));
    }
    items.extend(DESIGNS.iter().filter(|d| fits(&tr(d.1))).map(|d| Item::Font(d.0.into())));
    let mut group = |title: &str, list: Vec<&String>| {
        if !list.is_empty() {
            items.push(Item::Header(tr(title)));
            items.extend(list.into_iter().map(|f| Item::Font(f.clone())));
        }
    };
    for (kind, families) in app.fonts.groups() {
        group(kind, families.iter().filter(|f| fits(f)).collect());
    }
    // One chosen elsewhere, or before the list was made shorter.
    let now = &app.config.settings.fonts;
    let now = if for_folders { &now.folders } else { &now.interface };
    if query.is_empty() && *now != SAME_AS_INTERFACE && !DESIGNS.iter().any(|d| d.0 == now) && !app.fonts.lists(now) {
        items.insert(0, Item::Font(now.clone()));
    }
    let ready = app.fonts.has_samples();
    let book = &app.fonts;
    let fonts = &mut app.config.settings.fonts;
    let selected = if for_folders { &mut fonts.folders } else { &mut fonts.interface };
    let family = |choice: &str| match choice {
        _ if !ready => FontFamily::Proportional,
        c if DESIGNS.iter().any(|d| d.0 == c) || book.lists(c) => fonts::sample(c),
        _ => FontFamily::Proportional,
    };
    egui::ScrollArea::vertical().id_salt("fonts").max_height(ui.available_height().max(300.0)).auto_shrink([false, true]).show_rows(ui, 36.0, items.len(), |ui, range| {
        ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for item in &items[range] {
                match item {
                    Item::Header(h) => {
                        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
                        ui.painter().text(rect.left_bottom() + vec2(4.0, -8.0), Align2::LEFT_BOTTOM, h, FontId::proportional(12.0), ui.visuals().weak_text_color());
                    }
                    Item::Font(choice) => {
                        if choice_row(ui, &font_name(choice), family(choice), *selected == *choice) {
                            *selected = choice.clone();
                        }
                    }
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_is_long_and_repeated() {
        let mut f = PasswordForm { password: "short".into(), again: "short".into(), ..Default::default() };
        assert!(!f.is_ready(false));
        f.password = "a few words".into();
        assert!(!f.is_ready(false), "not repeated");
        f.again = "a few words".into();
        assert!(f.is_ready(false));
        assert!(!f.is_ready(true), "the present one is needed to change it");
        f.old = "before".into();
        assert!(f.is_ready(true));
    }

    #[test]
    fn fonts_have_names() {
        assert_eq!(font_name(""), "System");
        assert_eq!(font_name("Inter"), "Inter");
        assert_eq!(font_name(SAME_AS_INTERFACE), "Same as Interface");
    }
}
