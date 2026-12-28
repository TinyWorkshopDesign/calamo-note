//! The value of a formula, and how it should look. Angles are in degrees.

use super::{Area, Cell, Tables, Value};
use crate::formula::{BinaryOp, Expr, Function, ENGLISH};
use crate::number;
use crate::table::{ErrorKind, Format};

/// The value of one formula.
pub(super) struct Calculation<'a> {
    pub(super) tables: &'a Tables,
    pub(super) cell: &'a Cell,
}

type Outcome<T> = Result<T, ErrorKind>;

fn finite(x: f64) -> Outcome<Value> {
    if x.is_finite() { Ok(Value::Number(x)) } else { Err(ErrorKind::Number) }
}

fn as_number(v: &Value) -> Outcome<f64> {
    match v {
        Value::Empty => Ok(0.0),
        Value::Number(x) => Ok(*x),
        Value::Bool(b) => Ok(*b as u8 as f64),
        Value::Text(_) => Err(ErrorKind::Value),
        Value::Error(e) => Err(*e),
    }
}

/// None if one can not come before the other.
fn compare(a: &Value, b: &Value) -> Option<std::cmp::Ordering> {
    match (a, b) {
        (Value::Empty, Value::Empty) => Some(std::cmp::Ordering::Equal),
        (Value::Text(a), Value::Text(b)) => Some(a.to_lowercase().cmp(&b.to_lowercase())),
        (Value::Empty, Value::Text(b)) => Some("".cmp(b)),
        (Value::Text(a), Value::Empty) => Some(a.as_str().cmp("")),
        (Value::Text(_), _) | (_, Value::Text(_)) => None,
        _ => as_number(a).ok()?.partial_cmp(&as_number(b).ok()?),
    }
}

fn holds(op: BinaryOp, order: Option<std::cmp::Ordering>) -> Option<bool> {
    use std::cmp::Ordering::*;
    match op {
        BinaryOp::Equal => Some(order == Some(Equal)),
        BinaryOp::Different => Some(order != Some(Equal)),
        BinaryOp::Less => order.map(|o| o == Less),
        BinaryOp::LessOrEqual => order.map(|o| o != Greater),
        BinaryOp::Greater => order.map(|o| o == Greater),
        BinaryOp::GreaterOrEqual => order.map(|o| o != Less),
        _ => None,
    }
}

/// Adds without losing the small ones.
#[derive(Default)]
struct Sum {
    total: f64,
    lost: f64,
    largest: f64,
    count: usize,
}

impl Sum {
    fn add(&mut self, x: f64) {
        let t = self.total + x;
        self.lost += if self.total.abs() >= x.abs() { (self.total - t) + x } else { (x - t) + self.total };
        self.total = t;
        self.largest = self.largest.max(x.abs()).max(t.abs());
        self.count += 1;
    }

    fn total(&self) -> f64 {
        let x = self.total + self.lost;
        if x.is_finite() { number::tidy_sum(x, self.largest) } else { self.total }
    }
}

