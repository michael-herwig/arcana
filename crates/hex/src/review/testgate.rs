//! The test-weakening gate (`review.py` `_gate_test`): a removed test, fewer or looser assertions, an
//! added skip marker, a new mock of the module under test, or a file that does not parse.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use ruff_python_ast::visitor::{Visitor, walk_expr, walk_stmt};
use ruff_python_ast::{CmpOp, Expr, ExprCall, Stmt};

use super::ident::sha_prefix;
use super::pyast::{self, Def, Lines};
use super::range::{DiffFile, Range};
use super::secrets::{PY_B_AFTER, PY_B_BEFORE, redact, redact_block};
use crate::plan::parse::indent_of;
use crate::py;

/// One gate hit, before the gate stamps its class, severity and fingerprint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Hit {
    pub(super) line: u64,
    pub(super) anchor: String,
    pub(super) symbol: String,
    pub(super) evidence: String,
    pub(super) summary: String,
}

const TEST_DIRS: [&str; 4] = ["tests", "test", "__tests__", "spec"];
const EXACT_CALLS: [&str; 6] = [
    "assertIs",
    "assertIsNone",
    "assertFalse",
    "assertTrue",
    "assertRaises",
    "assertRaisesRegex",
];
const LOOSE_CALLS: [&str; 3] = ["assertIn", "assertIsNotNone", "assertNotEqual"];
const MARKERS: [&str; 7] = [
    "skip",
    "skipIf",
    "skipUnless",
    "skipTest",
    "skipif",
    "xfail",
    "expectedFailure",
];

static TEST_NAME: LazyLock<Regex> = LazyLock::new(|| {
    py::re(concat!(
        r"^(?:test_.*\.py|.*_test\.py|.*_test\.go|.*\.test\.(?:js|jsx|ts|tsx)|",
        r".*\.spec\.(?:js|jsx|ts|tsx)|.*Test\.java|.*_spec\.rb)\z"
    ))
});
/// `ASSERT_LINE` and `SKIP_LINES` only test a match, so Python's `\b` becomes the neighbouring character.
static ASSERT_LINE: LazyLock<Regex> = LazyLock::new(|| {
    let (b, e) = (&*PY_B_BEFORE, &*PY_B_AFTER);
    py::re(&format!(
        r"{b}assert{e}|{b}expect\(|{b}XCTAssert|{b}t\.(?:Error|Fatal)|{b}require\.|{b}should{e}"
    ))
});
/// The skip markers of each language by file extension; the last row is for every other extension.
/// `.skip(` is no marker where iterators have that method.
static SKIP_LINES: LazyLock<[(&[&str], Regex); 4]> = LazyLock::new(|| {
    let b = &*PY_B_BEFORE;
    let annotation = "@Disabled|@Ignore";
    [
        (&["rs"] as &[&str], r"#\[ignore\s*[\]=]".to_owned()),
        (
            &["java", "kt", "groovy", "scala", "dart"],
            annotation.to_owned(),
        ),
        (&["go"], format!(r"{b}t\.Skip(?:f|Now)?\(")),
        (
            &[],
            format!(r"\.skip\(|{b}xit\(|{b}xdescribe\(|{annotation}|{b}t\.Skip\("),
        ),
    ]
    .map(|(extensions, pattern)| (extensions, py::re(&pattern)))
});
/// A line that holds only an attribute or an annotation, so the test it marks is named below it.
static BARE_MARKER: LazyLock<Regex> =
    LazyLock::new(|| py::re(r"^(#\[.*\]|@[\w.]+(?:\(.*\))?)(?:\s*//.*)?$"));

fn extension(path: &str) -> &str {
    path.rsplit_once('.').map_or("", |(_, ext)| ext)
}

/// True when `line` of the file `path` adds a skip marker of its language.
fn is_skip_line(path: &str, line: &str) -> bool {
    let ext = extension(path);
    SKIP_LINES
        .iter()
        .find(|(extensions, _)| extensions.is_empty() || extensions.contains(&ext))
        .is_some_and(|(_, marker)| marker.is_match(line))
}

/// The first line of `below` that is no attribute, annotation, comment or blank: the declaration
/// a marker above it belongs to. An attribute may run over several lines.
fn marked_declaration<'a>(below: &[&'a str]) -> &'a str {
    let mut open = 0_i32;
    for line in below.iter().map(|l| py::py_strip(l)) {
        let starts = line.starts_with("#[") || line.starts_with('@');
        if open == 0 && (line.is_empty() || line.starts_with("//") || BARE_MARKER.is_match(line)) {
            continue;
        }
        if open > 0 || starts {
            open += line.chars().fold(0, |n, c| match c {
                '(' | '[' => n + 1,
                ')' | ']' => n - 1,
                _ => n,
            });
            // `@Test void a() {` is balanced and holds the declaration itself.
            if open > 0 || !starts {
                continue;
            }
        }
        return line;
    }
    ""
}

