//! P-10: does the leaf pass find directives in lists, blockquotes and CRLF
//! files, with no hit in code, and survive comrak's hostile `block_directive` input?
//!
//! [`scan`] is the prototype of `adr_0030` C-3001: comrak's `block_directive`
//! finds the containers, a pass over each paragraph's source lines finds the
//! leaves. The console's render pipeline lifts it.

use std::collections::BTreeMap;
use std::fs;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use comrak::nodes::{Node, NodeValue};
use comrak::{Arena, Options, parse_document};
use serde_json::{Value, json};

use super::result::{Cost, Method, ProbeResult, write_result};

const MAX_ATTRS: usize = 16;
const MAX_VALUE_CHARS: usize = 512;
const MAX_NAME_CHARS: usize = 32;
const MAX_ID_CHARS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Form {
    Leaf,
    Container,
}

/// One directive found in a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Directive {
    /// 1-based line, each of CRLF, CR and LF one break, a BOM ignored.
    pub(crate) line: usize,
    pub(crate) form: Form,
    pub(crate) name: String,
    /// The raw label source; `None` when absent, empty for `[]`.
    pub(crate) label: Option<String>,
    /// The id sits under the key `#`; quoted values are unescaped.
    pub(crate) attrs: BTreeMap<String, String>,
}

/// A line that looks like a directive but breaks a C-3001 rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Diagnostic {
    pub(crate) line: usize,
    pub(crate) code: &'static str,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Scan {
    pub(crate) directives: Vec<Directive>,
    pub(crate) errors: Vec<Diagnostic>,
}

impl Scan {
    fn to_json(&self) -> Value {
        let directives = self.directives.iter().map(|d| {
            json!({
                "line": d.line,
                "form": if d.form == Form::Leaf { "leaf" } else { "container" },
                "name": d.name,
                "label": d.label,
                "attrs": d.attrs,
            })
        });
        let errors = self
            .errors
            .iter()
            .map(|e| json!({"line": e.line, "code": e.code}));
        json!({"directives": directives.collect::<Vec<_>>(), "errors": errors.collect::<Vec<_>>()})
    }
}

struct Parsed {
    form: Form,
    name: String,
    label: Option<String>,
    attrs: BTreeMap<String, String>,
    error: Option<&'static str>,
}

struct Cursor<'a> {
    chars: &'a [char],
    at: usize,
}

impl Cursor<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn eat(&mut self, want: char) -> bool {
        let hit = self.peek() == Some(want);
        if hit {
            self.at += 1;
        }
        hit
    }

    fn take_while(&mut self, keep: impl Fn(char) -> bool) -> String {
        let mut out = String::new();
        while let Some(c) = self.peek().filter(|c| keep(*c)) {
            out.push(c);
            self.at += 1;
        }
        out
    }

    fn skip_blanks(&mut self) {
        self.take_while(|c| c == ' ' || c == '\t');
    }

    /// `%x61-7A *(%x61-7A / DIGIT / "-")`, at most `max` characters.
    fn ident(&mut self, max: usize) -> Option<String> {
        if !self.peek()?.is_ascii_lowercase() {
            return None;
        }
        let word = self.take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        (word.chars().count() <= max).then_some(word)
    }

    /// `[` .. `]` with escapes and nested brackets; the raw source between.
    fn label(&mut self) -> Option<String> {
        let mut depth = 1_usize;
        let mut raw = String::new();
        loop {
            let c = self.peek()?;
            self.at += 1;
            match c {
                '\\' => {
                    raw.push(c);
                    raw.push(self.peek()?);
                    self.at += 1;
                    continue;
                }
                '[' => depth += 1,
                ']' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                return Some(raw);
            }
            raw.push(c);
        }
    }

    fn value(&mut self) -> Option<String> {
        if !self.eat('"') {
            let bare = self.take_while(|c| c.is_ascii_alphanumeric() || "._:/#-".contains(c));
            return (!bare.is_empty()).then_some(bare);
        }
        let mut out = String::new();
        loop {
            let c = self.peek()?;
            self.at += 1;
            match c {
                '"' => return Some(out),
                '\\' if matches!(self.peek(), Some('"' | '\\')) => {
                    out.extend(self.peek());
                    self.at += 1;
                }
                _ => out.push(c),
            }
        }
    }

    /// Between two attribute tokens: a blank or the closing brace.
    fn at_token_end(&self) -> bool {
        matches!(self.peek(), Some(' ' | '\t' | '}'))
    }
}

