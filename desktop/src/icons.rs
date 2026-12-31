//! Small drawings for buttons, on a grid of 24.

use crate::calamo_paths::paths;
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Icon {
    Back,
    Undo,
    Redo,
    Plus,
    Pen,
    Pencil,
    Highlighter,
    Eraser,
    Books,
    Gear,
    Lock,
    LockOpen,
    Ellipsis,
    Check,
    Chevron,
    Clock,
    Star,
    Trash,
    Lasso,
    Text,
    AddPage,
    Pages,
    Scissors,
    Copy,
    Duplicate,
    AlignLeft,
    AlignCenter,
    AlignRight,
    Minus,
    Search,
    Up,
    Down,
    /// Shows or hides the pages beside the notebook.
    Sidebar,
    /// Six dots, to drag the tools by.
    Grip,
    Close,
    Table,
    AddRow,
    AddColumn,
    Calendar,
}

/// Its name among the drawings shared with the Apple app.
fn name_of(icon: Icon) -> &'static str {
    match icon {
        Icon::Back => "back",
        Icon::Undo => "undo",
        Icon::Redo => "redo",
        Icon::Plus => "plus",
        Icon::Pen => "pen",
        Icon::Pencil => "pencil",
        Icon::Highlighter => "highlighter",
        Icon::Eraser => "eraser",
        Icon::Books => "books",
        Icon::Gear => "gear",
        Icon::Lock => "lock",
        Icon::LockOpen => "lock-open",
        Icon::Ellipsis => "ellipsis",
        Icon::Check => "check",
        Icon::Chevron => "chevron",
        Icon::Clock => "clock",
        Icon::Star => "star",
        Icon::Trash => "trash",
        Icon::Lasso => "lasso",
        Icon::Text => "text",
        Icon::AddPage => "add-page",
        Icon::Pages => "pages",
        Icon::Scissors => "scissors",
        Icon::Copy => "copy",
        Icon::Duplicate => "duplicate",
        Icon::AlignLeft => "align-left",
        Icon::AlignCenter => "align-center",
        Icon::AlignRight => "align-right",
        Icon::Minus => "minus",
        Icon::Search => "search",
        Icon::Up => "up",
        Icon::Down => "down",
        Icon::Sidebar => "sidebar",
        Icon::Grip => "grip",
        Icon::Close => "close",
        // Drawn below.
        Icon::Table | Icon::AddRow | Icon::AddColumn | Icon::Calendar => "",
    }
}

/// Its points, and whether it is closed: then the first is again at the end.
fn without_end(points: &[(f32, f32)]) -> (&[(f32, f32)], bool) {
    let closed = points.len() > 3 && points.first() == points.last();
    (if closed { &points[..points.len() - 1] } else { points }, closed)
}

pub fn draw(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let k = rect.width() / 24.0;
    let p = |q: &(f32, f32)| pos2(rect.left() + q.0 * k, rect.top() + q.1 * k);
    let stroke = Stroke::new(1.8 * k, color);
    let round = |x: f32, y: f32, w: f32, h: f32| {
        painter.rect_stroke(Rect::from_min_max(p(&(x, y)), p(&(x + w, y + h))), 2.2 * k, stroke, egui::StrokeKind::Middle);
    };
    let lines = |all: &[[(f32, f32); 2]]| {
        for l in all {
            painter.line_segment([p(&l[0]), p(&l[1])], stroke);
        }
    };
    match icon {
        Icon::Table => {
            round(3.5, 5.0, 17.0, 14.0);
            lines(&[[(3.5, 10.0), (20.5, 10.0)], [(9.5, 5.0), (9.5, 19.0)], [(15.0, 10.0), (15.0, 19.0)]]);
        }
        Icon::AddRow => {
            round(3.0, 3.5, 18.0, 7.0);
            lines(&[[(12.0, 14.5), (12.0, 21.5)], [(8.5, 18.0), (15.5, 18.0)]]);
        }
        Icon::AddColumn => {
            round(3.5, 3.0, 7.0, 18.0);
            lines(&[[(14.5, 12.0), (21.5, 12.0)], [(18.0, 8.5), (18.0, 15.5)]]);
        }
        Icon::Calendar => {
            round(4.0, 5.5, 16.0, 14.5);
            lines(&[[(4.0, 10.0), (20.0, 10.0)], [(8.5, 3.0), (8.5, 7.0)], [(15.5, 3.0), (15.5, 7.0)]]);
        }
        _ => {}
    }
    for line in paths(name_of(icon)) {
        let (points, closed) = without_end(line);
        let on_screen: Vec<Pos2> = points.iter().map(p).collect();
        if closed {
            painter.add(Shape::closed_line(on_screen, stroke));
            continue;
        }
        // Round ends. In one color with what is under: a see-through one would show them.
        let is_dot = points.len() == 2 && (points[0].0 - points[1].0).abs() + (points[0].1 - points[1].1).abs() < 0.6;
        if color.a() == 255 || is_dot {
            let ends = if is_dot { &on_screen[..1] } else { &[on_screen[0], on_screen[on_screen.len() - 1]][..] };
            for q in ends {
                painter.circle_filled(*q, if is_dot { 1.25 } else { 0.9 } * k, color);
            }
        }
        if !is_dot {
            painter.add(Shape::line(on_screen, stroke));
        }
    }
}

