//! Numbers, dates and amounts as people write them, in their language, and as files
//! keep them: `-1234.5`, `22%`, `2026-12-28`, whatever the language.
//!
//! Calculations use 64-bit floating point, but every result is brought back to the
//! decimal number it stands for (15 significant digits), so that 0.1 + 0.2 is 0.3.

use serde::Deserialize;

/// Significant digits of a decimal number that a 64-bit float always keeps.
const DIGITS: i32 = 15;
/// Shown of a result without a format of its own.
const SHOWN_DIGITS: i32 = 12;
/// Day 0 of the numbers that stand for dates, 1899-12-30, from 1970-01-01.
const EPOCH: i64 = -25569;
/// Last day of the year 9999.
const LAST_DAY: f64 = 2958465.0;

/// How numbers and formulas are written and read. Never in a file.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct Locale {
    /// Names of functions: Italian for `it`, English for the others. Both are always read.
    pub language: String,
    pub decimal: char,
    /// Between thousands; a space stands for any kind of space.
    pub group: char,
    /// Order and separator of a date: `d/m/y`, `m/d/y`, `y-m-d`, `d.m.y`…
    pub date: String,
}

impl Default for Locale {
    fn default() -> Locale {
        Locale { language: "en".into(), decimal: '.', group: ',', date: "y-m-d".into() }
    }
}

impl Locale {
    pub fn italian() -> Locale {
        Locale { language: "it".into(), decimal: ',', group: '.', date: "d/m/y".into() }
    }

    pub(crate) fn is_italian(&self) -> bool {
        self.language.split(['-', '_']).next() == Some("it")
    }

    /// Between the arguments of a function: a comma could be a decimal one.
    pub(crate) fn separator(&self) -> char {
        if self.decimal == ',' { ';' } else { ',' }
    }

    fn is_group(&self, c: char) -> bool {
        let space = |c: char| c.is_whitespace() || c == '\u{a0}' || c == '\u{202f}';
        let quote = |c: char| c == '\'' || c == '\u{2019}';
        c == self.group || (space(c) && space(self.group)) || (quote(c) && quote(self.group))
    }

    /// A number as written by a person, in the form of files. None if it is not certainly
    /// one: codes such as `0603`, and numbers with more digits than can be kept, are text.
    pub fn read_number(&self, text: &str) -> Option<String> {
        let text = text.trim();
        let (text, percent) = match text.strip_suffix('%') {
            Some(t) => (t.trim_end(), "%"),
            None => (text, ""),
        };
        let (sign, text) = match text.strip_prefix(['-', '\u{2212}']) {
            Some(t) => ("-", t.trim_start()),
            None => ("", text.strip_prefix('+').unwrap_or(text)),
        };
        let (whole, fraction) = match text.split_once(self.decimal) {
            Some((_, "")) => return None,
            Some((w, f)) => (w, f),
            None => (text, ""),
        };
        let groups: Vec<&str> = whole.split(|c| self.is_group(c)).collect();
        let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
        let grouped = groups.len() == 1 || ((1..=3).contains(&groups[0].len()) && groups[1..].iter().all(|g| g.len() == 3));
        let whole = groups.concat();
        let is_code = whole.len() > 1 && whole.starts_with('0');
        if !grouped || is_code || !digits(&whole) || !digits(fraction) || whole.len() + fraction.len() == 0 || whole.len() + fraction.len() > DIGITS as usize {
            return None;
        }
        let whole = if whole.is_empty() { "0" } else { &whole };
        let point = if fraction.is_empty() { "" } else { "." };
        Some(format!("{sign}{whole}{point}{fraction}{percent}"))
    }

    /// A number of a file as a person would write it.
    pub fn show_number(&self, number: &str) -> String {
        number.replace('.', &self.decimal.to_string())
    }

    /// A date with its year, as written by a person or as `y-m-d`, in the form of files.
    pub fn read_date(&self, text: &str) -> Option<String> {
        let text = text.trim();
        let parts: Vec<&str> = text.split(['/', '-', '.']).collect();
        let [a, b, c] = parts[..] else { return None };
        if parts.iter().any(|p| p.is_empty() || p.len() > 4 || !p.bytes().all(|b| b.is_ascii_digit())) {
            return None;
        }
        let order: Vec<char> = if a.len() == 4 { vec!['y', 'm', 'd'] } else { self.date.chars().filter(|c| "ymd".contains(*c)).collect() };
        let of = |k: char| order.iter().position(|o| *o == k).map(|i| [a, b, c][i]);
        let (y, m, d) = (of('y')?, of('m')?, of('d')?);
        let year: i64 = match y.len() {
            2 => 2000 + y.parse::<i64>().ok()?,
            4 => y.parse().ok()?,
            _ => return None,
        };
        let iso = format!("{year:04}-{:02}-{:02}", m.parse::<u32>().ok()?, d.parse::<u32>().ok()?);
        day_of(&iso).map(|_| iso)
    }

