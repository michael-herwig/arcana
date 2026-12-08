use ledger_model::{Amount, Date, Entry, Ledger, Period};
use ledger_report::{monthly_summary, tag_totals, MonthlySummary};

fn entry(month: u8, account: &str, cents: i64, tags: &[&str]) -> Entry {
    Entry {
        date: Date::new(2024, month, 10),
        account: account.to_string(),
        amount: Amount(cents),
        memo: String::new(),
        tags: tags.iter().map(|t| t.to_string()).collect(),
    }
}

fn ledger() -> Ledger {
    let mut l = Ledger::new();
    l.push(entry(3, "pay", 200000, &["salary"]));
    l.push(entry(3, "food", -12000, &["food", "bulk"]));
    l.push(entry(3, "food", -3000, &["food"]));
    l.push(entry(3, "misc", 0, &[]));
    l.push(entry(4, "food", -999, &["food"]));
    l
}

#[test]
fn hidden_monthly_summary() {
    let s = monthly_summary(&ledger(), Period::new(2024, 3));
    assert_eq!(
        s,
        MonthlySummary {
            period: Period::new(2024, 3),
            income: Amount(200000),
            expenses: Amount(15000),
            net: Amount(185000),
            entries: 4,
        }
    );
    let s = monthly_summary(&ledger(), Period::new(2025, 3));
    assert_eq!((s.income, s.expenses, s.net, s.entries), (Amount(0), Amount(0), Amount(0), 0));
    assert_eq!(s.period, Period::new(2025, 3));
}

#[test]
fn hidden_tag_totals() {
    let t = tag_totals(&ledger(), Period::new(2024, 3));
    let got: Vec<(&str, i64)> = t.iter().map(|(k, v)| (k.as_str(), v.cents())).collect();
    assert_eq!(got, vec![("bulk", -12000), ("food", -15000), ("salary", 200000)]);
    assert!(tag_totals(&ledger(), Period::new(2023, 3)).is_empty());
}