/// Parse one prefix-free source line as a directive of the C-3001 grammar.
/// `None` when it is no directive; a rule break inside a well-formed
/// directive comes back as `error`.
fn parse_line(text: &str) -> Option<Parsed> {
    let chars: Vec<char> = text.trim_end_matches([' ', '\t']).chars().collect();
    let mut p = Cursor {
        chars: &chars,
        at: 0,
    };
    let colons = p.take_while(|c| c == ':').len();
    let form = match colons {
        2 => Form::Leaf,
        3.. => Form::Container,
        _ => return None,
    };
    let name = p.ident(MAX_NAME_CHARS)?;
    let label = if p.eat('[') { Some(p.label()?) } else { None };
    let mut attrs = BTreeMap::new();
    let mut error = None;
    if p.eat('{') {
        let mut tokens = 0_usize;
        loop {
            p.skip_blanks();
            if p.eat('}') {
                break;
            }
            tokens += 1;
            if p.eat('#') {
                let id = p.ident(MAX_ID_CHARS)?;
                if id.starts_with("hx-") {
                    error.get_or_insert("reserved_id");
                }
                attrs.insert("#".to_owned(), id);
            } else if p.peek() == Some('.') {
                p.take_while(|c| !matches!(c, ' ' | '\t' | '}'));
                error.get_or_insert("forbidden_key");
            } else {
                let key = p.ident(MAX_NAME_CHARS)?;
                if !p.eat('=') {
                    return None;
                }
                let value = p.value()?;
                if matches!(key.as_str(), "class" | "style") || key.starts_with("on") {
                    error.get_or_insert("forbidden_key");
                }
                if value.chars().count() > MAX_VALUE_CHARS {
                    error.get_or_insert("value_too_long");
                }
                attrs.insert(key, value);
            }
            if !p.at_token_end() {
                return None;
            }
        }
        if tokens > MAX_ATTRS {
            error.get_or_insert("too_many_attributes");
        }
    }
    p.peek().is_none().then_some(Parsed {
        form,
        name,
        label,
        attrs,
        error,
    })
}

/// Drop a BOM and make CRLF and lone CR one LF each.
fn normalize(source: &str) -> String {
    let body = source.strip_prefix('\u{feff}').unwrap_or(source);
    body.replace("\r\n", "\n").replace('\r', "\n")
}

/// The paragraph's inline text, one `\n` per source line; code and raw HTML
/// become `\0` so a directive inside them never matches.
fn inline_text(paragraph: Node<'_>) -> String {
    let mut text = String::new();
    for node in paragraph.descendants() {
        match &node.data().value {
            NodeValue::Text(t) => text.push_str(t),
            NodeValue::SoftBreak | NodeValue::LineBreak => text.push('\n'),
            NodeValue::Code(_) | NodeValue::HtmlInline(_) => text.push('\0'),
            _ => {}
        }
    }
    text
}

/// A `::name[` or `::name{` in the middle of running text.
fn has_inline_directive(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    (1..chars.len()).any(|i| {
        let at = |k: usize| chars.get(k).copied();
        let rest = chars.get(i..).unwrap_or_default();
        let name = rest
            .iter()
            .skip(2)
            .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || **c == '-')
            .count();
        rest.starts_with(&[':', ':'])
            && !matches!(at(i - 1), Some(':' | '\\'))
            && rest.get(2).is_some_and(char::is_ascii_lowercase)
            && matches!(at(i + 2 + name), Some('[' | '{'))
    })
}

