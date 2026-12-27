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
}

/// The tools and the main commands, as paths of SVG on the same grid.
fn path_of(icon: Icon) -> Option<&'static str> {
    Some(match icon {
        Icon::Pen => "M3 21L6 10L15 5L19 9L14 18Z M3 21L10 14M13 12a1.5 1.5 0 1 1-3 0 1.5 1.5 0 1 1 3 0M16 2L22 8",
        Icon::Highlighter => "M4 15L15 4L21 10L10 21Z M7 12L13 18M6 17L2 21H9",
        Icon::Eraser => "M3 14L14 3L21 10L10 21H9Z M8 9L15 16M10 21H22",
        Icon::Undo => "M9 5L3 11L9 17M3 11H15Q21 11 21 18",
        Icon::Redo => "M15 5L21 11L15 17M21 11H9Q3 11 3 18",
        Icon::Sidebar | Icon::Books => "M3 4H21V20H3ZM10 4V20M6 8H7M6 12H7",
        Icon::Search => "M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0M15 15l6 6",
        Icon::Star => "M12 2l3 7 7 .5-5 5 1.5 7-6.5-4-6.5 4 1.5-7-5-5L9 9z",
        Icon::Close => "M5 5l14 14M5 19L19 5",
        Icon::Plus => "M12 4v16M4 12h16",
        Icon::Back => "M15 5l-7 7 7 7",
        Icon::Chevron => "M9 5l7 7-7 7",
        Icon::Down => "M6 9l6 6 6-6",
        Icon::Up => "M6 15l6-6 6 6",
        Icon::Grip => "M9 5h.2M15 5h.2M9 12h.2M15 12h.2M9 19h.2M15 19h.2",
        _ => return None,
    })
}

/// Lines of a path with the commands used above, each with whether it is closed. Arcs are
/// halves of circles.
fn lines_of(path: &str) -> Vec<(Vec<(f32, f32)>, bool)> {
    let mut commands: Vec<(char, Vec<f32>)> = Vec::new();
    let mut word = String::new();
    let flush = |word: &mut String, commands: &mut Vec<(char, Vec<f32>)>| {
        if let (Ok(n), Some(last)) = (word.parse(), commands.last_mut()) {
            last.1.push(n);
        }
        word.clear();
    };
    for ch in path.chars() {
        match ch {
            'a'..='z' | 'A'..='Z' => {
                flush(&mut word, &mut commands);
                commands.push((ch, Vec::new()));
            }
            '-' => {
                flush(&mut word, &mut commands);
                word.push(ch);
            }
            '.' if word.contains('.') => {
                flush(&mut word, &mut commands);
                word.push(ch);
            }
            '.' | '0'..='9' => word.push(ch),
            _ => flush(&mut word, &mut commands),
        }
    }
    flush(&mut word, &mut commands);
    let mut out: Vec<(Vec<(f32, f32)>, bool)> = Vec::new();
    let (mut x, mut y) = (0.0, 0.0);
    for (command, values) in commands {
        let relative = command.is_ascii_lowercase();
        let count = match command.to_ascii_uppercase() {
            'M' | 'L' => 2,
            'H' | 'V' => 1,
            'Q' => 4,
            'A' => 7,
            _ => {
                if let Some(last) = out.last_mut() {
                    last.1 = true;
                    (x, y) = last.0[0];
                }
                continue;
            }
        };
        for (i, v) in values.chunks_exact(count).enumerate() {
            let at = |dx: f32, dy: f32| if relative { (x + dx, y + dy) } else { (dx, dy) };
            let from = (x, y);
            (x, y) = match command.to_ascii_uppercase() {
                'H' => (at(v[0], 0.0).0, y),
                'V' => (x, at(0.0, v[0]).1),
                _ => at(v[count - 2], v[count - 1]),
            };
            if command.eq_ignore_ascii_case(&'M') && i == 0 {
                out.push((vec![(x, y)], false));
                continue;
            }
            // After a closed one, another begins from where it did.
            if out.last().is_none_or(|l| l.1) {
                out.push((vec![from], false));
            }
            let line = &mut out.last_mut().unwrap().0;
            match command.to_ascii_uppercase() {
                'Q' => {
                    let (cx, cy) = if relative { (from.0 + v[0], from.1 + v[1]) } else { (v[0], v[1]) };
                    line.extend((1..=8).map(|i| {
                        let (t, u) = (i as f32 / 8.0, 1.0 - i as f32 / 8.0);
                        (u * u * from.0 + 2.0 * u * t * cx + t * t * x, u * u * from.1 + 2.0 * u * t * cy + t * t * y)
                    }));
                }
                'A' => {
                    let (cx, cy, r) = ((from.0 + x) / 2.0, (from.1 + y) / 2.0, v[0]);
                    let start = (from.1 - cy).atan2(from.0 - cx);
                    line.extend((1..=14).map(|i| {
                        let a = start + i as f32 / 14.0 * std::f32::consts::PI;
                        (cx + r * a.cos(), cy + r * a.sin())
                    }));
                }
                _ => line.push((x, y)),
            }
        }
    }
    out
}

