//! What an app shows of a cell while someone writes in it, before it is in the notebook:
//! the result, and the cells it refers to. And, for one with an error, where that comes from.

use super::{understood, Bound, Calculation, Cell, Key, Tables, Value};
use crate::document::Register;
use crate::formula::{BinaryOp, Expr, Formula, Function};
use crate::number::Locale;
use crate::ops::OpId;
use crate::table::{CellContent, CellStyle, ErrorKind, Format};
use serde::Serialize;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LookKind {
    Empty,
    Text,
    Number,
    Date,
    Formula,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CellLook {
    pub kind: LookKind,
    /// As the cell would show it.
    pub result: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause: Option<Cause>,
    /// In the order they are written, up to where the formula is understood.
    pub refs: Vec<LookRef>,
    pub style: CellStyle,
    /// The format in use, also when it comes from what is calculated.
    pub shown: Format,
}

/// The cells of a reference, and where that is in the text, in UTF-16 units.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LookRef {
    pub start: usize,
    pub length: usize,
    pub table: String,
    /// The first and the last one, by place.
    pub rows: [usize; 2],
    pub columns: [usize; 2],
}

/// The cell to look at for an error.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Cause {
    pub why: Why,
    pub table: String,
    pub row: String,
    pub column: String,
    /// As written in a formula of the table with the error.
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    /// It is divided by, and so is zero.
    Empty,
    Zero,
    /// It has text where a number is needed.
    Text,
    /// It has an error itself.
    Error,
}

impl Tables {
    /// How a cell would look with a text in it; None if the cell is not there.
    pub fn look(&self, table: &str, row: &str, column: &str, text: &str, locale: &Locale) -> Option<CellLook> {
        let key = self.shown_key(table, row, column)?;
        let (content, format, _) = self.read_input(key, text, locale);
        let own = &self.list[key.0 as usize];
        let mut style = own.style_of(key.1, key.2);
        if let Some((format, decimals)) = format {
            (style.format, style.decimals) = (format, style.decimals.or(decimals));
        }
        let (value, format, formula) = understood(&content);
        let bound = formula.iter().flat_map(|f| &f.refs).map(|r| self.find(key.0, r)).collect();
        let kind = match content {
            CellContent::Empty => LookKind::Empty,
            CellContent::Text(_) => LookKind::Text,
            CellContent::Number(_) => LookKind::Number,
            CellContent::Date(_) => LookKind::Date,
            CellContent::Formula(_) | CellContent::Draft(_) => LookKind::Formula,
        };
        let register = Register::new(content, OpId::zero());
        let mut cell = Cell { content: register, style: Register::new(None, OpId::zero()), formula, bound, value, format, mark: super::UNMARKED };
        if cell.formula.is_some() {
            (cell.value, cell.format) = if self.leads_to(&cell.bound, key) { (Value::Error(ErrorKind::Cycle), Format::Auto) } else { self.result(&cell) };
        }
        let shown = if style.format == Format::Auto { cell.format } else { style.format };
        Some(CellLook {
            kind,
            result: self.show(&cell, style, shown, locale),
            error: if let Value::Error(e) = cell.value { Some(e) } else { None },
            cause: self.cause(&cell, key),
            refs: self.written_refs(key, text, locale),
            style,
            shown,
        })
    }

    /// Whether calculating these cells needs another one.
    fn leads_to(&self, from: &[Option<Bound>], to: Key) -> bool {
        let mut open: Vec<Bound> = from.iter().flatten().copied().collect();
        let mut seen = HashSet::new();
        while let Some(b) = open.pop() {
            let Some(area) = self.area(&b) else { continue };
            let t = &self.list[b.table as usize];
            for r in area.rows {
                for c in area.columns.clone() {
                    let key = (b.table, t.columns.order[c], t.rows.order[r]);
                    if key == to {
                        return true;
                    }
                    if let Some(cell) = self.cell(key).filter(|c| c.formula.is_some() && seen.insert(key)) {
                        open.extend(cell.bound.iter().flatten());
                    }
                }
            }
        }
        false
    }

