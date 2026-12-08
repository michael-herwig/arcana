//! Summaries over a ledger.

use std::collections::BTreeMap;

use ledger_model::{Amount, Ledger};

mod budget;
mod render;
mod summary;

pub use budget::{budget_report, BudgetLine};
pub use render::render_budget_report;
pub use summary::{monthly_summary, tag_totals, MonthlySummary};

/// Sum of every entry (income positive, expenses negative).
pub fn total(ledger: &Ledger) -> Amount {
    Amount(ledger.entries.iter().map(|e| e.amount.0).sum())
}

/// Net amount per account, ordered by account name.
pub fn by_account(ledger: &Ledger) -> BTreeMap<String, Amount> {
    let mut out: BTreeMap<String, Amount> = BTreeMap::new();
    for e in &ledger.entries {
        out.entry(e.account.clone()).or_default().0 += e.amount.0;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ledger_model::{Date, Entry};

    fn entry(account: &str, cents: i64) -> Entry {
        Entry {
            date: Date::new(2024, 3, 1),
            account: account.into(),
            amount: Amount(cents),
            memo: String::new(),
            tags: Vec::new(),
        }
    }

    #[test]
    fn totals() {
        let mut l = Ledger::new();
        l.push(entry("food", -500));
        l.push(entry("salary", 10000));
        l.push(entry("food", -250));
        assert_eq!(total(&l), Amount(9250));
        let m = by_account(&l);
        assert_eq!(m["food"], Amount(-750));
        assert_eq!(m["salary"], Amount(10000));
    }

    #[test]
    fn parsed_text_feeds_reports() {
        let l = ledger_parse::parse_ledger("2024-03-01 | food | -1.00 | a\n").unwrap();
        assert_eq!(total(&l), Amount(-100));
    }
}
