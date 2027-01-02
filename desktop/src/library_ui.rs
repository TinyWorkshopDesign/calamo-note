//! The list of notebooks: the sidebar with its places and folders, what is in each, the
//! menus of notebooks and folders, and choosing several at once.

use crate::actions::{folder_item, sorted};
use crate::app::{App, Place};
use crate::config::SORTS;
use crate::covers::TALL;
use crate::dialogs::{Dialog, folder_icon};
use crate::folders::{self, MAX_DEPTH};
use crate::icons::{self, FolderState, Icon};
use crate::lang::{tr, tr_args, tr_count};
use crate::library::{Entry, Folder};
use crate::secure::State;
use crate::settings::{self, Screen};
use crate::theme::{self, accent, on_accent};
use crate::ui::{icon_button, line, title};
use egui::{Align, Align2, Color32, FontId, Frame, Layout, Margin, Rect, Response, RichText, Sense, StrokeKind, Ui, Vec2, pos2, vec2};
use std::path::PathBuf;

/// Width of a cover, and in a large window.
const CARD: f32 = 150.0;
const LARGE_CARD: f32 = 200.0;

fn red() -> Color32 {
    Color32::from_rgb(0xE5, 0x3B, 0x35)
}

#[derive(Clone)]
enum Item {
    Folder(Folder),
    Notebook(Entry),
}

impl Item {
    /// As kept in the selection.
    fn key(&self) -> String {
        match self {
            Item::Folder(f) => folder_item(&f.path),
            Item::Notebook(e) => e.dir.to_string_lossy().into_owned(),
        }
    }
}

/// What a card does in the place it is shown.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Normal,
    Secure,
    Deleted,
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let wide = ui.available_width() > 620.0;
    let window = ui.ctx().content_rect();
    if crate::desk::has_footer(window) {
        let mut themes = false;
        egui::Panel::bottom("keys").exact_size(crate::desk::FOOTER).show_separator_line(false).frame(Frame::new().fill(theme::now().sidebar)).show(ui, |ui| {
            let at = Rect::from_min_max(pos2(window.left(), window.bottom() - crate::desk::FOOTER), window.max);
            themes = crate::desk::keys(app, ui, at, &[("Ctrl F", "Search"), ("Ctrl N", "New"), ("Ctrl ,", "Settings"), ("Esc", "Notebook Library")]);
        });
        if themes {
            app.settings = Some(settings::View::on(Screen::Theme));
        }
    }
    if wide {
        let fill = ui.visuals().faint_bg_color;
        let width = (ui.available_width() * 0.2).clamp(236.0, 272.0);
        egui::Panel::left("folders").resizable(false).exact_size(width).frame(Frame::new().fill(fill).inner_margin(12)).show(ui, |ui| sidebar(app, ui));
    }
    if app.selection.is_some() {
        let fill = ui.visuals().panel_fill;
        egui::Panel::bottom("selection").frame(Frame::new().fill(fill).inner_margin(Margin::symmetric(24, 10))).show(ui, |ui| selection_bar(app, ui));
    }
    egui::CentralPanel::default().frame(Frame::new().fill(ui.visuals().panel_fill).inner_margin(Margin::symmetric(if window.width() > 1000.0 { 44 } else if wide { 24 } else { 16 }, 16))).show(ui, |ui| match app.place.clone() {
        _ if app.finding.is_some() => crate::home::search(app, ui),
        Place::Secure => secure_notes(app, ui, wide),
        Place::Deleted => deleted(app, ui, wide),
        place => items(app, ui, wide, place),
    });
    let sheets = app.settings.is_some() || app.password_sheet.is_some() || app.unlock_sheet;
    if app.busy && !sheets && app.working.is_none() {
        egui::Modal::new(egui::Id::unique("encrypting")).frame(settings::sheet_frame(ui.ctx())).show(ui.ctx(), |ui| {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("Working…"));
            });
        });
    }
}

// MARK: - Header

fn heading(ui: &mut Ui, text: &str, folder: bool) {
    let family = if folder { crate::fonts::folders_bold() } else { crate::fonts::title() };
    title_label(ui, RichText::new(text).heading().family(family));
}

/// A title, cut where the buttons on its right begin.
fn title_label(ui: &mut Ui, text: RichText) {
    let room = (ui.available_width() - ui.ctx().data(|d| d.get_temp::<f32>(tools_width())).unwrap_or(0.0) - 8.0).max(24.0);
    ui.scope(|ui| {
        ui.set_max_width(room);
        ui.add(egui::Label::new(text).truncate());
    });
}

/// Where the width of those buttons is kept from one frame to the next.
fn tools_width() -> egui::Id {
    egui::Id::unique("list tools width")
}

fn settings_button(app: &mut App, ui: &mut Ui) {
    if icon_button(ui, Icon::Gear, &tr("Settings"), true, false).clicked() {
        app.settings = Some(settings::View::default());
    }
}