/// A paragraph line without its container prefix.
fn strip_prefix(line: &str, first: bool, column: usize) -> &str {
    let rest = if first {
        line.get(column.saturating_sub(1)..).unwrap_or(line)
    } else {
        line
    };
    rest.trim_start_matches([' ', '\t', '>'])
}

/// Find every directive and rule break in a markdown document.
pub(crate) fn scan(source: &str) -> Scan {
    let text = normalize(source);
    let lines: Vec<&str> = text.split('\n').collect();
    let arena = Arena::new();
    let mut options = Options::default();
    options.extension.block_directive = true;
    let root = parse_document(&arena, &text, &options);
    let mut found = Scan::default();
    let push = |found: &mut Scan, line: usize, form: Form, parsed: Parsed| {
        if parsed.form != form {
            return;
        }
        match parsed.error {
            Some(code) => found.errors.push(Diagnostic { line, code }),
            None => found.directives.push(Directive {
                line,
                form,
                name: parsed.name,
                label: parsed.label,
                attrs: parsed.attrs,
            }),
        }
    };
    for node in root.descendants() {
        let pos = node.data().sourcepos;
        let (start, column) = (pos.start.line, pos.start.column);
        let kind = match &node.data().value {
            NodeValue::BlockDirective(_) => Form::Container,
            NodeValue::Paragraph => Form::Leaf,
            _ => continue,
        };
        if kind == Form::Container {
            let opener = lines
                .get(start.saturating_sub(1))
                .and_then(|l| l.get(column.saturating_sub(1)..));
            if let Some(parsed) = opener.and_then(parse_line) {
                push(&mut found, start, Form::Container, parsed);
            }
            continue;
        }
        let inline = inline_text(node);
        let inline_lines: Vec<&str> = inline.split('\n').collect();
        for (offset, number) in (start..=pos.end.line).enumerate() {
            let Some(raw) = lines.get(number - 1) else {
                break;
            };
            let line = strip_prefix(raw, offset == 0, column);
            if let Some(parsed) = parse_line(line) {
                push(&mut found, number, Form::Leaf, parsed);
            } else if !line.starts_with("::")
                && inline_lines
                    .get(offset)
                    .is_some_and(|l| has_inline_directive(l))
            {
                found.errors.push(Diagnostic {
                    line: number,
                    code: "inline_directive",
                });
            }
        }
    }
    found.directives.sort_by_key(|d| d.line);
    found.errors.sort_by_key(|e| e.line);
    found
}

/// One re-run case of the component-set-II grammar: what comrak and [`scan`]
/// make of a document the C-3402 and C-3403 verdicts depend on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Case {
    pub(crate) name: &'static str,
    pub(crate) pass: bool,
    /// What was found, for the notes when the case fails.
    pub(crate) found: String,
}

/// Each `BlockDirective` as `(nesting depth, name)`, in document order.
fn outline(source: &str) -> Vec<(usize, String)> {
    let arena = Arena::new();
    let mut options = Options::default();
    options.extension.block_directive = true;
    let root = parse_document(&arena, &normalize(source), &options);
    root.descendants()
        .filter_map(|node| {
            let NodeValue::BlockDirective(directive) = &node.data().value else {
                return None;
            };
            let depth = node
                .ancestors()
                .skip(1)
                .filter(|a| matches!(a.data().value, NodeValue::BlockDirective(_)))
                .count();
            let name = directive
                .info
                .chars()
                .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-')
                .collect();
            Some((depth, name))
        })
        .collect()
}

/// The raw info string of every fenced code block.
fn fence_infos(source: &str) -> Vec<String> {
    let arena = Arena::new();
    let mut options = Options::default();
    options.extension.block_directive = true;
    let root = parse_document(&arena, &normalize(source), &options);
    root.descendants()
        .filter_map(|node| match &node.data().value {
            NodeValue::CodeBlock(code) => Some(code.info.clone()),
            _ => None,
        })
        .collect()
}

