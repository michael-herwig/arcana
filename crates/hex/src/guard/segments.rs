//! Shell command text as the guard reads it: Python `shlex` with punctuation
//! tokens, the segments between separators, and the prefixes looked through.
//!
//! A quoted token made only of separator characters (`'|'`, `''`) splits a
//! segment exactly as `guard.py` does: the check looks at the token text.

/// Characters that end a word and form separator or redirection tokens.
const PUNCT: &str = "();<>|&\n";

/// Options of `sudo` that take a value.
const SUDO_VALUE: [&str; 17] = [
    "-u", "-g", "-h", "-p", "-C", "-D", "-r", "-t", "-U", "-T", "--user", "--group", "--host",
    "--prompt", "--chdir", "--role", "--type",
];

fn is_punct(c: char) -> bool {
    PUNCT.contains(c)
}

/// `shlex`'s white space here: newline is a separator, not a blank.
fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r')
}

/// Where the reader is inside one token.
#[derive(Clone, Copy)]
enum State {
    Start,
    Word,
    Punct,
    Quote(char),
    Escape(Back),
}

/// What an escape returns to.
#[derive(Clone, Copy)]
enum Back {
    Word,
    Quote(char),
}

enum Read {
    Token(String),
    End,
    Unterminated,
}

/// Python `shlex.shlex(cmd, posix=True, punctuation_chars=PUNCT)` with
/// `whitespace_split`, no comment character, white space ` \t\r`.
fn token(chars: &[char], at: &mut usize) -> Read {
    let mut tok = String::new();
    let mut quoted = false;
    let mut state = State::Start;
    loop {
        let next = chars.get(*at).copied();
        *at += usize::from(next.is_some());
        // Giving a character back is stepping the cursor one left.
        let mut push_back = || *at -= 1;
        state = match (state, next) {
            (State::Start, None) => return Read::End,
            (State::Start, Some(c)) if is_blank(c) => State::Start,
            (State::Start | State::Word, Some('\\')) => State::Escape(Back::Word),
            (State::Start, Some(c)) if is_punct(c) => {
                tok.push(c);
                State::Punct
            }
            (State::Start | State::Word, Some(c @ ('\'' | '"'))) => {
                quoted = true;
                State::Quote(c)
            }
            (State::Word | State::Punct, None) => break,
            (State::Word | State::Punct, Some(c)) if is_blank(c) => break,
            (State::Word, Some(c)) if is_punct(c) => {
                push_back();
                break;
            }
            (State::Start | State::Word, Some(c)) => {
                tok.push(c);
                State::Word
            }
            (State::Punct, Some(c)) if is_punct(c) => {
                tok.push(c);
                State::Punct
            }
            (State::Punct, Some(_)) => {
                push_back();
                break;
            }
            (State::Quote(_) | State::Escape(_), None) => return Read::Unterminated,
            (State::Quote(open), Some(c)) if c == open => State::Word,
            (State::Quote(open), Some('\\')) if open == '"' => State::Escape(Back::Quote(open)),
            (State::Quote(open), Some(c)) => {
                tok.push(c);
                State::Quote(open)
            }
            (State::Escape(back), Some(c)) => {
                if let Back::Quote(open) = back
                    && c != '\\'
                    && c != open
                {
                    tok.push('\\');
                }
                tok.push(c);
                match back {
                    Back::Word => State::Word,
                    Back::Quote(open) => State::Quote(open),
                }
            }
        };
    }
    if tok.is_empty() && !quoted {
        Read::End
    } else {
        Read::Token(tok)
    }
}

/// The `shlex` tokens of `cmd`, `None` when a quote or a backslash is left open.
pub(super) fn tokens(cmd: &str) -> Option<Vec<String>> {
    let chars: Vec<char> = cmd.chars().collect();
    let mut at = 0;
    let mut out = Vec::new();
    loop {
        match token(&chars, &mut at) {
            Read::Token(t) => out.push(t),
            Read::End => return Some(out),
            Read::Unterminated => return None,
        }
    }
}

