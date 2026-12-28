//! Tables on a page, as they are in the file: what they are made of, and the changes
//! made to them. `sheet` puts them together and calculates. See docs/tables.md.

use crate::number::Locale;
use crate::text::TextAlign;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::borrow::Cow;

/// For what is added by hand; whatever comes in a file is read.
pub const MAX_ROWS: usize = 1000;
pub const MAX_COLUMNS: usize = 50;
pub const MAX_TABLES: usize = 200;
/// Characters in a cell, and in a formula.
pub const MAX_TEXT: usize = 10_000;
pub const MAX_FORMULA: usize = 2_000;
pub const MAX_NAME: usize = 60;

pub const DEFAULT_WIDTH: i32 = 9000;
pub const DEFAULT_HEIGHT: i32 = 2400;
pub const DEFAULT_SIZE: i32 = 1200;
/// Smallest side of a cell, and largest.
pub const LINE_SIZES: std::ops::RangeInclusive<i32> = 800..=200_000;

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// Where a table is, in the units of `TextFrame`. Its sides are those of its lines,
/// times `scale`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableFrame {
    pub x: i32,
    pub y: i32,
    /// Clockwise around `(x, y)`, in 1/100 degree.
    #[serde(default, skip_serializing_if = "is_default")]
    pub angle: i32,
    /// In thousandths.
    #[serde(default = "whole", skip_serializing_if = "is_whole")]
    pub scale: i32,
}

fn whole() -> i32 {
    1000
}

fn is_whole(v: &i32) -> bool {
    *v == 1000
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AxisKind {
    Row,
    Column,
}

/// What a row or a column is for. Totals of a whole column leave out headers and footers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    #[default]
    Body,
    Header,
    Footer,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    /// As written, or as what it is calculated from.
    #[default]
    Auto,
    Number,
    /// Euro.
    Currency,
    Percent,
    Date,
    Text,
}

/// How a cell shows its value, which stays the same.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellStyle {
    #[serde(default, skip_serializing_if = "is_default")]
    pub format: Format,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decimals: Option<u8>,
    /// None: numbers on the right, text where writing starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<TextAlign>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub bold: bool,
}

/// What was written in a cell, the same in every language.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CellContent {
    #[default]
    Empty,
    Text(String),
    /// `-1234.50`, `22%`: see `number`.
    Number(String),
    /// `2026-12-28`.
    Date(String),
    /// With references by id: see `formula`.
    Formula(String),
    /// A formula that can not be understood, as it was written.
    Draft(Draft),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    pub text: String,
    pub error: ErrorKind,
}

/// Why a cell has no value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    Syntax,
    /// An unknown function or table.
    Name,
    /// A cell, row, column or table that was deleted.
    Reference,
    /// Text where a number is needed.
    Value,
    Division,
    /// Too large, or not a number.
    Number,
    /// It depends on itself.
    Cycle,
}

const ERRORS: [(ErrorKind, &str, &str); 7] = [
    (ErrorKind::Syntax, "#ERROR!", "#ERRORE!"),
    (ErrorKind::Name, "#NAME?", "#NOME?"),
    (ErrorKind::Reference, "#REF!", "#RIF!"),
    (ErrorKind::Value, "#VALUE!", "#VALORE!"),
    (ErrorKind::Division, "#DIV/0!", "#DIV/0!"),
    (ErrorKind::Number, "#NUM!", "#NUM!"),
    (ErrorKind::Cycle, "#CYCLE!", "#CICLO!"),
];

impl ErrorKind {
    pub fn label(self, locale: &Locale) -> &'static str {
        let (_, en, it) = ERRORS[self as usize];
        if locale.is_italian() { it } else { en }
    }

    /// The error whose label `text` starts with, and the length of that.
    pub(crate) fn read(text: &str) -> Option<(ErrorKind, usize)> {
        ERRORS.iter().find_map(|&(e, en, it)| [en, it].into_iter().find(|l| text.starts_with(l)).map(|l| (e, l.len())))
    }
}

/// A row or a column.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineRecord {
    /// Unique among those of its table, also deleted ones.
    pub id: String,
    /// Sorts it among the others, compared byte by byte: see `key_between`.
    pub at: String,
    /// Height or width, in 1/100 point.
    pub size: i32,
    #[serde(default, skip_serializing_if = "is_default")]
    pub role: Role,
    /// Of the cells of a column that have none.
    #[serde(default, skip_serializing_if = "is_default")]
    pub style: CellStyle,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CellRecord {
    pub row: String,
    pub column: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub content: CellContent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<CellStyle>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TableRecord {
    pub id: String,
    pub page: String,
    #[serde(flatten)]
    pub frame: TableFrame,
    pub name: String,
    /// Of the letters, in 1/100 point.
    pub size: i32,
    pub rows: Vec<LineRecord>,
    pub columns: Vec<LineRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<CellRecord>,
}

/// Kept in `Op::tables`, which versions without tables skip while they read the rest.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum TableChange {
    AddTable { table: TableRecord },
    SetTableFrame { table: String, frame: TableFrame },
    SetTableName { table: String, name: String },
    SetTableSize { table: String, size: i32 },
    SetTableVisible { table: String, visible: bool },
    AddLine { table: String, axis: AxisKind, line: LineRecord },
    SetLinePosition { table: String, axis: AxisKind, line: String, at: String },
    SetLineSize { table: String, axis: AxisKind, line: String, size: i32 },
    SetLineRole { table: String, axis: AxisKind, line: String, role: Role },
    SetLineStyle { table: String, axis: AxisKind, line: String, style: CellStyle },
    SetLineVisible { table: String, axis: AxisKind, line: String, visible: bool },
    SetCell { table: String, row: String, column: String, content: CellContent },
    /// None: as the column.
    SetCellStyle { table: String, row: String, column: String, style: Option<CellStyle> },
    /// Of a newer version: it does nothing, and the changes beside it still count.
    #[serde(untagged)]
    Unknown(Value),
}

