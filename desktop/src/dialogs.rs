//! What is asked over the list of notebooks: titles, covers, folders, and before what
//! can not be undone.

use crate::app::{App, Place};
use crate::folders::{self, COLORS, SYMBOLS};
use crate::fonts;
use crate::icons::{self, FolderState};
use crate::lang::{tr, tr_args, tr_count};
use crate::library::Entry;
use crate::secure::State;
use crate::settings::{sheet_body, sheet_frame};
use crate::theme::{accent, on_accent};
use egui::{Align, Color32, Layout, Margin, Rect, RichText, Sense, Ui, Vec2, pos2, vec2};
use notation_core::cover::{self, Cover};
use notation_core::{PageTemplate, notebook::NotebookInfo};
use std::path::PathBuf;

/// Of the page, with its name in the catalog of texts.
pub const TEMPLATES: [(PageTemplate, &str); 6] = [
    (PageTemplate::Blank, "Blank"),
    (PageTemplate::Lined, "Lined"),
    (PageTemplate::Grid, "Grid"),
    (PageTemplate::Dotted, "Dotted"),
    (PageTemplate::Genkoyoshi, "Genkō Yōshi"),
    (PageTemplate::Vertical, "Vertical Lines"),
];

/// Ways of showing the title on a cover, as named in files and in the catalog of texts.
pub const LABELS: [(&str, &str); 6] = [("label", "Label"), ("plate", "Framed Plate"), ("slip", "Vertical Slip"), ("band", "Band"), ("plain", "On the Cover"), ("none", "None")];
const ROUND: &str = "-round";

/// Groups of covers, with their names.
pub const TABS: [(&str, &str); 4] = [("simple", "Simple"), ("paper", "Papers"), ("pattern", "Patterns"), ("", "Other")];

pub enum Dialog {
    Rename { dir: PathBuf, text: String },
    /// Of a notebook of the list, or of the open one.
    Cover { entry: Entry, title: String, draft: Cover },
    NewNotebook { id: String, title: String, template: PageTemplate, cover: Cover, tab: &'static str },
    /// Makes a folder (`path` None) or changes one; `items` of the selection go into a new one.
    Folder { path: Option<String>, name: String, parent: String, color: String, symbol: String, items: Vec<String>, at_top: bool },
    DeleteFolders { paths: Vec<String>, notebooks: Vec<PathBuf> },
    /// Notebooks about to be made secure, once there is a password and it is unlocked.
    Protect(Vec<PathBuf>),
    Unprotect(PathBuf),
    /// Deleted for good, from Recently Deleted.
    Remove(Vec<PathBuf>),
}

impl Dialog {
    pub fn cover(entry: Entry) -> Dialog {
        Dialog::Cover { title: entry.info.title.clone(), draft: entry.info.cover.clone(), entry }
    }

    pub fn new_folder(parent: &str, items: Vec<String>, at_top: bool) -> Dialog {
        Dialog::Folder { path: None, name: String::new(), parent: parent.into(), color: String::new(), symbol: String::new(), items, at_top }
    }
}

fn red() -> Color32 {
    Color32::from_rgb(0xE5, 0x3B, 0x35)
}

/// A title, Cancel on the left and the action on the right. True: the action.
pub fn header(ui: &mut Ui, title: &str, action: &str, enabled: bool, cancel: &mut bool) -> bool {
    let mut done = false;
    ui.horizontal(|ui| {
        if ui.button(tr("Cancel")).clicked() {
            *cancel = true;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let button = egui::Button::new(RichText::new(action).color(on_accent())).fill(accent());
            done = ui.add_enabled(enabled, button).clicked();
            ui.centered_and_justified(|ui| ui.label(RichText::new(title).family(fonts::bold())));
        });
    });
    ui.add_space(10.0);
    done
}