/// On a narrow window, where the sidebar is not: its places in a menu.
fn places_button(app: &mut App, ui: &mut Ui) {
    let button = icon_button(ui, Icon::Books, &tr("Folders"), true, false);
    let mut go = None;
    egui::Popup::menu(&button).gap(8.0).show(|ui| {
        ui.set_min_width(220.0);
        for (place, name) in [(Place::Main, "Notebook Library"), (Place::Recents, "Recents"), (Place::Favorites, "Favorites")] {
            if ui.selectable_label(app.place == place, tr(name)).clicked() {
                go = Some(place);
            }
        }
        if !app.library.folders.is_empty() {
            ui.separator();
        }
        for f in &app.library.folders {
            let name = format!("{}{}", "    ".repeat(f.depth()), f.name());
            if ui.selectable_label(app.place == Place::Folder(f.path.clone()), RichText::new(name).family(crate::fonts::folders())).clicked() {
                go = Some(Place::Folder(f.path.clone()));
            }
        }
        ui.separator();
        for (place, name) in [(Place::Secure, "Secure Notes"), (Place::Deleted, "Recently Deleted")] {
            if ui.selectable_label(app.place == place, tr(name)).clicked() {
                go = Some(place);
            }
        }
    });
    if let Some(place) = go {
        app.go(place);
    }
}

/// How the notebooks are sorted.
fn sort_choices(app: &mut App, ui: &mut Ui) {
    ui.label(RichText::new(tr("Sort By")).small().weak());
    for (s, name) in SORTS {
        if ui.selectable_label(app.config.settings.list.sort == s, tr(name)).clicked() {
            app.config.settings.list.sort = s;
        }
    }
}

/// What is used less, in one button.
fn more_button(app: &mut App, ui: &mut Ui, selects: bool, sorts: bool) {
    let button = icon_button(ui, Icon::Ellipsis, &tr("More"), true, false);
    egui::Popup::menu(&button).gap(8.0).show(|ui| {
        ui.set_min_width(200.0);
        let plain = |ui: &mut Ui, name: &str| ui.add(egui::Button::new(tr(name)).frame_when_inactive(false)).clicked();
        if sorts {
            if cfg!(target_os = "linux") && plain(ui, "Import PDF…") {
                app.ask_import();
            }
            let parent = app.place.folder().to_owned();
            if folders::depth(&parent) < MAX_DEPTH && plain(ui, "New Folder…") {
                app.dialog = Some(Dialog::new_folder(&parent, Vec::new(), false));
            }
            ui.separator();
        }
        if selects && plain(ui, "Select") {
            app.selection = Some(Default::default());
        }
        if plain(ui, "Settings") {
            app.settings = Some(settings::View::default());
        }
        if sorts {
            ui.separator();
            sort_choices(app, ui);
        }
    });
}

/// The tools on the right of the title: adding, searching, sorting and choosing.
fn tools(app: &mut App, ui: &mut Ui, wide: bool, keys: &[String], adds: bool, extra: impl FnOnce(&mut App, &mut Ui)) {
    // With their names where the title has room too.
    let named = ui.available_width() > 640.0;
    let all = ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if let Some(selection) = &mut app.selection {
            if ui.button(RichText::new(tr("Done")).strong()).clicked() {
                app.selection = None;
            } else if !keys.is_empty() && ui.button(tr("Select All")).clicked() {
                selection.extend(keys.iter().cloned());
            }
            return;
        }
        if adds {
            let name = tr("New Notebook");
            if if named { crate::home::primary(ui, Icon::Plus, &name) } else { icon_button(ui, Icon::Plus, &name, true, false).clicked() } {
                app.new_notebook();
            }
        }
        if app.place != Place::Deleted {
            let name = tr("Search");
            if if named { crate::home::pill(ui, Icon::Search, &name, false) } else { icon_button(ui, Icon::Search, &name, true, false).clicked() } {
                app.find();
            }
        }
        more_button(app, ui, !keys.is_empty(), adds);
        if !wide {
            places_button(app, ui);
        }
        extra(app, ui);
    });
    keep_width(ui, all.response.rect.width());
}

/// The title is cut in the next frame if it has to be.
fn keep_width(ui: &Ui, width: f32) {
    let was = ui.ctx().data_mut(|d| d.get_temp::<f32>(tools_width()));
    if was != Some(width) {
        ui.ctx().data_mut(|d| d.insert_temp(tools_width(), width));
        ui.ctx().request_repaint();
    }
}

// MARK: - Places

