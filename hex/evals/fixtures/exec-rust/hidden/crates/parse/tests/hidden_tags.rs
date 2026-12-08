use ledger_model::{Amount, Date};
use ledger_parse::{extract_tags, parse_entry, parse_ledger};

#[test]
fn hidden_tags_extracted() {
    assert_eq!(extract_tags("weekly shop #Food #weekly"), vec!["food", "weekly"]);
    assert_eq!(extract_tags("#a #A #a"), vec!["a"]);
    assert_eq!(extract_tags("lunch #team-lunch, #q_1."), vec!["team-lunch", "q_1"]);
    assert!(extract_tags("").is_empty());
    assert!(extract_tags("no tags, a#b and # alone ## #!").is_empty());
}

#[test]
fn hidden_entry_keeps_memo_and_sets_tags() {
    let e = parse_entry("2024-03-02 | food | -12.50 | Shop #Food #bulk").unwrap();
    assert_eq!(e.date, Date::new(2024, 3, 2));
    assert_eq!(e.amount, Amount(-1250));
    assert_eq!(e.memo, "Shop #Food #bulk");
    assert_eq!(e.tags, vec!["food", "bulk"]);
    let plain = parse_entry("2024-03-02 | food | -1 | plain").unwrap();
    assert!(plain.tags.is_empty());
}

#[test]
fn hidden_ledger_entries_carry_tags() {
    let l = parse_ledger("# c\n2024-03-01 | pay | 100 | #salary\n\n2024-03-02 | food | -5 | x\n").unwrap();
    assert_eq!(l.len(), 2);
    assert_eq!(l.entries[0].tags, vec!["salary"]);
    assert!(l.entries[1].tags.is_empty());
}
