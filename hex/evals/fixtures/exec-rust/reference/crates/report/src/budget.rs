use std::collections::{BTreeMap, BTreeSet};

use ledger_model::{Amount, Budget, BudgetStatus, Ledger, Period};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetLine {
    pub account: String,
    pub limit: Option<Amount>,
    /// Positive total of the account's expenses in the period.
    pub spent: Amount,
    pub status: BudgetStatus,
}

/// One line per account that has a limit or any expense in the period, ordered
/// by account name. Income (positive amounts) is not spending.
pub fn budget_report(ledger: &Ledger, budget: &Budget, period: Period) -> Vec<BudgetLine> {
    let mut spent: BTreeMap<&str, Amount> = BTreeMap::new();
    for e in ledger.entries.iter().filter(|e| period.contains(e.date)) {
        if e.amount < Amount(0) {
            *spent.entry(e.account.as_str()).or_default() += e.amount.abs();
        }
    }
    let accounts: BTreeSet<&str> =
        spent.keys().copied().chain(budget.limits.keys().map(String::as_str)).collect();
    accounts
        .into_iter()
        .map(|account| {
            let spent = spent.get(account).copied().unwrap_or_default();
            BudgetLine {
                account: account.to_string(),
                limit: budget.limit(account),
                spent,
                status: budget.status(account, spent),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ledger_model::{Date, Entry};

    #[test]
    fn lines() {
        let mut l = Ledger::new();
        for (acc, cents) in [("food", -300), ("food", -200), ("pay", 9000), ("fun", -50)] {
            l.push(Entry {
                date: Date::new(2024, 3, 1),
                account: acc.into(),
                amount: Amount(cents),
                memo: String::new(),
                tags: vec![],
            });
        }
        let mut b = Budget::default();
        b.limits.insert("food".into(), Amount(400));
        b.limits.insert("rent".into(), Amount(1000));
        let lines = budget_report(&l, &b, Period::new(2024, 3));
        let names: Vec<&str> = lines.iter().map(|l| l.account.as_str()).collect();
        assert_eq!(names, ["food", "fun", "rent"]);
        assert_eq!(lines[0].status, BudgetStatus::Over { excess: Amount(100) });
        assert_eq!(lines[1].status, BudgetStatus::Unbudgeted);
    }
}
