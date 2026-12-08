use std::collections::BTreeMap;

use crate::Amount;

/// Spending limit per account. Limits are positive amounts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Budget {
    pub limits: BTreeMap<String, Amount>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetStatus {
    Unbudgeted,
    Within { remaining: Amount },
    Over { excess: Amount },
}

impl Budget {
    pub fn limit(&self, account: &str) -> Option<Amount> {
        self.limits.get(account).copied()
    }

    /// `spent` is a positive total. Spending exactly the limit is `Within`.
    pub fn status(&self, account: &str, spent: Amount) -> BudgetStatus {
        match self.limit(account) {
            None => BudgetStatus::Unbudgeted,
            Some(limit) if spent <= limit => BudgetStatus::Within { remaining: limit - spent },
            Some(limit) => BudgetStatus::Over { excess: spent - limit },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses() {
        let mut b = Budget::default();
        b.limits.insert("food".into(), Amount(1000));
        assert_eq!(b.status("food", Amount(400)), BudgetStatus::Within { remaining: Amount(600) });
        assert_eq!(b.status("food", Amount(1000)), BudgetStatus::Within { remaining: Amount(0) });
        assert_eq!(b.status("food", Amount(1001)), BudgetStatus::Over { excess: Amount(1) });
        assert_eq!(b.status("fun", Amount(5)), BudgetStatus::Unbudgeted);
    }
}