fn items(app: &mut App, ui: &mut Ui, wide: bool, place: Place) {
    let sort = app.config.settings.list.sort;
    let (folders, notebooks): (Vec<Folder>, Vec<Entry>) = match &place {
        Place::Main => (app.recent_folders(), sorted(app.library.listed().filter(|e| e.info.folder.is_empty()).cloned().collect(), sort)),
        Place::Recents => (Vec::new(), app.recents()),
        Place::Favorites => (Vec::new(), sorted(app.library.listed().filter(|e| e.info.favorite).cloned().collect(), sort)),
        Place::Folder(path) => {
            if app.folders().get(path).is_none() && !app.loading {
                app.go(Place::Main);
                return;
            }
            let inside = app.folders().inside(path).into_iter().cloned().collect();
            (inside, sorted(app.library.listed().filter(|e| &e.info.folder == path).cloned().collect(), sort))
        }
        Place::Secure | Place::Deleted => return,
    };
    let list: Vec<Item> = folders.iter().cloned().map(Item::Folder).chain(notebooks.iter().cloned().map(Item::Notebook)).collect();
    let keys: Vec<String> = list.iter().filter(|i| place != Place::Main || matches!(i, Item::Notebook(_))).map(Item::key).collect();
    ui.horizontal(|ui| {
        match &place {
            Place::Folder(path) => breadcrumb(app, ui, path),
            Place::Recents => heading(ui, &tr("Recents"), false),
            Place::Favorites => heading(ui, &tr("Favorites"), false),
            _ => heading(ui, &tr("Notebook Library"), false),
        }
        tools(app, ui, wide, &keys, place != Place::Recents && place != Place::Favorites, |_, _| {});
    });
    ui.add_space(10.0);
    if list.is_empty() {
        let (text, note) = match (&app.library.error, &place) {
            (Some(error), _) => (tr(error), String::new()),
            (None, Place::Recents) => (tr("No Recent Notebooks"), String::new()),
            (None, Place::Favorites) => (tr("No Favorites"), tr("Choose Add to Favorites in the menu of a notebook, or drag it onto Favorites in the sidebar.")),
            (None, Place::Folder(_)) => (tr("Empty Folder"), String::new()),
            (None, _) => (tr("No Notebooks"), String::new()),
        };
        empty(ui, app.loading, &text, &note);
        return;
    }
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.add_space(6.0);
        let in_folder = matches!(place, Place::Folder(_));
        if place == Place::Main && app.selection.is_none() {
            if let Some(release) = app.updates.banner(&app.config.settings.updates.dismissed).cloned() {
                update_banner(app, ui, &release);
            }
            crate::home::resume(app, ui);
        }
        if !folders.is_empty() {
            let name = if in_folder { tr("Folders") } else { tr("Recent Folders") };
            ui.label(RichText::new(name).size(17.0).family(crate::fonts::title()));
            ui.add_space(8.0);
            let items: Vec<Item> = folders.into_iter().map(Item::Folder).collect();
            grid(app, ui, &items, Kind::Normal);
        }
        if !notebooks.is_empty() && (in_folder || place == Place::Main) {
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Notebooks")).size(17.0).family(crate::fonts::title()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let count = if in_folder { notebooks.len() } else { app.library.listed().count() };
                    ui.label(RichText::new(tr_count("%lld in total", count)).small().weak());
                });
            });
            ui.add_space(8.0);
        }
        let items: Vec<Item> = notebooks.into_iter().map(Item::Notebook).collect();
        grid(app, ui, &items, Kind::Normal);
    });
}

/// Discreet banner shown in the main library when a newer release is available.
fn update_banner(app: &mut App, ui: &mut Ui, release: &crate::updates::Release) {
    let mut dismiss = false;
    Frame::new()
        .fill(theme::now().card)
        .stroke((1.0, theme::now().border))
        .corner_radius(theme::BIG_CORNER)
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                icons::draw(ui.painter(), rect, Icon::Down, accent());
                ui.add_space(6.0);
                ui.label(RichText::new(tr_args("Version %@ is available", &[&release.version])).size(14.0).family(crate::fonts::bold()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, Icon::Close, &tr("Close"), true, false).clicked() {
                        dismiss = true;
                    }
                    let button = egui::Button::new(RichText::new(tr("View Release")).color(on_accent())).fill(accent());
                    if ui.add(button).clicked() {
                        crate::updates::open_release(&release.url);
                    }
                });
            });
        });
    ui.add_space(12.0);
    if dismiss {
        app.dismiss_update_banner();
    }
}

/// The path of a folder, each step leading back to it.
fn breadcrumb(app: &mut App, ui: &mut Ui, path: &str) {
    let steps = folders::chain(path);
    let mut go = None;
    for (i, step) in steps.iter().enumerate() {
        let last = i + 1 == steps.len();
        let text = RichText::new(folders::name(step)).heading().family(crate::fonts::folders_bold());
        if last {
            title_label(ui, text);
        } else {
            if ui.add(egui::Button::new(text.color(accent())).frame(false)).clicked() {
                go = Some(step.clone());
            }
            ui.label(RichText::new("›").heading().weak());
        }
    }
    if let Some(step) = go {
        app.go(Place::Folder(step));
    }
}

fn empty(ui: &mut Ui, loading: bool, text: &str, note: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.3);
        if loading {
            ui.spinner();
            return;
        }
        ui.label(RichText::new(text).size(20.0).family(crate::fonts::bold()).weak());
        if !note.is_empty() {
            ui.add_space(4.0);
            ui.set_max_width(420.0_f32.min(ui.available_width()));
            ui.label(RichText::new(note).weak());
        }
    });
}

