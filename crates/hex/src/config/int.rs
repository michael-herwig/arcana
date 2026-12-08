//! The reader's integer: Python's arbitrary-precision `int` as read by the
//! `^[+-]?\d+$` scalar rule.
//!
//! Python's `\d` and `int()` both accept every Unicode decimal digit, so the
//! digit `٢` reads as 2, and the value has no width limit, so a 23-digit count
//! stays exact in every message. The value is kept as a normalised decimal
//! string; only comparisons with small bounds and the JSON number need more.
//!
//! Python 3.11+ refuses to convert a digit string over 4,300 characters (a
//! traceback in the oracle); this type reads it. No config key can need one.

use std::cmp::Ordering;
use std::fmt;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::py::re;

static DECIMAL_DIGIT: LazyLock<Regex> = LazyLock::new(|| re(r"^\p{Nd}$"));

/// Runs of Unicode decimal digits that sit back to back, so the offset to the
/// run start cannot be found by walking down: Mathematical digits and Myanmar Pao.
const ADJACENT_RUNS: [(u32, u32); 2] = [(0x1D7CE, 0x1D7FF), (0x116D0, 0x116E3)];

fn is_decimal_digit(c: char) -> bool {
    c.is_ascii_digit() || DECIMAL_DIGIT.is_match(c.encode_utf8(&mut [0; 4]))
}

/// Python's `unicodedata.decimal` of a character that is a decimal digit:
/// every Unicode digit run is ten consecutive code points starting at zero.
fn digit_value(c: char) -> u32 {
    let code = u32::from(c);
    if c.is_ascii_digit() {
        return code - u32::from('0');
    }
    if let Some(&(start, _)) = ADJACENT_RUNS
        .iter()
        .find(|&&(start, end)| (start..=end).contains(&code))
    {
        return (code - start) % 10;
    }
    (1..=9)
        .take_while(|back| {
            code.checked_sub(*back)
                .and_then(char::from_u32)
                .is_some_and(is_decimal_digit)
        })
        .count()
        .try_into()
        .unwrap_or(0)
}

/// An integer of any size, with the sign and digits Python's `int` would hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Int {
    negative: bool,
    /// ASCII digits without leading zeros; `0` is `"0"` and never negative.
    digits: String,
}

impl Int {
    /// Python's `int(text)` for a text that matches `^[+-]?\d+$`; `None` for any other text.
    #[must_use]
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let (negative, body) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text.strip_prefix('+').unwrap_or(text)),
        };
        if body.is_empty() || !body.chars().all(is_decimal_digit) {
            return None;
        }
        let ascii: String = body
            .chars()
            .filter_map(|c| char::from_digit(digit_value(c), 10))
            .collect();
        let trimmed = ascii.trim_start_matches('0');
        let digits = if trimmed.is_empty() { "0" } else { trimmed }.to_string();
        Some(Self {
            negative: negative && digits != "0",
            digits,
        })
    }

    /// The value as an `i64`, `None` when it does not fit.
    #[must_use]
    pub(crate) fn to_i64(&self) -> Option<i64> {
        self.to_string().parse().ok()
    }

    /// Compares with a small bound, as `v >= 1` and `v > 5` do in the resolver.
    #[must_use]
    pub(crate) fn cmp_i64(&self, bound: i64) -> Ordering {
        match self.to_i64() {
            Some(value) => value.cmp(&bound),
            None if self.negative => Ordering::Less,
            None => Ordering::Greater,
        }
    }

    /// The JSON number Python's `json.dumps` writes for the value.
    ///
    /// Beyond `u64` the digits round to an `f64`: `serde_json` carries no
    /// arbitrary-precision number without a feature the workspace does not
    /// enable, so the text differs there while the compared value agrees. A
    /// value past `f64` becomes its digit string.
    #[must_use]
    pub(crate) fn to_json(&self) -> Value {
        if let Some(value) = self.to_i64() {
            return Value::from(value);
        }
        if let Ok(value) = self.digits.parse::<u64>()
            && !self.negative
        {
            return Value::from(value);
        }
        self.to_string()
            .parse::<f64>()
            .ok()
            .and_then(serde_json::Number::from_f64)
            .map_or_else(|| Value::String(self.to_string()), Value::Number)
    }
}

impl From<i64> for Int {
    fn from(value: i64) -> Self {
        Self {
            negative: value < 0,
            digits: value.unsigned_abs().to_string(),
        }
    }
}

impl fmt::Display for Int {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.negative {
            f.write_str("-")?;
        }
        f.write_str(&self.digits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_scalar_rule_like_python_int() {
        for (text, shown) in [
            ("0004", "4"),
            ("+2", "2"),
            ("-0", "0"),
            ("-007", "-7"),
            ("\u{662}", "2"),
            ("-\u{663}\u{660}", "-30"),
            ("\u{ff11}\u{ff12}", "12"),
            ("\u{1d7d0}", "2"),
            ("\u{1d7f9}", "3"),
            ("\u{116da}", "0"),
            ("\u{116e3}", "9"),
            ("99999999999999999999999", "99999999999999999999999"),
        ] {
            assert_eq!(
                Int::parse(text).map(|n| n.to_string()).as_deref(),
                Some(shown),
                "{text:?}"
            );
        }
        for text in ["", "+", "-", "1_0", "1.5", "0x1", " 1", "1 ", "\u{b2}", "a"] {
            assert_eq!(Int::parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn compares_without_a_width_limit() {
        let big = Int::parse("99999999999999999999999").expect("int");
        let low = Int::parse("-99999999999999999999999").expect("int");
        assert_eq!(big.cmp_i64(5), Ordering::Greater);
        assert_eq!(low.cmp_i64(1), Ordering::Less);
        assert_eq!(Int::from(1).cmp_i64(1), Ordering::Equal);
        assert_eq!(Int::parse("-0").expect("int").cmp_i64(1), Ordering::Less);
        assert_eq!(Int::from(-3).to_string(), "-3");
    }

    #[test]
    fn json_keeps_what_fits_and_rounds_the_rest() {
        assert_eq!(Int::from(-7).to_json(), serde_json::json!(-7));
        let max = Int::parse("18446744073709551615").expect("int");
        assert_eq!(max.to_json(), serde_json::json!(u64::MAX));
        let big = Int::parse("99999999999999999999999")
            .expect("int")
            .to_json();
        assert_eq!(big.as_f64(), Some(1e23));
    }
}