impl TableChange {
    /// As `Change::register`.
    pub(crate) fn register(&self) -> Option<(u8, Cow<'_, str>)> {
        let line = |n, table: &str, axis: &AxisKind, line: &str| Some((n, Cow::Owned(format!("{table}/{axis:?}/{line}"))));
        let cell = |n, table: &str, row: &str, column: &str| Some((n, Cow::Owned(format!("{table}/{row}/{column}"))));
        match self {
            TableChange::AddTable { .. } | TableChange::AddLine { .. } | TableChange::Unknown(_) => None,
            TableChange::SetTableFrame { table, .. } => Some((100, table.into())),
            TableChange::SetTableName { table, .. } => Some((101, table.into())),
            TableChange::SetTableSize { table, .. } => Some((102, table.into())),
            TableChange::SetTableVisible { table, .. } => Some((103, table.into())),
            TableChange::SetLinePosition { table, axis, line: l, .. } => line(104, table, axis, l),
            TableChange::SetLineSize { table, axis, line: l, .. } => line(105, table, axis, l),
            TableChange::SetLineRole { table, axis, line: l, .. } => line(106, table, axis, l),
            TableChange::SetLineStyle { table, axis, line: l, .. } => line(107, table, axis, l),
            TableChange::SetLineVisible { table, axis, line: l, .. } => line(108, table, axis, l),
            TableChange::SetCell { table, row, column, .. } => cell(109, table, row, column),
            TableChange::SetCellStyle { table, row, column, .. } => cell(110, table, row, column),
        }
    }
}

impl TableChange {
    /// As `document::redo_form`.
    pub(crate) fn redo_form(&self) -> TableChange {
        match self {
            TableChange::AddTable { table } => TableChange::SetTableVisible { table: table.id.clone(), visible: true },
            TableChange::AddLine { table, axis, line } => TableChange::SetLineVisible { table: table.clone(), axis: *axis, line: line.id.clone(), visible: true },
            other => other.clone(),
        }
    }
}

const KEY_DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

fn digit(c: u8) -> usize {
    KEY_DIGITS.iter().position(|d| *d == c).unwrap_or(0)
}

/// Keys of the lines of a new table, in order.
pub fn first_key(i: usize) -> String {
    let d = |n: usize| KEY_DIGITS[n % 62] as char;
    format!("{}{}{}V", d(i / 3844), d(i / 62), d(i))
}

/// A key between two others (None: the start or the end), of any length: there is always
/// room. `salt` keeps apart those made at the same time by two devices.
pub fn key_between(before: Option<&str>, after: Option<&str>, salt: &str) -> String {
    let (a, b) = (before.unwrap_or("").as_bytes(), after.map(str::as_bytes));
    let mut out = String::new();
    // Once below `after` at some digit, only `before` counts.
    let mut free = b.is_none();
    for i in 0.. {
        let low = a.get(i).map_or(0, |c| digit(*c));
        let high = if free { 62 } else { b.and_then(|b| b.get(i)).map_or(0, |c| digit(*c)) };
        if high > low + 1 {
            // One after the other they get longer more slowly.
            let next = if free && i < a.len() { low + 1 } else { (low + high) / 2 };
            out.push(KEY_DIGITS[next] as char);
            break;
        }
        // Keys that are the same, or damaged: just after the first.
        if high < low || (i >= a.len() && !free && b.is_none_or(|b| i >= b.len())) {
            out.push('V');
            break;
        }
        free = free || high > low;
        out.push(KEY_DIGITS[low] as char);
    }
    // FNV-1a: the same everywhere.
    let mut hash = salt.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    for _ in 0..2 {
        out.push(KEY_DIGITS[(hash % 62) as usize] as char);
        hash /= 62;
    }
    // Something must always fit before it.
    out.push('V');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_is_always_room_between_two_keys() {
        let first: Vec<String> = (0..MAX_ROWS).map(first_key).collect();
        assert!(first.windows(2).all(|w| w[0] < w[1]));
        // Always in the same place, from every side, then anywhere.
        for side in 0..3u64 {
            let mut keys = first[..3].to_vec();
            let mut dice = 7u64;
            for i in 0..600 {
                dice = dice.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let at = [1, keys.len() - 1, (dice >> 33) as usize % (keys.len() + 1)][side as usize];
                let key = key_between(at.checked_sub(1).map(|i| &*keys[i]), keys.get(at).map(|k| &**k), &i.to_string());
                keys.insert(at, key);
            }
            assert!(keys.windows(2).all(|w| w[0] < w[1]), "{side}");
            assert!(keys.iter().all(|k| !k.ends_with('0') && k.len() < 1000));
        }
        assert!(key_between(None, Some("000V"), "") < "000V".into());
        assert_ne!(key_between(Some("001V"), Some("002V"), "aaaa-5-0"), key_between(Some("001V"), Some("002V"), "bbbb-5-0"));
    }

    #[test]
    fn unknown_changes_are_kept_and_the_others_read() {
        let json = r#"[{"type":"setTableSize","table":"t","size":900},{"deep":[1],"table":"t","type":"fold"},{"type":"setCell","table":"t","row":"0","column":"1","content":{"number":"12.50"}}]"#;
        let changes: Vec<TableChange> = serde_json::from_str(json).unwrap();
        assert!(matches!(&changes[..], [TableChange::SetTableSize { size: 900, .. }, TableChange::Unknown(_), TableChange::SetCell { content: CellContent::Number(_), .. }]));
        assert_eq!(serde_json::to_string(&changes).unwrap(), json);
    }
}