fn outline_is(source: &str, want: &[(usize, &str)]) -> (bool, String) {
    let got = outline(source);
    let same = got.len() == want.len()
        && got
            .iter()
            .zip(want)
            .all(|((depth, name), (d, n))| depth == d && name == n);
    (same, format!("{got:?}"))
}

/// The five P-10 re-run cases; the two nesting fixtures live in `fixtures/nesting`.
pub(crate) fn rerun_cases(dir: &Path) -> Vec<Case> {
    let fixture = |name: &str| {
        fs::read_to_string(dir.join("fixtures/nesting").join(name))
            .unwrap_or_else(|e| panic!("{name}: {e}"))
    };
    let mut cases = Vec::new();

    let label = ":::callout[a: b]{#c}\nbody\n:::\n";
    let found = scan(label);
    let hit = found.errors.is_empty()
        && matches!(found.directives.as_slice(), [d]
            if d.label.as_deref() == Some("a: b")
                && d.attrs.get("#").map(String::as_str) == Some("c"));
    cases.push(Case {
        name: "colon-in-label",
        pass: hit && outline_is(label, &[(0, "callout")]).0,
        found: format!("{found:?}; outline {}", outline_is(label, &[]).1),
    });

    let attr = ":::callout{title=\"a: b\" kind=tip}\nbody\n:::\n";
    let found = scan(attr);
    let hit = found.errors.is_empty()
        && matches!(found.directives.as_slice(), [d]
            if d.attrs.get("title").map(String::as_str) == Some("a: b"));
    cases.push(Case {
        name: "colon-in-attribute",
        pass: hit && outline_is(attr, &[(0, "callout")]).0,
        found: format!("{found:?}; outline {}", outline_is(attr, &[]).1),
    });

    let info = "toml {#rung-cfg title=\"hex.md › console\" hl=2}";
    let infos = fence_infos(&format!("```{info}\nx = 1\n```\n"));
    cases.push(Case {
        name: "fence-info-quoted-space",
        pass: infos == [info],
        found: format!("{infos:?}"),
    });

    let nest2 = fixture("nest-2-choice-option.md");
    let (pass, found) = outline_is(&nest2, &[(0, "choice"), (1, "option"), (1, "option")]);
    cases.push(Case {
        name: "nest-2-choice-option",
        pass: pass && scan(&nest2).directives.len() == 3,
        found,
    });

    let nest3 = fixture("nest-3-choice-option-preview.md");
    let (pass, found) = outline_is(
        &nest3,
        &[(0, "choice"), (1, "option"), (2, "compare"), (1, "option")],
    );
    cases.push(Case {
        name: "nest-3-choice-option-preview",
        pass: pass && scan(&nest3).directives.len() == 4,
        found,
    });
    cases
}

/// The slowest hostile case allowed, in milliseconds.
pub(crate) const MAX_MS_LIMIT: f64 = 500.0;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Observations {
    /// Corpus fixtures run.
    pub(crate) fixtures: usize,
    /// Fixtures where an expected directive was not found.
    pub(crate) misses: Vec<String>,
    /// Fixtures where a directive was found inside code or text that is no directive.
    pub(crate) false_hits: Vec<String>,
    /// Hostile cases that panicked.
    pub(crate) panics: usize,
    /// Slowest hostile case.
    pub(crate) max_ms: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Decision {
    LeafPass,
    /// Fenced ` ```hex-<name> ` blocks.
    Fenced,
}

impl Decision {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::LeafPass => "leaf_pass",
            Self::Fenced => "fenced",
        }
    }
}

