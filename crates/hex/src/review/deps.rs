//! The dependency-loosening gate (`review.py` `_gate_dependency`): a dependency that was an exact pin at the
//! base and is not at the head.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::Value;

use super::ident::clip;
use super::range::{DiffFile, Range};
use super::secrets::redact;
use super::testgate::{Hit, evidence, hunk_text, to_line};
use crate::py::{self, py_strip};

/// Compiles a Python pattern: its `\s` also matches U+001C..U+001F, which Rust's does not.
fn pat(pattern: &str) -> Regex {
    py::re(&pattern.replace(r"\s", r"[\s\x1c-\x1f]"))
}

static DEP_FILE: LazyLock<Regex> = LazyLock::new(|| {
    py::re(concat!(
        r"^(?:requirements.*\.txt|constraints.*\.txt|pyproject\.toml|Pipfile|package\.json|",
        r"Cargo\.toml)\z"
    ))
});
static PEP_STR: LazyLock<Regex> = LazyLock::new(|| {
    pat(concat!(
        r#"["']([A-Za-z0-9][A-Za-z0-9._-]*)\s*(?:\[[^\]]*\])?\s*"#,
        r#"((?:===|==|~=|>=|<=|>|<|!=|@)[^"']*)["']"#
    ))
});
static EXACT_PIN: LazyLock<Regex> =
    LazyLock::new(|| pat(r"^===?\s*[A-Za-z0-9][A-Za-z0-9.!+_-]*\z"));
static SEMVER: LazyLock<Regex> =
    LazyLock::new(|| pat(r"^=?\s*v?\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.+-]+)?\z"));
static AT_SHA: LazyLock<Regex> = LazyLock::new(|| pat(r"@[0-9a-f]{40,64}(?:[#&\s]|\z)"));
static HASH_SHA: LazyLock<Regex> = LazyLock::new(|| pat(r"#[0-9a-f]{40,64}(?:[#&\s]|\z)"));
static WHOLE_SHA: LazyLock<Regex> = LazyLock::new(|| py::re(r"^[0-9a-f]{40,64}\z"));
static COMMENT: LazyLock<Regex> = LazyLock::new(|| pat(r"\s#"));
static REQ_LINE: LazyLock<Regex> =
    LazyLock::new(|| pat(r"^([A-Za-z0-9][A-Za-z0-9._-]*)\s*(?:\[[^\]]*\])?\s*(.*)"));
static POETRY_SECTION: LazyLock<Regex> =
    LazyLock::new(|| pat(r"^\[tool\.poetry\.(?:group\.[\w-]+\.)?(?:dev-)?dependencies\]\z"));
