//! `hex version [--json]`: the binary's version and its contract number.

use clap::Args as ClapArgs;
use serde_json::{Map, Value};

use crate::envelope::Outcome;

/// The skew contract between this binary and the skills that call it.
pub(crate) const CONTRACT: u32 = 1;

/// Arguments of `hex version`.
#[derive(Debug, ClapArgs)]
pub(crate) struct Args {
    /// Print one JSON object instead of a text line.
    #[arg(long)]
    pub(crate) json: bool,
}

/// `hex <V> (contract 1)`, the text a skew message and `hex version` share.
#[must_use]
pub(crate) fn line() -> String {
    format!("hex {} (contract {CONTRACT})", env!("CARGO_PKG_VERSION"))
}

/// Answers `hex version`.
#[must_use]
pub(crate) fn run(_args: &Args) -> Outcome {
    let mut result = Map::new();
    result.insert("ok".to_owned(), Value::Bool(true));
    result.insert("command".to_owned(), Value::from("version"));
    result.insert("version".to_owned(), Value::from(env!("CARGO_PKG_VERSION")));
    result.insert("contract".to_owned(), Value::from(CONTRACT));
    Outcome::envelope(result, vec![line()])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::render;

    #[test]
    fn json_carries_ok_command_version_and_contract_in_order() {
        let got = render(&run(&Args { json: true }), true).expect("renders");
        let want = format!(
            "{{\n  \"ok\": true,\n  \"command\": \"version\",\n  \"version\": \"{}\",\n  \"contract\": 1\n}}\n",
            env!("CARGO_PKG_VERSION")
        );
        assert_eq!((got.stdout, got.code), (want, 0));
    }

    #[test]
    fn text_is_one_line() {
        let got = render(&run(&Args { json: false }), false).expect("renders");
        assert_eq!(
            got.stdout,
            format!("hex {} (contract 1)\n", env!("CARGO_PKG_VERSION"))
        );
    }
}