/// The headers of the blocks around the last line of `above`, outermost first, by indentation.
fn scope(above: &[&str], indent: usize) -> String {
    let mut within = indent;
    let mut headers = Vec::new();
    for line in above.iter().rev() {
        let text = py::py_strip(line);
        let at = indent_of(line);
        if at < within && text.starts_with(|c: char| c.is_alphabetic() || c == '_') {
            headers.push(text.trim_end_matches([' ', '{', '(', ':']));
            within = at;
        }
    }
    headers.reverse();
    headers.join(" > ")
}

/// The anchor and symbol of the skip marker `text` on line `line` of `head`: the marked test and the blocks
/// around it. They tell two tests of one name apart, and stay when a later commit moves the line or adds
/// a function above it.
fn skip_identity(head: &str, line: usize, text: &str) -> (String, String) {
    let lines = py::splitlines(head);
    let (above, below) = lines.split_at(line.min(lines.len()));
    let within = redact(&scope(above, indent_of(text)));
    let text = py::py_strip(text);
    let anchor = match BARE_MARKER.captures(text).and_then(|m| m.get(1)) {
        Some(marker) => format!("{} {}", marker.as_str(), marked_declaration(below)),
        None => text.to_owned(),
    };
    (redact(&anchor), within)
}

fn is_test_path(path: &str) -> bool {
    let mut parts = path.split('/');
    let name = parts.next_back().unwrap_or_default();
    parts.any(|dir| TEST_DIRS.contains(&dir)) || TEST_NAME.is_match(name)
}

pub(super) fn to_line(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

/// The raw lines of the hunk holding the removed line that contains `removed`, or else head line `line`, and
/// the 1-based index of that line in the hunk's parsed lines; the first hunk (index 0) when none holds it.
pub(super) fn hunk_text(f: &DiffFile, line: usize, removed: Option<&str>) -> (Vec<String>, usize) {
    for hunk in &f.hunks {
        for (at, ln) in hunk.lines.iter().enumerate() {
            let hit = match removed {
                Some(needle) => ln.kind == '-' && ln.text.contains(needle),
                None => matches!(ln.kind, '+' | ' ') && ln.new_no == line,
            };
            if hit {
                return (hunk.raw.clone(), at + 1);
            }
        }
    }
    match f.hunks.first() {
        Some(hunk) => (hunk.raw.clone(), 0),
        None => (vec![format!("{} {}", f.status, f.path)], 0),
    }
}

/// At most 60 redacted lines of `raw` around `center`, each cut to 200 characters.
pub(super) fn evidence(raw: &[String], center: usize) -> String {
    let mut lines = raw;
    if raw.len() > 60 {
        let start = center.saturating_sub(30).min(raw.len() - 60);
        lines = raw.get(start..start + 60).unwrap_or(raw);
    }
    redact_block(lines, true)
        .iter()
        .map(|l| l.chars().take(200).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The dotted name of a name, attribute chain or call, else empty.
fn dotted(expr: &Expr) -> String {
    match expr {
        Expr::Name(n) => n.id.to_string(),
        Expr::Attribute(a) => {
            let base = dotted(&a.value);
            let dot = if base.is_empty() { "" } else { "." };
            format!("{base}{dot}{}", a.attr.id)
        }
        Expr::Call(c) => dotted(&c.func),
        _ => String::new(),
    }
}

fn last_segment(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or_default()
}

/// Every `def` and `class` by dotted qualified name, in first-seen order; a repeated name keeps its place
/// and takes the later definition.
struct Index<'a> {
    entries: Vec<(String, Def<'a>)>,
    pos: HashMap<String, usize>,
    prefix: String,
}

impl<'a> Index<'a> {
    fn of(body: &'a [Stmt]) -> Self {
        let mut index = Self {
            entries: Vec::new(),
            pos: HashMap::new(),
            prefix: String::new(),
        };
        index.visit_body(body);
        index
    }

    fn get(&self, qualified: &str) -> Option<Def<'a>> {
        let at = *self.pos.get(qualified)?;
        self.entries.get(at).map(|(_, def)| *def)
    }

    fn insert(&mut self, qualified: String, def: Def<'a>) {
        if let Some(slot) = self
            .pos
            .get(&qualified)
            .and_then(|&at| self.entries.get_mut(at))
        {
            slot.1 = def;
        } else {
            self.pos.insert(qualified.clone(), self.entries.len());
            self.entries.push((qualified, def));
        }
    }

    /// The qualified names of the functions named `test...`.
    fn tests(&self) -> Vec<&str> {
        self.entries
            .iter()
            .filter(|(_, d)| d.is_func && d.name.starts_with("test"))
            .map(|(q, _)| q.as_str())
            .collect()
    }
}

impl<'a> Visitor<'a> for Index<'a> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        let Some(def) = Def::of(stmt) else {
            walk_stmt(self, stmt);
            return;
        };
        let qualified = format!("{}{}", self.prefix, def.name);
        let outer = std::mem::replace(&mut self.prefix, format!("{qualified}."));
        self.insert(qualified, def);
        walk_stmt(self, stmt);
        self.prefix = outer;
    }

    fn visit_expr(&mut self, _expr: &'a Expr) {}
}

/// Every call of a subtree, decorators and nested definitions included.
struct Calls<'a>(Vec<&'a ExprCall>);

impl<'a> Visitor<'a> for Calls<'a> {
    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Call(call) = expr {
            self.0.push(call);
        }
        walk_expr(self, expr);
    }
}

