use ledger_model::Budget;

use crate::{parse_amount, ErrorKind, ParseError};

/// Budget file: one `account = amount` per line; blank and `#` lines skipped.
/// Errors carry the 1-based line number.
pub fn parse_budget(text: &str) -> Result<Budget, ParseError> {
    let mut budget = Budget::default();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let err = |kind| ParseError { line: i + 1, kind };
        let (account, amount) = line
            .split_once('=')
            .map(|(a, v)| (a.trim(), v.trim()))
            .filter(|(a, _)| !a.is_empty())
            .ok_or_else(|| err(ErrorKind::BadBudget(line.to_string())))?;
        let limit = parse_amount(amount).map_err(err)?;
        if limit.cents() < 0 {
            return Err(err(ErrorKind::BadBudget(line.to_string())));
        }
        if budget.limits.insert(account.to_string(), limit).is_some() {
            return Err(err(ErrorKind::DuplicateAccount(account.to_string())));
        }
    }
    Ok(budget)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ledger_model::Amount;

    #[test]
    fn parses_and_rejects() {
        let b = parse_budget("# c\nfood = 300\n rent=1200.50 \n").unwrap();
        assert_eq!(b.limits["food"], Amount(30000));
        assert_eq!(b.limits["rent"], Amount(120050));
        assert_eq!(parse_budget("a = 1\na = 2").unwrap_err().kind, ErrorKind::DuplicateAccount("a".into()));
        assert_eq!(parse_budget("\nnope").unwrap_err().line, 2);
    }
}
