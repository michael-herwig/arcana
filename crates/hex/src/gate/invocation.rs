//! How a printed command names the gate daemon.

/// The compiled self-invocation every printed gate command starts with: the
/// `gate` subcommand of this binary, from the one ocx package.
pub const COMPILED: &str = concat!(
    "ocx package exec ocx.sh/arcana/hex:",
    env!("CARGO_PKG_VERSION"),
    " -- hex gate"
);

/// The environment variable that replaces [`COMPILED`] in builds with
/// `debug_assertions`, so tests start the daemon they built.
#[cfg(debug_assertions)]
const OVERRIDE: &str = "HEX_GATE_INVOCATION";

/// The gate invocation to print. Release builds ignore `HEX_GATE_INVOCATION`:
/// a production binary must name itself, whatever the environment holds.
#[cfg(debug_assertions)]
#[must_use]
pub fn prefix() -> String {
    choose(std::env::var(OVERRIDE).ok())
}

/// The gate invocation to print: always the compiled constant in a release build.
#[cfg(not(debug_assertions))]
#[must_use]
pub fn prefix() -> String {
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
    use std::path::Path;
    use std::process::Command;

    use super::*;

    #[test]
    fn the_compiled_prefix_names_the_crate_version() {
        assert_eq!(
            COMPILED,
            format!(
                "ocx package exec ocx.sh/arcana/hex:{} -- hex gate",
                env!("CARGO_PKG_VERSION")
            )
        );
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_debug_build_takes_a_non_empty_override() {
        assert_eq!(
            choose(Some("target/debug/hex gate".to_owned())),
            "target/debug/hex gate"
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

    #[test]
    fn no_tracked_file_under_hex_names_the_gate_invocation() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let listed = Command::new("git")
            .current_dir(&root)
            .args(["ls-files", "-z", "--", "hex"])
            .output()
            .expect("git runs");
        assert!(listed.status.success(), "git ls-files failed");
        let needle = concat!(" -- hex ", "gate");
        let hits: Vec<String> = String::from_utf8_lossy(&listed.stdout)
            .split('\0')
            .filter(|name| !name.is_empty())
            .filter(|name| {
                std::fs::read(root.join(name))
                    .is_ok_and(|bytes| String::from_utf8_lossy(&bytes).contains(needle))
            })
            .map(str::to_owned)
            .collect();
        assert!(
            hits.is_empty(),
            "the gate invocation is compiled in: {hits:?}"
        );
    }
}
