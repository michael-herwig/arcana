use ledger_model::Amount;
use ledger_parse::{parse_budget, ErrorKind, ParseError};

#[test]
fn hidden_budget_parses_lines() {
    let text = "# monthly limits\n\nfood = 300\n  rent=1200.50  \ntravel = 0.5\n";
    let b = parse_budget(text).unwrap();
    assert_eq!(b.limits.len(), 3);
    assert_eq!(b.limit("food"), Some(Amount(30000)));
    assert_eq!(b.limit("rent"), Some(Amount(120050)));
    assert_eq!(b.limit("travel"), Some(Amount(50)));
    assert!(parse_budget("").unwrap().limits.is_empty());
}

#[test]
fn hidden_budget_duplicate_account() {
    let err = parse_budget("food = 1\nrent = 2\n\nfood = 3\n").unwrap_err();
    assert_eq!(err, ParseError { line: 4, kind: ErrorKind::DuplicateAccount("food".to_string()) });
}

#[test]
fn hidden_budget_rejects_bad_lines() {
    let e = parse_budget("food = 1\nrent 20\n").unwrap_err();
    assert_eq!((e.line, e.kind), (2, ErrorKind::BadBudget("rent 20".to_string())));
    let e = parse_budget("= 20\n").unwrap_err();
    assert_eq!((e.line, e.kind), (1, ErrorKind::BadBudget("= 20".to_string())));
    let e = parse_budget("# c\nfood = -5\n").unwrap_err();
    assert_eq!((e.line, e.kind), (2, ErrorKind::BadBudget("food = -5".to_string())));
    let e = parse_budget("food = lots\n").unwrap_err();
    assert_eq!((e.line, e.kind), (1, ErrorKind::BadAmount("lots".to_string())));
}