static POETRY_LINE: LazyLock<Regex> =
    LazyLock::new(|| pat(r#"^([A-Za-z0-9._-]+)\s*=\s*(?:"([^"]*)"|\{.*version\s*=\s*"([^"]*)")"#));
static PLAIN_VERSION: LazyLock<Regex> = LazyLock::new(|| py::re(r"^\d+(?:\.\d+)*\z"));
static SECTION_LINE: LazyLock<Regex> = LazyLock::new(|| py::re(r"^\[(.+)\]\z"));
static TABLE_NAME: LazyLock<Regex> =
    LazyLock::new(|| py::re(r"^(?:.*\.)?(?:dev-|build-)?dependencies\.([A-Za-z0-9_-]+)\z"));
static TABLE_KEY: LazyLock<Regex> =
    LazyLock::new(|| pat(r#"^(version|rev|git|branch)\s*=\s*"([^"]*)""#));
static DEPS_SECTION: LazyLock<Regex> =
    LazyLock::new(|| py::re(r"(?:^|\.)(?:dev-|build-)?dependencies\z"));
static DEP_KEY: LazyLock<Regex> = LazyLock::new(|| pat(r"^([A-Za-z0-9_-]+)\s*=\s*(.*)"));
static INLINE_KEYS: LazyLock<Vec<(&'static str, Regex)>> = LazyLock::new(|| {
    ["version", "rev", "git", "branch"]
        .into_iter()
        .map(|key| (key, pat(&format!(r#"\b{key}\s*=\s*"([^"]*)""#))))
        .collect()
});

/// One declaration of a dependency: exact pin or not, its spec as written, and its line.
type Entry = (bool, String, usize);

/// The declarations of a file by dependency, in first-seen order. A dependency is its normalised name; in
/// `package.json` it is the section and name.
#[derive(Default)]
struct Pins {
    order: Vec<(String, String)>,
    found: HashMap<(String, String), Vec<Entry>>,
}

impl Pins {
    fn push(&mut self, section: &str, name: &str, entry: Entry) {
        let key = (section.to_owned(), name.to_owned());
        if !self.found.contains_key(&key) {
            self.order.push(key.clone());
        }
        self.found.entry(key).or_default().push(entry);
    }
}

/// Group `at` of a match, empty when it did not take part.
fn cap<'a>(caps: &Captures<'a>, at: usize) -> &'a str {
    caps.get(at).map_or("", |m| m.as_str())
}

/// The package name as pip compares it: lower case, each run of `-_.` one `-`.
fn pkg(name: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in name.to_lowercase().chars() {
        if matches!(c, '-' | '_' | '.') {
            if !dash {
                out.push('-');
            }
            dash = true;
        } else {
            out.push(c);
            dash = false;
        }
    }
    out
}

/// True when a version spec of a requirement pins one version, or a URL (a git URL only at a full sha).
fn exact_pep(spec: &str) -> bool {
    let spec = py_strip(spec.split(';').next().unwrap_or(spec));
    let spec = py_strip(spec.trim_end_matches('\\'));
    match spec.strip_prefix('@') {
        Some(rest) => {
            let url = py_strip(rest);
            !url.contains("git+") || AT_SHA.is_match(url)
        }
        None => EXACT_PIN.is_match(spec) && !spec.contains('*'),
    }
}

fn requirements(text: &str) -> Pins {
    let mut pins = Pins::default();
    for (at, raw) in py::splitlines(text).into_iter().enumerate() {
        let before = COMMENT
            .find(raw)
            .map_or(raw, |m| raw.get(..m.start()).unwrap_or(raw));
        let line = py_strip(before);
        if line.is_empty() || line.starts_with(['#', '-']) {
            continue;
        }
        if let Some(caps) = REQ_LINE.captures(line) {
            let spec = cap(&caps, 2);
            let exact = !spec.is_empty() && exact_pep(spec);
            pins.push(
                "",
                &pkg(cap(&caps, 1)),
                (exact, py_strip(spec).to_owned(), at + 1),
            );
        }
    }
    pins
}

/// `pyproject.toml` and `Pipfile`: poetry tables by line, everything else by quoted requirement string.
fn pyproject(text: &str) -> Pins {
    let mut pins = Pins::default();
    let mut section = String::new();
    for (at, raw) in py::splitlines(text).into_iter().enumerate() {
        let s = py_strip(raw);
        if s.starts_with('[') {
            s.clone_into(&mut section);
            continue;
        }
        if POETRY_SECTION.is_match(&section) {
            if let Some(caps) = POETRY_LINE.captures(s)
                && cap(&caps, 1).to_lowercase() != "python"
            {
                let spec = caps
                    .get(2)
                    .or_else(|| caps.get(3))
                    .map_or("", |m| m.as_str());
                let exact = spec.starts_with("==") || PLAIN_VERSION.is_match(spec);
                pins.push("", &pkg(cap(&caps, 1)), (exact, spec.to_owned(), at + 1));
            }
            continue;
        }
        for caps in PEP_STR.captures_iter(raw) {
            let spec = cap(&caps, 2);
            pins.push(
                "",
                &pkg(cap(&caps, 1)),
                (exact_pep(spec), py_strip(spec).to_owned(), at + 1),
            );
        }
    }
    pins
}

fn package_json(text: &str) -> Pins {
    let mut pins = Pins::default();
    let Ok(Value::Object(data)) = serde_json::from_str::<Value>(text) else {
        return pins;
    };
    let lines = py::splitlines(text);
    for section in [
        "dependencies",
        "devDependencies",
        "peerDependencies",
        "optionalDependencies",
    ] {
        let Some(Value::Object(deps)) = data.get(section) else {
            continue;
        };
        for (name, spec) in deps {
            let Some(spec) = spec.as_str() else {
                continue;
            };
            let exact = SEMVER.is_match(py_strip(spec)) || HASH_SHA.is_match(spec);
            let quoted = format!("\"{name}\"");
            let line = lines
                .iter()
                .position(|l| l.contains(&quoted))
                .map_or(0, |p| p + 1);
            pins.push(section, name, (exact, spec.to_owned(), line));
        }
    }
    pins
}

/// What a Cargo dependency declares.
#[derive(Default)]
struct Spec {
    line: usize,
    version: Option<String>,
    rev: Option<String>,
    git: Option<String>,
    branch: Option<String>,
}

impl Spec {
    fn at(line: usize) -> Self {
        Self {
            line,
            ..Self::default()
        }
    }

    fn set(&mut self, key: &str, value: &str) {
        let slot = match key {
            "version" => &mut self.version,
            "rev" => &mut self.rev,
            "git" => &mut self.git,
            _ => &mut self.branch,
        };
        *slot = Some(value.to_owned());
    }

    /// Records the dependency: a version is exact at `=` without a range, a git source at a full sha.
    fn commit(&self, pins: &mut Pins, name: &str) {
        if let Some(version) = &self.version {
            let exact = version.starts_with('=') && !version.contains(',');
            pins.push("", name, (exact, version.clone(), self.line));
        } else if self.git.is_some() {
            let rev = self.rev.as_deref().unwrap_or_default();
            let named = [rev, self.branch.as_deref().unwrap_or_default()]
                .into_iter()
                .find(|s| !s.is_empty())
                .unwrap_or_default();
            pins.push(
                "",
                name,
                (WHOLE_SHA.is_match(rev), format!("git {named}"), self.line),
            );
        }
    }
}

fn cargo(text: &str) -> Pins {
    let mut pins = Pins::default();
    let mut section = String::new();
    let mut table: Option<(String, Spec)> = None;
    for (at, raw) in py::splitlines(text).into_iter().enumerate() {
        let line = at + 1;
        let s = py_strip(raw.split(" #").next().unwrap_or(raw));
        if let Some(caps) = SECTION_LINE.captures(s) {
            if let Some((name, spec)) = table.take() {
                spec.commit(&mut pins, &name);
            }
            cap(&caps, 1).clone_into(&mut section);
            table = TABLE_NAME
                .captures(&section)
                .map(|t| (cap(&t, 1).to_owned(), Spec::at(line)));
            continue;
        }
        if let Some((_, spec)) = table.as_mut() {
            if let Some(kv) = TABLE_KEY.captures(s) {
                spec.set(cap(&kv, 1), cap(&kv, 2));
            }
            continue;
        }
        if !DEPS_SECTION.is_match(&section) {
            continue;
        }
        let Some(kv) = DEP_KEY.captures(s) else {
            continue;
        };
        let body = cap(&kv, 2);
        let mut spec = Spec::at(line);
        if body.starts_with('"') {
            spec.version = Some(body.trim_matches('"').to_owned());
        } else {
            for (key, rx) in INLINE_KEYS.iter() {
                if let Some(found) = rx.captures(body) {
                    spec.set(key, cap(&found, 1));
                }
            }
        }
        spec.commit(&mut pins, cap(&kv, 1));
    }
    if let Some((name, spec)) = table {
        spec.commit(&mut pins, &name);
    }
    pins
}

fn pins_of(path: &str, text: &str) -> Pins {
    match path.rsplit('/').next().unwrap_or_default() {
        "package.json" => package_json(text),
        "Cargo.toml" => cargo(text),
        "pyproject.toml" | "Pipfile" => pyproject(text),
        _ => requirements(text),
    }
}

/// What the gate finds in one changed file: the dependencies that were exact pins and no longer are.
pub(super) fn gate(rng: &Range, f: &DiffFile) -> Vec<Hit> {
    let name = f.path.rsplit('/').next().unwrap_or_default();
    if !DEP_FILE.is_match(name) || f.status == 'D' || f.binary {
        return Vec::new();
    }
    let head = rng.head_text(&f.path).unwrap_or_default();
    let base = if f.status == 'A' {
        String::new()
    } else {
        rng.base_text(&f.old).unwrap_or_default()
    };
    if head.is_empty() || base.is_empty() {
        return Vec::new();
    }
    let (was, now) = (pins_of(&f.path, &base), pins_of(&f.path, &head));
    let lines = py::splitlines(&head);
    let mut out = Vec::new();
    for key in &was.order {
        let (Some(before), Some(after)) = (was.found.get(key), now.found.get(key)) else {
            continue;
        };
        for ((exact, spec, _), (now_exact, now_spec, at)) in before.iter().zip(after) {
            if !exact || *now_exact {
                continue;
            }
            let label = key.1.as_str();
            let (raw, center) = hunk_text(f, *at, None);
            let anchor = at
                .checked_sub(1)
                .and_then(|i| lines.get(i))
                .map_or(label, |l| py_strip(l));
            let said = |text: &str, empty: &'static str| {
                clip(&redact(if text.is_empty() { empty } else { text }), 40)
            };
            out.push(Hit {
                line: to_line(*at),
                anchor: redact(anchor),
                symbol: String::new(),
                evidence: evidence(&raw, center),
                summary: format!(
                    "{} was an exact pin ({}) and is now {}.",
                    clip(&redact(label), 60),
                    said(spec, "exact"),
                    said(now_spec, "unpinned")
                ),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(pins: &Pins, section: &str, name: &str) -> Vec<(bool, String, usize)> {
        pins.found
            .get(&(section.to_owned(), name.to_owned()))
            .cloned()
            .unwrap_or_default()
    }

    fn row(exact: bool, spec: &str, line: usize) -> Vec<(bool, String, usize)> {
        vec![(exact, spec.to_owned(), line)]
    }

    #[test]
    fn a_requirement_is_exact_at_a_double_equals_or_a_pinned_url() {
        let text = "# c\n-r other.txt\nRequests_X[socks] == 2.0 ; python_version>'3'  # why\nflask>=2\nbare\nlib @ git+https://h/r.git@1234567890123456789012345678901234567890\nlib2 @ git+https://h/r.git@main\n";
        let pins = requirements(text);
        assert_eq!(
            entries(&pins, "", "requests-x"),
            row(true, "== 2.0 ; python_version>'3'", 3)
        );
        assert_eq!(entries(&pins, "", "flask"), row(false, ">=2", 4));
        assert_eq!(entries(&pins, "", "bare"), row(false, "", 5));
        assert!(entries(&pins, "", "lib")[0].0);
        assert!(!entries(&pins, "", "lib2")[0].0);
        assert!(!exact_pep("==1.*"));
        assert!(exact_pep("===1.0\\"));
    }

    #[test]
    fn a_cargo_dependency_is_exact_at_an_equals_requirement_or_a_full_sha() {
        let text = "[package]\nname = \"x\"\n\n[dependencies]\na = \"=1.0.0\"\nb = \"1.0\"\nc = { version = \"=2.0\", features = [\"f\"] }\nd = { git = \"https://h/d\", rev = \"1234567890123456789012345678901234567890\" }\ne = { git = \"https://h/e\", branch = \"main\" }\n\n[dev-dependencies.f]\nversion = \"=3\"\n\n[target.'cfg(unix)'.dependencies]\ng = \"1,<2\"\n";
        let pins = cargo(text);
        assert_eq!(entries(&pins, "", "a"), row(true, "=1.0.0", 5));
        assert_eq!(entries(&pins, "", "b"), row(false, "1.0", 6));
        assert_eq!(entries(&pins, "", "c"), row(true, "=2.0", 7));
        assert!(entries(&pins, "", "d")[0].0);
        assert_eq!(entries(&pins, "", "e"), row(false, "git main", 9));
        assert_eq!(entries(&pins, "", "f"), row(true, "=3", 11));
        assert_eq!(entries(&pins, "", "g"), row(false, "1,<2", 15));
    }

    #[test]
    fn package_json_pins_per_section_and_pyproject_pins_per_table() {
        let text = "{\n  \"dependencies\": {\n    \"a\": \"1.2.3\",\n    \"b\": \"^1.2.3\",\n    \"c\": 4\n  },\n  \"devDependencies\": {\n    \"a\": \"v1.0.0-rc.1\"\n  }\n}\n";
        let pins = package_json(text);
        assert_eq!(entries(&pins, "dependencies", "a"), row(true, "1.2.3", 3));
        assert_eq!(entries(&pins, "dependencies", "b"), row(false, "^1.2.3", 4));
        assert_eq!(entries(&pins, "dependencies", "c").len(), 0);
        assert_eq!(
            entries(&pins, "devDependencies", "a"),
            row(true, "v1.0.0-rc.1", 3)
        );
        assert!(package_json("[1]").order.is_empty() && package_json("{").order.is_empty());
        let toml = "[project]\ndependencies = [\"Foo.Bar==1.0\", \"baz>=2\"]\n\n[tool.poetry.dependencies]\npython = \"^3.9\"\nqux = \"1.2.3\"\nquux = { version = \"^1\", extras = [\"x\"] }\n";
        let pins = pyproject(toml);
        assert_eq!(entries(&pins, "", "foo-bar"), row(true, "==1.0", 2));
        assert_eq!(entries(&pins, "", "baz"), row(false, ">=2", 2));
        assert_eq!(entries(&pins, "", "qux"), row(true, "1.2.3", 6));
        assert_eq!(entries(&pins, "", "quux"), row(false, "^1", 7));
        assert_eq!(entries(&pins, "", "python").len(), 0);
    }

    #[test]
    fn the_gate_names_each_pin_that_was_loosened() {
        use crate::review::testutil::{commit, init, put};
        let dir = init();
        put(dir.path(), "requirements.txt", "a==1.0\nb==2.0\nc>=1\n");
        let base = commit(dir.path(), "base");
        put(dir.path(), "requirements.txt", "a>=1.0\nb==3.0\nc>=2\nd\n");
        let head = commit(dir.path(), "head");
        let rng = Range::new(dir.path(), base, Some(head));
        let found: Vec<(u64, String, String)> = rng
            .files()
            .expect("files")
            .iter()
            .flat_map(|f| gate(&rng, f))
            .map(|h| (h.line, h.anchor, h.summary))
            .collect();
        assert_eq!(
            found,
            [(
                1,
                "a>=1.0".to_owned(),
                "a was an exact pin (==1.0) and is now >=1.0.".to_owned()
            )]
        );
    }
}