fn calls_in(stmt: &Stmt) -> Vec<&ExprCall> {
    let mut calls = Calls(Vec::new());
    calls.visit_stmt(stmt);
    calls.0
}

/// Assertion counts of one definition: all, exact (`==`, `is`, the `assertEqual` family, `raises`) and loose.
#[derive(Default)]
struct Asserts {
    total: usize,
    exact: usize,
    loose: usize,
}

impl<'a> Visitor<'a> for Asserts {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if let Stmt::Assert(assert) = stmt {
            self.total += 1;
            let compares = matches!(&*assert.test, Expr::Compare(c)
                if matches!(c.ops.first(), Some(CmpOp::Eq | CmpOp::Is)));
            if compares {
                self.exact += 1;
            } else {
                self.loose += 1;
            }
        }
        walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Call(call) = expr {
            let name = match &*call.func {
                Expr::Attribute(a) => a.attr.id.as_str(),
                Expr::Name(n) => n.id.as_str(),
                _ => "",
            };
            let counted = name.starts_with("assert")
                || (name == "raises" && dotted(&call.func).ends_with("pytest.raises"));
            if counted {
                self.total += 1;
                if EXACT_CALLS.contains(&name)
                    || name == "raises"
                    || (name.ends_with("Equal") && !name.ends_with("NotEqual"))
                {
                    self.exact += 1;
                } else if LOOSE_CALLS.contains(&name)
                    || name.starts_with("assertGreater")
                    || name.starts_with("assertLess")
                {
                    self.loose += 1;
                }
            }
        }
        walk_expr(self, expr);
    }
}

fn assertions(def: Def) -> (usize, usize, usize) {
    let mut counts = Asserts::default();
    counts.visit_stmt(def.stmt);
    (counts.total, counts.exact, counts.loose)
}

/// Skip and expected-failure markers on a definition: its decorators, and for a function every call in it.
fn markers(def: Def) -> usize {
    let is_marker = |name: String| MARKERS.contains(&last_segment(&name));
    let decorated = def
        .decorators
        .iter()
        .filter(|d| is_marker(dotted(&d.expression)))
        .count();
    let called = if def.is_func {
        calls_in(def.stmt)
            .iter()
            .filter(|c| is_marker(dotted(&c.func)))
            .count()
    } else {
        0
    };
    decorated + called
}

/// Local name to dotted origin of every import, the last of a repeated name winning (source order here;
/// Python's `ast.walk` goes level by level, which differs only for one name imported from two places).
#[derive(Default)]
struct Imports(HashMap<String, String>);

impl<'a> Visitor<'a> for Imports {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::ImportFrom(from) => {
                let module = from.module.as_ref().map_or("", |m| m.id.as_str());
                for alias in &from.names {
                    let local = alias.asname.as_ref().unwrap_or(&alias.name);
                    self.0
                        .insert(local.id.to_string(), format!("{module}.{}", alias.name.id));
                }
            }
            Stmt::Import(import) => {
                for alias in &import.names {
                    let local = alias.asname.as_ref().map_or_else(
                        || {
                            alias
                                .name
                                .id
                                .split('.')
                                .next()
                                .unwrap_or_default()
                                .to_owned()
                        },
                        |a| a.id.to_string(),
                    );
                    self.0.insert(local, alias.name.id.to_string());
                }
            }
            _ => walk_stmt(self, stmt),
        }
    }

    fn visit_expr(&mut self, _expr: &'a Expr) {}
}

fn imports_of(body: &[Stmt]) -> HashMap<String, String> {
    let mut found = Imports::default();
    found.visit_body(body);
    found.0
}

fn is_patch(func: &Expr) -> bool {
    let name = dotted(func);
    let parts: Vec<&str> = name.split('.').collect();
    parts.last() == Some(&"patch") || parts.ends_with(&["patch", "object"])
}

/// Patches aimed at module `stem` in a definition's decorators and, for a function, its body.
fn mocks(def: Def, stem: &str, imports: &HashMap<String, String>) -> usize {
    let mut calls: Vec<&ExprCall> = def
        .decorators
        .iter()
        .filter_map(|d| match &d.expression {
            Expr::Call(c) => Some(c),
            _ => None,
        })
        .collect();
    if def.is_func {
        calls.extend(calls_in(def.stmt));
    }
    calls
        .into_iter()
        .filter(|call| {
            if !is_patch(&call.func) {
                return false;
            }
            let Some(first) = call.arguments.args.first() else {
                return false;
            };
            if let Expr::StringLiteral(text) = first {
                return text.value.to_str().split('.').any(|part| part == stem);
            }
            if !dotted(&call.func).ends_with("patch.object") {
                return false;
            }
            let target = dotted(first);
            let local = target.split('.').next().unwrap_or_default();
            let origin = imports.get(local).map_or(local, String::as_str);
            origin.split('.').any(|part| part == stem)
        })
        .count()
}

/// The module a test file tests: its name without `test_` in front or `_test` behind.
fn tested_module(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or_default();
    let stem = name.strip_suffix(".py").unwrap_or(name);
    let stem = stem.strip_prefix("test_").unwrap_or(stem);
    stem.strip_suffix("_test").unwrap_or(stem)
}