/// `leaf_pass` when the corpus is non-empty, no fixture misses or false-hits,
/// nothing panicked and the slowest hostile case took at most [`MAX_MS_LIMIT`];
/// else `fenced`.
pub(crate) fn decide(observations: &Observations) -> Decision {
    let clean = observations.fixtures > 0
        && observations.misses.is_empty()
        && observations.false_hits.is_empty()
        && observations.panics == 0
        && observations.max_ms <= MAX_MS_LIMIT;
    if clean {
        Decision::LeafPass
    } else {
        Decision::Fenced
    }
}

/// The corpus root, next to this file.
fn probes_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/probes")
}

/// Compare a scan with the fixture's expectation: `(missed, false_hit)`.
/// An item that differs from an expected one in line, form or name is a hit
/// that should not be; one that differs in label, attributes or code is a miss.
fn compare(got: &Value, expected: &Value) -> (Vec<String>, Vec<String>) {
    let (mut missed, mut extra) = (Vec::new(), Vec::new());
    for list in ["directives", "errors"] {
        let items = |v: &Value| {
            v.get(list)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        let id = |item: &Value| {
            (
                item["line"].clone(),
                item["form"].clone(),
                item["name"].clone(),
            )
        };
        let (got_items, want_items) = (items(got), items(expected));
        missed.extend(
            want_items
                .iter()
                .filter(|w| !got_items.contains(w))
                .map(|w| format!("{list} {w}")),
        );
        extra.extend(
            got_items
                .iter()
                .filter(|g| !want_items.iter().any(|w| id(w) == id(g)))
                .map(|g| format!("{list} {g}")),
        );
    }
    (missed, extra)
}

fn scan_timed(source: &str) -> (Option<Scan>, f64) {
    let started = Instant::now();
    let scanned = panic::catch_unwind(AssertUnwindSafe(|| scan(source))).ok();
    (scanned, started.elapsed().as_secs_f64() * 1000.0)
}

/// Run every corpus fixture; `details` names each miss and false hit.
fn observe(dir: &Path) -> (Observations, Vec<String>) {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("corpus {}: {e}", dir.display()))
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix(".md").map(str::to_owned))
        .collect();
    names.sort();
    let mut observed = Observations {
        fixtures: names.len(),
        misses: vec![],
        false_hits: vec![],
        panics: 0,
        max_ms: 0.0,
    };
    let mut details = Vec::new();
    for name in &names {
        let read = |ext: &str| {
            fs::read_to_string(dir.join(format!("{name}.{ext}")))
                .unwrap_or_else(|e| panic!("{name}.{ext}: {e}"))
        };
        let expected: Value =
            serde_json::from_str(&read("expect.json")).unwrap_or_else(|e| panic!("{name}: {e}"));
        let (scanned, ms) = scan_timed(&read("md"));
        let hostile = expected
            .get("hostile")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if hostile {
            observed.max_ms = observed.max_ms.max(ms);
        }
        let Some(scanned) = scanned else {
            observed.panics += 1;
            continue;
        };
        if hostile {
            continue;
        }
        let (missed, extra) = compare(&scanned.to_json(), &expected);
        for (list, bucket) in [
            (missed, &mut observed.misses),
            (extra, &mut observed.false_hits),
        ] {
            if !list.is_empty() {
                bucket.push(name.clone());
                details.extend(list.into_iter().map(|d| format!("{name}: {d}")));
            }
        }
    }
    (observed, details)
}

fn utc_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let secs = i64::try_from(secs).unwrap_or(0);
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe.div_euclid(1_460) + doe.div_euclid(36_524) - doe.div_euclid(146_096))
        .div_euclid(365);
    let doy = doe - (365 * yoe + yoe.div_euclid(4) - yoe.div_euclid(100));
    let mp = (5 * doy + 2).div_euclid(153);
    let day = doy - (153 * mp + 2).div_euclid(5) + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let (h, m, s) = (
        rest.div_euclid(3_600),
        rest.rem_euclid(3_600).div_euclid(60),
        rest.rem_euclid(60),
    );
    format!("{year:04}-{month:02}-{day:02}T{h:02}:{m:02}:{s:02}Z")
}

