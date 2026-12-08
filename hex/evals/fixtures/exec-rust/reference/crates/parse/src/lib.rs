//! Text to ledger types.
//!
//! Entry line: `YYYY-MM-DD | account | amount | memo`. Blank lines and lines
//! starting with `#` are skipped by `parse_ledger`.

use ledger_model::{Amount, Date, Ledger};

mod budget;
mod entry;
mod tags;

pub use budget::parse_budget;
pub use entry::parse_entry;
pub use tags::extract_tags;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorKind {
    /// Fewer than four `|`-separated fields; holds the count found.
    FieldCount(usize),
    BadDate(String),
    BadAmount(String),
    /// A budget line that is not `account = amount` with a non-negative amount.
    BadBudget(String),
    /// A budget account that appears twice.
    DuplicateAccount(String),
}

/// An error with the 1-based line number it occurred on (0 when unknown).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub kind: ErrorKind,
}

/// `12`, `12.5`, `12.50`, optionally negative. At most two decimals.
pub fn parse_amount(text: &str) -> Result<Amount, ErrorKind> {
    let bad = || ErrorKind::BadAmount(text.to_string());
    let t = text.trim();
    let (neg, digits) = match t.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, t),
    };
    let (whole, frac) = match digits.split_once('.') {
        Some((w, f)) => (w, f),
        None => (digits, ""),
    };
    if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    if frac.len() > 2 || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    let whole: i64 = whole.parse().map_err(|_| bad())?;
    let frac: i64 = match frac.len() {
        0 => 0,
        1 => frac.parse::<i64>().map_err(|_| bad())? * 10,
        _ => frac.parse().map_err(|_| bad())?,
    };
    let cents = whole * 100 + frac;
    Ok(Amount(if neg { -cents } else { cents }))
}

/// `YYYY-MM-DD`; month 1..=12, day 1..=31 (no calendar check beyond that).
pub fn parse_date(text: &str) -> Result<Date, ErrorKind> {
    let bad = || ErrorKind::BadDate(text.to_string());
    let parts: Vec<&str> = text.trim().split('-').collect();
    if parts.len() != 3 || parts[0].len() != 4 || parts[1].len() != 2 || parts[2].len() != 2 {
        return Err(bad());
    }
    let year: u16 = parts[0].parse().map_err(|_| bad())?;
    let month: u8 = parts[1].parse().map_err(|_| bad())?;
    let day: u8 = parts[2].parse().map_err(|_| bad())?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return Err(bad());
    }
    Ok(Date::new(year, month, day))
}

pub fn parse_ledger(text: &str) -> Result<Ledger, ParseError> {
    let mut ledger = Ledger::new();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let entry = parse_entry(line).map_err(|kind| ParseError { line: i + 1, kind })?;
        ledger.push(entry);
    }
    Ok(ledger)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts() {
        assert_eq!(parse_amount("12.50"), Ok(Amount(1250)));
        assert_eq!(parse_amount("-0.5"), Ok(Amount(-50)));
        assert_eq!(parse_amount(" 7 "), Ok(Amount(700)));
        assert!(parse_amount("1.234").is_err());
        assert!(parse_amount("abc").is_err());
        assert!(parse_amount("").is_err());
    }

    #[test]
    fn dates() {
        assert_eq!(parse_date("2024-03-07"), Ok(Date::new(2024, 3, 7)));
        assert!(parse_date("2024-13-01").is_err());
        assert!(parse_date("2024-3-1").is_err());
    }

    #[test]
    fn ledger_with_comments_and_error_line() {
        let ok = "# header\n\n2024-03-01 | food | -4.20 | lunch\n";
        assert_eq!(parse_ledger(ok).unwrap().len(), 1);
        let bad = "2024-03-01 | food | -4.20 | lunch\n2024-03-02 | food | x | oops\n";
        let err = parse_ledger(bad).unwrap_err();
        assert_eq!(err.line, 2);
        assert_eq!(err.kind, ErrorKind::BadAmount("x".into()));
    }
}
