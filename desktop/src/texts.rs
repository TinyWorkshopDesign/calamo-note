//! Text boxes: how their text is laid out and drawn over the page, how it changes
//! when written in or formatted, and the editor that writes in one.

use crate::tools::{TEXT_SIZES, TextStyle};
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Stroke};
use notation_core::{Color, TextAlign, TextContent, TextRun};
use std::collections::BTreeSet;

/// What can be done to the look of text.
#[derive(Clone, Debug, PartialEq)]
pub enum Format {
    Font(String),
    /// Points.
    Size(f32),
    Bigger,
    Smaller,
    Color(u32),
    /// On, or off where all of it has it already.
    Bold,
    Italic,
    Underline,
    Strike,
    // Of the whole box.
    Align(TextAlign),
    Spacing(f32),
}

// MARK: - Look of each letter

/// The look of each letter, as runs of one letter (`length` is 1).
pub fn letters(c: &TextContent) -> Vec<TextRun> {
    let count = c.text.chars().count();
    let mut out = Vec::with_capacity(count);
    for r in &c.runs {
        for _ in 0..r.length {
            if out.len() < count {
                out.push(TextRun { length: 1, ..r.clone() });
            }
        }
    }
    out.resize(count, TextRun { length: 1, ..Default::default() });
    out
}

/// Back to runs: the same ones together, and none for the text that is as in the box.
fn runs(letters: Vec<TextRun>) -> Vec<TextRun> {
    let plain = TextRun { length: 1, ..Default::default() };
    let end = letters.iter().rposition(|r| *r != plain).map_or(0, |i| i + 1);
    let mut out: Vec<TextRun> = Vec::new();
    for r in letters.into_iter().take(end) {
        match out.last_mut() {
            Some(last) if TextRun { length: 1, ..last.clone() } == r => last.length += 1,
            _ => out.push(r),
        }
    }
    out
}

/// With other text: what was typed looks like the letter before it.
pub fn retyped(c: &TextContent, text: &str) -> TextContent {
    let old: Vec<char> = c.text.chars().collect();
    let new: Vec<char> = text.chars().collect();
    let start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let end = old[start..].iter().rev().zip(new[start..].iter().rev()).take_while(|(a, b)| a == b).count();
    let mut looks = letters(c);
    let like = if start > 0 { looks[start - 1].clone() } else { looks.first().cloned().unwrap_or_default() };
    let typed = vec![TextRun { length: 1, ..like }; new.len() - start - end];
    looks.splice(start..old.len() - end, typed);
    let mut out = TextContent { text: text.to_owned(), ..c.clone() };
    out.runs = runs(looks);
    out
}

fn next_size(size: f32, bigger: bool) -> f32 {
    let found = if bigger { TEXT_SIZES.iter().find(|s| **s > size + 0.01) } else { TEXT_SIZES.iter().rev().find(|s| **s < size - 0.01) };
    found.copied().unwrap_or(size)
}

/// Changed in letters `start..end` (all of them if None).
pub fn formatted(c: &TextContent, range: Option<(usize, usize)>, format: &Format) -> TextContent {
    let mut out = c.clone();
    match format {
        Format::Align(a) => {
            out.align = *a;
            return out;
        }
        Format::Spacing(s) => {
            out.spacing = (s * 100.0).round() as i32;
            return out;
        }
        _ => {}
    }
    let mut looks = letters(c);
    let count = looks.len();
    let (start, end) = range.map_or((0, count), |(a, b)| (a.min(b).min(count), a.max(b).min(count)));
    let whole = range.is_none() || start == end && count == 0;
    // Toggles go on unless all of them have it.
    let all = |get: fn(&TextRun, &TextContent) -> bool| (start..end).all(|i| get(&looks[i], c)) && (end > start || get(&TextRun::default(), c));
    let on = match format {
        Format::Bold => !all(|r, c| r.bold.unwrap_or(c.bold)),
        Format::Italic => !all(|r, c| r.italic.unwrap_or(c.italic)),
        Format::Underline => !all(|r, c| r.underline.unwrap_or(c.underline)),
        Format::Strike => !all(|r, c| r.strike.unwrap_or(c.strike)),
        _ => false,
    };
    if whole {
        match format {
            Format::Font(f) => out.font = f.clone(),
            Format::Size(s) => out.size = (s * 100.0).round() as i32,
            Format::Bigger | Format::Smaller => out.size = (next_size(c.size as f32 / 100.0, *format == Format::Bigger) * 100.0).round() as i32,
            Format::Color(v) => out.color = Color(*v),
            Format::Bold => out.bold = on,
            Format::Italic => out.italic = on,
            Format::Underline => out.underline = on,
            Format::Strike => out.strike = on,
            Format::Align(_) | Format::Spacing(_) => {}
        }
        for r in &mut looks {
            match format {
                Format::Font(_) => r.font = None,
                Format::Size(_) | Format::Bigger | Format::Smaller => r.size = None,
                Format::Color(_) => r.color = None,
                Format::Bold => r.bold = None,
                Format::Italic => r.italic = None,
                Format::Underline => r.underline = None,
                Format::Strike => r.strike = None,
                Format::Align(_) | Format::Spacing(_) => {}
            }
        }
    } else {
        for r in &mut looks[start..end] {
            match format {
                Format::Font(f) => r.font = Some(f.clone()),
                Format::Size(s) => r.size = Some((s * 100.0).round() as i32),
                Format::Bigger | Format::Smaller => {
                    let now = r.size.unwrap_or(c.size) as f32 / 100.0;
                    r.size = Some((next_size(now, *format == Format::Bigger) * 100.0).round() as i32);
                }
                Format::Color(v) => r.color = Some(Color(*v)),
                Format::Bold => r.bold = Some(on),
                Format::Italic => r.italic = Some(on),
                Format::Underline => r.underline = Some(on),
                Format::Strike => r.strike = Some(on),
                Format::Align(_) | Format::Spacing(_) => {}
            }
        }
    }
    // What says the same as the box says nothing.
    for r in &mut looks {
        r.font = r.font.take().filter(|f| *f != out.font);
        r.size = r.size.filter(|s| *s != out.size);
        r.color = r.color.filter(|v| *v != out.color);
        r.bold = r.bold.filter(|v| *v != out.bold);
        r.italic = r.italic.filter(|v| *v != out.italic);
        r.underline = r.underline.filter(|v| *v != out.underline);
        r.strike = r.strike.filter(|v| *v != out.strike);
    }
    out.runs = runs(looks);
    out
}