/// A question with buttons, one under the other; the index of the one clicked.
pub fn ask(ctx: &egui::Context, title: &str, message: &str, buttons: &[(&str, bool)]) -> Option<Option<usize>> {
    let mut answer = None;
    let modal = egui::Modal::new(egui::Id::unique("question")).frame(sheet_frame(ctx)).show(ctx, |ui| {
        ui.set_width(360.0_f32.min(ctx.content_rect().width() - 40.0));
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(title).family(fonts::bold()).size(17.0));
            ui.add_space(6.0);
            ui.label(RichText::new(message).small());
            ui.add_space(12.0);
        });
        ui.with_layout(Layout::top_down_justified(Align::Center), |ui| {
            for (i, (name, destructive)) in buttons.iter().enumerate() {
                let text = RichText::new(*name).color(if *destructive { red() } else { ui.visuals().text_color() });
                if ui.button(text).clicked() {
                    answer = Some(Some(i));
                }
            }
            if ui.button(tr("Cancel")).clicked() {
                answer = Some(None);
            }
        });
    });
    answer.or(modal.should_close().then_some(None))
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let Some(mut dialog) = app.dialog.take() else { return };
    let keep = match &mut dialog {
        Dialog::Rename { dir, text } => rename(app, ctx, dir, text),
        Dialog::Cover { entry, title, draft } => cover_sheet(app, ctx, entry, title, draft),
        Dialog::NewNotebook { id, title, template, cover, tab } => new_notebook(app, ctx, id, title, template, cover, tab),
        Dialog::Folder { path, name, parent, color, symbol, items, at_top } => folder_sheet(app, ctx, path, name, parent, color, symbol, items, *at_top),
        Dialog::DeleteFolders { paths, notebooks } => delete_folders(app, ctx, paths, notebooks),
        Dialog::Protect(dirs) => protect(app, ctx, dirs),
        Dialog::Unprotect(dir) => unprotect(app, ctx, dir),
        Dialog::Remove(dirs) => remove(app, ctx, dirs),
    };
    // One of them can have asked for another.
    if keep && app.dialog.is_none() {
        app.dialog = Some(dialog);
    }
}

fn title_of(app: &App, dir: &PathBuf) -> String {
    let l = &app.library;
    l.listed().chain(&l.deleted).find(|e| &e.dir == dir).map(crate::ui::title).unwrap_or_default()
}

// MARK: - Notebooks

fn rename(app: &mut App, ctx: &egui::Context, dir: &PathBuf, text: &mut String) -> bool {
    let (mut cancel, mut done) = (false, false);
    let modal = egui::Modal::new(egui::Id::unique("rename")).frame(sheet_frame(ctx)).show(ctx, |ui| {
        ui.set_width(360.0_f32.min(ctx.content_rect().width() - 40.0));
        done = header(ui, &tr("Rename Notebook"), &tr("Rename"), true, &mut cancel);
        let field = ui.add(egui::TextEdit::singleline(text).hint_text(tr("Title")).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8)));
        // Asked before focusing it again, which would forget it.
        done |= field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if !done && !field.has_focus() && ui.ctx().memory(|m| m.focused().is_none()) {
            field.request_focus();
        }
    });
    if done {
        app.rename(dir, text);
    }
    !(done || cancel || modal.should_close())
}

/// The cover and the title of a notebook: over the list, or in the place of the pages.
fn cover_sheet(app: &mut App, ctx: &egui::Context, entry: &Entry, title: &mut String, draft: &mut Cover) -> bool {
    let (mut cancel, mut save) = (false, false);
    if app.canvas.is_some() {
        let desk = app.config.settings.desk;
        crate::desk::cover_screen(ctx, &desk, |ui| (cancel, save) = cover_form(app, ui, entry, title, draft));
    } else {
        let modal = egui::Modal::new(egui::Id::unique("cover")).frame(sheet_frame(ctx)).show(ctx, |ui| {
            ui.set_width(720.0_f32.min(ctx.content_rect().width() - 40.0));
            sheet_body(ui, |ui| (cancel, save) = cover_form(app, ui, entry, title, draft));
        });
        cancel |= modal.should_close();
    }
    if save {
        app.save_cover(entry, title, draft);
    }
    !(save || cancel)
}

/// A large cover, and what can be changed of it. Whether it was cancelled, or saved.
fn cover_form(app: &mut App, ui: &mut Ui, entry: &Entry, title: &mut String, draft: &mut Cover) -> (bool, bool) {
    let shown = if title.trim().is_empty() { tr("Untitled") } else { title.trim().to_owned() };
    let room = ui.available_size();
    let beside = room.x >= 520.0;
    // In steps: each width is drawn anew.
    let tall = if beside { ui.clip_rect().height().min(560.0) - 70.0 } else { 230.0 };
    let width = (((room.x * 0.46).min(tall / crate::covers::TALL) / 20.0).floor() * 20.0).clamp(120.0, 380.0);
    let mut out = (false, false);
    let art = |app: &mut App, ui: &mut Ui, draft: &Cover| {
        let (rect, _) = ui.allocate_exact_size(vec2(width, width * crate::covers::TALL + 12.0), Sense::hover());
        preview(app, ui, Rect::from_min_size(rect.min, vec2(width, width * crate::covers::TALL)), entry, draft, &shown);
    };
    if beside {
        ui.add_space(8.0);
        ui.horizontal_top(|ui| {
            let form = 330.0_f32.min(room.x - width - 40.0);
            ui.add_space(((room.x - width - form - 48.0) / 2.0).max(0.0));
            art(app, ui, draft);
            ui.add_space(32.0);
            ui.vertical(|ui| {
                ui.set_width(form);
                ui.add_space(((width * crate::covers::TALL - 380.0) / 2.0).max(0.0));
                out = cover_fields(app, ui, entry, title, draft, &shown);
            });
        });
    } else {
        ui.vertical_centered(|ui| art(app, ui, draft));
        ui.add_space(10.0);
        out = cover_fields(app, ui, entry, title, draft, &shown);
    }
    out
}