/// Points of a star with five tips, on the grid of 24.
fn star(cx: f32, cy: f32, r: f32) -> Vec<(f32, f32)> {
    (0..10)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
            let r = if i % 2 == 0 { r } else { r * 0.45 };
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// The outline of a folder, for "no symbol".
pub fn folder_outline(painter: &Painter, rect: Rect, color: Color32) {
    let k = rect.width() / 24.0;
    let (back, _) = without_end(paths("folder")[0]);
    painter.add(Shape::closed_line(back.iter().map(|q| pos2(rect.left() + q.0 * k, rect.top() + q.1 * k)).collect(), Stroke::new(1.7 * k, color)));
}

/// The picture of a folder (see `folders::SYMBOLS`), filled or drawn in one color.
pub fn symbol(painter: &Painter, rect: Rect, name: &str, color: Color32) {
    let k = rect.width() / 24.0;
    let p = |x: f32, y: f32| pos2(rect.left() + x * k, rect.top() + y * k);
    let stroke = Stroke::new(2.0 * k, color);
    let line = |points: &[(f32, f32)]| {
        painter.add(Shape::line(points.iter().map(|q| p(q.0, q.1)).collect(), stroke));
    };
    let fill = |points: &[(f32, f32)]| {
        painter.add(Shape::convex_polygon(points.iter().map(|q| p(q.0, q.1)).collect(), color, Stroke::NONE));
    };
    let rect_at = |x: f32, y: f32, x2: f32, y2: f32| Rect::from_min_max(p(x, y), p(x2, y2));
    use std::f32::consts::PI;
    match name {
        "book" => {
            fill(&[(3.0, 5.0), (11.0, 6.5), (11.0, 20.0), (3.0, 18.5)]);
            fill(&[(13.0, 6.5), (21.0, 5.0), (21.0, 18.5), (13.0, 20.0)]);
        }
        "school" => {
            fill(&[(12.0, 4.0), (23.0, 9.0), (12.0, 14.0), (1.0, 9.0)]);
            fill(&[(6.0, 12.0), (12.0, 15.0), (18.0, 12.0), (18.0, 17.0), (12.0, 20.0), (6.0, 17.0)]);
        }
        "science" => {
            for t in [0.0, PI / 3.0, 2.0 * PI / 3.0] {
                let pts: Vec<(f32, f32)> = (0..=32)
                    .map(|i| {
                        let a = i as f32 / 32.0 * 2.0 * PI;
                        let (x, y) = (9.5 * a.cos(), 3.6 * a.sin());
                        (12.0 + x * t.cos() - y * t.sin(), 12.0 + x * t.sin() + y * t.cos())
                    })
                    .collect();
                line(&pts);
            }
            painter.circle_filled(p(12.0, 12.0), 2.0 * k, color);
        }
        "math" => {
            line(&[(4.0, 12.0), (8.0, 12.0)]);
            line(&[(6.0, 10.0), (6.0, 14.0)]);
            line(&[(4.0, 18.5), (8.0, 18.5)]);
            line(&[(15.0, 4.0), (21.0, 10.0)]);
            line(&[(21.0, 4.0), (15.0, 10.0)]);
            line(&[(15.0, 17.0), (21.0, 17.0)]);
            painter.circle_filled(p(18.0, 14.5), 1.1 * k, color);
            painter.circle_filled(p(18.0, 19.5), 1.1 * k, color);
            line(&[(4.0, 6.0), (8.0, 6.0)]);
        }
        "language" => {
            painter.rect_filled(rect_at(2.0, 4.0, 22.0, 17.0), 4.0 * k, color);
            fill(&[(6.0, 16.0), (11.0, 16.0), (6.0, 21.0)]);
        }
        "history" => {
            fill(&[(12.0, 3.0), (22.0, 8.0), (2.0, 8.0)]);
            for x in [4.5, 9.5, 14.5, 19.5] {
                painter.rect_filled(rect_at(x - 1.2, 9.5, x + 1.2, 17.5), 0.0, color);
            }
            painter.rect_filled(rect_at(2.0, 18.5, 22.0, 21.0), 0.0, color);
        }
        "music" => {
            line(&[(9.0, 18.0), (9.0, 5.0), (19.0, 3.0), (19.0, 16.0)]);
            painter.circle_filled(p(6.5, 18.0), 3.0 * k, color);
            painter.circle_filled(p(16.5, 16.0), 3.0 * k, color);
        }
        "art" => {
            painter.circle_stroke(p(12.0, 12.0), 8.5 * k, stroke);
            for (x, y) in [(8.5, 10.0), (12.0, 7.5), (15.5, 10.0), (9.5, 14.5)] {
                painter.circle_filled(p(x, y), 1.7 * k, color);
            }
        }
        "work" => {
            painter.rect_filled(rect_at(2.0, 7.5, 22.0, 20.0), 2.5 * k, color);
            painter.rect_stroke(rect_at(8.5, 4.0, 15.5, 7.5), 1.5 * k, stroke, egui::StrokeKind::Middle);
        }
        "home" => {
            fill(&[(12.0, 3.0), (22.0, 12.0), (2.0, 12.0)]);
            painter.rect_filled(rect_at(5.0, 11.5, 19.0, 21.0), 1.0 * k, color);
        }
        "travel" => {
            fill(&[(11.0, 2.5), (13.0, 2.5), (13.5, 21.0), (10.5, 21.0)]);
            fill(&[(12.0, 8.0), (22.0, 14.0), (22.0, 16.0), (12.0, 13.0)]);
            fill(&[(12.0, 8.0), (12.0, 13.0), (2.0, 16.0), (2.0, 14.0)]);
            fill(&[(12.0, 17.0), (16.5, 20.0), (16.5, 21.5), (7.5, 21.5), (7.5, 20.0)]);
        }
        "idea" => {
            painter.circle_filled(p(12.0, 9.5), 6.5 * k, color);
            fill(&[(8.5, 13.0), (15.5, 13.0), (14.5, 17.0), (9.5, 17.0)]);
            line(&[(9.5, 19.0), (14.5, 19.0)]);
            line(&[(10.5, 21.5), (13.5, 21.5)]);
        }
        "heart" => {
            painter.circle_filled(p(8.0, 9.0), 4.8 * k, color);
            painter.circle_filled(p(16.0, 9.0), 4.8 * k, color);
            fill(&[(3.6, 11.0), (20.4, 11.0), (12.0, 21.0)]);
        }
        "star" => {
            let pts = star(12.0, 12.5, 10.0);
            for i in 0..5 {
                let a = pts[2 * i];
                let b = pts[(2 * i + 1) % 10];
                let c = pts[(2 * i + 9) % 10];
                fill(&[a, b, (12.0, 12.5), c]);
            }
        }
        "code" => {
            line(&[(8.0, 6.0), (2.5, 12.0), (8.0, 18.0)]);
            line(&[(16.0, 6.0), (21.5, 12.0), (16.0, 18.0)]);
            line(&[(13.5, 4.5), (10.5, 19.5)]);
        }
        "sport" => {
            painter.circle_filled(p(14.0, 4.0), 2.2 * k, color);
            line(&[(13.0, 7.0), (11.0, 13.0), (14.0, 16.0), (13.0, 21.0)]);
            line(&[(11.0, 13.0), (7.0, 17.0), (4.0, 17.0)]);
            line(&[(7.0, 9.5), (12.5, 7.5), (16.0, 11.0), (19.5, 11.0)]);
        }
        "health" => {
            painter.rect_filled(rect_at(9.0, 3.0, 15.0, 21.0), 1.5 * k, color);
            painter.rect_filled(rect_at(3.0, 9.0, 21.0, 15.0), 1.5 * k, color);
        }
        "food" => {
            line(&[(7.0, 3.0), (7.0, 21.0)]);
            line(&[(4.0, 3.0), (4.0, 8.0), (10.0, 8.0), (10.0, 3.0)]);
            fill(&[(17.0, 3.0), (20.0, 5.0), (20.0, 13.0), (17.0, 13.0)]);
            line(&[(17.5, 3.0), (17.5, 21.0)]);
        }
        "money" => {
            painter.rect_stroke(rect_at(3.0, 6.0, 21.0, 18.0), 2.5 * k, stroke, egui::StrokeKind::Middle);
            painter.circle_filled(p(12.0, 12.0), 2.8 * k, color);
            painter.circle_filled(p(6.5, 12.0), 1.0 * k, color);
            painter.circle_filled(p(17.5, 12.0), 1.0 * k, color);
        }
        "calendar" => {
            painter.rect_stroke(rect_at(3.0, 5.0, 21.0, 21.0), 2.0 * k, stroke, egui::StrokeKind::Middle);
            line(&[(3.0, 10.0), (21.0, 10.0)]);
            line(&[(8.0, 2.0), (8.0, 7.0)]);
            line(&[(16.0, 2.0), (16.0, 7.0)]);
            painter.circle_filled(p(9.0, 15.0), 2.0 * k, color);
        }
        "tasks" => {
            painter.circle_stroke(p(12.0, 12.0), 9.0 * k, stroke);
            line(&[(7.0, 12.0), (11.0, 16.0), (17.0, 8.0)]);
        }
        "clock" => {
            painter.circle_stroke(p(12.0, 12.0), 9.0 * k, stroke);
            line(&[(12.0, 5.0), (12.0, 12.0), (17.0, 15.0)]);
        }
        "flag" => {
            line(&[(5.0, 22.0), (5.0, 3.0)]);
            fill(&[(5.0, 3.0), (20.0, 3.0), (16.0, 8.0), (5.0, 8.0)]);
            fill(&[(5.0, 8.0), (16.0, 8.0), (20.0, 13.0), (5.0, 13.0)]);
        }
        "bookmark" => {
            line(&[(5.0, 21.0), (5.0, 3.0), (19.0, 3.0), (19.0, 21.0), (12.0, 16.0), (5.0, 21.0)]);
        }
        "camera" => {
            painter.rect_stroke(rect_at(2.0, 7.0, 22.0, 20.0), 2.0 * k, stroke, egui::StrokeKind::Middle);
            painter.circle_stroke(p(12.0, 13.0), 4.0 * k, stroke);
            fill(&[(7.0, 7.0), (9.0, 3.0), (15.0, 3.0), (17.0, 7.0)]);
        }
        "film" => {
            painter.rect_stroke(rect_at(3.0, 3.0, 21.0, 21.0), 2.0 * k, stroke, egui::StrokeKind::Middle);
            line(&[(7.0, 3.0), (7.0, 21.0)]);
            line(&[(17.0, 3.0), (17.0, 21.0)]);
            line(&[(3.0, 9.0), (7.0, 9.0)]);
            line(&[(17.0, 9.0), (21.0, 9.0)]);
            line(&[(3.0, 15.0), (7.0, 15.0)]);
            line(&[(17.0, 15.0), (21.0, 15.0)]);
            fill(&[(10.0, 8.0), (15.0, 12.0), (10.0, 16.0)]);
        }
        "computer" => {
            painter.rect_stroke(rect_at(2.0, 4.0, 22.0, 17.0), 2.0 * k, stroke, egui::StrokeKind::Middle);
            line(&[(12.0, 17.0), (12.0, 21.0)]);
            line(&[(6.0, 21.0), (18.0, 21.0)]);
        }
        "mail" => {
            painter.rect_stroke(rect_at(2.0, 5.0, 22.0, 19.0), 2.0 * k, stroke, egui::StrokeKind::Middle);
            line(&[(3.0, 6.0), (12.0, 13.0), (21.0, 6.0)]);
        }
        "chat" => {
            line(&[(3.0, 4.0), (21.0, 4.0), (21.0, 17.0), (11.0, 17.0), (6.0, 21.0), (6.0, 17.0), (3.0, 17.0), (3.0, 4.0)]);
            line(&[(7.0, 9.0), (17.0, 9.0)]);
            line(&[(7.0, 13.0), (14.0, 13.0)]);
        }
        "mountains" => {
            fill(&[(1.0, 20.0), (10.0, 4.0), (19.0, 20.0)]);
            fill(&[(12.0, 20.0), (17.0, 10.0), (23.0, 20.0)]);
        }
        "sun" => {
            painter.circle_stroke(p(12.0, 12.0), 5.0 * k, stroke);
            line(&[(12.0, 1.0), (12.0, 5.0)]);
            line(&[(12.0, 19.0), (12.0, 23.0)]);
            line(&[(1.0, 12.0), (5.0, 12.0)]);
            line(&[(19.0, 12.0), (23.0, 12.0)]);
            line(&[(4.0, 4.0), (7.0, 7.0)]);
            line(&[(17.0, 17.0), (20.0, 20.0)]);
            line(&[(4.0, 20.0), (7.0, 17.0)]);
            line(&[(17.0, 7.0), (20.0, 4.0)]);
        }
        "weather" => {
            painter.circle_filled(p(7.0, 13.0), 5.0 * k, color);
            painter.circle_filled(p(12.0, 10.0), 6.0 * k, color);
            painter.circle_filled(p(17.0, 13.0), 5.0 * k, color);
            fill(&[(7.0, 12.0), (17.0, 12.0), (17.0, 18.0), (7.0, 18.0)]);
        }
        "nature" => {
            line(&[(2.0, 22.0), (15.0, 9.0)]);
            line(&[(5.0, 18.0), (5.0, 11.0), (9.0, 6.0), (21.0, 3.0), (19.0, 14.0), (14.0, 19.0), (7.0, 19.0)]);
        }
        "location" => {
            painter.circle_stroke(p(12.0, 10.0), 7.0 * k, stroke);
            painter.circle_filled(p(12.0, 10.0), 2.0 * k, color);
            fill(&[(6.0, 14.0), (18.0, 14.0), (12.0, 23.0)]);
        }
        "car" => {
            painter.rect_stroke(rect_at(3.0, 10.0, 21.0, 18.0), 2.0 * k, stroke, egui::StrokeKind::Middle);
            line(&[(4.0, 10.0), (7.0, 4.0), (17.0, 4.0), (20.0, 10.0)]);
            line(&[(6.0, 18.0), (6.0, 21.0)]);
            line(&[(18.0, 18.0), (18.0, 21.0)]);
            painter.circle_filled(p(7.0, 14.0), 1.5 * k, color);
            painter.circle_filled(p(17.0, 14.0), 1.5 * k, color);
        }
        "coffee" => {
            line(&[(3.0, 8.0), (17.0, 8.0), (17.0, 14.0), (14.0, 18.0), (6.0, 18.0), (3.0, 14.0), (3.0, 8.0)]);
            line(&[(17.0, 9.0), (21.0, 9.0), (21.0, 13.0), (17.0, 14.0)]);
            line(&[(2.0, 21.0), (19.0, 21.0)]);
            line(&[(8.0, 2.0), (8.0, 5.0)]);
            line(&[(13.0, 2.0), (13.0, 5.0)]);
        }
        "gift" => {
            painter.rect_stroke(rect_at(4.0, 11.0, 20.0, 21.0), 2.0 * k, stroke, egui::StrokeKind::Middle);
            painter.rect_stroke(rect_at(2.0, 7.0, 22.0, 11.0), 2.0 * k, stroke, egui::StrokeKind::Middle);
            line(&[(12.0, 7.0), (12.0, 21.0)]);
            painter.circle_stroke(p(9.0, 5.0), 3.0 * k, stroke);
            painter.circle_stroke(p(15.0, 5.0), 3.0 * k, stroke);
        }
        "tools" => {
            fill(&[(2.0, 19.0), (13.0, 8.0), (16.0, 11.0), (5.0, 22.0)]);
            fill(&[(8.0, 6.0), (13.0, 2.0), (22.0, 11.0), (18.0, 15.0)]);
        }
        "homeAssistant" => {
            for part in paths("home-assistant") {
                line(part);
            }
        }
        "gear" => draw(painter, rect, Icon::Gear, color),
        "drawing" => draw(painter, rect, Icon::Pencil, color),
        "wifi" => {
            for r in [7.0, 12.0, 17.0] {
                let arc: Vec<_> = (-8..=8).map(|i| {
                    let a = i as f32 * 0.085;
                    (12.0 + r * a.sin(), 21.0 - r * a.cos())
                }).collect();
                line(&arc);
            }
            painter.circle_filled(p(12.0, 19.5), 1.8 * k, color);
        }
        "bolt" => {
            fill(&[(14.0, 1.0), (4.0, 14.0), (12.0, 14.0)]);
            fill(&[(10.0, 23.0), (20.0, 10.0), (12.0, 10.0)]);
        }
        "key" => {
            painter.circle_stroke(p(16.0, 8.0), 5.0 * k, stroke);
            line(&[(12.5, 11.5), (3.0, 21.0), (7.0, 21.0)]);
            line(&[(7.0, 17.0), (9.0, 19.0)]);
        }
        "shield" => fill(&[(12.0, 2.0), (21.0, 5.0), (20.0, 15.0), (17.0, 19.0), (12.0, 22.0), (7.0, 19.0), (4.0, 15.0), (3.0, 5.0)]),
        "network" => {
            painter.circle_stroke(p(12.0, 12.0), 9.5 * k, stroke);
            line(&[(2.5, 12.0), (21.5, 12.0)]);
            for d in [-4.0, 4.0] {
                line(&[(12.0, 2.5), (12.0 + d, 8.0), (12.0 + d, 16.0), (12.0, 21.5)]);
            }
        }
        "phone" => {
            painter.rect_stroke(rect_at(6.0, 2.0, 18.0, 22.0), 2.5 * k, stroke, egui::StrokeKind::Middle);
            line(&[(10.0, 18.5), (14.0, 18.5)]);
        }
        "headphones" => {
            line(&[(3.0, 17.0), (3.0, 10.0), (5.0, 6.0), (9.0, 3.0), (15.0, 3.0), (19.0, 6.0), (21.0, 10.0), (21.0, 17.0)]);
            for x in [2.0, 17.0] {
                painter.rect_filled(rect_at(x, 12.0, x + 5.0, 21.0), 2.0 * k, color);
            }
        }
        "games" => {
            line(&[(5.0, 6.0), (19.0, 6.0), (22.0, 17.0), (20.0, 19.0), (16.0, 15.0), (8.0, 15.0), (4.0, 19.0), (2.0, 17.0), (5.0, 6.0)]);
            line(&[(6.0, 10.5), (10.0, 10.5)]);
            line(&[(8.0, 8.5), (8.0, 12.5)]);
            painter.circle_filled(p(16.0, 10.5), 1.6 * k, color);
        }
        "people" => {
            for x in [7.0, 17.0] {
                painter.circle_filled(p(x, 7.0), 3.5 * k, color);
                painter.rect_filled(rect_at(x - 4.5, 12.0, x + 4.5, 20.0), 3.5 * k, color);
            }
        }
        "pets" => {
            for (x, y) in [(4.0, 10.0), (9.0, 5.5), (15.0, 5.5), (20.0, 10.0)] {
                painter.circle_filled(p(x, y), 2.3 * k, color);
            }
            fill(&[(5.0, 18.0), (10.0, 11.0), (14.0, 11.0), (19.0, 18.0), (17.0, 21.0), (7.0, 21.0)]);
        }
        "shopping" => {
            line(&[(2.0, 4.0), (5.0, 4.0), (8.0, 16.0), (19.0, 16.0), (22.0, 7.0), (6.0, 7.0)]);
            for x in [9.0, 18.0] {
                painter.circle_filled(p(x, 20.0), 1.7 * k, color);
            }
        }
        "tag" => {
            line(&[(3.0, 3.0), (12.0, 3.0), (22.0, 13.0), (13.0, 22.0), (3.0, 12.0), (3.0, 3.0)]);
            painter.circle_filled(p(8.0, 8.0), 1.7 * k, color);
        }
        "documents" => {
            line(&[(5.0, 2.0), (13.0, 2.0), (19.0, 8.0), (19.0, 22.0), (5.0, 22.0), (5.0, 2.0)]);
            line(&[(13.0, 2.0), (13.0, 8.0), (19.0, 8.0)]);
            for y in [12.0, 16.0] {
                line(&[(8.0, y), (16.0, y)]);
            }
        }
        "bell" => {
            fill(&[(3.0, 17.0), (6.0, 6.0), (12.0, 2.0), (18.0, 6.0), (21.0, 17.0)]);
            painter.circle_filled(p(12.0, 20.0), 2.0 * k, color);
        }
        "moon" => line(&[(11.0, 3.0), (6.0, 5.0), (3.0, 10.0), (4.0, 16.0), (8.0, 20.0), (15.0, 21.0), (21.0, 16.0), (15.0, 15.0), (11.0, 11.0), (11.0, 3.0)]),
        "flame" => line(&[(11.0, 2.0), (17.0, 8.0), (20.0, 15.0), (18.0, 20.0), (12.0, 22.0), (6.0, 20.0), (4.0, 14.0), (7.0, 9.0), (9.0, 13.0), (12.0, 8.0), (11.0, 2.0)]),
        "bike" => {
            for x in [5.0, 19.0] {
                painter.circle_stroke(p(x, 16.0), 3.8 * k, stroke);
            }
            line(&[(5.0, 16.0), (9.0, 8.0), (16.0, 8.0), (11.0, 16.0), (5.0, 16.0)]);
            line(&[(11.0, 16.0), (8.0, 5.0), (5.0, 5.0)]);
            line(&[(19.0, 16.0), (15.0, 4.0), (19.0, 4.0)]);
        }
        "motocross" => {
            for x in [4.7, 19.3] {
                painter.circle_stroke(p(x, 16.5), 3.5 * k, stroke);
            }
            line(&[(4.7, 16.5), (12.0, 14.0), (15.0, 8.0)]);
            line(&[(19.3, 16.5), (14.0, 4.0), (11.0, 4.0)]);
            line(&[(16.0, 9.0), (21.5, 8.0)]);
            line(&[(2.0, 7.0), (8.0, 9.0), (13.0, 9.0)]);
            fill(&[(5.0, 9.0), (10.0, 15.0), (13.0, 15.0), (16.0, 7.0), (12.0, 7.0)]);
        }
        "chart" => {
            fill(&[(3.0, 21.0), (3.0, 12.0), (7.0, 12.0), (7.0, 21.0)]);
            fill(&[(10.0, 21.0), (10.0, 3.0), (14.0, 3.0), (14.0, 21.0)]);
            fill(&[(17.0, 21.0), (17.0, 8.0), (21.0, 8.0), (21.0, 21.0)]);
        }
        "archive" => {
            painter.rect_filled(rect_at(2.0, 4.0, 22.0, 8.5), 1.5 * k, color);
            painter.rect_stroke(rect_at(4.0, 10.0, 20.0, 20.0), 1.5 * k, stroke, egui::StrokeKind::Middle);
            line(&[(9.5, 13.5), (14.5, 13.5)]);
        }
        _ => {}
    }
}

/// How a folder is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FolderState {
    Closed,
    /// The one shown, or under the pointer.
    Open,
    /// With notebooks or subfolders in it.
    Full,
    /// Chosen in the list.
    Selected,
}