pub fn draw(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let k = rect.width() / 24.0;
    let p = |x: f32, y: f32| pos2(rect.left() + x * k, rect.top() + y * k);
    let stroke = Stroke::new(1.8 * k, color);
    let line = |points: &[(f32, f32)]| {
        painter.add(Shape::line(points.iter().map(|q| p(q.0, q.1)).collect(), stroke));
        // Round ends. In one color with what is under: a see-through one would show them.
        if color.a() == 255 {
            for q in [points[0], points[points.len() - 1]] {
                painter.circle_filled(p(q.0, q.1), 0.9 * k, color);
            }
        }
    };
    if let Some(path) = path_of(icon) {
        for (points, is_closed) in lines_of(path) {
            if is_closed {
                painter.add(Shape::closed_line(points.iter().map(|q| p(q.0, q.1)).collect(), stroke));
            } else if icon == Icon::Grip {
                painter.circle_filled(p(points[0].0, points[0].1), 1.2 * k, color);
            } else {
                line(&points);
            }
        }
        return;
    }
    let closed = |points: &[(f32, f32)]| {
        painter.add(Shape::closed_line(points.iter().map(|q| p(q.0, q.1)).collect(), stroke));
    };
    match icon {
        Icon::Pencil => {
            closed(&[(17.0, 3.0), (21.0, 7.0), (8.0, 20.0), (3.0, 21.0), (4.0, 16.0)]);
            line(&[(14.0, 6.0), (18.0, 10.0)]);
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
        Icon::Trash => {
            line(&[(4.5, 6.5), (19.5, 6.5)]);
            line(&[(9.5, 6.5), (10.0, 4.0), (14.0, 4.0), (14.5, 6.5)]);
            closed(&[(6.5, 6.5), (7.5, 20.0), (16.5, 20.0), (17.5, 6.5)]);
            line(&[(10.0, 10.0), (10.0, 16.5)]);
            line(&[(14.0, 10.0), (14.0, 16.5)]);
        }
        // Drawn above.
        _ => {}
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_read() {
        assert_eq!(lines_of("M3 4H21V20H3ZM10 4V20"), [(vec![(3.0, 4.0), (21.0, 4.0), (21.0, 20.0), (3.0, 20.0)], true), (vec![(10.0, 4.0), (10.0, 20.0)], false)]);
        assert_eq!(lines_of("M9 5l7 7-7 7"), [(vec![(9.0, 5.0), (16.0, 12.0), (9.0, 19.0)], false)]);
        let star = lines_of(path_of(Icon::Star).unwrap());
        assert_eq!((star.len(), star[0].0[2]), (1, (22.0, 9.5)));
        for icon in [Icon::Pen, Icon::Highlighter, Icon::Eraser, Icon::Undo, Icon::Redo, Icon::Sidebar, Icon::Search, Icon::Folder, Icon::Grip] {
            for (points, _) in lines_of(path_of(icon).unwrap()) {
                assert!(points.iter().all(|p| (1.0..=23.0).contains(&p.0) && (1.0..=23.0).contains(&p.1)), "{icon:?} {points:?}");
            }
        }
    }
}
