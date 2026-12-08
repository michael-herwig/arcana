//! The only text of a transcript that reaches an entry: a program name and one
//! lowercase subcommand, or the tool name.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::py::re;

const PUNCTUATION: &str = "();<>|&";
const WRAPPERS: [&str; 6] = ["timeout", "time", "nice", "env", "sudo", "rtk"];

static ASSIGN_FULL: LazyLock<Regex> = LazyLock::new(|| re(r"\A[A-Za-z_][A-Za-z0-9_]*=\z"));
static ASSIGN_HEAD: LazyLock<Regex> = LazyLock::new(|| re(r"\A[A-Za-z_][A-Za-z0-9_]*="));
static WRAP_ARG: LazyLock<Regex> = LazyLock::new(|| re(r"\A\d+(?:\.\d+)?[smhd]?\z"));
static NICE_ARG: LazyLock<Regex> = LazyLock::new(|| re(r"\A-?\d+\z"));
// A program starts lowercase, has no capitals, is at most 24 characters and
// at most a third digits: `AKIA...` and `x9f3k2m8...` fall back to the tool name.
static PROGRAM: LazyLock<Regex> = LazyLock::new(|| re(r"\A[a-z][a-z0-9._+-]{0,23}\z"));
static TOOL: LazyLock<Regex> = LazyLock::new(|| re(r"\A[A-Za-z0-9_.:+-]{1,64}\z"));
static SUBCOMMAND: LazyLock<Regex> = LazyLock::new(|| re(r"\A[a-z][a-z-]{0,15}\z"));

#[derive(Clone, Copy, PartialEq)]
enum State {
    Space,
    Word,
    Punct,
    Quote(char),
    /// After a backslash; the state to return to (`None` is a bare word).
    Escape(Option<char>),
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n')
}

/// One token of Python's `shlex.shlex(posix=True, punctuation_chars=True)` with
/// `whitespace_split` and the default `#` comment character. `Ok(None)` is the
/// end of input; `Err` is `ValueError` (an open quote or a trailing backslash).
fn next_token(chars: &[char], pos: &mut usize) -> Result<Option<String>, ()> {
    let mut state = State::Space;
    let mut token = String::new();
    let mut quoted = false;
    loop {
        let next = chars.get(*pos).copied();
        if next.is_some() {
            *pos += 1;
        }
        match (state, next) {
            (State::Space | State::Word | State::Punct, None) => break,
            (State::Quote(_) | State::Escape(_), None) => return Err(()),
            (State::Space, Some(c)) => match c {
                _ if is_space(c) => {}
                '#' => skip_line(chars, pos),
                '\\' => state = State::Escape(None),
                '\'' | '"' => state = State::Quote(c),
                _ => {
                    token.push(c);
                    state = if PUNCTUATION.contains(c) {
                        State::Punct
                    } else {
                        State::Word
                    };
                }
            },
            (State::Word | State::Punct, Some(c)) if is_space(c) => break,
            (State::Word | State::Punct, Some('#')) => {
                skip_line(chars, pos);
                break;
            }
            (State::Punct, Some(c)) => {
                if PUNCTUATION.contains(c) {
                    token.push(c);
                } else {
                    *pos -= 1;
                    break;
                }
            }
            (State::Word, Some(c @ ('\'' | '"'))) => state = State::Quote(c),
            (State::Word, Some('\\')) => state = State::Escape(None),
            (State::Word, Some(c)) => {
                if PUNCTUATION.contains(c) {
                    *pos -= 1;
                    break;
                }
                token.push(c);
            }
            (State::Quote(open), Some(c)) => {
                quoted = true;
                if c == open {
                    state = State::Word;
                } else if c == '\\' && open == '"' {
                    state = State::Escape(Some(open));
                } else {
                    token.push(c);
                }
            }
            (State::Escape(from), Some(c)) => {
                if from.is_some_and(|q| c != q && c != '\\') {
                    token.push('\\');
                }
                token.push(c);
                state = from.map_or(State::Word, State::Quote);
            }
        }
    }
    Ok((!token.is_empty() || quoted).then_some(token))
}

/// `readline()`: drops the rest of the line, newline included.
fn skip_line(chars: &[char], pos: &mut usize) {
    while let Some(c) = chars.get(*pos) {
        *pos += 1;
        if *c == '\n' {
            break;
        }
    }
}

fn tokens(command: &str) -> Option<Vec<String>> {
    let chars: Vec<char> = command.chars().collect();
    let mut pos = 0;
    let mut out = Vec::new();
    while let Some(token) = next_token(&chars, &mut pos).ok()? {
        out.push(token);
    }
    Some(out)
}