fn cover_fields(app: &mut App, ui: &mut Ui, entry: &Entry, title: &mut String, draft: &mut Cover, shown: &str) -> (bool, bool) {
    let label = |ui: &mut Ui, name: &str| {
        ui.add_space(10.0);
        ui.label(RichText::new(tr(name)).family(fonts::bold()));
    };
    ui.label(RichText::new(tr("Cover")).size(20.0).family(fonts::title()));
    label(ui, "Title");
    let field = ui.add(egui::TextEdit::singleline(title).hint_text(tr("Untitled")).desired_width(f32::INFINITY).margin(Margin::symmetric(12, 10)));
    let mut save = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let catalog = cover::catalog();
    let design = catalog.iter().find(|d| d.id == draft.design);
    if design.is_some_and(|d| d.variants.len() > 1) {
        label(ui, "Color");
        swatches(ui, draft);
    }
    label(ui, "Motif");
    let name = match design {
        Some(d) => tr(d.name),
        None if draft.asset.is_none() => tr("First Page"),
        // Chosen on a device that has photos.
        None => tr("Photo"),
    };
    let mut chosen = None;
    egui::ComboBox::from_id_salt("motif").selected_text(name).width(ui.available_width()).height(330.0).show_ui(ui, |ui| {
        // Those with a motif first.
        let (first, rest): (Vec<_>, Vec<_>) = catalog.iter().partition(|d| crate::actions::MOTIFS.contains(&d.id));
        for d in first.into_iter().chain(rest) {
            let selected = draft.design == d.id;
            let cover = taken(with_design(draft, d), d);
            let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width().max(200.0), 52.0), Sense::click());
            if selected || response.hovered() || response.has_focus() {
                ui.painter().rect_filled(rect, crate::theme::CORNER, if selected { crate::theme::now().tint } else { crate::theme::now().hover });
            }
            if ui.is_rect_visible(rect) {
                let art = Rect::from_min_size(rect.min + vec2(8.0, 4.0), vec2(43.0 / crate::covers::TALL, 43.0));
                preview(app, ui, art, entry, &cover, shown);
                crate::ui::line(ui, pos2(art.right() + 12.0, rect.center().y - 9.0), rect.right() - art.right() - 16.0, &tr(d.name), egui::FontId::proportional(14.5), ui.visuals().text_color());
            }
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, tr(d.name)));
            if response.clicked() {
                chosen = Some(cover);
                ui.close();
            }
        }
        if ui.selectable_label(draft.design.is_empty() && draft.asset.is_none(), tr("First Page")).clicked() {
            chosen = Some(Cover::default());
        }
    });
    if let Some(cover) = chosen {
        *draft = cover;
    }
    if !draft.design.is_empty() {
        ui.add_space(10.0);
        title_style(ui, draft);
    }
    ui.add_space(18.0);
    let mut cancel = false;
    ui.horizontal(|ui| {
        cancel = ui.button(tr("Cancel")).clicked();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            save |= ui.add(egui::Button::new(RichText::new(tr("Save")).family(fonts::bold()).color(on_accent())).fill(accent())).clicked();
        });
    });
    (cancel, save && !cancel)
}

/// Another design in the same color, if it comes in it.
fn with_design(now: &Cover, d: &cover::Design) -> Cover {
    if now.design == d.id {
        return now.clone();
    }
    let color = d.variants.iter().find(|v| format!("#{:06x}", v.color) == now.color).or(d.variants.first());
    Cover { design: d.id.into(), color: color.map(|v| format!("#{:06x}", v.color)).unwrap_or_default(), ..Default::default() }
}

/// A cover someone chose: with its color written, also when the app had given the same one.
fn taken(mut cover: Cover, d: &cover::Design) -> Cover {
    cover.automatic = false;
    if let (true, Some(first)) = (cover.color.is_empty(), d.variants.first()) {
        cover.color = format!("#{:06x}", first.color);
    }
    cover
}

/// A cover drawn for the list, but with another design.
fn preview(app: &mut App, ui: &Ui, rect: Rect, entry: &Entry, cover: &Cover, title: &str) {
    let mut shown = entry.clone();
    shown.info.cover = cover.clone();
    let jobs = app.jobs.clone();
    app.covers.show(ui.painter(), rect, &shown, title, &jobs, &app.fonts.on_pages);
}

/// A notebook that is not there yet, for its covers to be drawn.
pub fn sample(title: &str) -> Entry {
    let info = NotebookInfo {
        id: "new".into(),
        title: title.into(),
        folder: String::new(),
        cover: Cover::default(),
        created: 0,
        modified: 0,
        deleted: 0,
        expires: 0,
        favorite: false,
        pages: Vec::new(),
        can_undo: false,
        can_redo: false,
        revision: 0,
    };
    Entry { dir: PathBuf::new(), info, vault: None, locked: false }
}