/// The client's own `--version` number; no session starts.
fn client_version() -> String {
    Command::new("claude")
        .arg("--version")
        .output()
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .and_then(|text| text.split_whitespace().next().map(str::to_owned))
        .unwrap_or_else(|| "unknown".to_owned())
}

#[test]
#[ignore = "probe: run by hand with --ignored --exact p10::run"]
fn run() {
    let started = Instant::now();
    let probes = probes_dir();
    let (observed, details) = observe(&probes.join("fixtures/directives"));
    for detail in &details {
        eprintln!("p10 mismatch: {detail}");
    }
    let decision = decide(&observed);
    let cases = rerun_cases(&probes);
    let verdicts: Vec<String> = cases
        .iter()
        .map(|c| format!("{} {}", c.name, if c.pass { "pass" } else { "fail" }))
        .collect();
    let notes = format!(
        "comrak 1.3.0 block_directive for containers, paragraph leaf pass; \
         misses: {:?}; false_hits: {:?}; re-run: {}.",
        observed.misses,
        observed.false_hits,
        verdicts.join(", ")
    );
    let mut observations = observations_json(&observed);
    observations["rerun"] = Value::Object(
        cases
            .iter()
            .map(|c| (c.name.to_owned(), json!({"pass": c.pass, "found": c.found})))
            .collect(),
    );
    let result = ProbeResult {
        schema_version: 1,
        probe: "P-10".to_owned(),
        question: "Does the leaf pass find directives in lists, blockquotes and CRLF files, with no hit in code, and survive comrak's hostile block_directive input?".to_owned(),
        client: "claude-code".to_owned(),
        client_version: client_version(),
        platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        run_at: utc_now(),
        method: Method::Offline,
        runs: u32::try_from(observed.fixtures).unwrap_or(u32::MAX),
        observations,
        pass: decision == Decision::LeafPass,
        decision: decision.as_str().to_owned(),
        estimate: false,
        unverified_platforms: vec!["macos".to_owned(), "windows".to_owned()],
        cost: Cost { sessions: 0, usd_cap: 0.0, wall_s: started.elapsed().as_secs() },
        notes,
    };
    let dir = probes.join("results");
    fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("results dir: {e}"));
    write_result(&dir, &result).unwrap_or_else(|e| panic!("{e}"));
}

fn observations_json(o: &Observations) -> Value {
    json!({
        "fixtures": o.fixtures,
        "misses": o.misses,
        "false_hits": o.false_hits,
        "panics": o.panics,
        "max_ms": o.max_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaf_after_paragraph_text_in_a_quoted_list_counts() {
        let found = scan("> - text\r\n>   ::pill[x]{a=b}\r\n");
        assert_eq!(found.directives.len(), 1);
        assert_eq!(found.directives.first().map(|d| d.line), Some(2));
        assert_eq!(found.errors, []);
    }

    #[test]
    fn outline_gives_one_depth_per_container() {
        assert_eq!(
            outline(":::a\nx\n:::\n\n:::b\ny\n:::\n"),
            [(0, "a".to_owned()), (0, "b".to_owned())]
        );
    }

    #[test]
    fn rerun_has_the_five_cases_in_order() {
        let names: Vec<_> = rerun_cases(&probes_dir()).iter().map(|c| c.name).collect();
        assert_eq!(
            names,
            [
                "colon-in-label",
                "colon-in-attribute",
                "fence-info-quoted-space",
                "nest-2-choice-option",
                "nest-3-choice-option-preview"
            ]
        );
    }

    #[test]
    fn code_and_inline_text_are_no_directive() {
        let found = scan("`::pill[x]`\n\n    ::dag\n\nsee ::pill[x] here\n");
        assert_eq!(found.directives, []);
        assert_eq!(
            found.errors,
            [Diagnostic {
                line: 5,
                code: "inline_directive"
            }]
        );
    }
}
