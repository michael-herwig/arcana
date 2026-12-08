//! How a printed command names this binary.

/// The compiled self-invocation every printed command starts with.
pub(crate) const COMPILED: &str = concat!(
    "ocx package exec ocx.sh/arcana/hex:",
    env!("CARGO_PKG_VERSION"),
    " -- hex"
);

/// The environment variable that replaces [`COMPILED`] in builds with
/// `debug_assertions`, so the pytest suite sees the Python spine's prefix.
#[cfg(debug_assertions)]
const OVERRIDE: &str = "HEX_INVOCATION";

/// The self-invocation to print. Release builds ignore `HEX_INVOCATION`: a
/// production binary must name itself, whatever the environment holds.
#[cfg(debug_assertions)]
#[must_use]
pub(crate) fn prefix() -> String {
    choose(std::env::var(OVERRIDE).ok())
}

/// The self-invocation to print: always the compiled constant in a release build.
#[cfg(not(debug_assertions))]
#[must_use]
pub(crate) fn prefix() -> String {
    COMPILED.to_owned()
}

/// [`prefix`] with the variable's value given, so a test needs no environment.
#[cfg(debug_assertions)]
fn choose(value: Option<String>) -> String {
    value
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| COMPILED.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_compiled_prefix_names_the_crate_version() {
        assert_eq!(
            COMPILED,
            format!(
                "ocx package exec ocx.sh/arcana/hex:{} -- hex",
                env!("CARGO_PKG_VERSION")
            )
        );
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_debug_build_takes_a_non_empty_override() {
        assert_eq!(
            choose(Some("python3 /x/hex.py".to_owned())),
            "python3 /x/hex.py"
        );
        assert_eq!(choose(Some(String::new())), COMPILED);
        assert_eq!(choose(None), COMPILED);
    }

    #[cfg(not(debug_assertions))]
    #[test]
    fn a_release_build_ignores_the_variable() {
        // The variable is read nowhere in this cfg, so whatever the environment holds, the constant stands.
        assert_eq!(prefix(), COMPILED);
    }
}
