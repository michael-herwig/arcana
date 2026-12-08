use ledger_model::{Amount, Budget, BudgetStatus, Period};
use ledger_parse::{parse_budget, parse_ledger};
use ledger_report::{budget_report, render_budget_report, BudgetLine};

const LEDGER: &str = "\
2024-03-01 | pay   | 2000.00 | #salary
2024-03-03 | food  | -250.00 | groceries
2024-03-09 | rent  | -1300.00 | #housing
2024-03-12 | fun   | -40.00 | cinema
2024-04-02 | food  | -99.00 | next month
";

const BUDGET: &str = "food = 300\nrent = 1200\ntravel = 500\n";

#[test]
fn hidden_budget_report_lines() {
    let ledger = parse_ledger(LEDGER).unwrap();
    let budget = parse_budget(BUDGET).unwrap();
    let lines = budget_report(&ledger, &budget, Period::new(2024, 3));
    let accounts: Vec<&str> = lines.iter().map(|l| l.account.as_str()).collect();
    assert_eq!(accounts, vec!["food", "fun", "rent", "travel"]);
    assert_eq!(
        lines[0],
        BudgetLine {
            account: "food".to_string(),
            limit: Some(Amount(30000)),
            spent: Amount(25000),
            status: BudgetStatus::Within { remaining: Amount(5000) },
        }
    );
    assert_eq!(lines[1].limit, None);
    assert_eq!(lines[1].spent, Amount(4000));
    assert_eq!(lines[1].status, BudgetStatus::Unbudgeted);
    assert_eq!(lines[2].status, BudgetStatus::Over { excess: Amount(10000) });
    assert_eq!(lines[3].spent, Amount(0));
    assert_eq!(lines[3].status, BudgetStatus::Within { remaining: Amount(50000) });
}

#[test]
fn hidden_budget_report_ignores_income_and_other_months() {
    let ledger = parse_ledger(LEDGER).unwrap();
    let lines = budget_report(&ledger, &Budget::default(), Period::new(2024, 4));
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].account, "food");
    assert_eq!(lines[0].spent, Amount(9900));
    let none = budget_report(&ledger, &Budget::default(), Period::new(2023, 1));
    assert!(none.is_empty());
}

#[test]
fn hidden_render_budget_report() {
    let ledger = parse_ledger(LEDGER).unwrap();
    let budget = parse_budget(BUDGET).unwrap();
    let period = Period::new(2024, 3);
    let text = render_budget_report(period, &budget_report(&ledger, &budget, period));
    let expected = concat!(
        "Budget report 2024-03\n",
        "food             250.00     300.00  ok, 50.00 left\n",
        "fun               40.00          -  unbudgeted\n",
        "rent            1300.00    1200.00  OVER by 100.00\n",
        "travel             0.00     500.00  ok, 500.00 left\n",
    );
    assert_eq!(text, expected);
    assert_eq!(render_budget_report(period, &[]), "Budget report 2024-03\n");
}
