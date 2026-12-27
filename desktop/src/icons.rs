//! Small drawings for buttons, on a grid of 24.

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
    Select,
    Sort,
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
}

pub fn draw(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let k = rect.width() / 24.0;
    let p = |x: f32, y: f32| pos2(rect.left() + x * k, rect.top() + y * k);
    let stroke = Stroke::new(1.7 * k, color);
    let line = |points: &[(f32, f32)]| {
        painter.add(Shape::line(points.iter().map(|q| p(q.0, q.1)).collect(), stroke));
    };
    let closed = |points: &[(f32, f32)]| {
        painter.add(Shape::closed_line(points.iter().map(|q| p(q.0, q.1)).collect(), stroke));
    };
    let turn = |mirror: bool| {
        let x = |v: f32| if mirror { 24.0 - v } else { v };
        line(&[(x(8.5), 4.5), (x(4.5), 8.5), (x(8.5), 12.5)]);
        let mut arc = vec![(x(4.5), 8.5), (x(14.5), 8.5)];
        arc.extend((0..=12).map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 / 12.0 * std::f32::consts::PI;
            (x(14.5 + 5.0 * a.cos()), 13.5 + 5.0 * a.sin())
        }));
        arc.push((x(9.0), 18.5));
        line(&arc);
    };
    match icon {
        Icon::Back => line(&[(14.5, 5.0), (7.5, 12.0), (14.5, 19.0)]),
        Icon::Undo => turn(false),
        Icon::Redo => turn(true),
        Icon::Plus => {
            line(&[(12.0, 5.0), (12.0, 19.0)]);
            line(&[(5.0, 12.0), (19.0, 12.0)]);
        }
        // A felt tip: the point down to the left.
        Icon::Pen => {
            closed(&[(16.5, 3.5), (20.5, 7.5), (10.0, 18.0), (6.0, 14.0)]);
            line(&[(6.0, 14.0), (4.0, 20.0), (10.0, 18.0)]);
        }
        Icon::Pencil => {
            closed(&[(17.0, 3.0), (21.0, 7.0), (8.0, 20.0), (3.0, 21.0), (4.0, 16.0)]);
            line(&[(14.0, 6.0), (18.0, 10.0)]);
        }
        Icon::Highlighter => {
            closed(&[(15.0, 3.0), (21.0, 9.0), (13.0, 16.0), (8.0, 11.0)]);
            closed(&[(8.0, 11.0), (13.0, 16.0), (10.5, 18.0), (6.0, 18.0), (6.0, 13.0)]);
            line(&[(3.0, 21.5), (21.0, 21.5)]);
        }
        Icon::Eraser => {
            closed(&[(13.5, 4.0), (20.5, 11.0), (12.5, 19.0), (8.0, 19.0), (3.5, 14.5)]);
            line(&[(8.5, 9.0), (15.5, 16.0)]);
            line(&[(8.0, 19.0), (20.0, 19.0)]);
        }
        Icon::Books => {
            closed(&[(4.0, 4.0), (8.0, 4.0), (8.0, 20.0), (4.0, 20.0)]);
            closed(&[(8.0, 4.0), (12.0, 4.0), (12.0, 20.0), (8.0, 20.0)]);
            closed(&[(13.5, 5.0), (17.0, 4.0), (20.5, 19.0), (17.0, 20.0)]);
        }
        // Eight teeth around a ring.
        Icon::Gear => {
            let c = p(12.0, 12.0);
            let points: Vec<Pos2> = (0..48)
                .map(|i| {
                    let a = i as f32 / 48.0 * std::f32::consts::TAU;
                    let tooth = (i / 3) % 2 == 0;
                    let r = if tooth { 8.6 } else { 6.6 } * k;
                    c + egui::vec2(a.cos(), a.sin()) * r
                })
                .collect();
            painter.add(Shape::closed_line(points, stroke));
            painter.circle_stroke(c, 2.8 * k, stroke);
        }
        Icon::Lock | Icon::LockOpen => {
            painter.rect_stroke(egui::Rect::from_min_max(p(5.0, 11.0), p(19.0, 20.5)), 2.0 * k, stroke, egui::StrokeKind::Middle);
            // Open, the shackle is lifted out of its right side.
            let (lift, right) = if icon == Icon::LockOpen { (3.0, 7.0) } else { (0.0, 11.0) };
            let mut arc = vec![(8.0, 11.0)];
            arc.extend((0..=12).map(|i| {
                let a = std::f32::consts::PI + i as f32 / 12.0 * std::f32::consts::PI;
                (12.0 + 4.0 * a.cos(), 7.5 - lift + 4.0 * a.sin())
            }));
            arc.push((16.0, right - lift));
            line(&arc);
            painter.circle_filled(p(12.0, 15.5), 1.3 * k, color);
        }
        Icon::Ellipsis => {
            painter.circle_stroke(p(12.0, 12.0), 9.0 * k, stroke);
            for x in [8.0, 12.0, 16.0] {
                painter.circle_filled(p(x, 12.0), 1.3 * k, color);
            }
        }
        Icon::Check => line(&[(5.0, 12.5), (10.0, 17.5), (19.5, 6.5)]),
        Icon::Lasso => {
            let loop_: Vec<(f32, f32)> = (0..=28)
                .map(|i| {
                    let a = i as f32 / 28.0 * std::f32::consts::TAU;
                    (12.0 + 8.0 * a.cos(), 9.5 + 5.5 * a.sin())
                })
                .collect();
            painter.extend(Shape::dashed_line(&loop_.iter().map(|q| p(q.0, q.1)).collect::<Vec<_>>(), stroke, 2.6 * k, 1.8 * k));
            line(&[(7.0, 13.5), (6.0, 17.0), (8.5, 20.5)]);
        }
        Icon::Text => {
            closed(&[(3.5, 4.5), (20.5, 4.5), (20.5, 19.5), (3.5, 19.5)]);
            line(&[(8.0, 8.5), (16.0, 8.5)]);
            line(&[(12.0, 8.5), (12.0, 16.5)]);
        }
        Icon::AddPage => {
            closed(&[(5.5, 3.5), (14.0, 3.5), (18.5, 8.0), (18.5, 20.5), (5.5, 20.5)]);
            line(&[(14.0, 3.5), (14.0, 8.0), (18.5, 8.0)]);
            line(&[(12.0, 10.5), (12.0, 17.5)]);
            line(&[(8.5, 14.0), (15.5, 14.0)]);
        }
        Icon::Pages => {
            closed(&[(8.0, 3.5), (20.5, 3.5), (20.5, 16.0), (8.0, 16.0)]);
            line(&[(16.0, 16.0), (16.0, 20.5), (3.5, 20.5), (3.5, 8.0), (8.0, 8.0)]);
        }
        Icon::Scissors => {
            painter.circle_stroke(p(7.0, 17.0), 3.0 * k, stroke);
            painter.circle_stroke(p(17.0, 17.0), 3.0 * k, stroke);
            line(&[(9.0, 14.8), (17.5, 3.5)]);
            line(&[(15.0, 14.8), (6.5, 3.5)]);
        }
        Icon::Copy => {
            closed(&[(8.5, 7.5), (19.5, 7.5), (19.5, 20.5), (8.5, 20.5)]);
            line(&[(15.5, 7.5), (15.5, 3.5), (4.5, 3.5), (4.5, 16.5), (8.5, 16.5)]);
        }
        Icon::Duplicate => {
            closed(&[(8.5, 7.5), (19.5, 7.5), (19.5, 20.5), (8.5, 20.5)]);
            line(&[(15.5, 7.5), (15.5, 3.5), (4.5, 3.5), (4.5, 16.5), (8.5, 16.5)]);
            line(&[(14.0, 11.0), (14.0, 17.0)]);
            line(&[(11.0, 14.0), (17.0, 14.0)]);
        }
        Icon::AlignLeft | Icon::AlignCenter | Icon::AlignRight => {
            for (i, w) in [16.0, 10.0, 16.0, 10.0].into_iter().enumerate() {
                let y = 6.0 + i as f32 * 4.0;
                let x = match icon {
                    Icon::AlignLeft => 4.0,
                    Icon::AlignCenter => 12.0 - w / 2.0,
                    _ => 20.0 - w,
                };
                line(&[(x, y), (x + w, y)]);
            }
        }
        Icon::Minus => line(&[(5.0, 12.0), (19.0, 12.0)]),
        Icon::Clock => {
            painter.circle_stroke(p(12.0, 12.0), 8.5 * k, stroke);
            line(&[(12.0, 7.0), (12.0, 12.0), (15.5, 14.0)]);
        }
        Icon::Star => closed(&star(12.0, 12.5, 9.0)),
        Icon::Trash => {
            line(&[(4.5, 6.5), (19.5, 6.5)]);
            line(&[(9.5, 6.5), (10.0, 4.0), (14.0, 4.0), (14.5, 6.5)]);
            closed(&[(6.5, 6.5), (7.5, 20.0), (16.5, 20.0), (17.5, 6.5)]);
            line(&[(10.0, 10.0), (10.0, 16.5)]);
            line(&[(14.0, 10.0), (14.0, 16.5)]);
        }
        Icon::Select => {
            painter.circle_stroke(p(12.0, 12.0), 8.5 * k, stroke);
            line(&[(8.0, 12.5), (11.0, 15.5), (16.5, 9.0)]);
        }
        Icon::Sort => {
            line(&[(8.0, 19.0), (8.0, 5.0)]);
            line(&[(4.5, 8.5), (8.0, 5.0), (11.5, 8.5)]);
            line(&[(16.0, 5.0), (16.0, 19.0)]);
            line(&[(12.5, 15.5), (16.0, 19.0), (19.5, 15.5)]);
        }
        Icon::Chevron => line(&[(9.0, 5.0), (16.0, 12.0), (9.0, 19.0)]),
        Icon::Search => {
            painter.circle_stroke(p(10.5, 10.5), 6.0 * k, stroke);
            line(&[(15.0, 15.0), (20.0, 20.0)]);
        }
        Icon::Up => line(&[(5.5, 15.0), (12.0, 8.5), (18.5, 15.0)]),
        Icon::Down => line(&[(5.5, 9.0), (12.0, 15.5), (18.5, 9.0)]),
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
    let p = |x: f32, y: f32| pos2(rect.left() + x * k, rect.top() + y * k);
    let pts = [(3.0, 6.0), (9.0, 6.0), (11.0, 8.0), (21.0, 8.0), (21.0, 19.0), (3.0, 19.0)];
    painter.add(Shape::closed_line(pts.iter().map(|q| p(q.0, q.1)).collect(), Stroke::new(1.7 * k, color)));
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

/// A folder of that color.
pub fn folder(painter: &Painter, rect: Rect, color: Color32) {
    let (w, h) = (rect.width(), rect.width() * 0.76);
    let top = rect.center().y - h / 2.0;
    let r = |x: f32, y: f32, x2: f32, y2: f32| Rect::from_min_max(Pos2::new(rect.left() + x * w, top + y * h), Pos2::new(rect.left() + x2 * w, top + y2 * h));
    painter.rect_filled(r(0.0, 0.0, 0.45, 0.5), w * 0.08, color);
    painter.rect_filled(r(0.0, 0.13, 1.0, 1.0), w * 0.09, color);
    painter.rect_filled(r(0.07, 0.25, 0.93, 0.32), w * 0.03, Color32::from_white_alpha(210));
}