/// Use the eventual notebook id for the paper texture, and the chosen template
/// for a first-page cover. No package is written until Create.
fn new_entry(id: &str, title: &str, template: PageTemplate) -> Entry {
    let mut entry = sample(title);
    entry.info.id = id.to_owned();
    let paper = notation_core::Paper::default();
    entry.info.pages.push(notation_core::notebook::PageInfo {
        id: String::new(), template, paper, revision: 0, stroke_count: 0, ink: 0,
        rotation: 0, background: None, texts: Vec::new(), tables: Vec::new(), tables_revision: 0,
    });
    entry
}

/// Design, color and title of a cover.
fn cover_chooser(app: &mut App, ui: &mut Ui, draft: &mut Cover, tab: &mut &'static str, title: &str, entry: &Entry) {
    let catalog = cover::catalog();
    let design = catalog.iter().find(|d| d.id == draft.design);
    if tab.is_empty() && design.is_some() {
        *tab = design.map_or("", |d| d.group);
    }
    ui.horizontal_wrapped(|ui| {
        for (group, name) in TABS {
            let selected = *tab == group || group.is_empty() && !TABS[..3].iter().any(|t| t.0 == *tab);
            if ui.selectable_label(selected, tr(name)).clicked() {
                *tab = if group.is_empty() { "other" } else { group };
            }
        }
    });
    ui.add_space(6.0);
    egui::ScrollArea::horizontal().id_salt("covers").show(ui, |ui| {
        ui.horizontal(|ui| {
            let width = 72.0;
            let cell = |ui: &mut Ui, name: &str, selected: bool| {
                let (rect, response) = ui.allocate_exact_size(vec2(width + 8.0, width * crate::covers::TALL + 30.0), Sense::click());
                let art = Rect::from_min_size(rect.min + vec2(4.0, 4.0), vec2(width, width * crate::covers::TALL));
                if selected {
                    ui.painter().rect_stroke(art.expand(3.0), 6.0, (3.0, accent()), egui::StrokeKind::Outside);
                }
                crate::ui::line(ui, pos2(rect.left() + 2.0, art.bottom() + 8.0), width + 4.0, name, egui::FontId::proportional(11.0), ui.visuals().text_color());
                (art, response)
            };
            if TABS[..3].iter().any(|t| t.0 == *tab) {
                let (motifs, others): (Vec<_>, Vec<_>) = catalog.iter().filter(|d| d.group == *tab).partition(|d| crate::actions::MOTIFS.contains(&d.id));
                for d in motifs.into_iter().chain(others) {
                    // Each button shows what clicking it selects. The preview alone
                    // shows the automatic artwork until a choice is made.
                    let selected = d.id == draft.design && !crate::covers::has_winch(draft);
                    let cover = taken(with_design(draft, d), d);
                    let (art, response) = cell(ui, &tr(d.name), selected);
                    preview(app, ui, art, entry, &cover, title);
                    if response.clicked() {
                        *draft = cover;
                    }
                }
            } else {
                let selected = draft.design.is_empty();
                let (art, response) = cell(ui, &tr("First Page"), selected);
                preview(app, ui, art, entry, &Cover::default(), title);
                if response.clicked() {
                    *draft = Cover::default();
                }
            }
        });
    });
    swatches(ui, draft);
    if !draft.design.is_empty() {
        title_style(ui, draft);
    }
}

/// The colors the design comes in.
fn swatches(ui: &mut Ui, draft: &mut Cover) {
    let catalog = cover::catalog();
    if let Some(d) = catalog.iter().find(|d| d.id == draft.design).filter(|d| d.variants.len() > 1) {
        ui.horizontal_wrapped(|ui| {
            let current = d.variants.iter().position(|v| format!("#{:06x}", v.color) == draft.color).unwrap_or(0);
            for (i, v) in d.variants.iter().enumerate() {
                let (rect, response) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
                let c = Color32::from_rgb((v.color >> 16) as u8, (v.color >> 8) as u8, v.color as u8);
                ui.painter().circle(rect.center(), 13.0, c, (1.0, Color32::from_black_alpha(40)));
                if i == current {
                    ui.painter().circle_stroke(rect.center(), 16.5, (2.5, accent()));
                }
                if response.on_hover_text(tr(v.name)).clicked() {
                    draft.automatic = false;
                    draft.color = format!("#{:06x}", v.color);
                }
            }
        });
    }
}

