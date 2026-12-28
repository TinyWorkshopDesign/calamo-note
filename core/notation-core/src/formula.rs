//! Formulas: read as people write them (`=SOMMA(D2:D6)*1,22`) and as files keep them
//! (`SUM([|c3|*])*1.22`), and written back in either way.
//!
//! In a file a reference is `[table|columns|rows]`, by id: an empty table is the one
//! the formula is in; columns and rows are one id, two (`a:b`), or `*` for all but
//! headers and footers. `$` before an id keeps it when the formula is copied elsewhere.

use crate::number::{value_of, Locale};
use crate::table::{ErrorKind, MAX_FORMULA};

/// How deep a formula can be: it is visited recursively.
const MAX_DEPTH: usize = 100;
const LEAF: usize = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Function {
    Sum,
    Average,
    Min,
    Max,
    Count,
    If,
    Round,
    SumIf,
    CountIf,
    Sqrt,
    Abs,
    Pi,
    Sin,
    Cos,
    Tan,
}

/// With its names in English, as in files, and in Italian, and how many arguments it takes.
pub const FUNCTIONS: [(Function, &str, &str, usize, usize); 15] = [
    (Function::Sum, "SUM", "SOMMA", 1, 255),
    (Function::Average, "AVERAGE", "MEDIA", 1, 255),
    (Function::Min, "MIN", "MIN", 1, 255),
    (Function::Max, "MAX", "MAX", 1, 255),
    (Function::Count, "COUNT", "CONTA", 1, 255),
    (Function::If, "IF", "SE", 2, 3),
    (Function::Round, "ROUND", "ARROTONDA", 1, 2),
    (Function::SumIf, "SUMIF", "SOMMA.SE", 2, 3),
    (Function::CountIf, "COUNTIF", "CONTA.SE", 2, 2),
    (Function::Sqrt, "SQRT", "RADQ", 1, 1),
    (Function::Abs, "ABS", "ASS", 1, 1),
    (Function::Pi, "PI", "PI.GRECO", 0, 0),
    (Function::Sin, "SIN", "SEN", 1, 1),
    (Function::Cos, "COS", "COS", 1, 1),
    (Function::Tan, "TAN", "TAN", 1, 1),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
    Equal,
    Different,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

/// The longest first, to read them; the first of each is the one written.
const OPERATORS: [(&str, BinaryOp); 16] = [
    ("<=", BinaryOp::LessOrEqual),
    ("\u{2264}", BinaryOp::LessOrEqual),
    (">=", BinaryOp::GreaterOrEqual),
    ("\u{2265}", BinaryOp::GreaterOrEqual),
    ("<>", BinaryOp::Different),
    ("\u{2260}", BinaryOp::Different),
    ("<", BinaryOp::Less),
    (">", BinaryOp::Greater),
    ("=", BinaryOp::Equal),
    ("+", BinaryOp::Add),
    ("-", BinaryOp::Subtract),
    ("\u{2212}", BinaryOp::Subtract),
    ("*", BinaryOp::Multiply),
    ("\u{d7}", BinaryOp::Multiply),
    ("/", BinaryOp::Divide),
    ("^", BinaryOp::Power),
];

impl BinaryOp {
    pub fn symbol(self) -> &'static str {
        OPERATORS.iter().find(|(_, o)| *o == self).map_or("", |(s, _)| s)
    }

    /// The operator at the start of a text, and what follows it.
    pub(crate) fn read(text: &str) -> Option<(BinaryOp, &str)> {
        OPERATORS.iter().find_map(|(s, op)| Some((*op, text.strip_prefix(s)?)))
    }

    fn is_comparison(self) -> bool {
        !matches!(self, BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide | BinaryOp::Power)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    /// As in a file, and its value.
    Number(String, f64),
    Text(String),
    Bool(bool),
    Error(ErrorKind),
    /// Of `Formula::refs`.
    Ref(usize),
    Negative(Box<Expr>),
    Percent(Box<Expr>),
    /// `30°`: angles are in degrees also without it.
    Degrees(Box<Expr>),
    /// Kept as written.
    Parens(Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    Call(Function, Vec<Expr>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coordinate {
    pub line: String,
    /// It stays the same when the formula is copied to another cell.
    pub fixed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Span {
    /// All but headers and footers, also those added later.
    Body,
    One(Coordinate),
    /// Those between the two, wherever they are.
    Two(Coordinate, Coordinate),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    /// None: the table the formula is in.
    pub table: Option<String>,
    pub columns: Span,
    pub rows: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Formula {
    pub expr: Expr,
    pub refs: Vec<Reference>,
}

/// A column or a row as written: its number from 0, and whether it has a `$`.
pub type Written = (usize, bool);

/// `B2`, `B2:C5`, `B:B`, `2:5`; None where every column or row is meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WrittenArea {
    pub columns: Option<(Written, Written)>,
    pub rows: Option<(Written, Written)>,
    pub is_range: bool,
}

/// Knows the names of tables and the places of their cells.
pub trait Names {
    fn find(&self, table: Option<&str>, area: WrittenArea) -> Result<Reference, ErrorKind>;
    /// As it is written now; None if it is not there any more.
    fn write(&self, reference: &Reference) -> Option<String>;
}

pub fn column_name(mut i: usize) -> String {
    let mut out = Vec::new();
    loop {
        out.push(b'A' + (i % 26) as u8);
        if i < 26 {
            break;
        }
        i = i / 26 - 1;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// The name of a table before a cell: `Costs!` or `'May trip'!`.
pub fn table_prefix(name: &str) -> String {
    let is_word = name.starts_with(char::is_alphabetic) && name.chars().all(|c| c.is_alphanumeric() || c == '_');
    if is_word { format!("{name}!") } else { format!("'{}'!", name.replace('\'', "''")) }
}

/// How a formula is written.
#[derive(Clone, Copy)]
enum Way<'a> {
    File,
    Person(&'a Locale, &'a dyn Names),
}

struct Reader<'a> {
    way: Way<'a>,
    rest: &'a str,
    refs: Vec<Reference>,
    /// How much was left to read before and after each of them.
    places: Vec<(usize, usize)>,
}

type Read<T> = Result<T, ErrorKind>;
const SYNTAX: ErrorKind = ErrorKind::Syntax;

impl Formula {
    /// Reads what follows `=` as written by a person.
    pub fn read(text: &str, locale: &Locale, names: &dyn Names) -> Result<Formula, ErrorKind> {
        Formula::read_in(text, Way::Person(locale, names))
    }

    /// The references in what follows `=`, with their places in it, up to where it can be
    /// understood: it may be only half written.
    pub fn written_refs(text: &str, locale: &Locale, names: &dyn Names) -> Vec<(Reference, std::ops::Range<usize>)> {
        if text.len() > MAX_FORMULA {
            return Vec::new();
        }
        let mut r = Reader { way: Way::Person(locale, names), rest: text, refs: Vec::new(), places: Vec::new() };
        let _ = r.comparison(0);
        r.refs.into_iter().zip(r.places).map(|(r, (a, b))| (r, text.len() - a..text.len() - b)).collect()
    }

    pub fn from_file(text: &str) -> Result<Formula, ErrorKind> {
        Formula::read_in(text, Way::File)
    }

    fn read_in(text: &str, way: Way) -> Result<Formula, ErrorKind> {
        // With ids it is longer.
        let longest = if matches!(way, Way::File) { MAX_FORMULA * 60 } else { MAX_FORMULA };
        if text.len() > longest {
            return Err(SYNTAX);
        }
        let mut r = Reader { way, rest: text, refs: Vec::new(), places: Vec::new() };
        let (expr, _) = r.comparison(0)?;
        r.space();
        if r.rest.is_empty() { Ok(Formula { expr, refs: r.refs }) } else { Err(SYNTAX) }
    }

    pub fn to_file(&self) -> String {
        self.write_in(Way::File)
    }

    /// As a person would write it, without `=`.
    pub fn write(&self, locale: &Locale, names: &dyn Names) -> String {
        self.write_in(Way::Person(locale, names))
    }

    fn write_in(&self, way: Way) -> String {
        let mut out = String::new();
        self.write_expr(&self.expr, way, &mut out);
        out
    }

    /// The same with other references; those that become None are errors.
    pub fn with_refs(&self, mut change: impl FnMut(&Reference) -> Option<Reference>) -> Formula {
        let mut out = self.clone();
        let mut lost = Vec::new();
        for (i, r) in out.refs.iter_mut().enumerate() {
            match change(r) {
                Some(new) => *r = new,
                None => lost.push(i),
            }
        }
        fn lose(e: &mut Expr, lost: &[usize]) {
            match e {
                Expr::Ref(i) if lost.contains(i) => *e = Expr::Error(ErrorKind::Reference),
                Expr::Negative(a) | Expr::Percent(a) | Expr::Degrees(a) | Expr::Parens(a) => lose(a, lost),
                Expr::Binary(_, a, b) => [a, b].into_iter().for_each(|e| lose(e, lost)),
                Expr::Call(_, args) => args.iter_mut().for_each(|e| lose(e, lost)),
                _ => {}
            }
        }
        if !lost.is_empty() {
            lose(&mut out.expr, &lost);
        }
        out
    }

    fn write_expr(&self, e: &Expr, way: Way, out: &mut String) {
        match e {
            Expr::Number(n, _) => match way {
                Way::File => out.push_str(n),
                Way::Person(l, _) => out.push_str(&l.show_number(n)),
            },
            Expr::Text(t) => {
                let shown = match way {
                    Way::Person(l, _) => criterion(t, |v| Some(show_literal(v, l))),
                    Way::File => None,
                };
                out.push_str(&format!("\"{}\"", shown.as_deref().unwrap_or(t).replace('"', "\"\"")));
            }
            Expr::Bool(b) => out.push_str(match (way, b) {
                (Way::Person(l, _), true) if l.is_italian() => "VERO",
                (Way::Person(l, _), false) if l.is_italian() => "FALSO",
                (_, true) => "TRUE",
                (_, false) => "FALSE",
            }),
            Expr::Error(e) => out.push_str(e.label(match way {
                Way::Person(l, _) => l,
                Way::File => &ENGLISH,
            })),
            Expr::Ref(i) => out.push_str(&match way {
                Way::File => self.refs[*i].to_file(),
                Way::Person(l, names) => names.write(&self.refs[*i]).unwrap_or_else(|| ErrorKind::Reference.label(l).into()),
            }),
            Expr::Negative(a) => {
                out.push('-');
                self.write_expr(a, way, out);
            }
            Expr::Percent(a) => {
                self.write_expr(a, way, out);
                out.push('%');
            }
            Expr::Degrees(a) => {
                self.write_expr(a, way, out);
                out.push('\u{b0}');
            }
            Expr::Parens(a) => {
                out.push('(');
                self.write_expr(a, way, out);
                out.push(')');
            }
            Expr::Binary(op, a, b) => {
                self.write_expr(a, way, out);
                out.push_str(op.symbol());
                self.write_expr(b, way, out);
            }
            Expr::Call(f, args) => {
                let (_, en, it, ..) = FUNCTIONS[*f as usize];
                let (name, separator) = match way {
                    Way::Person(l, _) => (if l.is_italian() { it } else { en }, l.separator()),
                    Way::File => (en, ','),
                };
                out.push_str(name);
                out.push('(');
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        out.push(separator);
                    }
                    self.write_expr(a, way, out);
                }
                out.push(')');
            }
        }
    }
}

pub(crate) static ENGLISH: std::sync::LazyLock<Locale> = std::sync::LazyLock::new(Locale::default);

/// The text of a condition such as `>1,5` with its number or date changed by `change`.
fn criterion(text: &str, change: impl Fn(&str) -> Option<String>) -> Option<String> {
    let (op, value) = BinaryOp::read(text).filter(|(op, _)| op.is_comparison())?;
    Some(format!("{}{}", op.symbol(), change(value)?))
}

fn show_literal(value: &str, locale: &Locale) -> String {
    match (value_of(value), crate::number::day_of(value)) {
        (_, Some(_)) => locale.show_date(value),
        (Some(_), _) => locale.show_number(value),
        _ => value.into(),
    }
}

impl Reference {
    fn to_file(&self) -> String {
        let one = |c: &Coordinate| format!("{}{}", if c.fixed { "$" } else { "" }, c.line);
        let span = |s: &Span| match s {
            Span::Body => "*".into(),
            Span::One(a) => one(a),
            Span::Two(a, b) => format!("{}:{}", one(a), one(b)),
        };
        format!("[{}|{}|{}]", self.table.as_deref().unwrap_or(""), span(&self.columns), span(&self.rows))
    }

    fn from_file(text: &str) -> Option<Reference> {
        let is_id = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        let one = |s: &str| {
            let (line, fixed) = s.strip_prefix('$').map_or((s, false), |l| (l, true));
            is_id(line).then(|| Coordinate { line: line.into(), fixed })
        };
        let span = |s: &str| match s.split_once(':') {
            _ if s == "*" => Some(Span::Body),
            Some((a, b)) => Some(Span::Two(one(a)?, one(b)?)),
            None => one(s).map(Span::One),
        };
        let mut parts = text.split('|');
        let (table, columns, rows) = (parts.next()?, parts.next()?, parts.next()?);
        if parts.next().is_some() || !(table.is_empty() || is_id(table)) {
            return None;
        }
        Some(Reference { table: (!table.is_empty()).then(|| table.into()), columns: span(columns)?, rows: span(rows)? })
    }

    pub fn is_cell(&self) -> bool {
        matches!((&self.columns, &self.rows), (Span::One(_), Span::One(_)))
    }
}

/// One end of an area as written: `B2`, `$B`, `3`. None if it is not one.
fn end(text: &str) -> Option<(Option<Written>, Option<Written>, &str)> {
    let dollar = |s: &'_ str| s.starts_with('$');
    let rest = text.strip_prefix('$').unwrap_or(text);
    let letters = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
    let (column, rest) = match letters {
        0 => (None, text),
        1..=3 => {
            let n = rest[..letters].bytes().fold(0, |n, b| n * 26 + (b.to_ascii_uppercase() - b'A') as usize + 1);
            (Some((n - 1, dollar(text))), &rest[letters..])
        }
        _ => return None,
    };
    let after = rest.strip_prefix('$').unwrap_or(rest);
    let digits = after.bytes().take_while(u8::is_ascii_digit).count();
    let (row, rest) = match digits {
        0 => (None, rest),
        1..=7 => (Some((after[..digits].parse::<usize>().ok()?.checked_sub(1)?, dollar(rest))), &after[digits..]),
        _ => return None,
    };
    (column.is_some() || row.is_some()).then_some((column, row, rest))
}

/// An area as written, and what follows it.
fn area(text: &str) -> Option<(WrittenArea, &str)> {
    let (c, r, rest) = end(text)?;
    let ends_here = |s: &str| !s.starts_with(|c: char| c.is_alphanumeric() || "_.$!(".contains(c));
    let other = rest.strip_prefix(':').and_then(end).filter(|(d, s, rest)| (d.is_some(), s.is_some()) == (c.is_some(), r.is_some()) && ends_here(rest));
    if let Some((d, s, rest)) = other {
        return Some((WrittenArea { columns: c.zip(d), rows: r.zip(s), is_range: true }, rest));
    }
    (c.is_some() && r.is_some() && ends_here(rest)).then_some((WrittenArea { columns: c.zip(c), rows: r.zip(r), is_range: false }, rest))
}

impl<'a> Reader<'a> {
    fn space(&mut self) {
        self.rest = self.rest.trim_start();
    }

    fn take(&mut self, c: char) -> bool {
        self.space();
        let found = self.rest.strip_prefix(c);
        self.rest = found.unwrap_or(self.rest);
        found.is_some()
    }

    fn operator(&mut self, of: impl Fn(BinaryOp) -> bool) -> Option<BinaryOp> {
        self.space();
        let (op, rest) = BinaryOp::read(self.rest).filter(|(op, _)| of(*op))?;
        self.rest = rest;
        Some(op)
    }

    /// Operators of one kind, from left to right. Every level says how deep it is.
    fn chain(&mut self, depth: usize, of: impl Fn(BinaryOp) -> bool, next: impl Fn(&mut Self, usize) -> Read<(Expr, usize)>) -> Read<(Expr, usize)> {
        let (mut left, mut deep) = next(self, depth)?;
        while let Some(op) = self.operator(&of) {
            let (right, d) = next(self, depth)?;
            deep = deep.max(d) + 1;
            // Also when it only grows to the left.
            if deep > MAX_DEPTH {
                return Err(SYNTAX);
            }
            left = Expr::Binary(op, left.into(), right.into());
        }
        Ok((left, deep))
    }

    fn comparison(&mut self, depth: usize) -> Read<(Expr, usize)> {
        if depth > MAX_DEPTH {
            return Err(SYNTAX);
        }
        self.chain(depth, BinaryOp::is_comparison, Self::sum)
    }

    fn sum(&mut self, depth: usize) -> Read<(Expr, usize)> {
        self.chain(depth, |op| matches!(op, BinaryOp::Add | BinaryOp::Subtract), Self::product)
    }

    fn product(&mut self, depth: usize) -> Read<(Expr, usize)> {
        self.chain(depth, |op| matches!(op, BinaryOp::Multiply | BinaryOp::Divide), Self::negative)
    }

    /// As in mathematics: −2² is −4.
    fn negative(&mut self, depth: usize) -> Read<(Expr, usize)> {
        if depth > MAX_DEPTH {
            return Err(SYNTAX);
        }
        match self.operator(|op| matches!(op, BinaryOp::Add | BinaryOp::Subtract)) {
            Some(BinaryOp::Subtract) => self.negative(depth + 1).map(|(e, d)| (Expr::Negative(e.into()), d + 1)),
            Some(_) => self.negative(depth + 1),
            None => self.power(depth),
        }
    }

    /// As in mathematics: 2^3^2 is 2^9.
    fn power(&mut self, depth: usize) -> Read<(Expr, usize)> {
        let (base, d) = self.postfix(depth)?;
        if self.operator(|op| op == BinaryOp::Power).is_none() {
            return Ok((base, d));
        }
        let (exponent, e) = self.negative(depth + 1)?;
        Ok((Expr::Binary(BinaryOp::Power, base.into(), exponent.into()), d.max(e) + 1))
    }

    fn postfix(&mut self, depth: usize) -> Read<(Expr, usize)> {
        let (mut e, mut d) = self.value(depth)?;
        loop {
            e = if self.take('%') {
                Expr::Percent(e.into())
            } else if self.take('\u{b0}') {
                Expr::Degrees(e.into())
            } else {
                return Ok((e, d));
            };
            d += 1;
            if d > MAX_DEPTH {
                return Err(SYNTAX);
            }
        }
    }

    fn reference(&mut self, r: Reference) -> Read<(Expr, usize)> {
        self.refs.push(r);
        Ok((Expr::Ref(self.refs.len() - 1), LEAF))
    }

    fn value(&mut self, depth: usize) -> Read<(Expr, usize)> {
        let leaf = |e| Ok((e, LEAF));
        if self.take('(') {
            let (e, d) = self.comparison(depth + 1)?;
            return if self.take(')') { Ok((Expr::Parens(e.into()), d + 1)) } else { Err(SYNTAX) };
        }
        if self.take('"') {
            return self.text().map(|t| (Expr::Text(t), LEAF));
        }
        if let Some((e, len)) = ErrorKind::read(self.rest) {
            self.rest = &self.rest[len..];
            return leaf(Expr::Error(e));
        }
        match self.way {
            Way::File => {
                if let Some(text) = self.rest.strip_prefix('[') {
                    let (r, rest) = text.split_once(']').ok_or(SYNTAX)?;
                    self.rest = rest;
                    return self.reference(Reference::from_file(r).ok_or(SYNTAX)?);
                }
            }
            Way::Person(_, names) => {
                let start = self.rest.len();
                let table = self.table_name();
                if let Some((a, rest)) = area(self.rest) {
                    self.rest = rest;
                    let found = names.find(table.as_deref(), a)?;
                    self.places.push((start, rest.len()));
                    return self.reference(found);
                }
                if table.is_some() {
                    return Err(SYNTAX);
                }
            }
        }
        if self.rest.starts_with(char::is_alphabetic) {
            return self.word(depth);
        }
        let number = self.number().ok_or(SYNTAX)?;
        let value = value_of(&number).ok_or(SYNTAX)?;
        leaf(Expr::Number(number, value))
    }

    /// The rest of a text in quotes; they are doubled inside.
    fn text(&mut self) -> Read<String> {
        let mut out = String::new();
        loop {
            let (part, rest) = self.rest.split_once('"').ok_or(SYNTAX)?;
            out.push_str(part);
            self.rest = rest;
            match self.rest.strip_prefix('"') {
                Some(rest) => {
                    out.push('"');
                    self.rest = rest;
                }
                None => break,
            }
        }
        if let Way::Person(l, _) = self.way {
            // A condition is the same in every language.
            return Ok(criterion(&out, |v| l.read_date(v).or_else(|| l.read_number(v))).unwrap_or(out));
        }
        Ok(out)
    }

    /// `Costs!` or `'May trip'!`, if it is next.
    fn table_name(&mut self) -> Option<String> {
        if let Some(text) = self.rest.strip_prefix('\'') {
            let mut name = String::new();
            let mut chars = text.char_indices().peekable();
            while let Some((i, c)) = chars.next() {
                if c != '\'' {
                    name.push(c);
                } else if chars.next_if(|(_, c)| *c == '\'').is_some() {
                    name.push('\'');
                } else {
                    self.rest = text[i + 1..].strip_prefix('!')?;
                    return Some(name);
                }
            }
            return None;
        }
        let end = self.rest.find(|c: char| !c.is_alphanumeric() && c != '_')?;
        let rest = self.rest[end..].strip_prefix('!').filter(|_| end > 0)?;
        let name = self.rest[..end].to_owned();
        self.rest = rest;
        Some(name)
    }

    /// A function, or true and false.
    fn word(&mut self, depth: usize) -> Read<(Expr, usize)> {
        let len = self.rest.find(|c: char| !c.is_alphanumeric() && c != '_' && c != '.').unwrap_or(self.rest.len());
        let word = self.rest[..len].to_uppercase();
        self.rest = &self.rest[len..];
        if !self.take('(') {
            return match &*word {
                "TRUE" | "VERO" => Ok((Expr::Bool(true), LEAF)),
                "FALSE" | "FALSO" => Ok((Expr::Bool(false), LEAF)),
                _ => Err(ErrorKind::Name),
            };
        }
        let &(function, _, _, least, most) = FUNCTIONS.iter().find(|(_, en, it, ..)| word == *en || word == *it).ok_or(ErrorKind::Name)?;
        let (mut args, mut deep) = (Vec::new(), LEAF);
        if !self.take(')') {
            loop {
                let (e, d) = self.comparison(depth + 1)?;
                args.push(e);
                deep = deep.max(d + 1);
                if self.take(')') {
                    break;
                }
                let comma = matches!(self.way, Way::Person(l, _) if l.decimal == ',');
                if !(self.take(';') || (!comma && self.take(','))) {
                    return Err(SYNTAX);
                }
            }
        }
        if (least..=most).contains(&args.len()) { Ok((Expr::Call(function, args), deep)) } else { Err(SYNTAX) }
    }

    fn number(&mut self) -> Option<String> {
        let (decimal, group) = match self.way {
            Way::File => ('.', None),
            // A comma between thousands could be the one between two arguments.
            Way::Person(l, _) => (l.decimal, Some(l.group).filter(|g| *g != ',' && !g.is_whitespace())),
        };
        let part = |c: char| c.is_ascii_digit() || c == decimal || Some(c) == group;
        let len = self.rest.find(|c| !part(c)).unwrap_or(self.rest.len());
        let (text, rest) = self.rest.split_at(len);
        let read = match self.way {
            Way::File => ENGLISH.read_number(text),
            Way::Person(l, _) => l.read_number(text),
        };
        self.rest = rest;
        read
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One table: line `c0` is column A, `r0` is row 1.
    struct Plain;

    impl Names for Plain {
        fn find(&self, table: Option<&str>, a: WrittenArea) -> Result<Reference, ErrorKind> {
            let span = |s: Option<(Written, Written)>, k: char| match s {
                None => Span::Body,
                Some(((a, x), _)) if !a_is_range(a, s) => Span::One(Coordinate { line: format!("{k}{a}"), fixed: x }),
                Some(((a, x), (b, y))) => Span::Two(Coordinate { line: format!("{k}{a}"), fixed: x }, Coordinate { line: format!("{k}{b}"), fixed: y }),
            };
            fn a_is_range(a: usize, s: Option<(Written, Written)>) -> bool {
                s.is_some_and(|s| s.1 .0 != a)
            }
            if table == Some("Nowhere") {
                return Err(ErrorKind::Name);
            }
            Ok(Reference { table: table.map(|t| t.replace(' ', "_")), columns: span(a.columns, 'c'), rows: span(a.rows, 'r') })
        }

        fn write(&self, r: &Reference) -> Option<String> {
            Some(r.to_file())
        }
    }

    fn file(text: &str, locale: &Locale) -> Result<String, ErrorKind> {
        Formula::read(text, locale, &Plain).map(|f| f.to_file())
    }

    #[test]
    fn the_file_is_the_same_in_every_language() {
        let (it, en) = (Locale::italian(), Locale::default());
        for (italian, english, saved) in [
            ("SOMMA(D2:D6)*1,22", "SUM(D2:D6)*1.22", "SUM([|c3|r1:r5])*1.22"),
            ("arrotonda(b2 * 22% ; 2)", "ROUND(B2*22%,2)", "ROUND([|c1|r1]*22%,2)"),
            ("SE(A1>=1,5;\"sì\";VERO)", "IF(A1>=1.5,\"sì\",TRUE)", "IF([|c0|r0]>=1.5,\"sì\",TRUE)"),
            ("SOMMA.SE(C:C;\">1,5\";Costi!D:D)", "SUMIF(C:C,\">1.5\",Costi!D:D)", "SUMIF([|c2|*],\">1.5\",[Costi|c3|*])"),
            ("CONTA.SE(A:A;\">=01/12/2026\")", "COUNTIF(A:A,\">=2026-12-01\")", "COUNTIF([|c0|*],\">=2026-12-01\")"),
            ("'May trip'!$B$2+PI.GRECO()", "'May trip'!$B$2+PI()", "[May_trip|$c1|$r1]+PI()"),
            ("SEN(30°)", "SIN(30°)", "SIN(30°)"),
            ("-(1.500−2)×3^2", "-(1500-2)*3^2", "-(1500-2)*3^2"),
        ] {
            assert_eq!(file(italian, &it).as_deref(), Ok(saved), "{italian}");
            assert_eq!(file(english, &en).as_deref(), Ok(saved), "{english}");
            let again = Formula::from_file(saved).unwrap();
            assert_eq!(again.to_file(), saved);
        }
        let f = Formula::from_file("SUMIF([|c2|*],\">1.5\",[|c3|*])*0.5").unwrap();
        assert_eq!(f.write(&it, &Plain), "SOMMA.SE([|c2|*];\">1,5\";[|c3|*])*0,5");
    }

    #[test]
    fn what_can_not_be_understood() {
        let it = Locale::italian();
        for text in ["", "1+", "SOMMA(", "SOMMA(A1,B2)", "(1", "1 2", "SOMMA()", "SE(1)", "A1:B", "Costi!", "\"a", "1,2,3", "0603", "A1:Costi!B2"] {
            assert_eq!(file(text, &it), Err(ErrorKind::Syntax), "{text}");
        }
        for text in ["PIPPO(1)", "Pippo", "A0", "Nowhere!A1", "LOG10(2)"] {
            assert_eq!(file(text, &it), Err(ErrorKind::Name), "{text}");
        }
        // Deep and long ones end soon, and do not end the program.
        for text in ["(".repeat(1900), "-".repeat(1900), "1+".repeat(900) + "1", "1^".repeat(900) + "1", "1".to_owned() + &"%".repeat(1900), "SUM(".repeat(400)] {
            assert_eq!(file(&text, &it), Err(ErrorKind::Syntax));
        }
        assert!(file(&("1+".repeat(90) + "1"), &it).is_ok());
        for text in ["[|a]", "[|a|b", "[|a b|c]", "[|a|b|c]"] {
            assert!(Formula::from_file(text).is_err());
        }
    }

    #[test]
    fn columns_have_letters() {
        assert_eq!([0, 25, 26, 51, 52, 701, 702].map(column_name), ["A", "Z", "AA", "AZ", "BA", "ZZ", "AAA"]);
        assert_eq!(area("$AB$12:AC13)").unwrap(), (WrittenArea { columns: Some(((27, true), (28, false))), rows: Some(((11, true), (12, false))), is_range: true }, ")"));
        assert_eq!((table_prefix("Costi"), table_prefix("L'auto 2")), ("Costi!".into(), "'L''auto 2'!".into()));
    }
}
