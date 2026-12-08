//! The symbol a finding sits in (`review.py` `DECL_RE`, `_symbol`).

use std::sync::LazyLock;

use regex::Regex;
use ruff_python_ast::visitor::{Visitor, walk_stmt};
use ruff_python_ast::{Expr, Stmt};

use super::pyast::{self, Def, Lines};
use crate::py;

/// A declaration line: optional modifiers, a declaring keyword, then the name.
static DECL_RE: LazyLock<Regex> = LazyLock::new(|| {
    py::re(concat!(
        r"^\s*(?:(?:export|public|private|protected|static|async|pub|final|abstract|default)\s+)*",
        r"(?:def|class|function|func|fn|interface|struct|enum|trait|impl|type|module)\s+",
        r"([A-Za-z_$][\w$]*)"
    ))
});

/// The innermost `def` or `class` holding `line`: the deepest one starts last.
struct Innermost<'a> {
    text: &'a str,
    lines: &'a Lines,
    line: usize,
    best: Option<(usize, &'a str)>,
}

impl<'a> Visitor<'a> for Innermost<'a> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if let Some(def) = Def::of(stmt) {
            let first = def.first_line(self.text, self.lines);
            let holds = first <= self.line && self.line <= def.last_line(self.lines);
            if holds && self.best.is_none_or(|(at, _)| first >= at) {
                self.best = Some((first, def.name));
            }
        }
        walk_stmt(self, stmt);
    }

    // A definition is a statement; no expression holds one.
    fn visit_expr(&mut self, _expr: &'a Expr) {}
}

/// The name of the innermost `def` or `class` of Python source `text` that holds `line` (1-based), or the
/// empty string when none does. `None` when `text` does not parse, so the caller falls back to a scan.
fn python_symbol(text: &str, line: usize) -> Option<String> {
    let parsed = pyast::parse(text)?;
    let lines = Lines::new(text);
    let mut walk = Innermost {
        text,
        lines: &lines,
        line,
        best: None,
    };
    walk.visit_body(parsed.suite());
    Some(
        walk.best
            .map_or_else(String::new, |(_, name)| name.to_owned()),
    )
}

/// The innermost enclosing `def` or `class` (Python, by parse) or the nearest preceding declaration line
/// (every other file, and a Python file that does not parse); empty when there is none.
pub(super) fn symbol(path: &str, text: &str, line: u64) -> String {
    if text.is_empty() || line < 1 {
        return String::new();
    }
    let line = usize::try_from(line).unwrap_or(usize::MAX);
    let is_python = path.rsplit_once('.').is_some_and(|(_, ext)| ext == "py");
    if is_python && let Some(found) = python_symbol(text, line) {
        return found;
    }
    let lines = py::splitlines(text);
    let upto = line.min(lines.len());
    lines
        .iter()
        .take(upto)
        .rev()
        .find_map(|l| DECL_RE.captures(l).and_then(|m| m.get(1)))
        .map_or_else(String::new, |m| m.as_str().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_preceding_declaration_names_the_symbol() {
        let js = "// util\nexport async function helper(a) {\n  return a * 2;\n}\n";
        assert_eq!(symbol("u.js", js, 3), "helper");
        assert_eq!(symbol("u.js", js, 1), "");
        assert_eq!(
            symbol("a.rs", "pub(crate) fn x() {}\nimpl Foo {\n  y\n}\n", 3),
            "Foo"
        );
        assert_eq!(symbol("a.rs", "pub fn x() {}\n", 99), "x");
        assert_eq!(symbol("a.rs", "static type_ = 1\n", 1), "");
    }

    #[test]
    fn an_empty_text_or_a_line_below_one_has_no_symbol() {
        assert_eq!(symbol("a.rs", "", 1), "");
        assert_eq!(symbol("a.rs", "fn x() {}\n", 0), "");
    }

    /// The symbol of lines `0..` of `text` in `a.py`.
    fn each_line(text: &str, count: usize) -> Vec<String> {
        (0..count).map(|n| symbol("a.py", text, n as u64)).collect()
    }

    #[test]
    fn a_python_file_names_the_innermost_def_or_class_by_parse() {
        let alpha = "import os\n\ndef alpha(x):\n    y = x + 1\n    return y\n\nclass Beta:\n    def gamma(self):\n        return 2\n";
        assert_eq!(
            each_line(alpha, 12),
            [
                "", "", "", "alpha", "alpha", "alpha", "", "Beta", "gamma", "gamma", "", ""
            ]
        );
        let nested = "class Outer:\n    @property\n    def a(self):\n        def inner():\n            return 1\n        return inner\n\n    def b(self):\n        pass\n";
        assert_eq!(
            each_line(nested, 11),
            [
                "", "Outer", "Outer", "a", "inner", "inner", "a", "Outer", "b", "b", ""
            ]
        );
    }

    #[test]
    fn a_decorator_line_is_outside_the_def_it_decorates() {
        let text = "@a\n@(b.c(\"x\"))  # c\n\n@d\nasync def f():\n    pass\n\nclass K:\n    pass\n";
        assert_eq!(
            each_line(text, 11),
            ["", "", "", "", "", "f", "f", "", "K", "K", ""]
        );
    }

    #[test]
    fn lines_end_at_cr_and_a_def_may_share_its_line_or_lack_a_final_newline() {
        assert_eq!(
            each_line("def f():\r\n    return 1\r\nx = 2\r\n", 5),
            ["", "f", "f", "", ""]
        );
        assert_eq!(each_line("def f(): pass\nx = 1\n", 4), ["", "f", "", ""]);
        assert_eq!(each_line("def f():\n    return 1", 4), ["", "f", "f", ""]);
    }

    #[test]
    fn a_line_past_the_last_def_has_an_empty_symbol_not_a_scan_hit() {
        assert_eq!(symbol("a.py", "def f():\n    return 1\n", 9), "");
    }

    #[test]
    fn only_a_lowercase_py_suffix_takes_the_parse() {
        let text = "def f():\n    return 1\nx = 2\n";
        assert_eq!(symbol("a.py", text, 3), "");
        assert_eq!(symbol("a.PY", text, 3), "f");
        assert_eq!(symbol(".py", text, 3), "");
    }

    #[test]
    fn a_python_file_that_does_not_parse_takes_the_scan() {
        let broken = "def ok():\n    return 1\n\ndef broken(:\n    pass\n";
        assert_eq!(symbol("b.py", broken, 5), "broken");
    }
}