/// How the title is on the cover.
fn title_style(ui: &mut Ui, draft: &mut Cover) {
    let catalog = cover::catalog();
    let design = catalog.iter().find(|d| d.id == draft.design);
    {
        let round = draft.label.ends_with(ROUND);
        let name = draft.label.strip_suffix(ROUND).unwrap_or(&draft.label).to_owned();
        let label = LABELS.iter().find(|l| l.0 == name).or_else(|| design.and_then(|d| LABELS.iter().find(|l| l.0 == d.label))).unwrap_or(&LABELS[0]).0;
        let has_corners = matches!(label, "label" | "plate" | "slip");
        let mut chosen = label;
        let mut rounded = round;
        ui.horizontal(|ui| {
            ui.label(tr("Title"));
            egui::ComboBox::from_id_salt("label").selected_text(tr(LABELS.iter().find(|l| l.0 == label).map_or("Label", |l| l.1))).show_ui(ui, |ui| {
                for (id, name) in LABELS {
                    ui.selectable_value(&mut chosen, id, tr(name));
                }
            });
            if has_corners {
                ui.checkbox(&mut rounded, tr("Rounded Corners"));
            }
        });
        if (chosen, rounded) != (label, round) {
            let corners = rounded && matches!(chosen, "label" | "plate" | "slip");
            draft.automatic = false;
            draft.label = format!("{chosen}{}", if corners { ROUND } else { "" });
        }
    }
}

fn new_paper(ui: &Ui, rect: Rect, template: PageTemplate) {
    let [r, g, b, _] = crate::page_ui::WARM.to_be_bytes();
    let paper = if crate::theme::now().sepia { Color32::from_rgb(r, g, b) } else { Color32::WHITE };
    ui.painter().rect_filled(rect, 3.0, paper);
    template_drawing(ui, rect, template);
    ui.painter().rect_stroke(rect, 3.0, (1.0, Color32::from_black_alpha(40)), egui::StrokeKind::Inside);
}

/// A small drawing of the paper of a page.
pub fn template_drawing(ui: &Ui, r: Rect, template: PageTemplate) {
    let p = ui.painter();
    let s = r.width() / 595.0;
    let line = Color32::from_rgb(0xC4, 0xD1, 0xDB);
    let stroke = (1.0_f32.max(0.6 * s), line);
    match template {
        PageTemplate::Blank => {}
        PageTemplate::Lined => {
            let mut y = r.top() + 78.0 * s;
            while y < r.bottom() - 26.0 * s {
                p.hline(r.x_range(), y, stroke);
                y += 26.0 * s;
            }
        }
        PageTemplate::Grid => {
            let mut x = r.left() + 7.5 * s;
            while x < r.right() {
                p.vline(x, r.y_range(), stroke);
                x += 20.0 * s;
            }
            let mut y = r.top() + s;
            while y < r.bottom() {
                p.hline(r.x_range(), y, stroke);
                y += 20.0 * s;
            }
        }
        PageTemplate::Dotted => {
            let mut y = r.top() + 11.0 * s;
            while y < r.bottom() {
                let mut x = r.left() + 17.5 * s;
                while x < r.right() {
                    p.circle_filled(pos2(x, y), 0.8_f32.max(0.9 * s), Color32::from_gray(150));
                    x += 20.0 * s;
                }
                y += 20.0 * s;
            }
        }
        PageTemplate::Genkoyoshi | PageTemplate::Vertical => {
            let ink = (1.0, Color32::from_rgb(0xD6, 0xA1, 0x8C));
            let inner = r.shrink(r.width() * 0.08);
            p.rect_stroke(inner, 0.0, ink, egui::StrokeKind::Middle);
            let columns = if template == PageTemplate::Genkoyoshi { 10 } else { 8 };
            for i in 1..columns {
                p.vline(inner.left() + inner.width() * i as f32 / columns as f32, inner.y_range(), ink);
            }
            if template == PageTemplate::Genkoyoshi {
                for i in 1..20 {
                    p.hline(inner.x_range(), inner.top() + inner.height() * i as f32 / 20.0, (0.6, ink.1));
                }
            }
        }
    }
}