/// A folder of that color. Gives the room there is for its symbol, on the front.
pub fn folder(painter: &Painter, rect: Rect, color: Color32, state: FolderState) -> Rect {
    let parts = paths(match state {
        FolderState::Closed => "folder",
        FolderState::Open => "folder-open",
        FolderState::Full => "folder-full",
        FolderState::Selected => "folder-selected",
    });
    let k = (rect.width() / 22.0).min(rect.height() / 18.0);
    let origin = rect.center() - egui::Vec2::splat(12.0 * k);
    let p = |q: &(f32, f32)| origin + egui::vec2(q.0, q.1) * k;
    let open = state == FolderState::Open;
    let front = if state == FolderState::Full { 3 } else { 1 };
    for (i, part) in parts.iter().enumerate() {
        let (points, closed) = without_end(part);
        let points: Vec<_> = points.iter().map(p).collect();
        if !closed {
            painter.add(Shape::line(points, Stroke::new(1.8 * k, folder_ink(color))));
            continue;
        }
        let fill = match i {
            0 => crate::theme::mix(color, Color32::BLACK, 0.32),
            1 if state == FolderState::Full => Color32::from_rgb(0xD7, 0xC6, 0xA5),
            2 if state == FolderState::Full => Color32::from_rgb(0xFF, 0xFA, 0xF0),
            _ => color,
        };
        fill_folder_layer(painter, &points, fill, i == front);
    }
    let center = if open { (13.0, 15.25) } else { (12.0, 14.25) };
    Rect::from_center_size(p(&center), egui::Vec2::splat(if open { 8.0 } else { 9.5 }) * k)
}

