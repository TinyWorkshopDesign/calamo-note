//! Operations: the unit of the append-only log, and their JSON encoding.

use crate::cover::Cover;
use crate::model::{Background, InkPoint, PageTemplate, Paper, Stroke, StrokeStyle};
use crate::table::TableChange;
use crate::text::{TextBox, TextContent, TextFrame};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::HashSet;

/// Total order of operations: Lamport clock, then device id.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OpId {
    pub lamport: u64,
    pub device: String,
}

impl OpId {
    pub fn zero() -> OpId {
        OpId { lamport: 0, device: String::new() }
    }
    /// Id of the n-th entity created by this operation.
    pub fn entity(&self, n: usize) -> String {
        format!("{}-{}-{}", self.device, self.lamport, n)
    }
}

/// Number of integers per encoded point.
pub const POINT_FIELDS: usize = 6;

/// x, y in 1/100 pt; pressure in 1/1000; altitude, azimuth in milliradians; t in ms.
pub fn encode_point(p: &InkPoint) -> [i32; POINT_FIELDS] {
    let q = |v: f32, s: f32| (v * s).round() as i32;
    [q(p.x, 100.0), q(p.y, 100.0), q(p.pressure, 1000.0), q(p.altitude, 1000.0), q(p.azimuth, 1000.0), q(p.t, 1000.0)]
}

pub fn decode_point(v: &[i32]) -> InkPoint {
    InkPoint {
        x: v[0] as f32 / 100.0,
        y: v[1] as f32 / 100.0,
        pressure: v[2] as f32 / 1000.0,
        altitude: v[3] as f32 / 1000.0,
        azimuth: v[4] as f32 / 1000.0,
        t: v[5] as f32 / 1000.0,
    }
}

/// Stroke as stored in the log.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StrokeRecord {
    pub id: String,
    pub page: String,
    #[serde(flatten)]
    pub style: StrokeStyle,
    /// Flat list, `POINT_FIELDS` integers per point (see `encode_point`).
    pub points: Vec<i32>,
}

impl From<&Stroke> for StrokeRecord {
    fn from(s: &Stroke) -> Self {
        StrokeRecord {
            id: s.id.clone(),
            page: s.page.clone(),
            style: s.style,
            points: s.points.iter().flat_map(encode_point).collect(),
        }
    }
}