fn new_notebook(app: &mut App, ctx: &egui::Context, id: &str, title: &mut String, template: &mut PageTemplate, draft: &mut Cover, tab: &mut &'static str) -> bool {
    let (mut cancel, mut done) = (false, false);
    let modal = egui::Modal::new(egui::Id::unique("new notebook")).frame(sheet_frame(ctx)).show(ctx, |ui| {
        ui.set_width(540.0_f32.min(ctx.content_rect().width() - 40.0));
        done = header(ui, &tr(if app.place == Place::Secure { "New Secure Notebook" } else { "New Notebook" }), &tr("Create"), true, &mut cancel);
        sheet_body(ui, |ui| {
            let field = ui.add(egui::TextEdit::singleline(title).hint_text(tr("Title")).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8)));
            done |= field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if !done && ui.ctx().memory(|m| m.focused().is_none()) {
                field.request_focus();
            }
            ui.add_space(10.0);
            ui.label(RichText::new(tr("Cover")).small().weak());
            let shown = if title.trim().is_empty() { tr("Untitled") } else { title.trim().to_owned() };
            let entry = new_entry(id, &shown, *template);
            let width = if ui.available_width() >= 510.0 { 150.0 } else { 100.0 };
            let layout = if ui.available_width() >= 460.0 { Layout::left_to_right(Align::Min) } else { Layout::top_down(Align::Min) };
            ui.with_layout(layout, |ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(width, width * crate::covers::TALL), Sense::hover());
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    cover_chooser(app, ui, draft, tab, &shown, &entry);
                });
                preview(app, ui, rect, &entry, draft, &shown);
            });
            ui.add_space(10.0);
            ui.label(RichText::new(tr("Paper")).small().weak());
            egui::ScrollArea::horizontal().id_salt("papers").show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (t, name) in TEMPLATES {
                        let (rect, response) = ui.allocate_exact_size(vec2(78.0, 128.0), Sense::click());
                        let page = Rect::from_min_size(rect.min + vec2(4.0, 4.0), vec2(70.0, 99.0));
                        new_paper(ui, page, t);
                        let selected = *template == t;
                        ui.painter().rect_stroke(page, 4.0, if selected { (3.0, accent()) } else { (1.0, Color32::from_gray(190)) }, egui::StrokeKind::Outside);
                        ui.painter().text(pos2(rect.center().x, page.bottom() + 14.0), egui::Align2::CENTER_CENTER, tr(name), egui::FontId::proportional(11.0), ui.visuals().text_color());
                        if response.clicked() {
                            *template = t;
                        }
                    }
                });
            });
        });
    });
    if done {
        let (title, template, cover) = (title.clone(), *template, draft.clone());
        app.make_notebook(id, &title, template, cover);
    }
    !(done || cancel || modal.should_close())
}

// MARK: - Folders

/// A folder in its color, with its symbol on it.
pub fn folder_icon(ui: &Ui, rect: Rect, color: &str, symbol: &str, state: FolderState) {
    let c = crate::ui::color_of(color);
    let front = icons::folder(ui.painter(), rect, c, state);
    // Chosen, a check is there.
    if !symbol.is_empty() && state != FolderState::Selected {
        icons::symbol(ui.painter(), front, symbol, icons::folder_ink(c));
    }
}

#[allow(clippy::too_many_arguments)]
fn folder_sheet(
    app: &mut App, ctx: &egui::Context, path: &Option<String>, name: &mut String, parent: &mut String, color: &mut String, symbol: &mut String,
    items: &[String], at_top: bool,
) -> bool {
    let (mut cancel, mut done) = (false, false);
    let target = folders::join(parent, &folders::clean(name));
    let existing = app.folders().named(&target, path.as_deref()).map(|f| folders::name(&f.path).to_owned());
    // One with others inside stays at the top.
    let places: Vec<String> = if at_top || path.as_ref().is_some_and(|p| !app.folders().inside(p).is_empty()) {
        Vec::new()
    } else {
        app.folders().inside("").into_iter().filter(|f| Some(&f.path) != path.as_ref()).map(|f| f.path.clone()).collect()
    };
    let modal = egui::Modal::new(egui::Id::unique("folder")).frame(sheet_frame(ctx)).show(ctx, |ui| {
        ui.set_width(440.0_f32.min(ctx.content_rect().width() - 40.0));
        let title = tr(if path.is_none() { "New Folder" } else { "Folder" });
        done = header(ui, &title, &tr(if path.is_none() { "Create" } else { "Done" }), !folders::clean(name).is_empty(), &mut cancel);
        sheet_body(ui, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(72.0, 60.0), Sense::hover());
                folder_icon(ui, rect, color, symbol, FolderState::Closed);
                ui.add_space(10.0);
                let field = ui.add(egui::TextEdit::singleline(name).hint_text(tr("Name")).font(egui::FontId::new(18.0, fonts::folders())).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8)));
                done |= field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !folders::clean(name).is_empty();
                if !done && path.is_none() && ui.ctx().memory(|m| m.focused().is_none()) {
                    field.request_focus();
                }
            });
            if let (Some(e), false) = (&existing, name.is_empty()) {
                let text = if path.is_none() { tr_args("\"%@\" already exists.", &[e]) } else { tr_args("\"%@\" already exists: the two will become one.", &[e]) };
                ui.label(RichText::new(text).small().weak());
            }
            if !places.is_empty() {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(tr("Inside"));
                    let shown = if parent.is_empty() { tr("No Folder") } else { parent.clone() };
                    egui::ComboBox::from_id_salt("inside").selected_text(shown).show_ui(ui, |ui| {
                        ui.selectable_value(parent, String::new(), tr("No Folder"));
                        for p in &places {
                            ui.selectable_value(parent, p.clone(), p);
                        }
                    });
                });
            }
            ui.add_space(10.0);
            ui.label(RichText::new(tr("Color")).small().weak());
            ui.horizontal_wrapped(|ui| {
                for (hex, n) in COLORS {
                    let (rect, response) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::click());
                    ui.painter().circle_filled(rect.center(), 15.0, crate::ui::color_of(hex));
                    if *color == hex {
                        ui.painter().circle_stroke(rect.center(), 18.0, (2.0, ui.visuals().text_color()));
                    }
                    if response.on_hover_text(tr(n)).clicked() {
                        *color = hex.into();
                    }
                }
            });
            ui.add_space(10.0);
            ui.label(RichText::new(tr("Symbol")).small().weak());
            ui.horizontal_wrapped(|ui| {
                for (id, n) in [("", "No symbol")].into_iter().chain(SYMBOLS) {
                    let (rect, response) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::click());
                    let selected = *symbol == id;
                    let fill = if selected { crate::ui::color_of(color) } else { crate::theme::now().button };
                    ui.painter().rect_filled(rect.shrink(2.0), crate::theme::CORNER, fill);
                    let ink = if selected { icons::folder_ink(fill) } else { ui.visuals().text_color() };
                    let r = Rect::from_center_size(rect.center(), Vec2::splat(22.0));
                    if id.is_empty() { icons::folder_outline(ui.painter(), r, ink) } else { icons::symbol(ui.painter(), r, id, ink) }
                    if response.on_hover_text(tr(n)).clicked() {
                        *symbol = id.into();
                    }
                }
            });
        });
    });
    if done {
        match path {
            Some(p) => app.change_folder(p, name, parent, color, symbol),
            None => app.add_folder(name, parent, color, symbol, items),
        }
    }
    !(done || cancel || modal.should_close())
}