/// How letters `start..end` look (the box itself if there are none): what the options show.
pub fn look(c: &TextContent, range: Option<(usize, usize)>) -> TextStyle {
    let mut style = TextStyle::of(c);
    let looks = letters(c);
    let Some((a, b)) = range else { return style };
    let (a, b) = (a.min(b), a.max(b));
    // The letter before the cursor, or the first of the selection.
    let at = if a == b { a.checked_sub(1) } else { Some(a) };
    if let Some(r) = at.and_then(|i| looks.get(i)) {
        style.font = r.font.clone().unwrap_or(style.font);
        style.size = r.size.map_or(style.size, |s| s as f32 / 100.0);
        style.color = r.color.map_or(style.color, |v| v.0);
        style.bold = r.bold.unwrap_or(style.bold);
        style.italic = r.italic.unwrap_or(style.italic);
        style.underline = r.underline.unwrap_or(style.underline);
        style.strike = r.strike.unwrap_or(style.strike);
    }
    style
}

// MARK: - Layout

pub fn color32(c: Color) -> Color32 {
    let [r, g, b, a] = c.rgba();
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// The text of a box laid out at `k` screen points per page point, wrapped at its width.
pub fn job(c: &TextContent, width: f32, k: f32, fonts: &BTreeSet<String>) -> LayoutJob {
    let mut job = LayoutJob { wrap: egui::text::TextWrapping { max_width: width * k, ..Default::default() }, ..Default::default() };
    job.halign = match c.align {
        TextAlign::Left => egui::Align::Min,
        TextAlign::Center => egui::Align::Center,
        TextAlign::Right => egui::Align::Max,
    };
    let spacing = c.spacing as f32 / 100.0;
    let looks = letters(c);
    let mut add = |text: &str, r: &TextRun| {
        let size = r.size.unwrap_or(c.size) as f32 / 100.0 * k;
        let color = color32(r.color.unwrap_or(c.color));
        let family = crate::fonts::of_text(r.font.as_deref().unwrap_or(&c.font), r.bold.unwrap_or(c.bold), fonts);
        let line = Stroke::new((size / 14.0).max(1.0), color);
        let format = TextFormat {
            font_id: FontId::new(size.max(0.5), family),
            color,
            italics: r.italic.unwrap_or(c.italic),
            underline: if r.underline.unwrap_or(c.underline) { line } else { Stroke::NONE },
            strikethrough: if r.strike.unwrap_or(c.strike) { line } else { Stroke::NONE },
            line_height: (spacing != 1.0).then_some(size * 1.2 * spacing),
            ..Default::default()
        };
        job.append(text, 0.0, format);
    };
    // Letters that look the same go together.
    let mut start = 0;
    let chars: Vec<(usize, char)> = c.text.char_indices().collect();
    for i in 1..=chars.len() {
        if i == chars.len() || looks[i] != looks[start] {
            let from = chars[start].0;
            let to = chars.get(i).map_or(c.text.len(), |c| c.0);
            add(&c.text[from..to], &looks[start]);
            start = i;
        }
    }
    if c.text.is_empty() {
        // The height of an empty line.
        add("", &TextRun::default());
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    fn content(text: &str) -> TextContent {
        TextStyle::default().content().with_text(text)
    }

    trait WithText {
        fn with_text(self, text: &str) -> Self;
    }

    impl WithText for TextContent {
        fn with_text(mut self, text: &str) -> Self {
            self.text = text.into();
            self
        }
    }

    #[test]
    fn typing_keeps_the_look_of_the_letters() {
        let c = formatted(&content("hello world"), Some((0, 5)), &Format::Bold);
        assert_eq!(c.runs.len(), 1);
        assert_eq!((c.runs[0].length, c.runs[0].bold), (5, Some(true)));
        // Typed inside the bold word, it is bold.
        let c = retyped(&c, "helXlo world");
        assert_eq!(c.runs[0].length, 6);
        // Taking the bold part away leaves no runs.
        let c = retyped(&c, " world");
        assert!(c.runs.is_empty());
    }

    #[test]
    fn toggles_go_on_unless_all_have_it() {
        let c = formatted(&content("ab"), Some((0, 1)), &Format::Italic);
        let c = formatted(&c, None, &Format::Italic);
        assert!(c.italic && c.runs.is_empty());
        let c = formatted(&c, None, &Format::Italic);
        assert!(!c.italic);
        let c = formatted(&c, Some((1, 2)), &Format::Size(24.0));
        assert_eq!(look(&c, Some((2, 2))).size, 24.0);
        assert_eq!(look(&c, Some((1, 1))).size, 16.0);
        let c = formatted(&c, None, &Format::Bigger);
        assert_eq!((c.size, c.runs.len()), (1800, 0));
    }
}
