//! Comparison of the oracle's answer with the binary's.
//!
//! Both sides are normalised in this order before comparing: `<FIXTURE>` for
//! the side's own fixture base, `<HEX>` for the self-invocation, the skill root,
//! `<TS>` when the scenario opts in, then the scenario's masks.
//!
//! The goldens were recorded from the retired Python spine, which printed its own script as `python3 <repo>/hex/<skill>/<script>`,
//! the bare path, `python3 <script>` or a bare `<script>` token; each becomes
//! `<HEX>` (`<HEX> retro` for `retro.py`, `<HEX> guard` for `guard.py`). The
//! binary side runs with `HEX_INVOCATION` set to [`BINARY_INVOCATION`], so a
//! debug build prints that word, which becomes `<HEX>`; a build that ignores
//! the variable prints `ocx package exec ocx.sh/arcana/hex:<version> -- hex`,
//! which also becomes `<HEX>` whatever the version. The goldens'
//! `<repo>/hex/` prefix is removed so shipped-file paths print skill-relative.

use std::path::Path;

use regex::Regex;
use serde_json::Value;

use crate::fixture::{Fixture, FixtureError};
use crate::oracle::{
    BINARY_INVOCATION, Oracle, OracleError, Outcome, read_probe, repo_root, run_binary,
};
use crate::scenarios::{
    Divergence, Implementation, Invocation, Isolation, Mask, Mode, Probe, ProbeDivergence,
    ProbeKind, Program, Scenario,
};

/// The first difference between two outcomes.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "scenario {scenario}: `{}` differs at {pointer}: oracle {oracle}, binary {binary}",
    if argv.is_empty() { name.clone() } else { argv.join(" ") }
)]
pub struct Mismatch {
    /// Scenario name.
    pub scenario: String,
    /// The invocation's name, shown when it has no argv.
    pub name: String,
    /// The invocation's argv; `probe <name>` for a probe.
    pub argv: Vec<String>,
    /// JSON pointer of the first difference, `exit code` or `stdout` outside JSON.
    pub pointer: String,
    /// The oracle's value there.
    pub oracle: String,
    /// The binary's value there.
    pub binary: String,
}