/// Python `str.isdigit` for a non-empty token; non-ASCII digits are approximated.
fn is_digits(text: &str) -> bool {
    // shortcut: any non-alphabetic Unicode number counts, where Python also rejects fractions and Roman numerals; a redirection fd is ASCII in practice.
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || (c.is_numeric() && !c.is_alphabetic()))
}

/// True for a token made only of separator characters, the empty token included.
fn is_separator_text(token: &str) -> bool {
    token.chars().all(is_punct)
}

/// Skips the body of each heredoc in `delimiters`, leaving `at` after its closing delimiter line.
fn skip_heredocs(toks: &[String], at: &mut usize, delimiters: &[String]) {
    let has_newline = |i: usize| toks.get(i).is_some_and(|t| t.contains('\n'));
    for delim in delimiters {
        while *at < toks.len()
            && !(toks.get(*at) == Some(delim)
                && has_newline(*at - 1)
                && (*at + 1 == toks.len() || has_newline(*at + 1)))
        {
            *at += 1;
        }
        *at += 1;
    }
}

/// The command segments of `cmd`: words between `&&`, `||`, `;`, `|`, `&`,
/// newlines and parentheses, with redirections and heredoc bodies dropped.
/// `None` when the text does not parse.
#[must_use]
pub(super) fn segments(cmd: &str) -> Option<Vec<Vec<String>>> {
    let toks = tokens(cmd)?;
    let (mut segs, mut cur, mut heredocs) = (Vec::new(), Vec::<String>::new(), Vec::new());
    let mut at = 0;
    while let Some(t) = toks.get(at) {
        at += 1;
        if !is_separator_text(t) {
            cur.push(t.clone());
        } else if t.contains(['<', '>']) {
            // A redirection and its target are not arguments.
            if t == "<<"
                && let Some(delim) = toks.get(at)
            {
                heredocs.push(delim.trim_start_matches('-').to_owned());
            }
            at += 1;
            if cur.last().is_some_and(|last| is_digits(last)) {
                cur.pop();
            }
        } else {
            if !cur.is_empty() {
                segs.push(std::mem::take(&mut cur));
            }
            if t.contains('\n') && !heredocs.is_empty() {
                skip_heredocs(&toks, &mut at, &heredocs);
                heredocs.clear();
            }
        }
    }
    if !cur.is_empty() {
        segs.push(cur);
    }
    Some(segs)
}

