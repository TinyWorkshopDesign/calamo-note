//! Handwriting on a page, split in lines for text recognition.
//!
//! Strokes are never changed once written, so the ids of those that are visible
//! tell whether a page, or a line, still says what it did when it was read.

use crate::geometry::Rect;
use crate::model::Stroke;

/// Strokes written next to each other, in writing order.
#[derive(Clone, Debug, PartialEq)]
pub struct InkLine {
    /// The same as long as the line has the same strokes, turned the same way.
    pub key: u64,
    /// Typical height of its letters, in points.
    pub height: f32,
    /// Indices in the strokes given.
    pub strokes: Vec<usize>,
}

/// Fingerprint of a set of strokes on a page turned by some quarter turns, in any
/// order; 0 if there are none.
pub fn ink_key<'a>(strokes: impl Iterator<Item = &'a Stroke>, turns: u8) -> u64 {
    let mut sum = 0u64;
    let mut any = false;
    for s in strokes {
        // FNV-1a, then mixed so that sums of similar ids do not meet.
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for b in s.id.bytes() {
            h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
        }
        sum = sum.wrapping_add(mix(h));
        any = true;
    }
    if any {
        mix(sum.wrapping_add(turns as u64)).max(1)
    } else {
        0
    }
}

fn mix(mut h: u64) -> u64 {
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^ (h >> 31)
}

/// The lines of writing among the strokes of a page, from the top. Letters are
/// joined to those beside them, so lines can climb and columns stay apart; dots,
/// accents and dashes go with the nearest letters. Rules and large drawings are left out.
pub fn lines(strokes: &[&Stroke], turns: u8) -> Vec<InkLine> {
    let boxes: Vec<Rect> = strokes.iter().map(|s| bounds(s)).collect();
    let height = |i: usize| boxes[i].max_y - boxes[i].min_y;
    let width = |i: usize| boxes[i].max_x - boxes[i].min_x;
    let middle = |i: usize| (boxes[i].max_y + boxes[i].min_y) / 2.0;

    // The typical letter: dots and dashes would make it too small.
    let mut heights: Vec<f32> = (0..strokes.len()).map(height).filter(|h| *h > 2.0).collect();
    if heights.is_empty() {
        return Vec::new();
    }
    let typical = median(&mut heights);
    let mut letters: Vec<usize> = Vec::new();
    let mut marks: Vec<usize> = Vec::new();
    for i in 0..strokes.len() {
        if height(i) > typical * 6.0 || (height(i) < width(i) * 0.12 && width(i) > typical * 5.0) {
            continue;
        }
        if height(i) < typical * 0.4 {
            marks.push(i);
        } else {
            letters.push(i);
        }
    }

    letters.sort_by(|a, b| boxes[*a].min_x.total_cmp(&boxes[*b].min_x));
    let widest = letters.iter().map(|i| width(*i)).fold(0.0, f32::max);
    let mut parent: Vec<usize> = (0..strokes.len()).collect();
    for (n, &a) in letters.iter().enumerate() {
        for &b in &letters[n + 1..] {
            if boxes[b].min_x > boxes[a].min_x + widest + typical * 2.5 * GAP {
                break;
            }
            let size = height(a).max(height(b)).min(typical * 2.5);
            let gap = boxes[b].min_x - boxes[a].max_x;
            let overlap = boxes[a].max_y.min(boxes[b].max_y) - boxes[a].min_y.max(boxes[b].min_y);
            if gap < size * GAP && (middle(a) - middle(b)).abs() < size * 0.6 && overlap > height(a).min(height(b)) * 0.35 {
                let (x, y) = (root(&mut parent, a), root(&mut parent, b));
                parent[x] = y;
            }
        }
    }
    let distance = |m: usize, l: usize| {
        let dx = (boxes[l].min_x - boxes[m].max_x).max(boxes[m].min_x - boxes[l].max_x).max(0.0);
        let dy = (boxes[l].min_y - boxes[m].max_y).max(boxes[m].min_y - boxes[l].max_y).max(0.0);
        // Dashes are beside the letters, dots above them more often than below.
        let above = if middle(m) > boxes[l].max_y { 2.0 } else { 1.0 };
        dx * 0.5 + dy * above
    };
    // Part of a letter, such as the arm of an F, can be too far from the middle of the line.
    let roots: Vec<usize> = (0..strokes.len()).map(|i| root(&mut parent, i)).collect();
    for &a in letters.iter().filter(|a| letters.iter().filter(|b| roots[**b] == roots[**a]).count() == 1) {
        let nearest = letters.iter().filter(|l| **l != a).map(|l| (distance(a, *l), *l)).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((d, l)) = nearest {
            if d < typical * 0.3 {
                let (x, y) = (root(&mut parent, a), root(&mut parent, l));
                parent[x] = y;
            }
        }
    }
    for &m in &marks {
        let nearest = letters.iter().map(|l| (distance(m, *l), *l)).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((d, l)) = nearest {
            if d < typical * 1.5 {
                parent[m] = root(&mut parent, l);
            }
        }
    }

    let mut groups: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for i in letters.iter().chain(&marks) {
        groups.entry(root(&mut parent, *i)).or_default().push(*i);
    }
    let mut out: Vec<(f32, f32, InkLine)> = groups
        .into_values()
        .filter_map(|mut strokes_in| {
            strokes_in.sort_unstable();
            let mut heights: Vec<f32> = strokes_in.iter().map(|i| height(*i)).filter(|h| *h >= typical * 0.4).collect();
            if heights.is_empty() {
                return None;
            }
            let height = median(&mut heights);
            let left = strokes_in.iter().map(|i| boxes[*i].min_x).fold(f32::MAX, f32::min);
            let mut middles: Vec<f32> = strokes_in.iter().map(|i| middle(*i)).collect();
            let key = ink_key(strokes_in.iter().map(|i| strokes[*i]), turns);
            Some((median(&mut middles), left, InkLine { key, height, strokes: strokes_in }))
        })
        .collect();
    // Top to bottom; pieces at the same height from the left.
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut start = 0;
    for i in 1..=out.len() {
        if i == out.len() || out[i].0 - out[start].0 > typical * 0.7 {
            out[start..i].sort_by(|a, b| a.1.total_cmp(&b.1));
            start = i;
        }
    }
    out.into_iter().map(|(_, _, l)| l).collect()
}