fn deleted(app: &mut App, ui: &mut Ui, wide: bool) {
    let entries = app.library.deleted.clone();
    let keys: Vec<String> = entries.iter().map(|e| e.dir.to_string_lossy().into_owned()).collect();
    ui.horizontal(|ui| {
        heading(ui, &tr("Recently Deleted"), false);
        let all: Vec<PathBuf> = entries.iter().map(|e| e.dir.clone()).collect();
        tools(app, ui, wide, &keys, false, |app, ui| {
            if all.is_empty() {
                return;
            }
            if ui.button(RichText::new(tr("Delete All Now…")).color(red())).clicked() {
                app.dialog = Some(Dialog::Remove(all.clone()));
            }
            if ui.button(tr("Recover All")).clicked() {
                app.recover(&all);
            }
        });
    });
    if entries.is_empty() {
        empty(ui, app.loading, &tr("No Deleted Notebooks"), &tr("Notebooks you delete stay here for 30 days."));
        return;
    }
    ui.label(RichText::new(tr("Notebooks stay here for 30 days, then they are removed for good. Recover one to open it.")).weak());
    ui.add_space(10.0);
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.add_space(6.0);
        let items: Vec<Item> = entries.into_iter().map(Item::Notebook).collect();
        grid(app, ui, &items, Kind::Deleted);
    });
}

/// The secure notebooks: a password is chosen, then asked for, then they are listed.
fn secure_notes(app: &mut App, ui: &mut Ui, wide: bool) {
    let state = app.secure_state();
    ui.horizontal(|ui| {
        heading(ui, &tr("Secure Notes"), false);
        let all = ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            settings_button(app, ui);
            if !wide {
                places_button(app, ui);
            }
            if state == State::Unlocked {
                if icon_button(ui, Icon::LockOpen, &tr("Lock Now"), true, false).clicked() {
                    app.lock();
                }
                if icon_button(ui, Icon::Plus, &tr("New Secure Notebook"), true, false).clicked() {
                    app.create_secure();
                }
            }
        });
        keep_width(ui, all.response.rect.width());
    });
    ui.add_space(10.0);
    match state {
        State::None => {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.22);
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::hover());
                icons::draw(ui.painter(), rect, Icon::Lock, ui.visuals().weak_text_color());
                ui.add_space(8.0);
                ui.label(RichText::new(tr("No Secure Notes")).size(20.0).family(crate::fonts::bold()));
                ui.add_space(4.0);
                ui.set_max_width(420.0_f32.min(ui.available_width()));
                ui.label(RichText::new(tr("Notebooks you make secure are encrypted with a password of your choice, and stay in their folders with a padlock. They open with it.")).weak());
                ui.add_space(14.0);
                if ui.add(egui::Button::new(RichText::new(tr("Choose a Password…")).color(on_accent())).fill(accent())).clicked() {
                    app.form = Default::default();
                    app.password_sheet = Some(false);
                }
            });
        }
        State::Locked => {
            ui.add_space(ui.available_height() * 0.12);
            ui.vertical_centered(|ui| {
                ui.set_max_width(420.0_f32.min(ui.available_width()));
                settings::unlock_form(app, ui);
            });
        }
        State::Unlocked => {
            let others = app.library.locked.len();
            if others > 0 {
                Frame::new().fill(theme::now().card).corner_radius(crate::theme::BIG_CORNER).inner_margin(12).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(if others == 1 { tr("A notebook has another password.") } else { tr_count("%lld notebooks have another password.", others) });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button(tr("Unlock…")).clicked() {
                                app.form = Default::default();
                                app.unlock_sheet = true;
                            }
                        });
                    });
                });
                ui.add_space(10.0);
            }
            let entries = sorted(app.library.secure.clone(), app.config.settings.list.sort);
            if entries.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.25);
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::hover());
                    icons::draw(ui.painter(), rect, Icon::LockOpen, ui.visuals().weak_text_color());
                    ui.add_space(8.0);
                    ui.label(RichText::new(tr("No Secure Notes")).size(20.0).family(crate::fonts::bold()));
                    ui.add_space(4.0);
                    ui.set_max_width(420.0_f32.min(ui.available_width()));
                    ui.label(RichText::new(tr("Create a notebook here, or choose Make Secure in the menu of one you have.")).weak());
                    ui.add_space(14.0);
                    if ui.add(egui::Button::new(RichText::new(tr("New Secure Notebook")).color(on_accent())).fill(accent())).clicked() {
                        app.create_secure();
                    }
                });
                return;
            }
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.add_space(6.0);
                let items: Vec<Item> = entries.into_iter().map(Item::Notebook).collect();
                grid(app, ui, &items, Kind::Secure);
            });
        }
    }
}

// MARK: - Cards

fn grid(app: &mut App, ui: &mut Ui, items: &[Item], kind: Kind) {
    // In a narrow window two covers fit side by side.
    let gap = if ui.available_width() < 400.0 { 14.0 } else { 26.0 };
    let has_folders = items.iter().any(|i| matches!(i, Item::Folder(_)));
    let width = if ui.available_width() > 860.0 && !has_folders { LARGE_CARD } else { CARD };
    let columns = (((ui.available_width() + gap) / (width + gap)) as usize).max(1);
    for row in items.chunks(columns) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for item in row {
                card(app, ui, item, kind, width);
            }
        });
        ui.add_space(18.0);
    }
}

