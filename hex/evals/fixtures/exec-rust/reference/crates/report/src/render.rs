use ledger_model::{BudgetStatus, Period};

use crate::BudgetLine;

/// Plain-text table. First line `Budget report <period>`, then one line per
/// `BudgetLine`: account left-aligned in 12 columns, spent and limit
/// (`-` when none) right-aligned in 10 columns, two spaces, then the status:
/// `ok, <remaining> left`, `OVER by <excess>` or `unbudgeted`. Every line,
/// the header included, ends with `\n`.
pub fn render_budget_report(period: Period, lines: &[BudgetLine]) -> String {
    let mut out = format!("Budget report {period}\n");
    for l in lines {
        let limit = l.limit.map_or("-".to_string(), |a| a.to_string());
        let status = match l.status {
            BudgetStatus::Within { remaining } => format!("ok, {remaining} left"),
            BudgetStatus::Over { excess } => format!("OVER by {excess}"),
            BudgetStatus::Unbudgeted => "unbudgeted".to_string(),
        };
        out.push_str(&format!("{:<12} {:>10} {:>10}  {}\n", l.account, l.spent.to_string(), limit, status));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ledger_model::Amount;

    #[test]
    fn rows() {
        let lines = vec![BudgetLine {
            account: "food".into(),
            limit: None,
            spent: Amount(5),
            status: BudgetStatus::Unbudgeted,
        }];
        assert_eq!(
            render_budget_report(Period::new(2024, 3), &lines),
            "Budget report 2024-03\nfood               0.05          -  unbudgeted\n"
        );
    }
}