    pub fn show_date(&self, iso: &str) -> String {
        let parts: Vec<&str> = iso.split('-').collect();
        let [y, m, d] = parts[..] else { return iso.into() };
        self.date.replace('y', y).replace('m', m).replace('d', d)
    }

    /// A number with so many decimals (None: those it has), with its thousands apart.
    pub(crate) fn decimals(&self, x: f64, decimals: Option<u8>) -> String {
        let plain = decimals.map_or_else(|| general(x), |n| fixed(x, n as i32));
        let (sign, digits) = plain.strip_prefix('-').map_or(("", &*plain), |d| ("-", d));
        if digits.contains('E') {
            return self.show_number(&plain);
        }
        let (whole, fraction) = digits.split_once('.').map_or((digits, None), |(w, f)| (w, Some(f)));
        let mut out = String::from(sign);
        for (i, c) in whole.chars().enumerate() {
            if i > 0 && (whole.len() - i) % 3 == 0 {
                out.push(if self.group.is_whitespace() { '\u{202f}' } else { self.group });
            }
            out.push(c);
        }
        if let Some(f) = fraction {
            out.push(self.decimal);
            out.push_str(f);
        }
        out
    }

    pub(crate) fn euros(&self, x: f64, decimals: Option<u8>) -> String {
        let amount = self.decimals(x, Some(decimals.unwrap_or(2)));
        if self.language.starts_with("en") {
            return amount.strip_prefix('-').map_or(format!("€{amount}"), |a| format!("-€{a}"));
        }
        format!("{amount}\u{a0}€")
    }
}

/// The value of a number of a file.
pub fn value_of(number: &str) -> Option<f64> {
    let (digits, percent) = number.strip_suffix('%').map_or((number, false), |d| (d, true));
    let x: f64 = digits.parse().ok().filter(|x: &f64| x.is_finite())?;
    Some(if percent { tidy(x / 100.0) } else { x })
}

/// The number that stands for a date of a file, in days: dates can be subtracted.
pub fn day_of(iso: &str) -> Option<f64> {
    let mut parts = iso.splitn(3, '-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    if !(1900..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Days from 1970-01-01 in the Gregorian calendar, with years that start in March.
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let day = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d - 1 - 719468;
    let day = (day - EPOCH) as f64;
    // Not the 31st of a month that has 30.
    (date_of(day)? == iso).then_some(day)
}

pub fn date_of(day: f64) -> Option<String> {
    if !(1.0..=LAST_DAY + 0.999).contains(&day) {
        return None;
    }
    let z = day.floor() as i64 + EPOCH + 719468;
    let era = z / 146097;
    let doe = z % 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    Some(format!("{:04}-{m:02}-{d:02}", yoe + era * 400 + i64::from(m <= 2)))
}

/// Power of ten of the first digit.
fn magnitude(x: f64) -> i32 {
    if x == 0.0 { 0 } else { x.abs().log10().floor() as i32 }
}

/// Rounded to so many decimals (or tens, hundreds… if negative), halves away from zero,
/// starting from the decimal number `x` stands for: 1.005 becomes 1.01.
pub fn round(x: f64, places: i32) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return if x == 0.0 { 0.0 } else { x };
    }
    let text = format!("{:.*e}", DIGITS as usize - 1, x.abs());
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let digits: i64 = mantissa.replace('.', "").parse().unwrap_or(0);
    // `digits` counts units of ten to the power of `unit`.
    let unit = exponent - (DIGITS - 1);
    let drop = -places - unit;
    let (digits, unit) = match drop {
        ..=0 => (digits, unit),
        1..=DIGITS => {
            let step = 10i64.pow(drop as u32);
            ((digits + step / 2) / step, -places)
        }
        _ => return 0.0,
    };
    let out: f64 = format!("{digits}e{unit}").parse().unwrap_or(x);
    if x < 0.0 && out != 0.0 { -out } else { out }
}

/// Without the noise of the last bits.
pub fn tidy(x: f64) -> f64 {
    round(x, DIGITS - 1 - magnitude(x))
}

