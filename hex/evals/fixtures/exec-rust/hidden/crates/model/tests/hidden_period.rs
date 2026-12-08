use ledger_model::{Date, Period};

#[test]
fn hidden_period_from_date_and_display() {
    let p = Date::new(2024, 3, 9).period();
    assert_eq!(p, Period::new(2024, 3));
    assert_eq!(p.to_string(), "2024-03");
    assert_eq!(Period::new(987, 11).to_string(), "0987-11");
}

#[test]
fn hidden_period_contains_and_next() {
    let p = Period::new(2024, 12);
    assert!(p.contains(Date::new(2024, 12, 31)));
    assert!(!p.contains(Date::new(2025, 12, 1)));
    assert!(!p.contains(Date::new(2024, 11, 30)));
    assert_eq!(p.next(), Period::new(2025, 1));
    assert_eq!(Period::new(2024, 1).next(), Period::new(2024, 2));
    assert!(Period::new(2024, 12) < Period::new(2025, 1));
}
