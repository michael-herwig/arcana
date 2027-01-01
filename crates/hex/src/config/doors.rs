//! The Preferences key `one-way-doors`: repository globs for public
//! interfaces, wire formats and schemas that the door classifier treats as
//! one-way. It has no path rules of its own.

use std::fmt;
use std::path::Path;

use super::ctx::Level;
use super::resolved::resolve;
use super::vocab::DOORS_KEY;
use super::yaml::Yaml;

/// The key is present but unreadable: a malformed glob, or not a list of strings.
/// The classifier reads it as `uncertain`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MalformedDoors {
    /// The `config check` message of each error found on the key.
    pub(crate) messages: Vec<String>,
}

impl fmt::Display for MalformedDoors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.messages.join("; "))
    }
}

impl std::error::Error for MalformedDoors {}

/// The globs of `one-way-doors` in the Preferences block of the project at `root`;
/// empty when the key is absent.
///
/// # Errors
/// [`MalformedDoors`] when `config check` would report an error on the key.
pub(crate) fn one_way_doors(root: &Path) -> Result<Vec<String>, MalformedDoors> {
    let resolved = resolve(root);
    let messages: Vec<String> = resolved
        .warnings()
        .iter()
        .filter(|w| w.key == DOORS_KEY && w.level == Level::Error)
        .map(|w| w.message.clone())
        .collect();
    if !messages.is_empty() {
        return Err(MalformedDoors { messages });
    }
    let globs = match resolved.values().get(DOORS_KEY).map(|e| &e.value) {
        Some(Yaml::List(items)) => items
            .iter()
            .filter_map(|item| match item {
                Yaml::Str(s) => Some(s.clone()),
                // Unreachable: validation already turned every item into a string.
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    Ok(globs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(yaml: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        let memory = dir.path().join(".agents/memory/hex.md");
        std::fs::create_dir_all(memory.parent().expect("parent")).expect("mkdir");
        let text = format!("# hex\n\n## Preferences\n\n```yaml\n{yaml}\n```\n");
        std::fs::write(memory, text).expect("write");
        dir
    }

    #[test]
    fn an_absent_key_or_file_is_no_globs() {
        let empty = tempfile::tempdir().expect("tempdir");
        assert_eq!(one_way_doors(empty.path()), Ok(Vec::new()));
        let dir = project("limits:\n  loop-rounds: 1");
        assert_eq!(one_way_doors(dir.path()), Ok(Vec::new()));
    }

    #[test]
    fn an_empty_value_or_list_is_no_globs() {
        for yaml in ["one-way-doors:", "one-way-doors: []"] {
            let dir = project(yaml);
            assert_eq!(one_way_doors(dir.path()), Ok(Vec::new()), "{yaml}");
        }
    }

    #[test]
    fn the_globs_come_back_in_written_order() {
        let dir = project("one-way-doors:\n  - b/**\n  - a/*.json\n  - 7");
        assert_eq!(
            one_way_doors(dir.path()),
            Ok(vec!["b/**".into(), "a/*.json".into(), "7".into()])
        );
    }

    #[test]
    fn a_malformed_glob_or_shape_is_an_error() {
        for yaml in [
            "one-way-doors:\n  - ../x",
            "one-way-doors:\n  - ok/**\n  - a**b",
            "one-way-doors: api/**",
        ] {
            let dir = project(yaml);
            let err = one_way_doors(dir.path()).expect_err(yaml);
            assert!(!err.messages.is_empty(), "{yaml}");
        }
    }
}