fn delete_folders(app: &mut App, ctx: &egui::Context, paths: &[String], notebooks: &[PathBuf]) -> bool {
    let f = app.folders();
    let one = paths.len() == 1 && notebooks.is_empty();
    let count = notebooks.len() + paths.iter().map(|p| f.count(p, app.library.listed())).sum::<usize>();
    let inside = if paths.iter().all(|p| f.inside(p).is_empty()) { String::new() } else { tr("The folders inside are deleted too.") + " " };
    let title = if one {
        tr_args("Delete the folder \"%@\"?", &[folders::name(&paths[0])])
    } else if notebooks.is_empty() {
        tr_count("Delete %lld folders?", paths.len())
    } else {
        tr_count("Delete the %lld selected items?", paths.len() + notebooks.len())
    };
    let message = inside
        + &match (one, count) {
            (true, 0) => tr("There are no notebooks in it."),
            (true, 1) => tr("Its notebook goes to Recently Deleted for 30 days. Recovering it brings the folder back."),
            (true, n) => tr_count("Its %lld notebooks go to Recently Deleted for 30 days. Recovering them brings the folder back.", n),
            (false, 0) => tr("There are no notebooks in them."),
            (false, 1) => tr("One notebook goes to Recently Deleted for 30 days. Recovering it brings its folder back."),
            (false, n) => tr_count("%lld notebooks go to Recently Deleted for 30 days. Recovering them brings their folders back.", n),
        };
    let button = tr(if one { "Delete Folder" } else { "Delete" });
    match ask(ctx, &title, &message, &[(&button, true)]) {
        Some(Some(_)) => {
            app.delete_folders(paths);
            if !notebooks.is_empty() {
                app.delete(notebooks);
            }
            app.selection = None;
            false
        }
        Some(None) => false,
        None => true,
    }
}

// MARK: - Secure notebooks

/// Makes them secure at once, with the password there is. The first time one is chosen; on
/// a computer that was never given it, it is asked for once.
fn protect(app: &mut App, ctx: &egui::Context, dirs: &[PathBuf]) -> bool {
    let asked = egui::Id::unique("secure asked");
    if app.can_protect() {
        ctx.memory_mut(|m| m.data.remove::<bool>(asked));
        app.protect(dirs.to_vec(), true);
        app.selection = None;
        return false;
    }
    if app.password_sheet.is_some() || app.unlock_sheet || app.busy {
        return true;
    }
    // A cancel ends it.
    if ctx.memory_mut(|m| m.data.remove_temp::<bool>(asked)).is_some() {
        return false;
    }
    ctx.memory_mut(|m| m.data.insert_temp(asked, true));
    app.form = Default::default();
    if app.secure_state() == State::None { app.password_sheet = Some(false) } else { app.unlock_sheet = true }
    true
}

fn unprotect(app: &mut App, ctx: &egui::Context, dir: &PathBuf) -> bool {
    let title = tr_args("Remove the protection of \"%@\"?", &[&title_of(app, dir)]);
    let message = tr("It is no longer encrypted: whoever can open the folder of your notebooks can read it.");
    match ask(ctx, &title, &message, &[(&tr("Remove Protection"), false)]) {
        Some(Some(_)) => {
            app.unprotect(dir);
            false
        }
        Some(None) => false,
        None => true,
    }
}