/// Why a scenario check failed.
#[derive(Debug, thiserror::Error)]
pub enum CheckError {
    /// The fixture could not be built.
    #[error(transparent)]
    Fixture(#[from] FixtureError),
    /// The oracle or the binary could not answer.
    #[error(transparent)]
    Oracle(#[from] OracleError),
    /// The two answers differ.
    #[error(transparent)]
    Mismatch(#[from] Box<Mismatch>),
    /// Two invocations share a name, so their goldens and setup snapshots would share a path.
    #[error("scenario {scenario} names invocation `{invocation}` twice")]
    DuplicateInvocation {
        /// Scenario name.
        scenario: String,
        /// The repeated invocation name.
        invocation: String,
    },
}

/// Which side's output is normalised.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    /// The golden, which carries the retired Python spine's strings.
    Oracle,
    /// The binary under test.
    Binary,
}

/// `<repo>/hex/hex-core/scripts/hex.py` and its siblings: path below the skill
/// root, bare script name and what each becomes.
const SCRIPTS: [(&str, &str, &str); 3] = [
    ("hex-core/scripts/hex.py", "hex.py", "<HEX>"),
    ("hex-retro/scripts/retro.py", "retro.py", "<HEX> retro"),
    ("hex-guard/guard.py", "guard.py", "<HEX> guard"),
];

const COMPILED_PREFIX: &str = "ocx package exec ocx.sh/arcana/hex:";

/// The fixture's base directory as the oracles may print it: as built, and
/// canonicalised when that differs (a symlinked temp directory).
fn base_names(fixture: &Fixture) -> Vec<String> {
    names_of(fixture.base())
}

fn names_of(path: &Path) -> Vec<String> {
    let mut names = vec![path.to_string_lossy().into_owned()];
    if let Ok(real) = path.canonicalize() {
        let real = real.to_string_lossy().into_owned();
        if !names.contains(&real) {
            names.push(real);
        }
    }
    names
}

fn replace_all(text: String, names: &[String], with: &str) -> String {
    names
        .iter()
        .fold(text, |text, name| text.replace(name.as_str(), with))
}

/// Replaces `token` where a space, backtick, newline or the start of the text precedes it.
fn replace_bounded(text: &str, token: &str, with: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((head, tail)) = rest.split_once(token) {
        out.push_str(head);
        match out.chars().next_back() {
            None | Some(' ' | '`' | '\n') => out.push_str(with),
            Some(_) => out.push_str(token),
        }
        rest = tail;
    }
    out.push_str(rest);
    out
}

/// Replaces the compiled self-invocation, whatever its version.
fn replace_compiled_prefix(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((head, tail)) = rest.split_once(COMPILED_PREFIX) {
        out.push_str(head);
        let version_len = tail
            .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-')))
            .unwrap_or(tail.len());
        let (version, after) = tail.split_at(version_len);
        match after.strip_prefix(" -- hex") {
            Some(next) if !version.is_empty() => {
                out.push_str("<HEX>");
                rest = next;
            }
            _ => {
                out.push_str(COMPILED_PREFIX);
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Replaces `%Y-%m-%dT%H:%M:%SZ` stamps with `<TS>`.
fn replace_timestamps(text: &str) -> String {
    const SHAPE: &[u8; 20] = b"dddd-dd-ddTdd:dd:ddZ";
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let window = chars.get(i..i + SHAPE.len());
        let hit = window.is_some_and(|w| {
            w.iter().zip(SHAPE).all(|(c, shape)| match shape {
                b'd' => c.is_ascii_digit(),
                other => *c == char::from(*other),
            })
        });
        if hit {
            out.push_str("<TS>");
            i += SHAPE.len();
        } else if let Some(c) = chars.get(i) {
            out.push(*c);
            i += 1;
        }
    }
    out
}

/// `text` with the fixture base written as `<FIXTURE>`: the first step of [`normalise_side`].
pub(crate) fn fixture_placeholder(text: &str, fixture: &Fixture) -> String {
    replace_all(text.to_owned(), &base_names(fixture), "<FIXTURE>")
}

/// The fixed part of normalisation: `<FIXTURE>`, `<HEX>` and the skill root.
pub(crate) fn normalise_side(text: &str, fixture: &Fixture, side: Side) -> String {
    let text = fixture_placeholder(text, fixture);
    match side {
        Side::Binary => replace_compiled_prefix(&text.replace(BINARY_INVOCATION, "<HEX>")),
        Side::Oracle => {
            let repo = names_of(&repo_root());
            let mut text = text;
            for (below_skill_root, name, with) in SCRIPTS {
                for repo in &repo {
                    let path = format!("{repo}/hex/{below_skill_root}");
                    text = text
                        .replace(&format!("python3 {path}"), with)
                        .replace(&path, with);
                }
                text = replace_bounded(&text.replace(&format!("python3 {name}"), with), name, with);
            }
            let roots: Vec<String> = repo.iter().map(|r| format!("{r}/hex/")).collect();
            replace_all(text, &roots, "")
        }
    }
}

/// One side's full normalisation of a scenario.
struct Normaliser<'a> {
    scenario: &'a Scenario,
    fixture: &'a Fixture,
    side: Side,
    regexes: Vec<Regex>,
}

impl<'a> Normaliser<'a> {
    fn new(scenario: &'a Scenario, fixture: &'a Fixture, side: Side) -> Result<Self, String> {
        let mut regexes = Vec::new();
        for mask in &scenario.masks {
            if let Mask::Regex(pattern) = mask {
                regexes.push(Regex::new(pattern).map_err(|e| format!("mask `{pattern}`: {e}"))?);
            }
        }
        Ok(Self {
            scenario,
            fixture,
            side,
            regexes,
        })
    }

    fn text(&self, text: &str) -> String {
        let mut text = normalise_side(text, self.fixture, self.side);
        if self.scenario.timestamps {
            text = replace_timestamps(&text);
        }
        self.regexes.iter().fold(text, |text, re| {
            re.replace_all(&text, "<MASKED>").into_owned()
        })
    }

    fn value(&self, value: &Value) -> Value {
        let mut value = self.map_strings(value);
        for mask in &self.scenario.masks {
            if let Mask::Pointer(pointer) = mask
                && let Some(slot) = value.pointer_mut(pointer)
            {
                *slot = Value::String("<MASKED>".to_owned());
            }
        }
        value
    }

    /// [`Self::value`] of an invocation's JSON stdout, then the keys only the binary
    /// prints removed; a probe file shares no such keys, so probes use `value`.
    fn answer(&self, value: &Value) -> Value {
        let mut value = self.value(value);
        if self.side != Side::Binary {
            for mask in &self.scenario.masks {
                if let Mask::OracleOnly(pointer) = mask {
                    remove_pointer(&mut value, pointer);
                }
            }
            return value;
        }
        for mask in &self.scenario.masks {
            match mask {
                Mask::BinaryOnly(pointer) => {
                    remove_pointer(&mut value, pointer);
                }
                Mask::BinaryOnlyItems {
                    pointer,
                    id_prefixes,
                } => remove_items(&mut value, pointer, id_prefixes),
                Mask::OracleOnly(_) | Mask::Pointer(_) | Mask::Regex(_) => {}
            }
        }
        value
    }

    fn map_strings(&self, value: &Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.text(text)),
            Value::Array(items) => {
                Value::Array(items.iter().map(|v| self.map_strings(v)).collect())
            }
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(k, v)| (k.clone(), self.map_strings(v)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }
}

const MISSING: &str = "<missing>";

fn escape(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

fn keys(map: &serde_json::Map<String, Value>) -> String {
    Value::Array(map.keys().map(|k| Value::String(k.clone())).collect()).to_string()
}

/// First difference as (pointer, oracle value, binary value); object key order counts.
fn diff(path: &str, oracle: &Value, binary: &Value) -> Option<(String, String, String)> {
    let here = || {
        if path.is_empty() {
            "(root)".to_owned()
        } else {
            path.to_owned()
        }
    };
    match (oracle, binary) {
        (Value::Object(o), Value::Object(b)) => {
            let (mut oi, mut bi) = (o.iter(), b.iter());
            loop {
                match (oi.next(), bi.next()) {
                    (None, None) => return None,
                    (Some((k, v)), None) => {
                        return Some((
                            format!("{path}/{}", escape(k)),
                            v.to_string(),
                            MISSING.into(),
                        ));
                    }
                    (None, Some((k, v))) => {
                        return Some((
                            format!("{path}/{}", escape(k)),
                            MISSING.into(),
                            v.to_string(),
                        ));
                    }
                    (Some((ko, vo)), Some((kb, vb))) if ko == kb => {
                        if let Some(found) = diff(&format!("{path}/{}", escape(ko)), vo, vb) {
                            return Some(found);
                        }
                    }
                    (Some((ko, vo)), Some((kb, vb))) => {
                        return Some(if !b.contains_key(ko) {
                            (
                                format!("{path}/{}", escape(ko)),
                                vo.to_string(),
                                MISSING.into(),
                            )
                        } else if !o.contains_key(kb) {
                            (
                                format!("{path}/{}", escape(kb)),
                                MISSING.into(),
                                vb.to_string(),
                            )
                        } else {
                            (here(), keys(o), keys(b))
                        });
                    }
                }
            }
        }
        (Value::Array(o), Value::Array(b)) => {
            for (index, (vo, vb)) in o.iter().zip(b).enumerate() {
                if let Some(found) = diff(&format!("{path}/{index}"), vo, vb) {
                    return Some(found);
                }
            }
            let shared = o.len().min(b.len());
            let pointer = format!("{path}/{shared}");
            match (o.get(shared), b.get(shared)) {
                (Some(v), None) => Some((pointer, v.to_string(), MISSING.into())),
                (None, Some(v)) => Some((pointer, MISSING.into(), v.to_string())),
                _ => None,
            }
        }
        _ if oracle == binary => None,
        _ => Some((here(), oracle.to_string(), binary.to_string())),
    }
}

/// Sets the value at `pointer` to `value`: replaces an existing one, or adds
/// a missing key to an existing object. Returns false when the parent is absent.
fn set_pointer(root: &mut Value, pointer: &str, value: &Value) -> bool {
    if let Some(slot) = root.pointer_mut(pointer) {
        *slot = value.clone();
        return true;
    }
    let Some((parent, key)) = pointer.rsplit_once('/') else {
        return false;
    };
    match root.pointer_mut(parent) {
        Some(Value::Object(map)) => {
            map.insert(key.replace("~1", "/").replace("~0", "~"), value.clone());
            true
        }
        _ => false,
    }
}

fn mismatch(
    scenario: &Scenario,
    name: &str,
    argv: &[String],
    pointer: &str,
    oracle: String,
    binary: String,
) -> Box<Mismatch> {
    Box::new(Mismatch {
        scenario: scenario.name.clone(),
        name: name.to_owned(),
        argv: argv.to_vec(),
        pointer: pointer.to_owned(),
        oracle,
        binary,
    })
}

/// Compares exit code first, then JSON with key order kept (or stdout bytes in
/// text mode), on one fixture shared by both sides. See [`compare_sides`].
///
/// # Errors
/// Returns the first [`Mismatch`].
pub fn compare(
    scenario: &Scenario,
    invocation: &Invocation,
    fixture: &Fixture,
    oracle: &Outcome,
    binary: &Outcome,
) -> Result<(), Box<Mismatch>> {
    compare_sides(scenario, invocation, fixture, fixture, oracle, binary)
}

/// Compares the oracle's answer, produced on `oracle_fixture`, with the
/// binary's, produced on `binary_fixture`: first the declared divergence is
/// applied to the oracle's answer, then the exit codes, the exit-1-never-empty
/// invariant on the binary (every program but `guard`), and JSON with key
/// order kept or stdout bytes, after the normalisation in the module docs.
///
/// # Errors
/// Returns the first [`Mismatch`].
pub fn compare_sides(
    scenario: &Scenario,
    invocation: &Invocation,
    oracle_fixture: &Fixture,
    binary_fixture: &Fixture,
    oracle: &Outcome,
    binary: &Outcome,
) -> Result<(), Box<Mismatch>> {
    let fail = |pointer: &str, o: String, b: String| {
        mismatch(scenario, &invocation.name, &invocation.argv, pointer, o, b)
    };
    if let Some(divergence) = &invocation.divergence
        && !divergence.reason_is_valid()
    {
        return Err(fail(
            "divergence reason",
            divergence.reason().to_owned(),
            "one line citing adr_0029".to_owned(),
        ));
    }
    let oracle = match &invocation.divergence {
        Some(Divergence::Exit { code, stdout, .. }) => Outcome {
            code: *code,
            stdout: stdout.clone(),
            stderr: oracle.stderr.clone(),
        },
        _ => oracle.clone(),
    };
    if oracle.code != binary.code {
        return Err(fail(
            "exit code",
            oracle.code.to_string(),
            binary.code.to_string(),
        ));
    }
    if binary.code == 1 && binary.stdout.is_empty() && invocation.program != Program::Guard {
        return Err(fail(
            "stdout",
            "<non-empty>".to_owned(),
            "exit 1 with empty stdout (C-2908)".to_owned(),
        ));
    }
    let side = |fixture, side| {
        Normaliser::new(scenario, fixture, side).map_err(|e| fail("mask", e, String::new()))
    };
    let (o_norm, b_norm) = (
        side(oracle_fixture, Side::Oracle)?,
        side(binary_fixture, Side::Binary)?,
    );
    let json = |text: &str| serde_json::from_str::<Value>(text);
    if invocation.mode == Mode::Json
        && let (Ok(o), Ok(b)) = (json(&oracle.stdout), json(&binary.stdout))
    {
        let (mut o, b) = (o_norm.answer(&o), b_norm.answer(&b));
        if let Some(Divergence::Pointer {
            pointer, binary, ..
        }) = &invocation.divergence
            && !set_pointer(&mut o, pointer, binary)
        {
            return Err(fail(
                "divergence pointer",
                format!("{pointer} is absent from the oracle's JSON"),
                String::new(),
            ));
        }
        return match diff("", &o, &b) {
            None => Ok(()),
            Some((pointer, o, b)) => Err(fail(&pointer, o, b)),
        };
    }
    if matches!(&invocation.divergence, Some(Divergence::Pointer { .. })) {
        return Err(fail(
            "divergence pointer",
            "a pointer divergence needs JSON on both sides".to_owned(),
            String::new(),
        ));
    }
    let (o_text, b_text) = (o_norm.text(&oracle.stdout), b_norm.text(&binary.stdout));
    if o_text == b_text {
        Ok(())
    } else {
        Err(fail("stdout", format!("{o_text:?}"), format!("{b_text:?}")))
    }
}

/// Removes the value at `pointer`; false when it is absent or is the whole document.
fn remove_pointer(root: &mut Value, pointer: &str) -> bool {
    let Some((parent, key)) = pointer.rsplit_once('/') else {
        return false;
    };
    let key = key.replace("~1", "/").replace("~0", "~");
    match root.pointer_mut(parent) {
        Some(Value::Object(map)) => map.shift_remove(&key).is_some(),
        Some(Value::Array(items)) => key
            .parse::<usize>()
            .ok()
            .filter(|index| *index < items.len())
            .map(|index| items.remove(index))
            .is_some(),
        _ => false,
    }
}

/// Drops the elements of the array at `pointer` whose string `id` starts with one of `prefixes`.
fn remove_items(root: &mut Value, pointer: &str, prefixes: &[String]) {
    if let Some(Value::Array(items)) = root.pointer_mut(pointer) {
        items.retain(|item| {
            !item
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| prefixes.iter().any(|p| id.starts_with(p.as_str())))
        });
    }
}

const PROBE_DIVERGENCE: &str = "probe divergence";

/// The declared pointers of `probe`, after checking each reason and that the
/// probe is a JSON one. Errors are (pointer, oracle text, binary text).
fn declared_pointers<'a>(
    scenario: &'a Scenario,
    probe: &Probe,
) -> Result<Vec<&'a str>, (String, String, String)> {
    let declared: Vec<&ProbeDivergence> = scenario
        .probe_divergences
        .iter()
        .filter(|d| d.probe == probe.name)
        .collect();
    if let Some(bad) = declared.iter().find(|d| !d.reason_is_valid()) {
        return Err((
            format!("{PROBE_DIVERGENCE} reason"),
            bad.reason.clone(),
            "one non-empty line".to_owned(),
        ));
    }
    if !declared.is_empty() && !matches!(probe.kind, ProbeKind::Json(_)) {
        return Err((
            format!("{PROBE_DIVERGENCE} pointer"),
            "a pointer needs a JSON probe".to_owned(),
            String::new(),
        ));
    }
    Ok(declared.iter().map(|d| d.pointer.as_str()).collect())
}

/// Removes each declared pointer from both sides; a pointer absent from both is an error.
fn strip_pointers(
    pointers: &[&str],
    oracle: &mut Value,
    binary: &mut Value,
) -> Result<(), (String, String, String)> {
    for pointer in pointers {
        let (on_oracle, on_binary) = (
            remove_pointer(oracle, pointer),
            remove_pointer(binary, pointer),
        );
        if !on_oracle && !on_binary {
            return Err((
                format!("{PROBE_DIVERGENCE} pointer"),
                format!("{pointer} is absent from both sides"),
                String::new(),
            ));
        }
    }
    Ok(())
}

/// The first probe divergence that names no probe of the scenario.
fn stale_probe_divergence(scenario: &Scenario) -> Option<Box<Mismatch>> {
    let stale = scenario
        .probe_divergences
        .iter()
        .find(|d| scenario.probes.iter().all(|p| p.name != d.probe))?;
    Some(mismatch(
        scenario,
        &stale.probe,
        &["probe".to_owned(), stale.probe.clone()],
        &format!("{PROBE_DIVERGENCE} probe"),
        format!("`{}` names no probe of the scenario", stale.probe),
        String::new(),
    ))
}

/// Compares what `probe` read on each side after normalisation; a
/// [`ProbeKind::Json`] probe compares as a value with key order kept, after
/// the scenario's [`ProbeDivergence`]s for it are removed from both sides.
///
/// # Errors
/// Returns the first [`Mismatch`]; its argv is `probe <name>`. A declared
/// divergence on a probe that is not JSON on both sides, with an invalid
/// reason, or at a pointer absent from both sides is a mismatch too.
pub fn compare_probe(
    scenario: &Scenario,
    probe: &Probe,
    oracle_fixture: &Fixture,
    binary_fixture: &Fixture,
    oracle: &str,
    binary: &str,
) -> Result<(), Box<Mismatch>> {
    let argv = vec!["probe".to_owned(), probe.name.clone()];
    let fail =
        |pointer: &str, o: String, b: String| mismatch(scenario, &probe.name, &argv, pointer, o, b);
    let side = |fixture, side| {
        Normaliser::new(scenario, fixture, side).map_err(|e| fail("mask", e, String::new()))
    };
    let (o_norm, b_norm) = (
        side(oracle_fixture, Side::Oracle)?,
        side(binary_fixture, Side::Binary)?,
    );
    let pointers = declared_pointers(scenario, probe).map_err(|(p, o, b)| fail(&p, o, b))?;
    if matches!(probe.kind, ProbeKind::Json(_))
        && let (Ok(o), Ok(b)) = (
            serde_json::from_str::<Value>(oracle),
            serde_json::from_str::<Value>(binary),
        )
    {
        let (mut o, mut b) = (o_norm.value(&o), b_norm.value(&b));
        strip_pointers(&pointers, &mut o, &mut b).map_err(|(p, o, b)| fail(&p, o, b))?;
        return match diff("", &o, &b) {
            None => Ok(()),
            Some((pointer, o, b)) => Err(fail(&pointer, o, b)),
        };
    }
    if !pointers.is_empty() {
        return Err(fail(
            &format!("{PROBE_DIVERGENCE} pointer"),
            "a pointer divergence needs JSON on both sides".to_owned(),
            String::new(),
        ));
    }
    let (o_text, b_text) = (o_norm.text(oracle), b_norm.text(binary));
    if o_text == b_text {
        Ok(())
    } else {
        Err(fail(
            "content",
            format!("{o_text:?}"),
            format!("{b_text:?}"),
        ))
    }
}

/// Builds the scenario's fixture (two with [`Isolation::PerSide`]), then for
/// every invocation in order asks `oracle` and runs `binary` and compares;
/// a setup invocation runs through its implementation on each fixture and is
/// not compared. After the last invocation every probe is read on both
/// sides and compared. A snapshot-backed setup applies the scenario's recorded
/// snapshot to each fixture. Invocation names key the
/// goldens and snapshots, so a repeated one fails first.
///
/// # Errors
/// Returns the first [`CheckError`].
pub fn check(scenario: &Scenario, binary: &Path, oracle: &Oracle) -> Result<(), CheckError> {
    let mut names = std::collections::HashSet::new();
    if let Some(repeat) = scenario
        .invocations
        .iter()
        .find(|inv| !names.insert(inv.name.as_str()))
    {
        return Err(CheckError::DuplicateInvocation {
            scenario: scenario.name.clone(),
            invocation: repeat.name.clone(),
        });
    }
    if let Some(stale) = stale_probe_divergence(scenario) {
        return Err(stale.into());
    }
    let oracle_fixture = Fixture::build(&scenario.spec)?;
    let own_fixture;
    let binary_fixture = match scenario.isolation {
        Isolation::Shared => &oracle_fixture,
        Isolation::PerSide => {
            own_fixture = Fixture::build(&scenario.spec)?;
            &own_fixture
        }
    };
    let separate = scenario.isolation == Isolation::PerSide;
    for invocation in &scenario.invocations {
        if let Some(implementation) = invocation.setup {
            match implementation {
                Implementation::Python => {
                    oracle.setup_for(scenario, invocation, &oracle_fixture)?;
                    if separate {
                        oracle.setup_for(scenario, invocation, binary_fixture)?;
                    }
                }
                Implementation::Binary => {
                    run_binary(binary, invocation, binary_fixture)?;
                }
            }
            continue;
        }
        let expected = oracle.answer(scenario, invocation, &oracle_fixture)?;
        let actual = run_binary(binary, invocation, binary_fixture)?;
        compare_sides(
            scenario,
            invocation,
            &oracle_fixture,
            binary_fixture,
            &expected,
            &actual,
        )?;
    }
    for probe in &scenario.probes {
        let expected = oracle.probe(scenario, probe, &oracle_fixture)?;
        let actual = read_probe(binary_fixture, probe)?;
        compare_probe(
            scenario,
            probe,
            &oracle_fixture,
            binary_fixture,
            &expected,
            &actual,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::fs;

    use super::*;
    use crate::fixture::{FixtureOptions, FixtureSpec, RepoKind};

    fn pointer(oracle: &str, binary: &str) -> (String, String, String) {
        let o: Value = serde_json::from_str(oracle).expect("json");
        let b: Value = serde_json::from_str(binary).expect("json");
        diff("", &o, &b).expect("differ")
    }

    #[test]
    fn a_mismatch_without_arguments_shows_the_invocation_name() {
        let (_, spec) = plain();
        let sc = Scenario::new("s", spec, Vec::new());
        let text = |argv: &[&str]| {
            let argv: Vec<String> = argv.iter().map(|a| (*a).to_owned()).collect();
            let m = mismatch(&sc, "list-open", &argv, "stdout", "a".into(), "b".into());
            assert_eq!(m.argv, argv);
            m.to_string()
        };
        assert!(text(&[]).starts_with("scenario s: `list-open` differs at stdout"));
        assert!(text(&["plan", "lint"]).starts_with("scenario s: `plan lint` differs"));
    }

    #[test]
    fn a_missing_key_and_a_short_array_name_the_absent_side() {
        assert_eq!(
            pointer("{\"a\":1,\"b\":2}", "{\"a\":1}"),
            ("/b".into(), "2".into(), MISSING.into())
        );
        assert_eq!(
            pointer("{\"l\":[1]}", "{\"l\":[1,2]}"),
            ("/l/1".into(), MISSING.into(), "2".into())
        );
    }

    #[test]
    fn a_reordered_object_points_at_the_object_with_both_key_lists() {
        assert_eq!(
            pointer("{\"a\":{\"x\":1,\"y\":2}}", "{\"a\":{\"y\":2,\"x\":1}}"),
            ("/a".into(), "[\"x\",\"y\"]".into(), "[\"y\",\"x\"]".into())
        );
    }

    #[test]
    fn pointer_keys_are_escaped() {
        assert_eq!(pointer("{\"a/b\":1}", "{\"a/b\":2}").0, "/a~1b");
    }

    #[test]
    fn a_base_directory_inside_a_json_string_is_normalised() {
        let spec = FixtureSpec {
            kind: RepoKind::NotGit,
            ..FixtureSpec::default()
        };
        let fixture = Fixture::build_with(&spec, FixtureOptions::default()).expect("build");
        let sc = Scenario::new("n", spec, Vec::new());
        let inv = Invocation::new("i", &[], Mode::Json);
        let oracle = Outcome {
            code: 0,
            stdout: format!("{{\"root\":\"{}/repo\"}}", fixture.base().display()),
            stderr: String::new(),
        };
        let binary = Outcome {
            stdout: "{\"root\":\"<FIXTURE>/repo\"}".into(),
            ..oracle.clone()
        };
        assert!(compare(&sc, &inv, &fixture, &oracle, &binary).is_ok());
    }

    fn plain() -> (Fixture, FixtureSpec) {
        let spec = FixtureSpec {
            kind: RepoKind::NotGit,
            ..FixtureSpec::default()
        };
        (
            Fixture::build_with(&spec, FixtureOptions::default()).expect("build"),
            spec,
        )
    }

    fn out(code: i32, stdout: &str) -> Outcome {
        Outcome {
            code,
            stdout: stdout.into(),
            stderr: String::new(),
        }
    }

    fn run_compare(
        sc: &Scenario,
        inv: &Invocation,
        oracle: &Outcome,
        binary: &Outcome,
    ) -> Result<(), Box<Mismatch>> {
        let (fixture, _) = plain();
        compare(sc, inv, &fixture, oracle, binary)
    }

    fn text_scenario(configure: impl FnOnce(Scenario) -> Scenario) -> (Scenario, Invocation) {
        let (_, spec) = plain();
        let inv = Invocation::new("i", &["x"], Mode::Text);
        (configure(Scenario::new("s", spec, vec![inv.clone()])), inv)
    }

    #[test]
    fn the_oracle_self_invocation_becomes_hex_in_every_form() {
        let (fixture, _) = plain();
        let repo = repo_root().display().to_string();
        let script = format!("{repo}/hex/hex-core/scripts/hex.py");
        let text = format!(
            "a `python3 {script} plan lint` b {script} c python3 hex.py d `hex.py x` e\nhex.py f gethex.py"
        );
        assert_eq!(
            normalise_side(&text, &fixture, Side::Oracle),
            "a `<HEX> plan lint` b <HEX> c <HEX> d `<HEX> x` e\n<HEX> f gethex.py"
        );
        let retro = format!("python3 {repo}/hex/hex-retro/scripts/retro.py capture; guard.py");
        assert_eq!(
            normalise_side(&retro, &fixture, Side::Oracle),
            "<HEX> retro capture; <HEX> guard"
        );
    }

    #[test]
    fn the_oracle_skill_root_prefix_is_removed() {
        let (fixture, _) = plain();
        let repo = repo_root().display().to_string();
        let text = format!("{repo}/hex/hex-core/references/workers/builder.md");
        assert_eq!(
            normalise_side(&text, &fixture, Side::Oracle),
            "hex-core/references/workers/builder.md"
        );
        assert_eq!(
            normalise_side(&text, &fixture, Side::Binary),
            text,
            "the binary side keeps the prefix, so a path it prints is a difference"
        );
    }

    #[test]
    fn the_binary_invocation_becomes_hex_whether_set_by_the_kit_or_compiled() {
        let (fixture, _) = plain();
        let text = format!(
            "run {BINARY_INVOCATION} status; run ocx package exec ocx.sh/arcana/hex:0.1.0-rc.1 -- hex retro; ocx package exec ocx.sh/arcana/hex: -- hex"
        );
        assert_eq!(
            normalise_side(&text, &fixture, Side::Binary),
            "run <HEX> status; run <HEX> retro; ocx package exec ocx.sh/arcana/hex: -- hex"
        );
    }

    #[test]
    fn timestamps_are_replaced_only_when_the_scenario_opts_in() {
        let stamp = "at 2026-12-05T10:11:12Z done";
        let (off, inv) = text_scenario(|sc| sc);
        let (on, _) = text_scenario(Scenario::with_timestamps);
        assert!(
            run_compare(
                &off,
                &inv,
                &out(0, stamp),
                &out(0, "at 2026-12-05T10:11:13Z done")
            )
            .is_err()
        );
        assert!(
            run_compare(
                &on,
                &inv,
                &out(0, stamp),
                &out(0, "at 2026-12-05T10:11:13Z done")
            )
            .is_ok()
        );
        assert_eq!(
            replace_timestamps("2026-12-05T10:11:12"),
            "2026-12-05T10:11:12"
        );
    }

    #[test]
    fn masks_hide_a_json_pointer_and_a_text_regex_on_both_sides() {
        let (_, spec) = plain();
        let inv = Invocation::new("i", &["x"], Mode::Json);
        let sc = Scenario::new("s", spec, vec![inv.clone()]).with_masks(vec![
            Mask::Pointer("/cores".into()),
            Mask::Regex(r"git version \S+".into()),
        ]);
        let oracle = out(0, r#"{"cores": 4, "git": "git version 2.43.0", "n": 1}"#);
        let binary = out(0, r#"{"cores": 16, "git": "git version 2.50.1", "n": 1}"#);
        assert!(run_compare(&sc, &inv, &oracle, &binary).is_ok());
        let other = out(0, r#"{"cores": 16, "git": "git version 2.50.1", "n": 2}"#);
        assert_eq!(
            run_compare(&sc, &inv, &oracle, &other)
                .expect_err("n differs")
                .pointer,
            "/n"
        );
    }

    #[test]
    fn a_binary_only_key_is_dropped_from_the_binary_and_every_other_key_still_compares() {
        let (_, spec) = plain();
        let inv = Invocation::new("i", &["x"], Mode::Json);
        let sc = Scenario::new("s", spec, vec![inv.clone()])
            .with_masks(vec![Mask::BinaryOnly("/extra".into())]);
        let oracle = out(0, r#"{"n": 1}"#);
        assert!(run_compare(&sc, &inv, &oracle, &out(0, r#"{"n": 1, "extra": 7}"#)).is_ok());
        let other = out(0, r#"{"n": 2, "extra": 7}"#);
        assert_eq!(
            run_compare(&sc, &inv, &oracle, &other)
                .expect_err("n differs")
                .pointer,
            "/n"
        );
        let on_oracle = out(0, r#"{"n": 1, "extra": 7}"#);
        assert!(
            run_compare(&sc, &inv, &on_oracle, &out(0, r#"{"n": 1}"#)).is_err(),
            "a key the oracle prints is not hidden"
        );
    }

    #[test]
    fn remove_pointer_drops_an_array_element_and_ignores_an_index_out_of_range() {
        let mut doc = serde_json::json!({"a": [10, 20, 30], "o": {"k": 1}});
        assert!(remove_pointer(&mut doc, "/a/1"));
        assert_eq!(doc["a"], serde_json::json!([10, 30]));
        assert!(!remove_pointer(&mut doc, "/a/2"), "index 2 is past the end");
        assert!(!remove_pointer(&mut doc, "/a/x"), "not an index");
        assert!(
            !remove_pointer(&mut doc, "/o/k/0"),
            "a number has no elements"
        );
        assert_eq!(doc["a"], serde_json::json!([10, 30]));
        assert!(!remove_pointer(&mut doc, "/missing/0"));
    }

    #[test]
    fn binary_only_items_drop_the_binary_elements_by_id_prefix_and_keep_the_oracles() {
        let (_, spec) = plain();
        let inv = Invocation::new("i", &["x"], Mode::Json);
        let sc =
            Scenario::new("s", spec, vec![inv.clone()]).with_masks(vec![Mask::BinaryOnlyItems {
                pointer: "/grants".into(),
                id_prefixes: vec!["door:".into(), "extra".into()],
            }]);
        let oracle = out(
            0,
            r#"{"grants": [{"id": "a", "n": 1}, {"id": "b", "n": 2}]}"#,
        );
        let binary = out(
            0,
            r#"{"grants": [{"id": "a", "n": 1}, {"id": "b", "n": 2}, {"id": "door:x"}, {"id": "extra"}]}"#,
        );
        assert!(run_compare(&sc, &inv, &oracle, &binary).is_ok());
        let changed = out(
            0,
            r#"{"grants": [{"id": "a", "n": 1}, {"id": "b", "n": 3}, {"id": "door:x"}]}"#,
        );
        assert_eq!(
            run_compare(&sc, &inv, &oracle, &changed)
                .expect_err("the oracle's own item differs")
                .pointer,
            "/grants/1/n"
        );
        let on_oracle = out(
            0,
            r#"{"grants": [{"id": "a", "n": 1}, {"id": "b", "n": 2}, {"id": "door:x"}]}"#,
        );
        assert!(
            run_compare(&sc, &inv, &on_oracle, &oracle).is_err(),
            "an oracle element is never hidden"
        );
        let absent = out(0, r#"{"other": 1}"#);
        assert!(run_compare(&sc, &inv, &absent, &absent).is_ok());
    }

    #[test]
    fn a_bad_mask_regex_is_a_mismatch_naming_it() {
        let (sc, inv) = text_scenario(|sc| sc.with_masks(vec![Mask::Regex("(".into())]));
        let err = run_compare(&sc, &inv, &out(0, "a"), &out(0, "a")).expect_err("bad regex");
        assert_eq!(err.pointer, "mask");
        assert!(err.oracle.contains("mask `(`"), "{err}");
    }

    #[test]
    fn a_pointer_divergence_replaces_the_oracle_value_before_comparing() {
        let (_, spec) = plain();
        let divergence = Divergence::pointer(
            "/contract",
            serde_json::json!(1),
            "adr_0029 C-2907: new field",
        );
        let inv = Invocation::new("i", &["x"], Mode::Json).diverging(divergence);
        let sc = Scenario::new("s", spec, vec![inv.clone()]);
        let oracle = out(0, r#"{"ok": true, "contract": 0}"#);
        assert!(
            run_compare(
                &sc,
                &inv,
                &oracle,
                &out(0, r#"{"ok": true, "contract": 1}"#)
            )
            .is_ok()
        );
        let wrong = run_compare(
            &sc,
            &inv,
            &oracle,
            &out(0, r#"{"ok": true, "contract": 2}"#),
        );
        assert_eq!(
            wrong.expect_err("binary value is pinned").pointer,
            "/contract"
        );
        let added = out(0, r#"{"ok": true}"#);
        assert!(run_compare(&sc, &inv, &added, &out(0, r#"{"ok": true, "contract": 1}"#)).is_ok());
    }

    #[test]
    fn an_exit_divergence_pins_the_binary_code_and_stdout() {
        let divergence = Divergence::exit(2, "", "adr_0029 C-2906: usage error");
        let (sc, _) = text_scenario(|sc| sc);
        let inv = Invocation::new("i", &["x"], Mode::Text).diverging(divergence);
        assert!(run_compare(&sc, &inv, &out(1, ""), &out(2, "")).is_ok());
        assert_eq!(
            run_compare(&sc, &inv, &out(1, ""), &out(1, ""))
                .expect_err("pinned")
                .pointer,
            "exit code"
        );
        assert!(run_compare(&sc, &inv, &out(1, ""), &out(2, "x")).is_err());
    }

    #[test]
    fn a_divergence_reason_is_one_line_citing_the_decision_record() {
        let (sc, _) = text_scenario(|sc| sc);
        for bad in ["", "no record cited", "adr_0029 a\nb"] {
            let inv =
                Invocation::new("i", &["x"], Mode::Text).diverging(Divergence::exit(2, "", bad));
            let err = run_compare(&sc, &inv, &out(2, ""), &out(2, "")).expect_err(bad);
            assert_eq!(err.pointer, "divergence reason", "{bad:?}");
        }
    }

    #[test]
    fn exit_one_with_empty_stdout_fails_except_for_guard() {
        let (sc, inv) = text_scenario(|sc| sc);
        let err = run_compare(&sc, &inv, &out(1, ""), &out(1, "")).expect_err("C-2908");
        assert!(err.binary.contains("C-2908"), "{err}");
        assert!(run_compare(&sc, &inv, &out(1, "x\n"), &out(1, "x\n")).is_ok());
        let guard = Invocation::new("i", &["x"], Mode::Text).with_program(Program::Guard);
        assert!(run_compare(&sc, &guard, &out(1, ""), &out(1, "")).is_ok());
    }

    #[test]
    fn a_json_probe_compares_as_a_value_and_a_file_probe_as_bytes() {
        let (fixture, spec) = plain();
        let sc = Scenario::new("s", spec, Vec::new());
        let json = Probe::json("goal", "g.json");
        let ok = compare_probe(
            &sc,
            &json,
            &fixture,
            &fixture,
            "{\"a\":1,\"b\":2}",
            "{\n  \"a\": 1,\n  \"b\": 2\n}\n",
        );
        assert!(ok.is_ok());
        let swapped = compare_probe(
            &sc,
            &json,
            &fixture,
            &fixture,
            "{\"a\":1,\"b\":2}",
            "{\"b\":2,\"a\":1}",
        )
        .expect_err("key order counts");
        assert_eq!(swapped.argv, ["probe", "goal"]);
        let file = Probe::file("note", "n.txt");
        let spaced =
            compare_probe(&sc, &file, &fixture, &fixture, "a\n", "a \n").expect_err("bytes");
        assert_eq!(spaced.pointer, "content");
    }

    /// An executable `sh` script both sides run: appends its first argument to
    /// `count` in the working directory and prints the file.
    #[cfg(unix)]
    fn appender() -> (tempfile::TempDir, std::path::PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("append.sh");
        fs::write(&path, "#!/bin/sh\nprintf '%s' \"$1\" >> count\ncat count\n").expect("write");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("chmod");
        (dir, path)
    }

    #[cfg(unix)]
    fn appending(isolation: crate::scenarios::Isolation) -> Scenario {
        let (_, spec) = plain();
        let call = |name| Invocation::new(name, &["x"], Mode::Text);
        let mut sc = Scenario::new("s", spec, vec![call("one"), call("two")]);
        sc.isolation = isolation;
        sc
    }

    /// A golden directory holding `files` (paths below it), and the oracle reading it.
    #[cfg(unix)]
    fn goldens(files: &[(&str, &str)]) -> (tempfile::TempDir, Oracle) {
        let dir = tempfile::tempdir().expect("tempdir");
        for (rel, text) in files {
            let path = dir.path().join(rel);
            fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
            fs::write(path, text).expect("write");
        }
        let oracle = Oracle::Golden {
            dir: dir.path().to_path_buf(),
        };
        (dir, oracle)
    }

    #[cfg(unix)]
    #[test]
    fn per_side_isolation_gives_the_binary_its_own_fixture_and_ordered_state() {
        let (_dir, script) = appender();
        let (_goldens, oracle) = goldens(&[("s/one.txt", "x"), ("s/two.txt", "xx")]);
        let per_side = appending(Isolation::PerSide);
        check(&per_side, &script, &oracle).expect("the binary counts alone");
        let (_goldens, wrong) = goldens(&[("s/one.txt", "x"), ("s/two.txt", "x")]);
        let err = check(&per_side, &script, &wrong).expect_err("the second call sees the first");
        assert!(err.to_string().contains("stdout"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn a_setup_snapshot_is_applied_and_its_effect_is_compared_by_a_probe() {
        let (_dir, script) = appender();
        let setup =
            |name| Invocation::new(name, &["s"], Mode::Text).as_setup(Implementation::Python);
        let mut sc = appending(Isolation::PerSide);
        sc.invocations = vec![setup("seed"), Invocation::new("read", &["x"], Mode::Text)];
        sc.probes = vec![Probe::file("count", "count")];
        let files = [
            ("s/setup/seed/.deleted", ""),
            ("s/setup/seed/repo/count", "s"),
            ("s/read.txt", "sx"),
        ];
        let (_g, oracle) = goldens(&[files[0], files[1], files[2], ("s/count.txt", "sx")]);
        check(&sc, &script, &oracle).expect("the binary reads the applied snapshot");
        let (_g, other) = goldens(&[files[0], files[1], files[2], ("s/count.txt", "sy")]);
        let err = check(&sc, &script, &other).expect_err("the probe differs");
        assert!(err.to_string().contains("probe count"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn a_binary_setup_seeds_the_binary_side_and_is_not_compared() {
        let (_dir, script) = appender();
        let mut sc = appending(Isolation::PerSide);
        sc.invocations = vec![
            Invocation::new("seed", &["s"], Mode::Text).as_setup(Implementation::Binary),
            Invocation::new("read", &["x"], Mode::Text),
        ];
        let (_g, oracle) = goldens(&[("s/read.txt", "sx")]);
        check(&sc, &script, &oracle).expect("a binary setup seeds the binary side");
    }

    /// An executable `sh` script: `setup-a` and `setup-b` write the files `a`
    /// and `b`; anything else lists the ones present.
    #[cfg(unix)]
    fn lister() -> (tempfile::TempDir, std::path::PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("list.sh");
        let body = "#!/bin/sh\ncase \"$1\" in\nsetup-a) echo a > a ;;\nsetup-b) echo b > b ;;\n*) for f in a b; do [ -f $f ] && echo $f; done; exit 0 ;;\nesac\n";
        fs::write(&path, body).expect("write");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("chmod");
        (dir, path)
    }

    /// Two snapshot-backed setups with a compared call between and after them.
    #[cfg(unix)]
    fn two_setups(isolation: Isolation) -> Scenario {
        let (_, spec) = plain();
        let setup = |name, arg: &str| {
            Invocation::new(name, &[arg], Mode::Text).as_setup(Implementation::Python)
        };
        let mut sc = Scenario::new(
            "two-setups",
            spec,
            vec![
                setup("seed-a", "setup-a"),
                Invocation::new("mid", &["ls"], Mode::Text),
                setup("seed-b", "setup-b"),
                Invocation::new("end", &["ls"], Mode::Text),
            ],
        );
        sc.isolation = isolation;
        sc
    }

    #[cfg(unix)]
    const TWO_SETUPS: [(&str, &str); 6] = [
        ("two-setups/setup/seed-a/.deleted", ""),
        ("two-setups/setup/seed-a/repo/a", "a\n"),
        ("two-setups/setup/seed-b/.deleted", ""),
        ("two-setups/setup/seed-b/repo/b", "b\n"),
        ("two-setups/mid.txt", "a\n"),
        ("two-setups/end.txt", "a\nb\n"),
    ];

    #[cfg(unix)]
    #[test]
    fn golden_applies_each_setup_at_its_own_invocation_on_a_shared_fixture() {
        let (_dir, script) = lister();
        let (_g, golden) = goldens(&TWO_SETUPS);
        check(&two_setups(Isolation::Shared), &script, &golden)
            .expect("`b` must not exist before seed-b");
    }

    #[cfg(unix)]
    #[test]
    fn golden_applies_each_setup_at_its_own_invocation_on_both_per_side_fixtures() {
        let (_dir, script) = lister();
        let (_g, golden) = goldens(&TWO_SETUPS);
        check(&two_setups(Isolation::PerSide), &script, &golden)
            .expect("`b` must not exist before seed-b");
    }

    #[cfg(unix)]
    #[test]
    fn a_missing_setup_snapshot_fails_the_scenario_naming_it() {
        let (_dir, script) = lister();
        let kept: Vec<_> = TWO_SETUPS
            .into_iter()
            .filter(|(rel, _)| !rel.contains("seed-b"))
            .collect();
        let (_g, golden) = goldens(&kept);
        let err = check(&two_setups(Isolation::Shared), &script, &golden)
            .expect_err("seed-b has no snapshot");
        assert_eq!(err.to_string(), "no golden for two-setups/setup/seed-b");
    }

    #[test]
    fn a_repeated_invocation_name_fails_before_anything_is_built() {
        let (_, spec) = plain();
        let sc = Scenario::new(
            "twice",
            spec,
            vec![
                Invocation::new("same", &[], Mode::Text),
                Invocation::new("other", &[], Mode::Text),
                Invocation::new("same", &["x"], Mode::Text),
            ],
        );
        let golden = Oracle::Golden {
            dir: std::path::PathBuf::from("/nonexistent-goldens"),
        };
        let err = check(&sc, Path::new("/nonexistent-binary"), &golden).expect_err("repeat");
        assert_eq!(
            err.to_string(),
            "scenario twice names invocation `same` twice"
        );
    }
}