/// `VAR=value` as a shell sees an assignment word.
pub(super) fn is_assignment(word: &str) -> bool {
    let Some((name, _)) = word.split_once('=') else {
        return false;
    };
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn skip(rest: &mut &[String], count: usize) {
    *rest = rest.get(count..).unwrap_or_default();
}

/// True when the option word `word` takes its value from the next word: `-I`, and `-rI` where only
/// its last letter takes one. In `-I{}` and `-k5s` the value is attached.
fn wants_next(word: &str, takes_value: &[&str]) -> bool {
    let cluster = word.strip_prefix('-').filter(|rest| !rest.starts_with('-'));
    let Some(letters) = cluster else {
        return takes_value.contains(&word);
    };
    let takes = |c: char| takes_value.contains(&format!("-{c}").as_str());
    letters
        .char_indices()
        .find(|&(_, c)| takes(c))
        .is_some_and(|(at, c)| at + c.len_utf8() == letters.len())
}

/// Skips the option words at the front of `rest`: each `-x` word, the word after one that takes a
/// value, and a `--` that ends them.
pub(super) fn skip_options(rest: &mut &[String], takes_value: &[&str]) {
    while let Some(a) = rest.first().filter(|a| a.starts_with('-')) {
        let (value, end) = (wants_next(a, takes_value), a == "--");
        skip(rest, 1);
        if end {
            break;
        }
        if value && !rest.is_empty() {
            skip(rest, 1);
        }
    }
}

/// Options of `timeout`, `ionice`, `time` and `xargs` that take their value as the next word.
const TIMEOUT_VALUE: [&str; 4] = ["-s", "--signal", "-k", "--kill-after"];
const NICE_VALUE: [&str; 2] = ["-n", "--adjustment"];
const IONICE_VALUE: [&str; 10] = [
    "-c",
    "-n",
    "-p",
    "-P",
    "-u",
    "--class",
    "--classdata",
    "--pid",
    "--pgid",
    "--uid",
];
const TIME_VALUE: [&str; 4] = ["-f", "-o", "--format", "--output"];
const XARGS_VALUE: [&str; 14] = [
    "-a",
    "-d",
    "-E",
    "-I",
    "-L",
    "-n",
    "-P",
    "-s",
    "--arg-file",
    "--delimiter",
    "--eof",
    "--max-lines",
    "--max-args",
    "--max-procs",
];
const EXEC_VALUE: [&str; 1] = ["-a"];

/// Looks through leading `VAR=value`, `env`, `command`, `sudo`, `rtk [proxy]`, a brace
/// group's `{`, and the launchers `exec`, `nohup`, `timeout`, `nice`, `ionice`, `time` and `xargs`
/// with their options, each by bare name or by path.
#[must_use]
pub(super) fn strip(argv: &[String]) -> &[String] {
    let mut rest = argv;
    while let Some(word) = rest.first() {
        let name = word.rsplit('/').next().unwrap_or(word);
        match name {
            _ if is_assignment(word) || matches!(name, "{" | "nohup") => skip(&mut rest, 1),
            "exec" => {
                skip(&mut rest, 1);
                skip_options(&mut rest, &EXEC_VALUE);
            }
            "timeout" => {
                skip(&mut rest, 1);
                skip_options(&mut rest, &TIMEOUT_VALUE);
                skip(&mut rest, 1);
            }
            "nice" => {
                skip(&mut rest, 1);
                skip_options(&mut rest, &NICE_VALUE);
            }
            "ionice" => {
                skip(&mut rest, 1);
                skip_options(&mut rest, &IONICE_VALUE);
            }
            "time" => {
                skip(&mut rest, 1);
                skip_options(&mut rest, &TIME_VALUE);
            }
            "xargs" => {
                skip(&mut rest, 1);
                skip_options(&mut rest, &XARGS_VALUE);
            }
            "env" => {
                skip(&mut rest, 1);
                while let Some(a) = rest.first() {
                    if a == "-u" || a == "--unset" {
                        skip(&mut rest, 2);
                    } else if a.starts_with('-') || is_assignment(a) {
                        skip(&mut rest, 1);
                    } else {
                        break;
                    }
                }
            }
            "command" => {
                skip(&mut rest, 1);
                while rest.first().is_some_and(|a| a.starts_with('-')) {
                    skip(&mut rest, 1);
                }
            }
            "sudo" => {
                skip(&mut rest, 1);
                while let Some(a) = rest.first().filter(|a| a.starts_with('-')) {
                    let takes_value = SUDO_VALUE.contains(&a.as_str());
                    let end = a == "--";
                    skip(&mut rest, 1);
                    if end {
                        break;
                    }
                    if takes_value && !rest.is_empty() {
                        skip(&mut rest, 1);
                    }
                }
            }
            "rtk" => {
                skip(&mut rest, 1);
                if rest.first().is_some_and(|a| a == "proxy") {
                    skip(&mut rest, 1);
                }
            }
            _ => break,
        }
    }
    rest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    fn segs(cmd: &str) -> Option<Vec<Vec<String>>> {
        segments(cmd)
    }

    fn expect(cmd: &str, want: &[&[&str]]) {
        let want: Vec<Vec<String>> = want.iter().map(|s| words(s)).collect();
        assert_eq!(segs(cmd), Some(want), "{cmd:?}");
    }

    /// Each row was produced by `guard._segments` of the oracle.
    #[test]
    fn segments_match_the_python_oracle() {
        expect("git status", &[&["git", "status"]]);
        expect(
            "git commit -m 'two words'",
            &[&["git", "commit", "-m", "two words"]],
        );
        expect(
            "a && b || c; d | e & f",
            &[&["a"], &["b"], &["c"], &["d"], &["e"], &["f"]],
        );
        expect(
            "git status\ngit commit -m x",
            &[&["git", "status"], &["git", "commit", "-m", "x"]],
        );
        expect("(git commit -m x)", &[&["git", "commit", "-m", "x"]]);
        expect(
            "git commit -m x > /tmp/out 2>&1",
            &[&["git", "commit", "-m", "x"]],
        );
        expect("echo hi 2>/dev/null; ls", &[&["echo", "hi"], &["ls"]]);
        expect("echo hi >&2", &[&["echo", "hi"]]);
        expect(
            "git commit -m \"a\\\"b\\n\"",
            &[&["git", "commit", "-m", "a\"b\\n"]],
        );
        expect("echo a\\ b", &[&["echo", "a b"]]);
        expect(
            "echo a # not a comment",
            &[&["echo", "a", "#", "not", "a", "comment"]],
        );
        expect("x=1 y=2 git commit", &[&["x=1", "y=2", "git", "commit"]]);
        expect("cmd <<< word; ls", &[&["cmd"], &["ls"]]);
        expect("cmd 3< in.txt out", &[&["cmd", "out"]]);
        expect("a\r\nb", &[&["a"], &["b"]]);
        expect(
            "echo \u{e9} \u{df}; ls",
            &[&["echo", "\u{e9}", "\u{df}"], &["ls"]],
        );
        expect("sleep 1 &", &[&["sleep", "1"]]);
        expect(
            "git push origin HEAD:main",
            &[&["git", "push", "origin", "HEAD:main"]],
        );
        expect(
            "cd \"$(git rev-parse --show-toplevel)\" && git commit -m x",
            &[
                &["cd", "$(git rev-parse --show-toplevel)"],
                &["git", "commit", "-m", "x"],
            ],
        );
    }

    #[test]
    fn nothing_and_separators_alone_make_no_segment() {
        expect("", &[]);
        expect("   ", &[]);
        expect(";;", &[]);
    }

    #[test]
    fn an_open_quote_or_a_trailing_backslash_does_not_parse() {
        assert_eq!(segs("git commit -m 'unclosed"), None);
        assert_eq!(segs("git commit -m \"unclosed"), None);
        assert_eq!(segs("echo trailing\\"), None);
    }

    #[test]
    fn a_quoted_separator_or_empty_word_splits_the_segment() {
        expect("echo '' x", &[&["echo"], &["x"]]);
        expect("echo \"\" ; ls", &[&["echo"], &["ls"]]);
        expect("echo '|' x", &[&["echo"], &["x"]]);
    }

    #[test]
    fn heredoc_bodies_are_data() {
        expect(
            "cat <<'EOF' > notes.txt\ngit status\nEOF\ngit commit -m x",
            &[&["cat"], &["git", "commit", "-m", "x"]],
        );
        expect(
            "cat <<-EOF > notes.txt\n\tgit commit -m foo\n\tEOF\necho done",
            &[&["cat"], &["echo", "done"]],
        );
        expect("cat <<EOF\nline\n", &[&["cat"]]);
        expect(
            "git commit -m \"$(cat <<'EOF'\nfeat: x\n\nbody\nEOF\n)\"",
            &[&[
                "git",
                "commit",
                "-m",
                "$(cat <<'EOF'\nfeat: x\n\nbody\nEOF\n)",
            ]],
        );
    }

    fn stripped(argv: &[&str]) -> Vec<String> {
        strip(&words(argv)).to_vec()
    }

    /// Each row was produced by `guard._strip` of the oracle.
    #[test]
    fn strip_matches_the_python_oracle() {
        let git_commit = words(&["git", "commit"]);
        for argv in [
            &["git", "commit"][..],
            &["FOO=1", "BAR=2", "git", "commit"],
            &["env", "-u", "X", "FOO=1", "git", "commit"],
            &["sudo", "-u", "root", "git", "commit"],
            &["rtk", "proxy", "git", "commit"],
            &["rtk", "git", "commit"],
        ] {
            assert_eq!(stripped(argv), git_commit, "{argv:?}");
        }
        assert_eq!(stripped(&["env", "-i", "git"]), words(&["git"]));
        assert_eq!(
            stripped(&["command", "-p", "git", "status"]),
            words(&["git", "status"])
        );
        assert_eq!(
            stripped(&["command", "--", "git"]),
            words(&["git"]),
            "`command` drops every dash word"
        );
        assert_eq!(stripped(&["sudo", "--", "git", "x"]), words(&["git", "x"]));
        assert_eq!(stripped(&["sudo", "-n", "-E", "git"]), words(&["git"]));
        assert_eq!(
            stripped(&["env", "A=1", "sudo", "-u", "r", "rtk", "git", "log"]),
            words(&["git", "log"])
        );
    }

    #[test]
    fn strip_looks_through_launchers_and_their_options() {
        let git = words(&["git", "status"]);
        for argv in [
            &["exec", "-a", "x", "git", "status"][..],
            &["nohup", "git", "status"],
            &["timeout", "5", "git", "status"],
            &["timeout", "-k", "2", "--signal=KILL", "10", "git", "status"],
            &["/usr/bin/timeout", "-s", "KILL", "5", "git", "status"],
            &["nice", "-n", "5", "git", "status"],
            &["nice", "-5", "git", "status"],
            &["ionice", "-c", "2", "-n", "7", "git", "status"],
            &["time", "-p", "git", "status"],
            &["/usr/bin/time", "-f", "%e", "git", "status"],
            &["xargs", "-r", "-I", "{}", "-P", "4", "git", "status"],
            &["xargs", "-rI", "{}", "-rn1", "git", "status"],
            &["timeout", "-k5s", "10", "git", "status"],
            &["/usr/bin/env", "-i", "A=1", "git", "status"],
            &["{", "git", "status"],
            &["nohup", "nice", "{", "sudo", "git", "status"],
        ] {
            assert_eq!(stripped(argv), git, "{argv:?}");
        }
        for argv in [&["timeout"][..], &["xargs", "-n"]] {
            assert!(stripped(argv).is_empty(), "{argv:?}");
        }
    }

    #[test]
    fn strip_looks_through_a_path_qualified_prefix() {
        for argv in [
            &["/usr/bin/sudo", "git", "status"][..],
            &["./command", "git", "status"],
            &["/opt/rtk", "git", "status"],
            &["~/.cargo/bin/rtk", "proxy", "git", "status"],
            &["/usr/bin/sudo", "-u", "root", "git", "status"],
        ] {
            assert_eq!(stripped(argv), words(&["git", "status"]), "{argv:?}");
        }
    }

    #[test]
    fn strip_stops_at_a_word_that_is_not_a_prefix() {
        for argv in [&["1X=2", "git"][..], &["=x", "git"], &["a-b=1", "git"]] {
            assert_eq!(stripped(argv), words(argv), "{argv:?}");
        }
    }

    #[test]
    fn strip_can_consume_everything() {
        for argv in [
            &[][..],
            &["env"],
            &["rtk", "proxy"],
            &["sudo", "-u"],
            &["env", "-u"],
        ] {
            assert!(stripped(argv).is_empty(), "{argv:?}");
        }
    }
}
