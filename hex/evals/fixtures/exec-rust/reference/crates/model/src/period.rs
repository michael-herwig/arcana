use std::fmt;

use crate::Date;

/// A calendar month.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Period {
    pub year: u16,
    pub month: u8,
}

impl Period {
    pub fn new(year: u16, month: u8) -> Period {
        Period { year, month }
    }

    pub fn contains(self, date: Date) -> bool {
        date.period() == self
    }

    /// The following month; December rolls into January of the next year.
    pub fn next(self) -> Period {
        if self.month >= 12 {
            Period::new(self.year + 1, 1)
        } else {
            Period::new(self.year, self.month + 1)
        }
    }
}

impl fmt::Display for Period {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}", self.year, self.month)
    }
}

impl Date {
    pub fn period(self) -> Period {
        Period::new(self.year, self.month)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn period_basics() {
        let d = Date::new(2024, 3, 9);
        assert_eq!(d.period(), Period::new(2024, 3));
        assert_eq!(d.period().to_string(), "2024-03");
        assert!(Period::new(2024, 3).contains(d));
        assert!(!Period::new(2024, 4).contains(d));
        assert_eq!(Period::new(2024, 12).next(), Period::new(2025, 1));
    }
}
