//! Core ledger types. Amounts are whole cents; expenses are negative.

use std::fmt;

mod budget;
mod ops;
mod period;

pub use budget::{Budget, BudgetStatus};
pub use period::Period;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

impl Date {
    pub fn new(year: u16, month: u8, day: u8) -> Date {
        Date { year, month, day }
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// Money in cents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Amount(pub i64);

impl Amount {
    pub fn from_cents(cents: i64) -> Amount {
        Amount(cents)
    }

    pub fn cents(self) -> i64 {
        self.0
    }
}

impl fmt::Display for Amount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let abs = self.0.unsigned_abs();
        write!(f, "{}{}.{:02}", sign, abs / 100, abs % 100)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub date: Date,
    pub account: String,
    pub amount: Amount,
    pub memo: String,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ledger {
    pub entries: Vec<Entry>,
}

impl Ledger {
    pub fn new() -> Ledger {
        Ledger::default()
    }

    pub fn push(&mut self, entry: Entry) {
        self.entries.push(entry);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amount_display() {
        assert_eq!(Amount(-1250).to_string(), "-12.50");
        assert_eq!(Amount(5).to_string(), "0.05");
        assert_eq!(Amount(0).to_string(), "0.00");
        assert_eq!(Amount(123456).to_string(), "1234.56");
    }

    #[test]
    fn date_display_and_order() {
        assert_eq!(Date::new(2024, 3, 7).to_string(), "2024-03-07");
        assert!(Date::new(2024, 3, 7) < Date::new(2024, 12, 1));
    }

    #[test]
    fn ledger_push() {
        let mut l = Ledger::new();
        assert!(l.is_empty());
        l.push(Entry {
            date: Date::new(2024, 1, 2),
            account: "food".into(),
            amount: Amount(-300),
            memo: String::new(),
            tags: Vec::new(),
        });
        assert_eq!(l.len(), 1);
    }
}