/// What a leading `NAME=` or wrapper contributes: tokens to skip, or `None` when
/// the whole command falls back to the tool name.
fn skip_prefix(toks: &[String]) -> Option<usize> {
    let mut i = 0;
    while let Some(tok) = toks.get(i) {
        if ASSIGN_FULL.is_match(tok) {
            return None;
        }
        if ASSIGN_HEAD.is_match(tok) {
            i += 1;
        } else if WRAPPERS.contains(&tok.as_str()) {
            let arg: Vec<&str> = toks
                .iter()
                .skip(i + 1)
                .take(2)
                .map(String::as_str)
                .collect();
            i += 1;
            let first = arg.first().copied();
            if (tok == "rtk" && first == Some("proxy"))
                || (tok == "env" && first == Some("-i"))
                || (tok == "timeout" && first.is_some_and(|a| WRAP_ARG.is_match(a)))
            {
                i += 1;
            } else if tok == "nice"
                && first == Some("-n")
                && arg.len() == 2
                && arg.get(1).is_some_and(|a| NICE_ARG.is_match(a))
            {
                i += 2;
            }
            if toks.get(i).is_some_and(|t| t.starts_with('-')) {
                return None;
            }
        } else {
            break;
        }
    }
    Some(i)
}

/// `<program> <subcommand>`, the program alone, or the tool name.
pub(super) fn call_key(tool: Option<&Value>, input: Option<&Value>) -> String {
    let tool = tool
        .and_then(Value::as_str)
        .filter(|t| TOOL.is_match(t))
        .unwrap_or("tool");
    let command = input.and_then(|i| i.get("command")).and_then(Value::as_str);
    let Some(command) = command.filter(|_| tool == "Bash") else {
        return tool.to_owned();
    };
    program_key(command).unwrap_or_else(|| tool.to_owned())
}

fn program_key(command: &str) -> Option<String> {
    let mut toks = tokens(command)?;
    // Leading `cd ...` and `export ...` segments.
    while toks.first().is_some_and(|t| t == "cd" || t == "export") {
        let Some(sep) = toks.iter().position(|t| t == "&&" || t == ";") else {
            break;
        };
        toks.drain(..=sep);
    }
    let i = skip_prefix(&toks)?;
    let program = toks.get(i).map_or("", String::as_str);
    if program.contains("://") || program.contains('=') {
        return None;
    }
    let base = program.rsplit('/').next().unwrap_or("");
    let digits = base.chars().filter(char::is_ascii_digit).count();
    if !PROGRAM.is_match(base) || 3 * digits > base.chars().count() {
        return None;
    }
    let next = toks.get(i + 1).map_or("", String::as_str);
    Some(if SUBCOMMAND.is_match(next) {
        format!("{base} {next}")
    } else {
        base.to_owned()
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn key(command: &str) -> String {
        call_key(Some(&json!("Bash")), Some(&json!({"command": command})))
    }

    #[test]
    fn a_program_and_one_subcommand_make_the_key() {
        assert_eq!(key("cd src && cargo build --release"), "cargo build");
        assert_eq!(key("FOO=bar timeout 30 python3.11 -m pytest"), "python3.11");
        assert_eq!(key("rtk proxy git status"), "git status");
        assert_eq!(key("/usr/bin/make slow"), "make slow");
    }

    #[test]
    fn a_secret_never_reaches_the_key() {
        assert_eq!(key("PW= hunter2 psql"), "Bash");
        assert_eq!(key("env -S 'x' cmd"), "Bash");
        assert_eq!(key("curl https://x"), "curl");
        assert_eq!(
            key(&format!("{} sub", concat!("AKIA", "IOSFODNN7EXAMPLE"))),
            "Bash"
        );
        assert_eq!(key("echo 'unterminated"), "Bash");
        assert_eq!(key("FOO=bar"), "Bash");
    }

    #[test]
    fn other_tools_keep_their_name_or_fall_back() {
        assert_eq!(call_key(Some(&json!("Read")), Some(&json!({}))), "Read");
        assert_eq!(call_key(Some(&json!("bad name")), None), "tool");
        assert_eq!(call_key(None, None), "tool");
    }

    #[test]
    fn the_lexer_splits_punctuation_and_drops_comments() {
        let words = |s: &str| tokens(s).expect("lexes");
        assert_eq!(words("a&&b;c"), ["a", "&&", "b", ";", "c"]);
        assert_eq!(words("a 'b c' \"d\\\"e\" # x"), ["a", "b c", "d\"e"]);
        assert_eq!(words("''"), [""]);
        assert!(tokens("a\\").is_none());
    }
}
