use ledger_model::Entry;

use crate::{extract_tags, parse_amount, parse_date, ErrorKind};

/// Parse one `date | account | amount | memo` line. The memo may contain `|`.
pub fn parse_entry(line: &str) -> Result<Entry, ErrorKind> {
    let fields: Vec<&str> = line.splitn(4, '|').map(str::trim).collect();
    if fields.len() < 4 {
        return Err(ErrorKind::FieldCount(fields.len()));
    }
    Ok(Entry {
        date: parse_date(fields[0])?,
        account: fields[1].to_string(),
        amount: parse_amount(fields[2])?,
        memo: fields[3].to_string(),
        tags: extract_tags(fields[3]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ledger_model::{Amount, Date};

    #[test]
    fn full_line() {
        let e = parse_entry("2024-03-01 | food | -4.20 | lunch | with Sam").unwrap();
        assert_eq!(e.date, Date::new(2024, 3, 1));
        assert_eq!(e.account, "food");
        assert_eq!(e.amount, Amount(-420));
        assert_eq!(e.memo, "lunch | with Sam");
    }

    #[test]
    fn too_few_fields() {
        assert_eq!(parse_entry("2024-03-01 | food"), Err(ErrorKind::FieldCount(2)));
    }
}