impl Calculation<'_> {
    fn area(&self, i: usize) -> Outcome<Area> {
        self.cell.bound.get(i).and_then(Option::as_ref).and_then(|b| self.tables.area(b)).ok_or(ErrorKind::Reference)
    }

    /// The area an argument is, if it is one.
    fn area_of(&self, e: &Expr) -> Option<Outcome<Area>> {
        match e {
            Expr::Ref(i) => Some(self.area(*i)),
            Expr::Parens(e) => self.area_of(e),
            _ => None,
        }
    }

    pub(super) fn value(&self, e: &Expr) -> Outcome<Value> {
        Ok(match e {
            Expr::Number(_, x) => Value::Number(*x),
            Expr::Text(t) => Value::Text(t.clone()),
            Expr::Bool(b) => Value::Bool(*b),
            Expr::Error(e) => return Err(*e),
            Expr::Parens(e) | Expr::Degrees(e) => return self.value(e),
            Expr::Negative(e) => return finite(0.0 - self.number(e)?),
            Expr::Percent(e) => return finite(number::tidy(self.number(e)? / 100.0)),
            Expr::Ref(i) => {
                let area = self.area(*i)?;
                if area.columns.len() != 1 || area.rows.len() != 1 {
                    return Err(ErrorKind::Value);
                }
                let cell = self.tables.cells_in(&area).next().flatten();
                match cell.map(|c| &c.value) {
                    Some(Value::Error(e)) => return Err(*e),
                    v => v.cloned().unwrap_or_default(),
                }
            }
            Expr::Binary(op, a, b) => return self.binary(*op, a, b),
            Expr::Call(f, args) => return self.call(*f, args),
        })
    }

    fn number(&self, e: &Expr) -> Outcome<f64> {
        as_number(&self.value(e)?)
    }

    fn binary(&self, op: BinaryOp, a: &Expr, b: &Expr) -> Outcome<Value> {
        let (a, b) = (self.value(a)?, self.value(b)?);
        if let Some(is_true) = holds(op, compare(&a, &b)) {
            return Ok(Value::Bool(is_true));
        }
        let (x, y) = (as_number(&a)?, as_number(&b)?);
        let sum = |z: f64| finite(z).and_then(|_| finite(number::tidy_sum(z, x.abs().max(y.abs()).max(z.abs()))));
        match op {
            BinaryOp::Add => sum(x + y),
            BinaryOp::Subtract => sum(x - y),
            BinaryOp::Multiply => finite(number::tidy(x * y)),
            BinaryOp::Divide if y == 0.0 => Err(ErrorKind::Division),
            BinaryOp::Divide => finite(number::tidy(x / y)),
            BinaryOp::Power if x == 0.0 && y < 0.0 => Err(ErrorKind::Division),
            BinaryOp::Power => finite(number::tidy(x.powf(y))),
            _ => Err(ErrorKind::Value),
        }
    }

    /// The numbers among the arguments. In cells, what is not a number is left out.
    fn sum(&self, args: &[Expr], mut each: impl FnMut(f64)) -> Outcome<Sum> {
        let mut sum = Sum::default();
        for e in args {
            let Some(area) = self.area_of(e) else {
                let x = self.number(e)?;
                sum.add(x);
                each(x);
                continue;
            };
            for cell in self.tables.cells_in(&area?).flatten() {
                match cell.value {
                    Value::Number(x) => {
                        sum.add(x);
                        each(x);
                    }
                    Value::Error(e) => return Err(e),
                    _ => {}
                }
            }
        }
        Ok(sum)
    }

    fn call(&self, f: Function, args: &[Expr]) -> Outcome<Value> {
        let angle = || self.number(&args[0]).map(|d| d.rem_euclid(360.0).to_radians());
        // Of 30, 45, 90… the exact ones.
        let near = |x: f64| number::round(x, 15);
        match f {
            Function::Sum => finite(self.sum(args, |_| {})?.total()),
            Function::Average => {
                let s = self.sum(args, |_| {})?;
                if s.count == 0 { Err(ErrorKind::Division) } else { finite(number::tidy(s.total() / s.count as f64)) }
            }
            Function::Min | Function::Max => {
                let mut best: Option<f64> = None;
                self.sum(args, |x| best = Some(best.map_or(x, |b| if f == Function::Min { b.min(x) } else { b.max(x) })))?;
                Ok(Value::Number(best.unwrap_or(0.0)))
            }
            Function::Count => {
                let mut n = 0;
                for e in args {
                    n += match self.area_of(e) {
                        Some(area) => self.tables.cells_in(&area?).flatten().filter(|c| matches!(c.value, Value::Number(_))).count(),
                        None => matches!(self.value(e)?, Value::Number(_)) as usize,
                    };
                }
                Ok(Value::Number(n as f64))
            }
            Function::If => {
                if self.number(&args[0])? != 0.0 {
                    self.value(&args[1])
                } else {
                    args.get(2).map_or(Ok(Value::Bool(false)), |e| self.value(e))
                }
            }
            Function::Round => {
                let places = args.get(1).map_or(Ok(0.0), |e| self.number(e))?;
                finite(number::round(self.number(&args[0])?, places.trunc().clamp(-300.0, 300.0) as i32))
            }
            Function::SumIf | Function::CountIf => self.matching(f, args),
            Function::Sqrt => {
                let x = self.number(&args[0])?;
                if x < 0.0 { Err(ErrorKind::Number) } else { finite(number::tidy(x.sqrt())) }
            }
            Function::Abs => finite(self.number(&args[0])?.abs()),
            Function::Pi => Ok(Value::Number(number::tidy(std::f64::consts::PI))),
            Function::Sin => finite(near(angle()?.sin())),
            Function::Cos => finite(near(angle()?.cos())),
            Function::Tan => {
                let (sin, cos) = angle()?.sin_cos();
                if near(cos) == 0.0 { Err(ErrorKind::Division) } else { finite(near(sin / cos)) }
            }
        }
    }

    /// SUMIF and COUNTIF.
    fn matching(&self, f: Function, args: &[Expr]) -> Outcome<Value> {
        let area = |e: &Expr| self.area_of(e).unwrap_or(Err(ErrorKind::Value));
        let looked = area(&args[0])?;
        let summed = args.get(2).map_or_else(|| Ok(looked.clone()), area)?;
        if (looked.columns.len(), looked.rows.len()) != (summed.columns.len(), summed.rows.len()) {
            return Err(ErrorKind::Value);
        }
        let (op, wanted) = match self.value(&args[1])? {
            Value::Text(t) => {
                let (op, value) = BinaryOp::read(&t).filter(|(op, _)| holds(*op, None).is_some() || holds(*op, Some(std::cmp::Ordering::Equal)).is_some()).unwrap_or((BinaryOp::Equal, &t));
                // Not in the language of who reads: the formula was changed when written.
                let number = number::day_of(value).or_else(|| ENGLISH.read_number(value).and_then(|n| number::value_of(&n)));
                (op, number.map_or_else(|| Value::Text(value.into()), Value::Number))
            }
            v => (BinaryOp::Equal, v),
        };
        let mut sum = Sum::default();
        for (cell, with) in self.tables.cells_in(&looked).zip(self.tables.cells_in(&summed)) {
            let value = cell.map_or(&Value::Empty, |c| &c.value);
            // An empty cell is not a zero here.
            let is_comparable = !matches!((value, &wanted), (Value::Error(_), _) | (Value::Empty, Value::Number(_)));
            if !holds(op, if is_comparable { compare(value, &wanted) } else { None }).unwrap_or(false) {
                continue;
            }
            match with.map(|c| &c.value) {
                _ if f == Function::CountIf => sum.count += 1,
                Some(Value::Number(x)) => sum.add(*x),
                Some(Value::Error(e)) => return Err(*e),
                _ => {}
            }
        }
        finite(if f == Function::CountIf { sum.count as f64 } else { sum.total() })
    }

    /// How the result should look: a price times a quantity is a price.
    pub(super) fn format(&self, e: &Expr) -> Format {
        use Format::*;
        match e {
            Expr::Ref(i) => {
                let Ok(area) = self.area(*i) else { return Auto };
                let t = &self.tables.list[area.table as usize];
                let first = area.rows.clone().take(20).filter_map(|r| {
                    let (c, r) = (t.columns.order.get(area.columns.start)?, t.rows.order.get(r)?);
                    Some(t.format_of(*c, *r)).filter(|f| matches!(f, Currency | Percent | Date))
                });
                first.into_iter().next().unwrap_or(Auto)
            }
            Expr::Percent(_) => Percent,
            Expr::Negative(e) | Expr::Parens(e) => self.format(e),
            Expr::Binary(op, a, b) => match (op, self.format(a), self.format(b)) {
                (BinaryOp::Add | BinaryOp::Subtract, Currency, _) | (BinaryOp::Add | BinaryOp::Subtract, _, Currency) => Currency,
                (BinaryOp::Add, Date, Auto) | (BinaryOp::Subtract, Date, Auto) | (BinaryOp::Add, Auto, Date) => Date,
                (BinaryOp::Add | BinaryOp::Subtract, Percent, Percent) | (BinaryOp::Multiply | BinaryOp::Divide, Percent, Auto) => Percent,
                (BinaryOp::Multiply, Currency, x) | (BinaryOp::Multiply, x, Currency) | (BinaryOp::Divide, Currency, x) if x != Currency => Currency,
                _ => Auto,
            },
            Expr::Call(Function::Sum | Function::Average | Function::Min | Function::Max | Function::Round | Function::Abs, args) => self.format(&args[0]),
            Expr::Call(Function::If, args) => args[1..].iter().map(|e| self.format(e)).find(|f| *f != Auto).unwrap_or(Auto),
            Expr::Call(Function::SumIf, args) => self.format(args.get(2).unwrap_or(&args[0])),
            _ => Auto,
        }
    }
}