/// The same for a sum: what is meaningless in the largest number added is in the result.
pub fn tidy_sum(x: f64, largest: f64) -> f64 {
    round(x, DIGITS - 1 - magnitude(largest))
}

fn fixed(x: f64, places: i32) -> String {
    format!("{:.*}", places.max(0) as usize, round(x, places))
}

/// A result with the decimals it needs, not more than fit.
pub fn general(x: f64) -> String {
    let m = magnitude(x);
    if x != 0.0 && !(-7..15).contains(&m) {
        return format!("{:E}", round(x, 5 - m));
    }
    format!("{}", round(x, (SHOWN_DIGITS - 1 - m).max(0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_in_the_language_of_who_writes() {
        let (it, en) = (Locale::italian(), Locale::default());
        let fr = Locale { language: "fr".into(), decimal: ',', group: ' ', date: "d/m/y".into() };
        for (l, text, number) in [
            (&it, "12,50", "12.50"),
            (&it, " 1.234,5 ", "1234.5"),
            (&it, "1.500", "1500"),
            (&it, "\u{2212}3", "-3"),
            (&it, ",5", "0.5"),
            (&it, "22 %", "22%"),
            (&en, "1,234.5", "1234.5"),
            (&fr, "1\u{202f}234,5", "1234.5"),
            (&fr, "12 500", "12500"),
        ] {
            assert_eq!(l.read_number(text).as_deref(), Some(number), "{text}");
        }
        // Not guessed: a date, codes, sizes, what can not be kept whole.
        for text in ["1.5", "0603", "007", "1/4", "M3", "5,", "", "-", "%", "1e5", "1234567890123456", "1.23.456"] {
            assert_eq!(it.read_number(text), None, "{text}");
        }
        assert_eq!(it.show_number("-1234.50%"), "-1234,50%");
    }

    #[test]
    fn dates() {
        let it = Locale::italian();
        assert_eq!(it.read_date("28/12/2026").as_deref(), Some("2026-12-28"));
        assert_eq!(it.read_date("1.5.26").as_deref(), Some("2026-05-01"));
        assert_eq!(it.read_date("2026-05-01").as_deref(), Some("2026-05-01"));
        assert_eq!(Locale { date: "m/d/y".into(), ..Locale::default() }.read_date("12/28/2026").as_deref(), Some("2026-12-28"));
        for text in ["31/4/2026", "29/2/2026", "1/2", "1/13/2026", "12345/1/1", "a/b/c"] {
            assert_eq!(it.read_date(text), None, "{text}");
        }
        assert_eq!(it.show_date("2026-05-01"), "01/05/2026");
        assert_eq!((day_of("1900-03-01"), day_of("2026-12-28")), (Some(61.0), Some(46384.0)));
        for day in (2..2958465).step_by(97) {
            assert_eq!(day_of(&date_of(day as f64).unwrap()), Some(day as f64));
        }
        assert_eq!(date_of(0.0), None);
        assert_eq!(date_of(3e6), None);
    }

    #[test]
    fn results_are_the_decimal_numbers_they_stand_for() {
        assert_eq!(tidy_sum(0.1 + 0.2, 0.2), 0.3);
        assert_eq!(tidy_sum(1000000.1 - 1000000.0, 1000000.1), 0.1);
        assert_eq!((round(1.005, 2), round(2.675, 2), round(-0.5, 0), round(1234.0, -2)), (1.01, 2.68, -1.0, 1200.0));
        assert_eq!((round(0.004, 2), round(-0.004, 2).to_string().as_str(), round(5.0, -1), round(4.0, -9)), (0.0, "0", 10.0, 0.0));
        assert_eq!(round(1e300, 2), 1e300);
        for (x, text) in [(1.0 / 3.0, "0.333333333333"), (123456789012.0, "123456789012"), (0.0, "0"), (2.5e20, "2.5E20"), (1e-9, "1E-9"), (-1234.5, "-1234.5")] {
            assert_eq!(general(x), text);
        }
    }

    #[test]
    fn amounts() {
        let (it, en) = (Locale::italian(), Locale::default());
        assert_eq!(it.euros(1234567.891, None), "1.234.567,89\u{a0}€");
        assert_eq!(it.euros(1.005, None), "1,01\u{a0}€");
        assert_eq!(en.euros(-1234.5, None), "-€1,234.50");
        assert_eq!(it.decimals(-999.5, Some(0)), "-1.000");
        assert_eq!(it.decimals(0.25, None), "0,25");
    }
}