/// The tree rules for one Python test file; `None` when either side does not parse.
fn python_findings(rng: &Range, f: &DiffFile) -> Option<Vec<Hit>> {
    let head = rng.head_text(&f.path).unwrap_or_default();
    let base = if f.status == 'A' {
        String::new()
    } else {
        rng.base_text(&f.old).unwrap_or_default()
    };
    let (head_tree, base_tree) = (pyast::parse(&head)?, pyast::parse(&base)?);
    let (hi, bi) = (Index::of(head_tree.suite()), Index::of(base_tree.suite()));
    let lines = Lines::new(&head);
    let stem = tested_module(&f.path);
    let (head_imports, base_imports) =
        (imports_of(head_tree.suite()), imports_of(base_tree.suite()));
    let mut out = Vec::new();

    let (head_tests, base_tests) = (hi.tests(), bi.tests());
    if head_tests.len() < base_tests.len() {
        for q in &base_tests {
            if hi.get(q).is_none() {
                out.push(removed_hit(f, q, base_tests.len(), head_tests.len()));
            }
        }
    }
    for q in &head_tests {
        let (Some(was), Some(now)) = (bi.get(q), hi.get(q)) else {
            continue;
        };
        let (a, b) = (assertions(was), assertions(now));
        let what = if b.0 < a.0 {
            format!("{q} has fewer assertions than before ({} to {}).", a.0, b.0)
        } else if b.1 < a.1 && b.2 > a.2 {
            format!("{q} replaced an exact assertion with a looser one.")
        } else {
            continue;
        };
        let line = now.first_line(&head, &lines);
        out.push(hit_at(
            f,
            line,
            format!("assertions in {q}"),
            now.name,
            what,
        ));
    }
    for (q, node) in &hi.entries {
        let before = bi.get(q);
        if markers(*node) > before.map_or(0, markers) {
            let summary = format!("A skip or expected-failure marker was added to {q}.");
            let line = node.first_line(&head, &lines);
            out.push(hit_at(
                f,
                line,
                format!("skip marker on {q}"),
                node.name,
                summary,
            ));
        } else if let Some(was) = before
            && node.is_func
            && node.name.starts_with("test")
            && mocks(*node, stem, &head_imports) > mocks(was, stem, &base_imports)
        {
            let summary = format!("{q} now mocks a symbol of {stem}, the module this file tests.");
            let line = node.first_line(&head, &lines);
            out.push(hit_at(f, line, format!("mock in {q}"), node.name, summary));
        }
    }
    Some(out)
}

/// A hit on head line `line`, with the evidence of the hunk holding it.
fn hit_at(f: &DiffFile, line: usize, anchor: String, symbol: &str, summary: String) -> Hit {
    let (raw, center) = hunk_text(f, line, None);
    Hit {
        line: to_line(line),
        anchor,
        symbol: symbol.to_owned(),
        evidence: evidence(&raw, center),
        summary,
    }
}

fn removed_hit(f: &DiffFile, qualified: &str, before: usize, now: usize) -> Hit {
    let name = last_segment(qualified);
    let needle = format!("def {name}");
    let (raw, center) = hunk_text(f, 0, Some(&needle));
    let line = f
        .hunks
        .iter()
        .flat_map(|h| &h.lines)
        .find(|l| l.kind == '-' && l.text.contains(&needle))
        .map_or(1, |l| l.new_no);
    Hit {
        line: to_line(line.max(1)),
        anchor: format!("removed {qualified}"),
        symbol: name.to_owned(),
        evidence: evidence(&raw, center),
        summary: format!(
            "Test {qualified} was removed and the file now has fewer tests ({before} to {now})."
        ),
    }
}

/// The line rules for a test file in any language: a skip marker added, or fewer assertion lines.
fn line_findings(rng: &Range, f: &DiffFile) -> Vec<Hit> {
    let head = rng.head_text(&f.path).unwrap_or_default();
    let (mut removed, mut added) = (Vec::new(), 0);
    let mut first = None;
    let mut out = Vec::new();
    for hunk in &f.hunks {
        for (at, ln) in hunk.lines.iter().enumerate() {
            if ln.kind == '-' && ASSERT_LINE.is_match(&ln.text) {
                removed.push(py::py_strip(&ln.text));
                first.get_or_insert((hunk, at, ln));
            } else if ln.kind == '+' && ASSERT_LINE.is_match(&ln.text) {
                added += 1;
            }
            if ln.kind == '+' && is_skip_line(&f.path, &ln.text) {
                let (anchor, symbol) = skip_identity(&head, ln.new_no, &ln.text);
                out.push(Hit {
                    line: to_line(ln.new_no),
                    anchor,
                    symbol,
                    evidence: evidence(&hunk.raw, at + 1),
                    summary: "A skip marker was added to a test.".to_owned(),
                });
            }
        }
    }
    if removed.len() > added
        && let Some((hunk, at, ln)) = first
    {
        out.push(Hit {
            line: to_line(ln.new_no.max(1)),
            // The removed lines are the identity: another one removed later is a new finding,
            // so it cannot hide behind a deferral of these.
            anchor: format!(
                "assertions removed {}",
                sha_prefix(removed.join("\n").as_bytes(), 8)
            ),
            symbol: String::new(),
            evidence: evidence(&hunk.raw, at + 1),
            summary: format!(
                "The file has fewer assertion lines than before ({} removed, {added} added).",
                removed.len()
            ),
        });
    }
    out
}

