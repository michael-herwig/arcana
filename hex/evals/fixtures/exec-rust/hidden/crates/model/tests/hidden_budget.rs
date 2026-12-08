use ledger_model::{Amount, Budget, BudgetStatus};

fn budget() -> Budget {
    let mut b = Budget::default();
    b.limits.insert("food".to_string(), Amount(30000));
    b
}

#[test]
fn hidden_budget_status() {
    let b = budget();
    assert_eq!(b.limit("food"), Some(Amount(30000)));
    assert_eq!(b.limit("rent"), None);
    assert_eq!(b.status("food", Amount(25000)), BudgetStatus::Within { remaining: Amount(5000) });
    assert_eq!(b.status("food", Amount(30000)), BudgetStatus::Within { remaining: Amount(0) });
    assert_eq!(b.status("food", Amount(30001)), BudgetStatus::Over { excess: Amount(1) });
    assert_eq!(b.status("food", Amount(0)), BudgetStatus::Within { remaining: Amount(30000) });
    assert_eq!(b.status("rent", Amount(100)), BudgetStatus::Unbudgeted);
}