fn card(app: &mut App, ui: &mut Ui, item: &Item, kind: Kind, width: f32) {
    let art = if matches!(item, Item::Folder(_)) { width * 0.8 } else { width * TALL };
    let (rect, response) = ui.allocate_exact_size(vec2(width, art + 46.0), Sense::click());
    let key = item.key();
    // The recent folders are only a way to them.
    let selectable = !(matches!(item, Item::Folder(_)) && app.place == Place::Main);
    let chosen = app.selection.as_ref().filter(|_| selectable).map(|s| s.contains(&key));
    if response.clicked() {
        match (&mut app.selection, item) {
            (Some(_), _) if !selectable => {}
            (Some(s), _) => {
                if !s.remove(&key) {
                    s.insert(key.clone());
                }
            }
            (None, Item::Folder(f)) => app.go(Place::Folder(f.path.clone())),
            (None, Item::Notebook(e)) if kind != Kind::Deleted => app.open(&e.dir),
            (None, Item::Notebook(_)) => {}
        }
    }
    let cover = Rect::from_min_size(rect.min, vec2(width, art));
    let text = ui.visuals().text_color();
    let name = match item {
        Item::Folder(f) => f.name().to_owned(),
        Item::Notebook(e) => title(e),
    };
    if ui.is_rect_visible(rect) {
        let highlighted = response.hovered() || response.context_menu_opened() || response.has_focus();
        if highlighted || chosen == Some(true) {
            let strength = if chosen == Some(true) { 0.18 } else { 0.09 };
            ui.painter().rect_filled(rect.expand(6.0), crate::theme::CORNER, accent().gamma_multiply(strength));
        }
        let (detail, family) = match item {
            Item::Folder(f) => {
                let count = app.folders().count(&f.path, app.library.listed());
                let inside = app.folders().inside(&f.path).len();
                let state = match chosen {
                    Some(true) => FolderState::Selected,
                    _ if highlighted => FolderState::Open,
                    _ if count > 0 || inside > 0 => FolderState::Full,
                    _ => FolderState::Closed,
                };
                folder_icon(ui, cover.shrink(6.0), &f.color, &f.symbol, state);
                let detail = match (count, inside) {
                    (0, 0) => tr("Empty Folder"),
                    (1, _) => tr("1 notebook"),
                    (n, _) => tr_count("%lld notebooks", n),
                };
                (detail, crate::fonts::folders_bold())
            }
            Item::Notebook(e) => {
                app.covers.show(ui.painter(), cover, e, &name, &app.jobs, &app.fonts.on_pages);
                if e.info.favorite && kind == Kind::Normal {
                    let star = Rect::from_center_size(cover.right_bottom() - vec2(18.0, 18.0), Vec2::splat(26.0));
                    ui.painter().circle_filled(star.center(), 14.0, Color32::from_black_alpha(90));
                    icons::symbol(ui.painter(), star.shrink(5.0), "star", Color32::from_rgb(0xFF, 0xCC, 0x00));
                }
                if e.vault.is_some() {
                    crate::home::padlock(ui, cover, e.locked);
                }
                let detail = match (kind, e.info.pages.len()) {
                    (Kind::Deleted, _) => App::days_left(e),
                    _ if e.locked => tr("Secure Notebook"),
                    (_, 1) => tr("1 page"),
                    (_, n) => tr_count("%lld pages", n),
                };
                (detail, crate::fonts::bold())
            }
        };
        if chosen == Some(true) || response.has_focus() {
            ui.painter().rect_stroke(rect.expand(6.0), crate::theme::CORNER, (2.0, accent()), StrokeKind::Inside);
        }
        if let Some(on) = chosen {
            let c = cover.left_top() + vec2(16.0, 16.0);
            ui.painter().circle_filled(c, 11.0, if on { accent() } else { Color32::from_white_alpha(200) });
            ui.painter().circle_stroke(c, 11.0, (1.5, Color32::WHITE));
            if on {
                icons::draw(ui.painter(), Rect::from_center_size(c, Vec2::splat(16.0)), Icon::Check, on_accent());
            }
        }
        line(ui, pos2(rect.left(), cover.bottom() + 8.0), width, &name, FontId::new(14.0, family), text);
        line(ui, pos2(rect.left(), cover.bottom() + 27.0), width, &detail, FontId::proportional(13.0), text.gamma_multiply(0.72));
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    if app.selection.is_some() {
        return;
    }
    let menu = |app: &mut App, ui: &mut Ui| match item {
        Item::Folder(f) => folder_menu(app, ui, f),
        Item::Notebook(e) => match kind {
            Kind::Normal => notebook_menu(app, ui, e),
            Kind::Secure => secure_menu(app, ui, e),
            Kind::Deleted => deleted_menu(app, ui, e),
        },
    };
    if kind == Kind::Deleted {
        // A deleted notebook does not open: a click shows what can be done with it.
        let opens = (response.clicked() || response.secondary_clicked()).then_some(egui::SetOpenCommand::Bool(true));
        egui::Popup::menu(&response).open_memory(opens).at_pointer_fixed().show(|ui| menu(app, ui));
    } else {
        response.context_menu(|ui| menu(app, ui));
    }
}

fn item(ui: &mut Ui, name: &str) -> bool {
    ui.button(name).clicked()
}

fn destructive(ui: &mut Ui, name: &str) -> bool {
    ui.button(RichText::new(name).color(red())).clicked()
}

fn notebook_menu(app: &mut App, ui: &mut Ui, e: &Entry) {
    ui.set_min_width(200.0);
    if item(ui, &tr("Rename…")) {
        app.dialog = Some(Dialog::Rename { dir: e.dir.clone(), text: e.info.title.clone() });
    }
    if !e.locked && item(ui, &tr("Cover…")) {
        app.dialog = Some(Dialog::cover(e.clone()));
    }
    let favorite = if e.info.favorite { tr("Remove from Favorites") } else { tr("Add to Favorites") };
    if item(ui, &favorite) {
        app.set_favorite(std::slice::from_ref(&e.dir), !e.info.favorite);
    }
    let keys = vec![e.dir.to_string_lossy().into_owned()];
    move_menu(app, ui, &keys, &e.info.folder);
    if e.vault.is_some() {
        if item(ui, &tr("Remove Protection…")) {
            app.dialog = Some(Dialog::Unprotect(e.dir.clone()));
        }
    } else if item(ui, &tr("Make Secure")) {
        app.dialog = Some(Dialog::Protect(vec![e.dir.clone()]));
    }
    ui.separator();
    if destructive(ui, &tr("Delete")) {
        app.delete(std::slice::from_ref(&e.dir));
    }
}

fn secure_menu(app: &mut App, ui: &mut Ui, e: &Entry) {
    ui.set_min_width(200.0);
    if item(ui, &tr("Rename…")) {
        app.dialog = Some(Dialog::Rename { dir: e.dir.clone(), text: e.info.title.clone() });
    }
    if item(ui, &tr("Cover…")) {
        app.dialog = Some(Dialog::cover(e.clone()));
    }
    if item(ui, &tr("Remove Protection…")) {
        app.dialog = Some(Dialog::Unprotect(e.dir.clone()));
    }
    ui.separator();
    if destructive(ui, &tr("Delete")) {
        app.delete(std::slice::from_ref(&e.dir));
    }
}

fn deleted_menu(app: &mut App, ui: &mut Ui, e: &Entry) {
    ui.set_min_width(200.0);
    if item(ui, &tr("Recover")) {
        app.recover(std::slice::from_ref(&e.dir));
    }
    let folder = &e.info.folder;
    let same: Vec<PathBuf> = app.library.deleted.iter().filter(|d| !folder.is_empty() && &d.info.folder == folder).map(|d| d.dir.clone()).collect();
    if same.len() > 1 && item(ui, &tr_args("Recover All %lld in \"%@\"", &[&same.len().to_string(), folders::name(folder)])) {
        app.recover(&same);
    }
    ui.separator();
    if destructive(ui, &tr("Delete Now…")) {
        app.dialog = Some(Dialog::Remove(vec![e.dir.clone()]));
    }
}

fn folder_menu(app: &mut App, ui: &mut Ui, f: &Folder) {
    ui.set_min_width(200.0);
    if item(ui, &tr("Edit Folder…")) {
        let parent = folders::parent(&f.path).to_owned();
        app.dialog = Some(Dialog::Folder {
            path: Some(f.path.clone()),
            name: f.name().to_owned(),
            parent,
            color: f.color.clone(),
            symbol: f.symbol.clone(),
            items: Vec::new(),
            at_top: false,
        });
    }
    if folders::depth(&f.path) < MAX_DEPTH && item(ui, &tr("New Folder Inside…")) {
        app.dialog = Some(Dialog::new_folder(&f.path, Vec::new(), false));
    }
    move_menu(app, ui, &[folder_item(&f.path)], folders::parent(&f.path));
    ui.separator();
    if destructive(ui, &tr("Delete Folder")) {
        app.dialog = Some(Dialog::DeleteFolders { paths: vec![f.path.clone()], notebooks: Vec::new() });
    }
}

/// Where items of the selection can go: no folder, each folder they fit in, or a new one.
fn move_menu(app: &mut App, ui: &mut Ui, keys: &[String], now: &str) {
    let moved: Vec<Folder> = keys.iter().filter_map(|k| k.strip_prefix("folder:")).filter_map(|p| app.folders().get(p).cloned()).collect();
    let fits = |app: &App, into: &str| moved.iter().all(|f| app.folders().can_move(f, into));
    let can_new = moved.is_empty() || app.folders().can_gather(&moved.iter().collect::<Vec<_>>());
    let somewhere = !now.is_empty() && fits(app, "") || app.library.folders.iter().any(|f| f.path != now && fits(app, &f.path));
    if !can_new && !somewhere {
        return;
    }
    let mut target = None;
    let mut new_folder = false;
    ui.menu_button(tr("Move to Folder"), |ui| {
        ui.set_min_width(200.0);
        if !now.is_empty() && fits(app, "") && item(ui, &tr("No Folder")) {
            target = Some(String::new());
        }
        for f in &app.library.folders {
            if f.path == now || !fits(app, &f.path) {
                continue;
            }
            let (rect, response) = ui.allocate_exact_size(vec2(210.0, 28.0), Sense::click());
            if response.hovered() {
                ui.painter().rect_filled(rect, crate::theme::CORNER, ui.visuals().widgets.hovered.weak_bg_fill);
            }
            let left = rect.left() + 6.0 + f.depth() as f32 * 16.0;
            folder_icon(ui, Rect::from_center_size(pos2(left + 10.0, rect.center().y), Vec2::splat(18.0)), &f.color, &f.symbol, if response.hovered() { FolderState::Open } else { FolderState::Closed });
            line(ui, pos2(left + 26.0, rect.center().y - 8.0), rect.right() - left - 30.0, f.name(), FontId::new(14.0, crate::fonts::folders()), ui.visuals().text_color());
            if response.clicked() {
                target = Some(f.path.clone());
            }
        }
        if can_new {
            if somewhere {
                ui.separator();
            }
            if item(ui, &tr("New Folder…")) {
                new_folder = true;
            }
        }
    });
    if let Some(path) = target {
        app.drop_into(keys, &path);
        app.selection = None;
        ui.close();
    }
    if new_folder {
        app.dialog = Some(Dialog::new_folder("", keys.to_vec(), !moved.is_empty()));
        ui.close();
    }
}

// MARK: - Several at once

fn selection_bar(app: &mut App, ui: &mut Ui) {
    let keys: Vec<String> = app.selection.iter().flatten().cloned().collect();
    let dirs: Vec<PathBuf> = keys.iter().filter(|k| !k.starts_with("folder:")).map(PathBuf::from).collect();
    let paths: Vec<String> = keys.iter().filter_map(|k| k.strip_prefix("folder:")).map(str::to_owned).collect();
    let count = match keys.len() {
        0 => tr("Select Items"),
        1 => tr("1 Selected"),
        n => tr_count("%lld Selected", n),
    };
    let count = RichText::new(count).strong();
    let buttons = |ui: &mut Ui| {
        ui.add_enabled_ui(!keys.is_empty(), |ui| {
            if app.place == Place::Deleted {
                if destructive(ui, &tr("Delete Now…")) {
                    app.dialog = Some(Dialog::Remove(dirs.clone()));
                    app.selection = None;
                }
                if item(ui, &tr("Recover")) {
                    app.recover(&dirs);
                    app.selection = None;
                }
                return;
            }
            if destructive(ui, &tr("Delete")) {
                if paths.is_empty() {
                    app.delete(&dirs);
                    app.selection = None;
                } else {
                    app.dialog = Some(Dialog::DeleteFolders { paths: paths.clone(), notebooks: dirs.clone() });
                }
            }
            if paths.is_empty() {
                let some_clear = app.library.notebooks.iter().any(|e| dirs.contains(&e.dir));
                if some_clear && item(ui, &tr("Make Secure")) {
                    app.dialog = Some(Dialog::Protect(dirs.clone()));
                }
                let all_favorite = app.library.listed().filter(|e| dirs.contains(&e.dir)).all(|e| e.info.favorite);
                let name = if all_favorite { tr("Remove from Favorites") } else { tr("Favorite") };
                if item(ui, &name) {
                    app.set_favorite(&dirs, !all_favorite);
                    app.selection = None;
                }
            }
            // In a list of notebooks from any folder, "No Folder" is always offered.
            let now = match &app.place {
                Place::Main => String::new(),
                Place::Folder(p) => p.clone(),
                _ => "\0".into(),
            };
            if ui.layout().main_wrap {
                ui.end_row();
            }
            ui.scope(|ui| move_menu(app, ui, &keys, &now));
        });
    };
    if ui.available_width() < 560.0 {
        // Under the count, on as many lines as they take.
        ui.label(count);
        ui.horizontal_wrapped(buttons);
    } else {
        ui.horizontal(|ui| {
            ui.label(count);
            ui.with_layout(Layout::right_to_left(Align::Center), buttons);
        });
    }
}

// MARK: - Sidebar

/// A row of the sidebar; the drawing is a folder (its color and symbol) or an icon.
fn row(ui: &mut Ui, name: &str, depth: usize, count: usize, selected: bool, look: Result<&Folder, Icon>, chevron: Option<bool>) -> (Response, bool) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    let room = if count > 0 { 34.0 } else { 8.0 };
    if selected || response.hovered() || response.context_menu_opened() {
        let fill = if selected { theme::now().tint } else { ui.visuals().widgets.hovered.weak_bg_fill.gamma_multiply(0.6) };
        ui.painter().rect_filled(rect, crate::theme::CORNER, fill);
    }
    crate::desk::focus_ring(ui, rect, &response);
    let left = rect.left() + 18.0 + depth as f32 * 16.0;
    let text = if selected { accent() } else { ui.visuals().text_color() };
    let mut toggled = false;
    if let Some(open) = chevron {
        let at = Rect::from_center_size(pos2(left - 9.0, rect.center().y), Vec2::splat(14.0));
        let c = at.center();
        let points = if open { vec![c + vec2(-4.0, -2.0), c + vec2(0.0, 2.5), c + vec2(4.0, -2.0)] } else { vec![c + vec2(-2.0, -4.0), c + vec2(2.5, 0.0), c + vec2(-2.0, 4.0)] };
        ui.painter().add(egui::Shape::line(points, (1.6, text.gamma_multiply(0.6))));
        toggled = response.clicked() && response.interact_pointer_pos().is_some_and(|p| at.expand(6.0).contains(p));
    }
    let icon = Rect::from_center_size(pos2(left + 11.0, rect.center().y), Vec2::splat(22.0));
    let family = match look {
        Ok(f) => {
            let state = if selected { FolderState::Open } else if count > 0 || chevron.is_some() { FolderState::Full } else { FolderState::Closed };
            folder_icon(ui, icon, &f.color, &f.symbol, state);
            crate::fonts::folders()
        }
        Err(drawing) => {
            icons::draw(ui.painter(), icon.shrink(1.0), drawing, text);
            if selected { crate::fonts::bold() } else { egui::FontFamily::Proportional }
        }
    };
    line(ui, pos2(left + 30.0, rect.center().y - 9.0), rect.right() - room - left - 30.0, name, FontId::new(15.0, family), text);
    if count > 0 {
        ui.painter().text(rect.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, count, FontId::proportional(12.0), text.gamma_multiply(0.5));
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, name));
    (response, toggled)
}