/// How far apart words of a line can be, in heights of a letter.
const GAP: f32 = 5.0;

fn bounds(s: &Stroke) -> Rect {
    let mut r = Rect::empty();
    for p in &s.points {
        r.include(p.x, p.y);
    }
    r
}

fn median(values: &mut [f32]) -> f32 {
    values.sort_by(f32::total_cmp);
    values[values.len() / 2]
}

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Color, Dash, InkPoint, StrokeStyle, Tool};

    fn stroke(id: usize, points: &[(f32, f32)]) -> Stroke {
        let style = StrokeStyle { tool: Tool::Pen, color: Color(0xff), width: 1.5, dash: Dash::from_index(0), pressure: false, nib_turned: false };
        let points = points.iter().map(|&(x, y)| InkPoint { x, y, pressure: 0.3, altitude: 1.0, azimuth: 0.0, t: 0.0 }).collect();
        Stroke { id: format!("d-{id}-0"), page: "p".into(), style, points }
    }

    /// Letters 6 wide and 10 high from x, y (their top), 9 apart, climbing by `slope`.
    fn word(first: usize, n: usize, x: f32, y: f32, slope: f32) -> Vec<Stroke> {
        (0..n)
            .map(|i| {
                let (x, y) = (x + 9.0 * i as f32, y - slope * i as f32);
                stroke(first + i, &[(x, y), (x + 6.0, y + 10.0)])
            })
            .collect()
    }

    fn split(strokes: &[Stroke]) -> Vec<Vec<usize>> {
        lines(&strokes.iter().collect::<Vec<_>>(), 0).into_iter().map(|l| l.strokes).collect()
    }

    #[test]
    fn lines_are_split_and_ordered() {
        // The second line was written first.
        let mut s = word(0, 5, 50.0, 100.0, 0.0);
        s.extend(word(5, 5, 50.0, 78.0, 0.0));
        s.extend(word(10, 3, 130.0, 80.0, 0.0));
        assert_eq!(split(&s), vec![(5..13).collect::<Vec<_>>(), (0..5).collect()]);
    }

    #[test]
    fn a_climbing_line_stays_together() {
        assert_eq!(split(&word(0, 40, 50.0, 300.0, 1.5)).len(), 1);
    }

    #[test]
    fn columns_stay_apart() {
        let mut s = word(0, 5, 50.0, 100.0, 0.0);
        s.extend(word(5, 5, 300.0, 100.0, 0.0));
        assert_eq!(split(&s), vec![(0..5).collect::<Vec<_>>(), (5..10).collect()]);
    }

    #[test]
    fn dots_and_dashes_go_with_their_letters() {
        let mut s = word(0, 5, 50.0, 100.0, 0.0);
        s.extend(word(5, 5, 50.0, 122.0, 0.0));
        // Above the second line, below the first; a dash before the first.
        s.push(stroke(10, &[(62.0, 117.5)]));
        s.push(stroke(11, &[(38.0, 105.0), (44.0, 105.0)]));
        assert_eq!(split(&s), vec![vec![0, 1, 2, 3, 4, 11], vec![5, 6, 7, 8, 9, 10]]);
    }

    #[test]
    fn the_arm_of_a_letter_goes_with_it() {
        let mut s = word(0, 5, 50.0, 100.0, 0.0);
        s.push(stroke(5, &[(70.0, 100.0), (76.0, 95.0)]));
        assert_eq!(split(&s), vec![(0..6).collect::<Vec<_>>()]);
    }

    #[test]
    fn rules_drawings_and_lone_dots_are_left_out() {
        let mut s = word(0, 5, 50.0, 100.0, 0.0);
        s.push(stroke(5, &[(40.0, 113.0), (200.0, 114.0)]));
        s.push(stroke(6, &[(40.0, 90.0), (400.0, 500.0)]));
        s.push(stroke(7, &[(400.0, 700.0)]));
        assert_eq!(split(&s), vec![vec![0, 1, 2, 3, 4]]);
        assert!(split(&s[7..]).is_empty());
        assert!(split(&[]).is_empty());
    }

    #[test]
    fn keys_follow_the_strokes() {
        let s = word(0, 3, 0.0, 0.0, 0.0);
        let key = |ids: &[usize], turns| ink_key(ids.iter().map(|i| &s[*i]), turns);
        assert_eq!(key(&[0, 1, 2], 0), key(&[2, 0, 1], 0));
        assert_ne!(key(&[0, 1, 2], 0), key(&[0, 1], 0));
        assert_ne!(key(&[0, 1, 2], 0), key(&[0, 1, 2], 1));
        assert_eq!(key(&[], 1), 0);
    }
}