impl StrokeRecord {
    pub fn to_stroke(&self) -> Stroke {
        Stroke {
            id: self.id.clone(),
            page: self.page.clone(),
            style: self.style,
            points: self.points.chunks_exact(POINT_FIELDS).map(decode_point).collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Change {
    SetTitle { title: String },
    /// Folder the notebook is listed in ("" = none).
    SetFolder { folder: String },
    /// When the notebook was put among the deleted ones, in milliseconds since
    /// 1970; 0 = it is not.
    SetDeleted { deleted: u64 },
    /// Whether the notebook is among the favorites.
    SetFavorite { favorite: bool },
    /// Cover shown in the list; an empty design shows the first page.
    SetCover { cover: Cover },
    AddPage {
        page: String,
        template: PageTemplate,
        /// Sort key among pages; absent: the page's creation rank.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        position: Option<f64>,
        /// Absent: default paper (A4 portrait, white).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        paper: Option<Paper>,
        /// Imported document page drawn under the ink (fixed for the page's life).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        background: Option<Background>,
        /// As in `SetPageRotation` (copies of turned pages); absent: 0.
        #[serde(default, skip_serializing_if = "is_zero")]
        rotation: u32,
    },
    SetPagePosition { page: String, position: f64 },
    /// Size before turning the page, like the strokes' coordinates.
    SetPagePaper { page: String, paper: Paper },
    /// Clockwise degrees (0, 90, 180, 270) the page is shown turned by.
    SetPageRotation { page: String, rotation: u32 },
    SetPageTemplate { page: String, template: PageTemplate },
    SetPageVisible { page: String, visible: bool },
    AddStroke { stroke: StrokeRecord },
    SetStrokeVisible { stroke: String, visible: bool },
    AddText { text: TextBox },
    SetTextFrame { text: String, frame: TextFrame },
    SetTextContent { text: String, content: TextContent },
    SetTextVisible { text: String, visible: bool },
    /// Written in `Op::tables`, never among the others.
    #[serde(skip)]
    Table(TableChange),
}

impl Change {
    /// What the list shows of a secure notebook while it is locked, by the names in the
    /// log. Everything else is only ever written encrypted.
    pub const LISTED: [&'static str; 5] = ["setTitle", "setFolder", "setDeleted", "setFavorite", "setCover"];

    /// The register it sets (which one, of what); None for creations.
    fn register(&self) -> Option<(u8, Cow<'_, str>)> {
        let (n, id): (u8, &str) = match self {
            Change::Table(t) => return t.register(),
            Change::AddPage { .. } | Change::AddStroke { .. } | Change::AddText { .. } => return None,
            Change::SetTitle { .. } => (0, ""),
            Change::SetFolder { .. } => (1, ""),
            Change::SetDeleted { .. } => (2, ""),
            Change::SetFavorite { .. } => (3, ""),
            Change::SetCover { .. } => (4, ""),
            Change::SetPagePosition { page, .. } => (5, &**page),
            Change::SetPagePaper { page, .. } => (6, page),
            Change::SetPageRotation { page, .. } => (7, page),
            Change::SetPageTemplate { page, .. } => (8, page),
            Change::SetPageVisible { page, .. } => (9, page),
            Change::SetStrokeVisible { stroke, .. } => (10, stroke),
            Change::SetTextFrame { text, .. } => (11, text),
            Change::SetTextContent { text, .. } => (12, text),
            Change::SetTextVisible { text, .. } => (13, text),
        };
        Some((n, id.into()))
    }
}

/// Changes made one after the other as those of a single operation, in which only
/// the first to set a register counts: keeps the last one of each.
pub fn merged(changes: &[Change]) -> Vec<Change> {
    let mut seen = HashSet::new();
    let mut out: Vec<Change> = changes.iter().rev().filter(|c| c.register().is_none_or(|r| seen.insert(r))).cloned().collect();
    out.reverse();
    out
}

fn is_zero(v: &u32) -> bool {
    *v == 0
}

/// One line of a device log: of a notebook, unless said otherwise.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Op<C = Change> {
    pub lamport: u64,
    pub device: String,
    /// Wall clock time in milliseconds since 1970 (informational only, never used for ordering).
    #[serde(default)]
    pub time: u64,
    pub changes: Vec<C>,
    /// Applied after the others, with them. Versions without tables skip an operation with
    /// a change they do not know, but not one with a field they do not know.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tables: Vec<TableChange>,
}

impl<C> Op<C> {
    pub fn id(&self) -> OpId {
        OpId { lamport: self.lamport, device: self.device.clone() }
    }
    pub fn cmp_order(&self, other: &Self) -> Ordering {
        (self.lamport, &self.device).cmp(&(other.lamport, &other.device))
    }
    pub fn to_line(&self) -> String
    where
        C: Serialize,
    {
        let mut s = serde_json::to_string(self).expect("op serializes");
        s.push('\n');
        s
    }
}

/// Parses a device log. Lines that do not parse (a torn last line after a crash,
/// or a line from a newer format version) are skipped.
pub fn parse_log<C: DeserializeOwned>(text: &str) -> Vec<Op<C>> {
    let complete = match text.rfind('\n') {
        Some(i) => &text[..=i],
        None => "",
    };
    complete
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Color, Tool};

    #[test]
    fn point_encoding_is_stable() {
        let p = InkPoint { x: 12.3456, y: -7.891, pressure: 0.1234, altitude: 1.0123, azimuth: -2.5, t: 0.123456 };
        let q = p.quantized();
        assert_eq!(q, q.quantized());
        assert_eq!(encode_point(&q), encode_point(&p));
        assert!((q.x - 12.35).abs() < 1e-4);
    }

    #[test]
    fn op_round_trip() {
        let stroke = Stroke {
            id: "d-1-0".into(),
            page: "d-0-0".into(),
            style: StrokeStyle::new(Tool::Pen, Color(0x1c1c1eff), 2.0),
            points: vec![InkPoint::new(1.0, 2.0, 0.5).quantized(), InkPoint::new(3.0, 4.0, 0.25).quantized()],
        };
        let op = Op {
            lamport: 7,
            device: "abc".into(),
            time: 1,
            changes: vec![
                Change::AddStroke { stroke: StrokeRecord::from(&stroke) },
                Change::SetPageTemplate { page: "d-0-0".into(), template: PageTemplate::Grid },
            ],
            tables: Vec::new(),
        };
        let line = op.to_line();
        assert!(line.contains("\"type\":\"addStroke\""));
        assert!(line.contains("\"color\":\"#1c1c1eff\""));
        let back: Vec<Op> = parse_log(&line);
        assert_eq!(back, vec![op.clone()]);
        match &back[0].changes[0] {
            Change::AddStroke { stroke: r } => assert_eq!(r.to_stroke(), stroke),
            _ => panic!(),
        }
    }

    #[test]
    fn torn_and_unknown_lines_are_skipped() {
        let op = Op { lamport: 1, device: "a".into(), time: 0, changes: vec![Change::SetTitle { title: "x".into() }], tables: Vec::new() };
        let text = format!("{}{{\"lamport\":2,\"device\":\"a\",\"changes\":[{{\"type\":\"fromTheFuture\"}}]}}\n{}{{\"lamport\":3,", op.to_line(), op.to_line());
        assert_eq!(parse_log::<Change>(&text).len(), 2);
    }
}