fn sidebar(app: &mut App, ui: &mut Ui) {
    egui::Panel::bottom("place").frame(Frame::NONE).show_separator_line(false).show(ui, |ui| {
        let place = app.config.settings.library.as_deref().map(crate::config::short).unwrap_or_default();
        let link = egui::Button::new(RichText::new(&place).small().weak()).frame(false).truncate();
        if ui.add(link).on_hover_text(tr("Notebooks Folder")).clicked() {
            app.settings = Some(settings::View::on(Screen::Folder));
        }
        if row(ui, &tr("Settings"), 0, 0, false, Err(Icon::Gear), None).0.clicked() {
            app.settings = Some(settings::View::default());
        }
    });
    crate::home::brand(app, ui);
    ui.add_space(8.0);
    let mut go = None;
    let finds = app.finding.is_some();
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        let favorites = app.library.listed().filter(|e| e.info.favorite).count();
        for (place, name, icon, count) in [
            (Place::Main, "Notebook Library", Icon::Books, app.library.listed().count()),
            (Place::Recents, "Recents", Icon::Clock, 0),
            (Place::Favorites, "Favorites", Icon::Star, favorites),
        ] {
            let main = place == Place::Main;
            if row(ui, &tr(name), 0, count, app.place == place && !finds, Err(icon), None).0.clicked() {
                go = Some(place);
            }
            if main && row(ui, &tr("Search"), 0, 0, finds, Err(Icon::Search), None).0.clicked() {
                app.find();
            }
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Folders")).small().weak());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (rect, add) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                let color = if add.hovered() { accent() } else { ui.visuals().weak_text_color() };
                icons::draw(ui.painter(), rect, Icon::Plus, color);
                if add.on_hover_text(tr("New Folder…")).clicked() {
                    app.dialog = Some(Dialog::new_folder("", Vec::new(), false));
                }
            });
        });
        let all = app.library.folders.clone();
        for f in &all {
            let closed = &app.config.settings.list.closed;
            if folders::chain(&f.path).iter().rev().skip(1).any(|p| closed.contains(p)) {
                continue;
            }
            let has_inside = all.iter().any(|o| folders::parent(&o.path) == f.path);
            let chevron = has_inside.then(|| !closed.contains(&f.path));
            let count = app.folders().count(&f.path, app.library.listed());
            let selected = app.place == Place::Folder(f.path.clone()) && !finds;
            let (response, toggled) = row(ui, f.name(), f.depth(), count, selected, Ok(f), chevron);
            if toggled {
                let closed = &mut app.config.settings.list.closed;
                match closed.iter().position(|p| p == &f.path) {
                    Some(i) => {
                        closed.remove(i);
                    }
                    None => closed.push(f.path.clone()),
                }
            } else if response.clicked() {
                go = Some(Place::Folder(f.path.clone()));
            }
            response.context_menu(|ui| folder_menu(app, ui, f));
        }
        ui.add_space(8.0);
        let unlocked = app.secure_state() == State::Unlocked;
        let secure_count = app.library.secure.len() + app.library.locked.len();
        let lock = if unlocked { Icon::LockOpen } else { Icon::Lock };
        if row(ui, &tr("Secure Notes"), 0, secure_count, app.place == Place::Secure && !finds, Err(lock), None).0.clicked() {
            go = Some(Place::Secure);
        }
        if row(ui, &tr("Recently Deleted"), 0, app.library.deleted.len(), app.place == Place::Deleted && !finds, Err(Icon::Trash), None).0.clicked() {
            go = Some(Place::Deleted);
        }
    });
    if let Some(place) = go {
        app.go(place);
    }
}