fn remove(app: &mut App, ctx: &egui::Context, dirs: &[PathBuf]) -> bool {
    let title = if dirs.len() == 1 { tr_args("Delete \"%@\" for good?", &[&title_of(app, &dirs[0])]) } else { tr_count("Delete %lld notebooks for good?", dirs.len()) };
    let message = tr("This can not be undone.");
    match ask(ctx, &title, &message, &[(&tr("Delete"), true)]) {
        Some(Some(_)) => {
            app.remove(dirs);
            false
        }
        Some(None) => false,
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leonardo_changes_only_white_screen_paper_and_its_preview_key() {
        use crate::page_ui::{screen_paper, WARM};
        use crate::theme::{self, Appearance, Desktop};
        let ctx = egui::Context::default();
        let before = theme::now();
        let mut entry = new_entry("test", "Study", PageTemplate::Lined);
        let page = &mut entry.info.pages[0];
        theme::wear(&ctx, Desktop::default().palette(Appearance::Light));
        let white = crate::covers::state(page);
        theme::wear(&ctx, Desktop::default().palette(Appearance::Leonardo));
        assert_ne!(white, crate::covers::state(page));
        assert_eq!(screen_paper(page, true).color.0, WARM);
        assert_eq!(screen_paper(page, false), notation_core::Paper::default());
        assert_eq!(page.paper.color.0, 0xFFFFFFFF);
        page.background = Some(notation_core::Background { asset: "assets/test.pdf".into(), page: 0 });
        assert_eq!(screen_paper(page, true), page.paper);
        page.background = None;
        page.paper.color = notation_core::Color(0xEEF4FBFF);
        assert_eq!(screen_paper(page, true), page.paper);
        theme::wear(&ctx, before);
    }

    #[test]
    fn leonardo_preview_survives_creation_and_selecting_the_same_motif() {
        use crate::theme::{self, Appearance, Desktop};
        let ctx = egui::Context::default();
        let before = theme::now();
        theme::wear(&ctx, Desktop::default().palette(Appearance::Leonardo));
        let root = std::env::temp_dir().join(format!("notation-preview-{}", crate::config::uuid()));
        let catalog = cover::catalog();
        let rosette = catalog.iter().find(|d| d.id == "rosette").unwrap();
        let given = Cover { design: "rosette".into(), color: "#135954".into(), automatic: true, ..Default::default() };
        let clicked = taken(with_design(&given, rosette), rosette);
        assert_eq!(given.color, clicked.color);
        for (draft, winch) in [(given, true), (clicked, false), (Cover::default(), false)] {
            let id = crate::config::uuid();
            let entry = new_entry(&id, "Study", PageTemplate::Grid);
            assert_eq!(crate::covers::has_winch(&draft), winch);
            let nb = crate::library::make(&root, "here", &id, "Study", "", None, PageTemplate::Grid, draft.clone()).unwrap();
            let info = notation_core::Notebook::open(nb.dir(), "there").unwrap().info();
            assert_eq!(info.id, entry.info.id);
            assert_eq!(info.cover, draft);
            assert_eq!(crate::covers::has_winch(&info.cover), winch);
            assert_eq!(info.pages[0].template, entry.info.pages[0].template);
            assert_eq!(info.pages[0].paper, entry.info.pages[0].paper);
        }
        theme::wear(&ctx, before);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn another_motif_keeps_the_color_it_can() {
        let catalog = cover::catalog();
        let find = |id: &str| catalog.iter().find(|d| d.id == id).unwrap();
        let now = Cover { design: "rosette".into(), color: "#513120".into(), ..Default::default() };
        assert_eq!(with_design(&now, find("rosette")), now);
        let other = with_design(&now, find("orbit"));
        assert_eq!((other.design.as_str(), other.color.as_str()), ("orbit", "#513120"));
        // Of a photo nothing is left behind.
        let photo = Cover { asset: Some("assets/a.jpg".into()), ..Default::default() };
        let leaf = with_design(&photo, find("leaf"));
        assert_eq!((leaf.design.as_str(), leaf.asset.as_deref()), ("leaf", None));
        assert!(!leaf.color.is_empty());
        // One the app gave becomes chosen when it is clicked.
        let given = Cover { design: "rosette".into(), automatic: true, ..Default::default() };
        assert_eq!(with_design(&given, find("rosette")), given);
        let chosen = taken(given, find("rosette"));
        assert_eq!(chosen.color, "#135954");
        assert!(!chosen.automatic);
        assert_eq!(taken(Cover { automatic: true, ..now.clone() }, find("rosette")), now);
        assert_eq!(taken(now.clone(), find("rosette")), now);
    }
}