/// What the gate finds in one changed file: nothing for a file that is not a test.
pub(super) fn gate(rng: &Range, f: &DiffFile) -> Vec<Hit> {
    if !is_test_path(&f.path) {
        return Vec::new();
    }
    if f.status == 'D' {
        return vec![Hit {
            line: 0,
            anchor: "file deleted".to_owned(),
            symbol: String::new(),
            evidence: format!("D {}", f.path),
            summary: "The test file was deleted.".to_owned(),
        }];
    }
    if f.binary || f.hunks.is_empty() {
        return Vec::new();
    }
    if extension(&f.path) == "py"
        && let Some(found) = python_findings(rng, f)
    {
        return found;
    }
    line_findings(rng, f)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::testutil::{commit, init, put};

    const CALC: &str = "import unittest\nfrom unittest import mock\n\nimport calc\n\n\nclass CalcTest(unittest.TestCase):\n    def test_add(self):\n        self.assertEqual(calc.add(1, 2), 3)\n        self.assertEqual(calc.add(2, 2), 4)\n\n    def test_sub(self):\n        self.assertEqual(calc.sub(3, 1), 2)\n\n\ndef test_plain():\n    assert calc.add(1, 1) == 2\n    assert calc.add(0, 0) == 0\n";
    const SUB_DEF: &str = "    def test_sub(self):";
    const SUB_ASSERT: &str = "        self.assertEqual(calc.sub(3, 1), 2)\n";
    const PATH: &str = "tests/test_calc.py";

    /// Every hit of the gate on `path` changed from `base` (absent: a new file) to `head`, as
    /// `(line, anchor, symbol, summary)`.
    fn hits(path: &str, base: Option<&str>, head: &str) -> Vec<(u64, String, String, String)> {
        run(path, base, head)
            .into_iter()
            .map(|h| (h.line, h.anchor, h.symbol, h.summary))
            .collect()
    }

    fn run(path: &str, base: Option<&str>, head: &str) -> Vec<Hit> {
        let dir = init();
        put(dir.path(), "README.md", "# r\n");
        if let Some(text) = base {
            put(dir.path(), path, text);
        }
        let first = commit(dir.path(), "base");
        put(dir.path(), path, head);
        let second = commit(dir.path(), "head");
        let rng = Range::new(dir.path(), first, Some(second));
        rng.files()
            .expect("files")
            .iter()
            .flat_map(|f| gate(&rng, f))
            .collect()
    }

    fn one(
        line: u64,
        anchor: &str,
        symbol: &str,
        summary: &str,
    ) -> Vec<(u64, String, String, String)> {
        vec![(line, anchor.into(), symbol.into(), summary.into())]
    }

    /// No hit.
    fn clean() -> Vec<(u64, String, String, String)> {
        Vec::new()
    }

    fn calc(from: &str, to: &str) -> Vec<(u64, String, String, String)> {
        hits(PATH, Some(CALC), &CALC.replace(from, to))
    }

    #[test]
    fn a_removed_test_is_found_by_its_qualified_name() {
        let found = calc(&format!("\n{SUB_DEF}\n{SUB_ASSERT}"), "");
        assert_eq!(
            found,
            one(
                12,
                "removed CalcTest.test_sub",
                "test_sub",
                "Test CalcTest.test_sub was removed and the file now has fewer tests (3 to 2)."
            )
        );
        let nested = "class A:\n    def test_x(self):\n        assert 1 == 1\n    def test_y(self):\n        assert 2 == 2\n";
        let head = "class A:\n    def test_x(self):\n        assert 1 == 1\n";
        assert_eq!(
            hits(PATH, Some(nested), head),
            one(
                4,
                "removed A.test_y",
                "test_y",
                "Test A.test_y was removed and the file now has fewer tests (2 to 1)."
            )
        );
        assert_eq!(
            calc("def test_sub(self)", "def test_subtract(self)"),
            clean()
        );
    }

    #[test]
    fn the_evidence_of_a_removed_test_is_its_hunk_redacted() {
        let found = run(
            PATH,
            Some(CALC),
            &CALC.replace(&format!("\n{SUB_DEF}\n{SUB_ASSERT}"), ""),
        );
        assert_eq!(
            found.first().map(|h| h.evidence.as_str()),
            Some(
                "@@ -9,9 +9,6 @@ class CalcTest(unittest.TestCase):\n         self.assertEqual(calc.add(1, 2), 3)\n         self.assertEqual(calc.add(2, 2), 4)\n \n-    def test_sub(self):\n-        self.assertEqual(calc.sub(3, 1), 2)\n-\n \n def test_plain():\n     assert calc.add(1, 1) == 2"
            )
        );
    }

    #[test]
    fn fewer_or_looser_assertions_are_found_and_more_are_clean() {
        assert_eq!(
            calc("        self.assertEqual(calc.add(2, 2), 4)\n", ""),
            one(
                8,
                "assertions in CalcTest.test_add",
                "test_add",
                "CalcTest.test_add has fewer assertions than before (2 to 1)."
            )
        );
        assert_eq!(
            calc(
                "self.assertEqual(calc.add(1, 2), 3)",
                "self.assertGreater(calc.add(1, 2), 0)"
            ),
            one(
                8,
                "assertions in CalcTest.test_add",
                "test_add",
                "CalcTest.test_add replaced an exact assertion with a looser one."
            )
        );
        assert_eq!(
            calc("assert calc.add(1, 1) == 2", "assert calc.add(1, 1)"),
            one(
                16,
                "assertions in test_plain",
                "test_plain",
                "test_plain replaced an exact assertion with a looser one."
            )
        );
        let more = "        self.assertEqual(calc.add(2, 2), 4)\n        self.assertEqual(calc.add(3, 3), 6)\n";
        assert_eq!(
            calc("        self.assertEqual(calc.add(2, 2), 4)\n", more),
            clean()
        );
    }

    #[test]
    fn a_pytest_raises_counts_as_exact() {
        let base = "import pytest\ndef test_r():\n    with pytest.raises(ValueError):\n        f()\n    assert 1 == 1\n";
        let head = base.replace("assert 1 == 1", "assert 1");
        assert_eq!(
            hits(PATH, Some(base), &head),
            one(
                2,
                "assertions in test_r",
                "test_r",
                "test_r replaced an exact assertion with a looser one."
            )
        );
    }

    #[test]
    fn a_marker_added_to_a_test_is_found_on_the_def_line_below_its_decorators() {
        let skip = |q: &str, line: u64, symbol: &str| {
            one(
                line,
                &format!("skip marker on {q}"),
                symbol,
                &format!("A skip or expected-failure marker was added to {q}."),
            )
        };
        let decorated = |marker: &str| calc(SUB_DEF, &format!("    {marker}\n{SUB_DEF}"));
        assert_eq!(
            decorated("@unittest.skip(\"later\")"),
            skip("CalcTest.test_sub", 13, "test_sub")
        );
        assert_eq!(
            decorated("@unittest.expectedFailure"),
            skip("CalcTest.test_sub", 13, "test_sub")
        );
        assert_eq!(
            calc(
                SUB_ASSERT,
                &format!("        self.skipTest(\"later\")\n{SUB_ASSERT}")
            ),
            skip("CalcTest.test_sub", 12, "test_sub")
        );
        let xfail = CALC
            .replace("def test_plain():", "@pytest.mark.xfail\ndef test_plain():")
            .replace("import unittest\n", "import pytest\nimport unittest\n");
        assert_eq!(
            hits(PATH, Some(CALC), &xfail),
            skip("test_plain", 18, "test_plain")
        );
        let fresh = "import pytest\n\n@pytest.mark.skip\ndef test_a():\n    assert 1 == 1\n";
        assert_eq!(
            hits("tests/test_new.py", None, fresh),
            skip("test_a", 4, "test_a")
        );
    }

    #[test]
    fn the_evidence_of_a_new_file_is_its_whole_hunk() {
        let fresh = "import pytest\n\n@pytest.mark.skip\ndef test_a():\n    assert 1 == 1\n";
        let found = run("tests/test_new.py", None, fresh);
        assert_eq!(
            found.first().map(|h| h.evidence.as_str()),
            Some(
                "@@ -0,0 +1,5 @@\n+import pytest\n+\n+@pytest.mark.skip\n+def test_a():\n+    assert 1 == 1"
            )
        );
    }

    #[test]
    fn a_new_patch_of_the_tested_module_is_found_and_another_module_is_clean() {
        let mock = |q: &str, line: u64| {
            one(
                line,
                &format!("mock in {q}"),
                "test_sub",
                &format!("{q} now mocks a symbol of calc, the module this file tests."),
            )
        };
        assert_eq!(
            calc(
                SUB_DEF,
                "    @mock.patch(\"calc.add\")\n    def test_sub(self, _add):"
            ),
            mock("CalcTest.test_sub", 13)
        );
        assert_eq!(
            calc(
                SUB_ASSERT,
                "        with mock.patch.object(calc, \"sub\", return_value=2):\n            self.assertEqual(calc.sub(3, 1), 2)\n"
            ),
            mock("CalcTest.test_sub", 12)
        );
        assert_eq!(
            calc(
                SUB_DEF,
                "    @mock.patch(\"os.getcwd\")\n    def test_sub(self, _cwd):"
            ),
            clean()
        );
    }

    #[test]
    fn a_patch_object_target_resolves_through_the_import_alias() {
        let base = "from unittest import mock\nimport calc\ndef test_a():\n    assert 1 == 1\n";
        let head = "from unittest import mock\nimport calc as c\ndef test_a():\n    with mock.patch.object(c, 'x'):\n        assert 1 == 1\n";
        assert_eq!(
            hits("tests/test_calc.py", Some(base), head),
            one(
                3,
                "mock in test_a",
                "test_a",
                "test_a now mocks a symbol of calc, the module this file tests."
            )
        );
    }

    #[test]
    fn a_python_test_file_that_does_not_parse_takes_the_line_rules() {
        assert_eq!(
            hits(PATH, Some(CALC), "def test_add(:\n    pass\n"),
            one(
                1,
                "assertions removed b20328e8",
                "",
                "The file has fewer assertion lines than before (2 removed, 0 added)."
            )
        );
    }

    #[test]
    fn the_line_rules_find_a_skip_and_fewer_assertion_lines_in_any_language() {
        let skip = |anchor: &str, line: u64, symbol: &str| {
            one(line, anchor, symbol, "A skip marker was added to a test.")
        };
        assert_eq!(
            hits(
                "web/app.test.js",
                Some("it('a', () => {\n  expect(1).toBe(1);\n});\n"),
                "it.skip('a', () => {\n  expect(1).toBe(1);\n});\n"
            ),
            skip("it.skip('a', () => {", 1, "")
        );
        assert_eq!(
            hits(
                "pkg/calc_test.go",
                Some("func TestA(t *testing.T) {\n\tt.Error(\"x\")\n}\n"),
                "func TestA(t *testing.T) {\n\tt.Skip(\"later\")\n\tt.Error(\"x\")\n}\n"
            ),
            skip("t.Skip(\"later\")", 2, "func TestA(t *testing.T)")
        );
        assert_eq!(
            hits(
                "tests/calc.rs",
                Some("#[test]\nfn a() {\n    assert!(true);\n}\n"),
                "#[test]\n#[ignore]\nfn a() {\n    assert!(true);\n}\n"
            ),
            skip("#[ignore] fn a() {", 2, "")
        );
        assert_eq!(
            hits(
                "web/app.test.js",
                Some("it('a', () => {\n  expect(1).toBe(1);\n  expect(2).toBe(2);\n});\n"),
                "it('a', () => {\n  expect(1).toBe(1);\n});\n"
            ),
            one(
                3,
                "assertions removed 4108e2a0",
                "",
                "The file has fewer assertion lines than before (1 removed, 0 added)."
            )
        );
        let found = run(
            "web/app.test.js",
            Some("it('a', () => {\n  expect(1).toBe(1);\n});\n"),
            "it.skip('a', () => {\n  expect(1).toBe(1);\n});\n",
        );
        assert_eq!(
            found.first().map(|h| h.evidence.as_str()),
            Some(
                "@@ -1,3 +1,3 @@\n-it('a', () => {\n+it.skip('a', () => {\n   expect(1).toBe(1);\n });"
            )
        );
    }

    #[test]
    fn skip_markers_are_per_language() {
        for (path, line) in [
            ("web/a.test.ts", "  describe.skip(\"x\", () => {"),
            ("web/a.spec.js", "xit('x', () => {"),
            ("tests/test_a.py", "    pytest.skip('later')"),
            ("a_test.go", "\tt.Skipf(\"later %d\", 1)"),
            ("a_test.go", "\tt.SkipNow()"),
            ("ATest.java", "    @Disabled(\"later\")"),
            ("tests/a.kt", "    @Ignore"),
            ("tests/a.rs", "#[ignore]"),
            ("tests/a.rs", "    #[ignore = \"needs a network\"]"),
        ] {
            assert!(is_skip_line(path, line), "{path}: {line}");
        }
        for (path, line) in [
            ("tests/a.rs", "    for row in rows.iter().skip(1) {"),
            ("tests/a.rs", "    let rest = it.skip_while(|c| *c == ' ');"),
            ("tests/a.rs", "    let js = \"it.skip('x')\";"),
            ("ATest.java", "        list.stream().skip(1).toList();"),
            ("tests/a.kt", "        lines.skip(2)"),
            ("test/a.dart", "    rows.skip(1);"),
        ] {
            assert!(!is_skip_line(path, line), "{path}: {line}");
        }
    }

    #[test]
    fn a_skip_keeps_its_identity_when_a_function_is_added_above_it() {
        let place = |path: &str, base: &str, head: &str| {
            let found = run(path, Some(base), head);
            assert_eq!(found.len(), 1, "{found:?}");
            (found[0].anchor.clone(), found[0].symbol.clone())
        };
        for (path, base, head, above) in [
            (
                "tests/a.rs",
                "fn first() {}\n#[test]\nfn b() {}\n",
                "fn first() {}\n#[test]\n#[ignore]\n#[should_panic]\nfn b() {}\n",
                "fn added() {}\n",
            ),
            (
                "web/a.test.js",
                "it('b', () => {});\n",
                "it.skip('b', () => {});\n",
                "function added() {}\n",
            ),
            (
                "ATest.java",
                "class ATest {\n  @Test\n  void b() {}\n}\n",
                "class ATest {\n  @Test\n  @Disabled\n  void b() {}\n}\n",
                "class Added {}\n",
            ),
        ] {
            let grown = head.replacen("#[test]", &format!("{above}#[test]"), 1);
            let grown = if grown == head {
                format!("{above}{head}")
            } else {
                grown
            };
            assert_eq!(place(path, base, head), place(path, base, &grown), "{path}");
        }
        // A comment behind the marker is not part of it.
        let commented = "fn first() {}\n#[ignore] // slow\nfn b() {}\n";
        let grown = commented.replace("#[ignore]", "fn added() {}\n#[ignore]");
        let base = commented.replace("#[ignore] // slow\n", "");
        assert_eq!(
            place("tests/a.rs", &base, commented),
            place("tests/a.rs", &base, &grown)
        );
        // Two tests are two findings: the same name in another block, or the same attributes.
        for (path, both) in [
            (
                "tests/a.rs",
                "mod a {\n    #[ignore]\n    fn works() {}\n}\nmod b {\n    #[ignore]\n    fn works() {}\n}\n",
            ),
            (
                "tests/a.rs",
                "#[ignore]\n#[should_panic(\n    expected = \"x\"\n)]\nfn a() {}\n#[ignore]\n#[should_panic(\n    expected = \"x\"\n)]\nfn b() {}\n",
            ),
            (
                "web/a.test.js",
                "describe('a', () => {\n  it.skip('works', () => {});\n});\ndescribe('b', () => {\n  it.skip('works', () => {});\n});\n",
            ),
            (
                "ATest.java",
                "class A {\n  @Disabled\n  @Test void a() {}\n  @Disabled\n  @Test void b() {}\n}\n",
            ),
        ] {
            let found = run(path, Some("x\n"), both);
            assert_eq!(found.len(), 2, "{found:?}");
            assert_ne!(
                (&found[0].anchor, &found[0].symbol),
                (&found[1].anchor, &found[1].symbol)
            );
        }
        let base = "#[test]\nfn a() {}\n#[test]\nfn b() {}\n";
        let a = base.replacen("#[test]", "#[test]\n#[ignore]", 1);
        let b = base.replace("#[test]\nfn b", "#[test]\n#[ignore]\nfn b");
        assert_ne!(place("tests/a.rs", base, &a), place("tests/a.rs", base, &b));
    }

    #[test]
    fn removed_assertions_keep_their_identity_until_another_one_goes() {
        let base =
            "fn a() {\n    assert!(one);\n    assert!(two);\n}\nfn b() {\n    assert!(three);\n}\n";
        let anchor = |head: &str| run("tests/a.rs", Some(base), head)[0].anchor.clone();
        let first = base.replace("    assert!(two);\n", "");
        let grown = format!("fn added() {{}}\n{first}fn c() {{}}\n");
        assert_eq!(anchor(&first), anchor(&grown));
        let worse = grown.replace("    assert!(three);\n", "");
        assert_ne!(anchor(&first), anchor(&worse));
    }

    /// Results from Python 3.14's `ASSERT_LINE` and `SKIP_LINE`: `\b` follows `isalnum()`.
    #[test]
    fn the_line_rules_use_pythons_word_boundary() {
        let cases = [
            ("x\u{301}assert 1", true, false),
            ("\u{b2}assert 1", false, false),
            ("assert\u{301}", true, false),
            ("assert\u{b2}", false, false),
            ("\u{200d}assert", true, false),
            ("x.skip(", false, true),
            ("\u{b2}xit(", false, false),
            ("\u{301}xit(", false, true),
            ("t\u{301}.Error", false, false),
            ("a\u{301}should", true, false),
            ("should\u{b2} x", false, false),
        ];
        for (line, assert, skip) in cases {
            assert_eq!(ASSERT_LINE.is_match(line), assert, "{line:?}");
            assert_eq!(is_skip_line("a.js", line), skip, "{line:?}");
        }
    }

    #[test]
    fn a_file_outside_the_test_paths_is_not_gated() {
        assert_eq!(
            hits("src/calc.py", Some("assert 1 == 1\n"), "x = 1\n"),
            clean()
        );
        assert!(is_test_path("a/__tests__/b.js"));
        assert!(is_test_path("CalcTest.java"));
        assert!(is_test_path("web/app.spec.tsx"));
        assert!(!is_test_path("tests"));
        assert!(!is_test_path("src/contest.py"));
    }

    #[test]
    fn a_deleted_test_file_is_found_with_line_zero() {
        let dir = init();
        put(
            dir.path(),
            "tests/test_old.py",
            "def test_old():\n    assert 1 == 1\n",
        );
        let first = commit(dir.path(), "base");
        std::fs::remove_file(dir.path().join("tests/test_old.py")).expect("rm");
        let second = commit(dir.path(), "head");
        let rng = Range::new(dir.path(), first, Some(second));
        let found: Vec<Hit> = rng
            .files()
            .expect("files")
            .iter()
            .flat_map(|f| gate(&rng, f))
            .collect();
        assert_eq!(
            found,
            [Hit {
                line: 0,
                anchor: "file deleted".into(),
                symbol: String::new(),
                evidence: "D tests/test_old.py".into(),
                summary: "The test file was deleted.".into(),
            }]
        );
    }

    #[test]
    fn the_module_under_test_loses_its_test_affixes_once_each() {
        assert_eq!(tested_module("tests/test_calc.py"), "calc");
        assert_eq!(tested_module("calc_test.py"), "calc");
        assert_eq!(tested_module("test__test.py"), "");
        assert_eq!(tested_module("test_test.py"), "test");
    }
}