pub fn folder_ink(color: Color32) -> Color32 {
    if crate::theme::contrast(Color32::WHITE, color) >= 3.5 { Color32::WHITE } else { Color32::from_rgb(0x15, 0x18, 0x1F) }
}

fn fill_folder_layer(painter: &Painter, points: &[Pos2], color: Color32, front: bool) {
    let bounds = Rect::from_points(points);
    // Low enough to see over the tab of a folder.
    let middle = pos2(bounds.center().x, egui::lerp(bounds.y_range(), 0.6));
    let mut mesh = egui::Mesh::default();
    let top = crate::theme::mix(color, Color32::WHITE, 0.20);
    let bottom = crate::theme::mix(color, Color32::BLACK, 0.10);
    for &point in std::iter::once(&middle).chain(points) {
        let t = (point.y - bounds.top()) / bounds.height();
        mesh.colored_vertex(point, if front { crate::theme::mix(top, bottom, t) } else { color });
    }
    let n = points.len() as u32;
    (0..n).for_each(|i| mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n));
    painter.add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_drawn() {
        use Icon::*;
        for icon in [Back, Undo, Redo, Plus, Pen, Pencil, Highlighter, Eraser, Books, Gear, Lock, LockOpen, Ellipsis, Check, Chevron, Clock, Star, Trash, Lasso, Text, AddPage, Pages, Scissors, Copy, Duplicate, AlignLeft, AlignCenter, AlignRight, Minus, Search, Up, Down, Sidebar, Grip, Close] {
            let lines = paths(name_of(icon));
            assert!(!lines.is_empty(), "{icon:?}");
            assert!(lines.iter().all(|l| l.len() > 1 && l.iter().all(|q| (0.0..=24.0).contains(&q.0) && (0.0..=24.0).contains(&q.1))), "{icon:?}");
        }
    }

    #[test]
    fn folders_have_a_back_and_a_front_in_every_state() {
        for (name, sides, lines) in [("folder", 2, 0), ("folder-open", 2, 0), ("folder-full", 4, 0), ("folder-selected", 2, 1)] {
            let closed = paths(name).iter().filter(|l| without_end(l).1).count();
            assert_eq!((closed, paths(name).len() - closed), (sides, lines), "{name}");
        }
    }
}
