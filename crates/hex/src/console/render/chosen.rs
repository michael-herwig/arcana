//! The decision outcome of a record: the value it names and the options that
//! value resolves to.

/// The text after the outcome label of `line`: `Chosen option:` (MADR),
/// `**Chosen Option:**`, `**Chosen Option**:` or the same with `Recommended`.
fn outcome_value(line: &str) -> Option<&str> {
    let line = line.trim().trim_start_matches('*');
    ["chosen option", "recommended option"]
        .iter()
        .find_map(|label| {
            let head = line.get(..label.len())?;
            let rest = line.get(label.len()..)?;
            let rest = rest.trim_start_matches('*').strip_prefix(':')?;
            head.eq_ignore_ascii_case(label)
                .then(|| rest.trim_start_matches('*'))
        })
}

/// The value the decision outcome names, as written: the quoted name of
/// MADR's `Chosen option: "<name>"`, else the rest of a `**Chosen Option:**`
/// or `**Recommended Option:**` line without its emphasis, code ticks and
/// closing period (C-3440). `None` when no line names one.
pub(crate) fn chosen_option(source: &str) -> Option<String> {
    let rest = source.lines().find_map(outcome_value)?.trim();
    if let Some(inner) = rest.strip_prefix(['"', '\u{201c}']) {
        let end = inner.find(['"', '\u{201d}'])?;
        return Some(inner.get(..end)?.trim().to_owned());
    }
    let value = rest
        .replace(['*', '`'], "")
        .trim()
        .trim_end_matches('.')
        .trim()
        .to_owned();
    (!value.is_empty()).then_some(value)
}

/// One option of the record as the outcome can name it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct OptionRef {
    /// The option's `value` attribute, `choice` form.
    pub(crate) value: String,
    /// Its anchor id (`option-2`, `x-<id>`).
    pub(crate) id: String,
    /// Its heading or row label (`Option 2: Push`).
    pub(crate) label: String,
    /// The `<n>` of `Option <n>`, when it has one.
    pub(crate) number: Option<u32>,
}

/// What one token of an outcome value names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Chosen {
    /// The index into the options passed to [`resolve_chosen`].
    Option(usize),
    /// A token no option answers to, as written.
    Unresolved(String),
}

/// Resolves each token of `value` (a comma list of option values, ids, labels,
/// `Option <n>` or bare tokens such as `O3`, `A` and `(a)`) against `options`.
/// An exact value, id, number or label wins over a label that merely starts
/// with the token at a word boundary.
pub(crate) fn resolve_chosen(value: &str, options: &[OptionRef]) -> Vec<Chosen> {
    value
        .split(',')
        .map(|token| token.trim().trim_matches(['(', ')', '[', ']', '`']).trim())
        .filter(|token| !token.is_empty())
        .map(|token| {
            resolve_token(token, options)
                .map_or_else(|| Chosen::Unresolved(token.to_owned()), Chosen::Option)
        })
        .collect()
}

fn resolve_token(token: &str, options: &[OptionRef]) -> Option<usize> {
    let lower = token.to_lowercase();
    let number = lower
        .strip_prefix("option")
        .and_then(|rest| rest.trim().parse::<u32>().ok());
    let exact = options.iter().position(|option| {
        [&option.value, &option.id, &option.label]
            .iter()
            .any(|name| !name.is_empty() && name.to_lowercase() == lower)
            || number.is_some_and(|n| option.number == Some(n))
    });
    exact.or_else(|| {
        options
            .iter()
            .position(|option| !option.label.is_empty() && names(&option.label, token))
    })
}

/// True when the option heading `heading` is the one `chosen` names: equal,
/// or one starts the other at a word boundary (`Option 1` is not `Option 10`).
pub(crate) fn names(heading: &str, chosen: &str) -> bool {
    let (heading, chosen) = (heading.to_lowercase(), chosen.to_lowercase());
    let at_boundary = |long: &str, short: &str| {
        long.strip_prefix(short)
            .is_some_and(|tail| !tail.starts_with(char::is_alphanumeric))
    };
    at_boundary(&heading, &chosen) || at_boundary(&chosen, &heading)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn option(value: &str, number: Option<u32>, label: &str) -> OptionRef {
        OptionRef {
            value: value.to_owned(),
            id: number.map_or_else(String::new, |n| format!("option-{n}")),
            label: label.to_owned(),
            number,
        }
    }

    fn named(source: &str) -> Vec<Chosen> {
        let options = [
            option("o1", Some(1), "Option 1: Poll"),
            option("o2", Some(2), "Option 2: Push"),
            option("o3", Some(3), "Option 3: Stream"),
            option("a", None, "A"),
            option("d3", None, "D3"),
            option("w3", None, "W3"),
            option("b", None, "B"),
        ];
        let value = chosen_option(source).expect("an outcome line");
        resolve_chosen(&value, &options)
    }

    /// S-3447 (C-3440): every outcome form reads, and resolves to its option.
    #[test]
    fn chosen_option_forms() {
        use Chosen::{Option as At, Unresolved};
        for line in [
            "Chosen option: \"Option 2: Push\", because it is cheap.",
            "**Chosen Option:** Option 2",
            "**Chosen Option**: o2",
            "**Recommended Option:** [option-2]",
            "**Recommended Option**: `o2`.",
            "Chosen Option: Option 2: Push",
        ] {
            assert_eq!(named(line), [At(1)], "{line}");
        }
        assert_eq!(named("**Chosen Option:** O3"), [At(2)]);
        assert_eq!(named("**Recommended Option:** A"), [At(3)]);
        assert_eq!(named("**Recommended Option:** (a)"), [At(3)]);
        assert_eq!(named("**Chosen Option:** B, D3, W3"), [At(6), At(4), At(5)]);
        assert_eq!(
            named("**Chosen Option:** Z9, A"),
            [Unresolved("Z9".to_owned()), At(3)],
            "an unknown value comes back as written"
        );
        assert_eq!(
            chosen_option("Chosen option: \"Option 2\", because.\n").as_deref(),
            Some("Option 2")
        );
        assert_eq!(chosen_option("## Decision Outcome\n\nNone yet.\n"), None);
    }
}