    fn written_refs(&self, key: Key, text: &str, locale: &Locale) -> Vec<LookRef> {
        let Some(formula) = text.trim().strip_prefix('=') else { return Vec::new() };
        let before = text.len() - text.trim_start().len() + 1;
        let units = |to: usize| text[..to].encode_utf16().count();
        let found = Formula::written_refs(formula, locale, &super::Seen { tables: self, key });
        let place = |(r, at): (crate::formula::Reference, std::ops::Range<usize>)| {
            let area = self.area(&self.find(key.0, &r)?)?;
            let start = units(before + at.start);
            Some(LookRef {
                start,
                length: units(before + at.end) - start,
                table: self.list[area.table as usize].id.clone(),
                rows: [area.rows.start, area.rows.end.checked_sub(1).filter(|e| *e >= area.rows.start)?],
                columns: [area.columns.start, area.columns.end.checked_sub(1).filter(|e| *e >= area.columns.start)?],
            })
        };
        found.into_iter().filter_map(place).collect()
    }

    /// The cell an error of a formula comes from.
    fn cause(&self, cell: &Cell, key: Key) -> Option<Cause> {
        let Value::Error(error) = cell.value else { return None };
        let formula = cell.formula.as_ref()?;
        let value = |k: &Key| self.cell(*k).map_or(&Value::Empty, |c| &c.value);
        let first = |is: &dyn Fn(&Value) -> bool| cell.bound.iter().flatten().flat_map(|b| self.keys(b)).find(|k| *k != key && is(value(k)));
        let (at, why) = if let Some(k) = first(&|v| matches!(v, Value::Error(_))) {
            (k, Why::Error)
        } else if error == ErrorKind::Value {
            (first(&|v| matches!(v, Value::Text(_)))?, Why::Text)
        } else if error == ErrorKind::Division {
            let c = Calculation { tables: self, cell };
            let mut refs = Vec::new();
            refs_in(divisor(&c, &formula.expr)?, &mut refs);
            let mut keys = refs.iter().filter_map(|i| cell.bound.get(*i)?.as_ref()).flat_map(|b| self.keys(b));
            let k = keys.find(|k| matches!(value(k), Value::Empty) || *value(k) == Value::Number(0.0))?;
            (k, if *value(&k) == Value::Empty { Why::Empty } else { Why::Zero })
        } else {
            return None;
        };
        let (own, t) = (&self.list[key.0 as usize], &self.list[at.0 as usize]);
        let (row, column) = (&t.rows.lines[at.2 as usize].id, &t.columns.lines[at.1 as usize].id);
        Some(Cause { why, table: t.id.clone(), row: row.clone(), column: column.clone(), name: self.reference(&own.id, &t.id, (row, column), None)? })
    }

    fn keys(&self, b: &Bound) -> Vec<Key> {
        let Some(area) = self.area(b) else { return Vec::new() };
        let t = &self.list[b.table as usize];
        area.rows.flat_map(|r| area.columns.clone().map(move |c| (r, c))).map(|(r, c)| (b.table, t.columns.order[c], t.rows.order[r])).collect()
    }
}

/// What a formula divides by where that is zero.
fn divisor<'a>(c: &Calculation, e: &'a Expr) -> Option<&'a Expr> {
    match e {
        Expr::Binary(op, a, b) => {
            let inside = divisor(c, a).or_else(|| divisor(c, b));
            inside.or_else(|| (*op == BinaryOp::Divide && matches!(c.value(b), Ok(Value::Empty | Value::Number(0.0) | Value::Bool(false)))).then_some(b))
        }
        Expr::Negative(a) | Expr::Percent(a) | Expr::Degrees(a) | Expr::Parens(a) => divisor(c, a),
        // The average of no numbers.
        Expr::Call(Function::Average, _) if c.value(e) == Err(ErrorKind::Division) => Some(e),
        Expr::Call(_, args) => args.iter().find_map(|a| divisor(c, a)),
        _ => None,
    }
}

fn refs_in(e: &Expr, out: &mut Vec<usize>) {
    match e {
        Expr::Ref(i) => out.push(*i),
        Expr::Negative(a) | Expr::Percent(a) | Expr::Degrees(a) | Expr::Parens(a) => refs_in(a, out),
        Expr::Binary(_, a, b) => [a, b].into_iter().for_each(|e| refs_in(e, out)),
        Expr::Call(_, args) => args.iter().for_each(|e| refs_in(e, out)),
        _ => {}
    }
}
