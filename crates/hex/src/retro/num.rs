//! Python's number behaviour where the ledger and the miner depend on it.

use serde_json::{Number, Value};

/// The `float` of an integer: exact below 2^53, correctly rounded above.
pub(super) fn float(n: i64) -> f64 {
    n.to_string().parse().unwrap_or(f64::NAN)
}

/// Python's `int(x)`: truncation toward zero.
pub(super) fn trunc(x: f64) -> i64 {
    format!("{:.0}", x.trunc()).parse().unwrap_or(0)
}

/// Python's `round(x, digits)`: the exact decimal expansion, ties to even.
pub(super) fn round(x: f64, digits: usize) -> f64 {
    format!("{x:.digits$}").parse().unwrap_or(x)
}

/// A JSON number that remembers whether Python would call it an `int` or a `float`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Num {
    Int(i64),
    Float(f64),
}

impl Num {
    /// The number a JSON value holds; `None` for a bool or anything else.
    pub(super) fn of(value: &Value) -> Option<Self> {
        let Value::Number(n) = value else {
            return None;
        };
        n.as_i64()
            .map(Self::Int)
            .or_else(|| n.as_f64().map(Self::Float))
    }

    pub(super) fn as_f64(self) -> f64 {
        match self {
            Self::Int(n) => float(n),
            Self::Float(x) => x,
        }
    }

    /// Python's `a + b`: an `int` only when both are.
    pub(super) fn plus(self, other: Self) -> Self {
        match (self, other) {
            (Self::Int(a), Self::Int(b)) => a
                .checked_add(b)
                .map_or_else(|| Self::Float(float(a) + float(b)), Self::Int),
            _ => Self::Float(self.as_f64() + other.as_f64()),
        }
    }

    /// Python's `round(x, digits)`: an `int` stays as it is.
    pub(super) fn rounded(self, digits: usize) -> Self {
        match self {
            Self::Int(n) => Self::Int(n),
            Self::Float(x) => Self::Float(round(x, digits)),
        }
    }

    pub(super) fn value(self) -> Value {
        match self {
            Self::Int(n) => Value::from(n),
            Self::Float(x) => Number::from_f64(x).map_or(Value::Null, Value::Number),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn round_is_exact_and_ties_go_to_even_like_python() {
        assert!((round(0.125, 2) - 0.12).abs() < f64::EPSILON);
        assert!((round(0.375, 2) - 0.38).abs() < f64::EPSILON);
        assert!((round(2.675, 2) - 2.67).abs() < f64::EPSILON);
        assert!((round(0.25, 1) - 0.2).abs() < f64::EPSILON);
    }

    #[test]
    fn trunc_cuts_toward_zero() {
        assert_eq!((trunc(30.9), trunc(-2.5), trunc(0.0)), (30, -2, 0));
    }

    #[test]
    fn an_int_sum_stays_an_int() {
        let sum = Num::Int(2).plus(Num::Int(3)).rounded(2);
        assert_eq!(sum.value(), json!(5));
        let mixed = Num::Int(2).plus(Num::Float(0.5)).rounded(2);
        assert_eq!(mixed.value(), json!(2.5));
        assert_eq!(Num::Float(3.0).value().to_string(), "3.0");
    }

    #[test]
    fn a_bool_is_no_number() {
        assert_eq!(Num::of(&json!(true)), None);
        assert_eq!(Num::of(&json!(7)), Some(Num::Int(7)));
        assert_eq!(Num::of(&json!(7.5)), Some(Num::Float(7.5)));
    }
}
