use std::collections::BTreeMap;

use ledger_model::{Amount, Ledger, Period};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthlySummary {
    pub period: Period,
    /// Sum of positive amounts.
    pub income: Amount,
    /// Sum of the absolute values of negative amounts (a positive number).
    pub expenses: Amount,
    /// `income - expenses`.
    pub net: Amount,
    /// Number of entries dated in the period, zero amounts included.
    pub entries: usize,
}

pub fn monthly_summary(ledger: &Ledger, period: Period) -> MonthlySummary {
    let mut income = Amount(0);
    let mut expenses = Amount(0);
    let mut entries = 0;
    for e in ledger.entries.iter().filter(|e| period.contains(e.date)) {
        entries += 1;
        if e.amount > Amount(0) {
            income += e.amount;
        } else {
            expenses += e.amount.abs();
        }
    }
    MonthlySummary { period, income, expenses, net: income - expenses, entries }
}

/// Signed total per tag for entries in the period; an entry with several tags
/// counts toward each, untagged entries toward none.
pub fn tag_totals(ledger: &Ledger, period: Period) -> BTreeMap<String, Amount> {
    let mut out: BTreeMap<String, Amount> = BTreeMap::new();
    for e in ledger.entries.iter().filter(|e| period.contains(e.date)) {
        for tag in &e.tags {
            *out.entry(tag.clone()).or_default() += e.amount;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ledger_model::{Date, Entry};

    fn e(month: u8, cents: i64, tags: &[&str]) -> Entry {
        Entry {
            date: Date::new(2024, month, 5),
            account: "a".into(),
            amount: Amount(cents),
            memo: String::new(),
            tags: tags.iter().map(|t| t.to_string()).collect(),
        }
    }

    #[test]
    fn summary_and_tags() {
        let mut l = Ledger::new();
        l.push(e(3, 1000, &["pay"]));
        l.push(e(3, -400, &["x", "y"]));
        l.push(e(4, -9, &["x"]));
        let s = monthly_summary(&l, Period::new(2024, 3));
        assert_eq!((s.income, s.expenses, s.net, s.entries), (Amount(1000), Amount(400), Amount(600), 2));
        let t = tag_totals(&l, Period::new(2024, 3));
        assert_eq!(t["x"], Amount(-400));
        assert_eq!(t.len(), 3);
    }
}
