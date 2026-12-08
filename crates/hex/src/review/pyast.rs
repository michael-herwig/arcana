//! Python `ast` stand-ins over `ruff_python_parser`: a parse that fails on any error, line numbers of byte
//! offsets, and the `def`/`class` view that `_symbol` and the test gate share.

use ruff_python_ast::{Decorator, ModModule, Stmt};
use ruff_python_parser::{Parsed, parse_module};

/// The module of `text`, or `None` when it does not parse, as `ast.parse` raising `SyntaxError` or
/// `ValueError` (a NUL byte) has it. The parser recovers from errors, so any error counts as a failure.
///
/// Syntax newer than the parser knows, or refused by `ast.parse` and accepted here (or the reverse), takes
/// the other branch than the oracle; the parser targets the latest Python it knows.
pub(super) fn parse(text: &str) -> Option<Parsed<ModModule>> {
    if text.contains('\0') {
        return None;
    }
    parse_module(text).ok()
}

/// Line starts of a text; a line ends at `\n`, `\r\n` or a lone `\r`, as the Python tokenizer has it.
pub(super) struct Lines {
    starts: Vec<usize>,
}

impl Lines {
    pub(super) fn new(text: &str) -> Self {
        let bytes = text.as_bytes();
        let mut starts = vec![0];
        for (at, byte) in bytes.iter().enumerate() {
            let ends = match byte {
                b'\n' => true,
                b'\r' => bytes.get(at + 1) != Some(&b'\n'),
                _ => false,
            };
            if ends {
                starts.push(at + 1);
            }
        }
        Self { starts }
    }

    /// The 1-based line holding byte `offset`.
    pub(super) fn line_of(&self, offset: usize) -> usize {
        self.starts.partition_point(|&start| start <= offset)
    }
}

/// A function or class definition: Python's `FunctionDef`, `AsyncFunctionDef` and `ClassDef`.
#[derive(Clone, Copy)]
pub(super) struct Def<'a> {
    pub(super) stmt: &'a Stmt,
    pub(super) name: &'a str,
    pub(super) is_func: bool,
    pub(super) decorators: &'a [Decorator],
    start: usize,
    end: usize,
}

impl<'a> Def<'a> {
    pub(super) fn of(stmt: &'a Stmt) -> Option<Self> {
        let (name, is_func, decorators, range) = match stmt {
            Stmt::FunctionDef(f) => (
                f.name.id.as_str(),
                true,
                f.decorator_list.as_slice(),
                f.range,
            ),
            Stmt::ClassDef(c) => (
                c.name.id.as_str(),
                false,
                c.decorator_list.as_slice(),
                c.range,
            ),
            _ => return None,
        };
        Some(Self {
            stmt,
            name,
            is_func,
            decorators,
            start: range.start().to_usize(),
            end: range.end().to_usize(),
        })
    }

    /// Python's `lineno`: the line of `def`, `async` or `class`, below any decorator (the parser's range
    /// starts at the first decorator).
    pub(super) fn first_line(&self, text: &str, lines: &Lines) -> usize {
        let Some(last) = self.decorators.last() else {
            return lines.line_of(self.start);
        };
        let bytes = text.as_bytes();
        let mut at = last.range.end().to_usize();
        loop {
            match bytes.get(at) {
                Some(b'#') => {
                    while bytes.get(at).is_some_and(|b| !matches!(b, b'\n' | b'\r')) {
                        at += 1;
                    }
                }
                Some(b' ' | b'\t' | b'\n' | b'\r' | b'\\' | 0x0c) => at += 1,
                _ => return lines.line_of(at),
            }
        }
    }

    /// Python's `end_lineno`: the line of the last character.
    pub(super) fn last_line(&self, lines: &Lines) -> usize {
        lines.line_of(self.end.saturating_sub(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_ends_at_lf_crlf_or_a_lone_cr() {
        let lines = Lines::new("a\nb\r\nc\rd");
        let at: Vec<usize> = [0, 1, 2, 3, 4, 5, 6, 7]
            .into_iter()
            .map(|n| lines.line_of(n))
            .collect();
        assert_eq!(at, [1, 1, 2, 2, 2, 3, 3, 4]);
    }

    #[test]
    fn any_error_or_a_nul_byte_is_no_parse() {
        assert!(parse("def f():\n    return 1\n").is_some());
        assert!(parse("").is_some());
        assert!(parse("def f(:\n    pass\n").is_none());
        assert!(parse("x = 1\0\n").is_none());
    }

    #[test]
    fn a_decorated_def_starts_on_its_def_line() {
        let text = "@a\n@(b.c(\"x\"))  # c\n\n@d\nasync def f():\n    pass\n\nclass K:\n    pass\n";
        let parsed = parse(text).expect("parses");
        let lines = Lines::new(text);
        let defs: Vec<(usize, usize)> = parsed
            .suite()
            .iter()
            .filter_map(Def::of)
            .map(|d| (d.first_line(text, &lines), d.last_line(&lines)))
            .collect();
        assert_eq!(defs, [(5, 6), (8, 9)]);
    }
}
