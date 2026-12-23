//! Shell text as the container rule reads it: command lists, pipelines and words with the command
//! substitutions and variables inside them. [`super::segments`] flattens all of that away, and gives
//! up on an apostrophe in a comment or a heredoc.
//!
//! The reader never fails: text a shell would reject is read as far as it goes.

/// How deep substitutions, groups and `${...}` may nest; the text past that is not read, so a
/// hostile command cannot overflow the stack, which would end the guard without an answer.
const MAX_DEPTH: usize = 32;

/// Pipelines in the order they run.
pub(super) type List = Vec<Vec<Stage>>;

/// One command of a pipeline.
#[derive(Debug, Default)]
pub(super) struct Stage {
    pub(super) words: Vec<Word>,
    /// What standard input is redirected from: the word after `<` or `<<<`.
    pub(super) inputs: Vec<Word>,
    /// The heredoc bodies on standard input.
    pub(super) bodies: Vec<String>,
    /// The list of a `( ... )` group.
    pub(super) group: Option<List>,
}

/// One word: quotes removed, expansions kept as written.
#[derive(Debug, Default)]
pub(super) struct Word {
    pub(super) text: String,
    /// The lists of `$(...)`, backticks, `<(...)` and `>(...)` in it.
    pub(super) subs: Vec<List>,
    /// The names of the variables it expands.
    pub(super) vars: Vec<String>,
    quoted: bool,
}

/// The commands of `text`.
pub(super) fn parse(text: &str) -> List {
    nested(text, 0)
}

fn nested(text: &str, depth: usize) -> List {
    let chars: Vec<char> = text.chars().collect();
    let mut reader = Reader::new(&chars, depth);
    let mut list = List::new();
    // A `)` with no partner, as in a `case` pattern, ends one list and not the text.
    while reader.at < chars.len() {
        list.extend(reader.list());
    }
    list
}

struct Reader<'a> {
    chars: &'a [char],
    at: usize,
    depth: usize,
    /// Where the line that opened a heredoc ends, and where the text goes on after the bodies.
    heredoc: Option<(usize, usize)>,
}

fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r')
}

impl<'a> Reader<'a> {
    fn new(chars: &'a [char], depth: usize) -> Self {
        Self {
            chars,
            at: 0,
            depth,
            heredoc: None,
        }
    }

    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.at + ahead).copied()
    }

    /// Takes one character; the end of a heredoc's line jumps over the bodies.
    fn next(&mut self) -> Option<char> {
        let c = self.peek(0)?;
        self.at += 1;
        if let Some((line, after)) = self.heredoc
            && self.at >= line
        {
            self.at = after.max(self.at);
            self.heredoc = None;
        }
        Some(c)
    }

    fn eat(&mut self, want: char) -> bool {
        let found = self.peek(0) == Some(want);
        if found {
            self.next();
        }
        found
    }

    fn skip_while(&mut self, wanted: impl Fn(char) -> bool) {
        while self.peek(0).is_some_and(&wanted) {
            self.next();
        }
    }

    /// Runs `read` one level deeper, or drops the rest of the text at [`MAX_DEPTH`].
    fn deeper<T: Default>(&mut self, read: impl FnOnce(&mut Self) -> T) -> T {
        if self.depth >= MAX_DEPTH {
            self.at = self.chars.len();
            return T::default();
        }
        self.depth += 1;
        let read = read(self);
        self.depth -= 1;
        read
    }

    /// The commands up to a `)` that closes this list, or the end.
    fn list(&mut self) -> List {
        self.deeper(Self::commands)
    }

    fn commands(&mut self) -> List {
        let mut list = List::new();
        let mut pipe = Vec::new();
        let mut stage = Stage::default();
        while let Some(c) = self.peek(0) {
            match c {
                c if is_blank(c) => {
                    self.next();
                }
                '\\' if self.peek(1) == Some('\n') => {
                    self.next();
                    self.next();
                }
                '#' => self.skip_while(|c| c != '\n'),
                ')' => {
                    self.next();
                    break;
                }
                '(' => {
                    self.next();
                    // `name()` ends here, so the body's first word is read as a command. A group
                    // after `|` keeps its pipeline, or its input would be lost.
                    if !stage.is_empty() {
                        end(&mut stage, &mut pipe, &mut list);
                    }
                    stage.group = Some(self.list());
                }
                '&' if self.peek(1) == Some('>') => {
                    self.next();
                }
                '|' if self.peek(1) != Some('|') => {
                    self.next();
                    self.eat('&');
                    pipe.push(std::mem::take(&mut stage));
                }
                // A line that ends in `|` goes on in the next one.
                '\n' if stage.is_empty() => {
                    self.next();
                }
                ';' | '&' | '|' | '\n' => {
                    self.next();
                    self.eat('|');
                    end(&mut stage, &mut pipe, &mut list);
                }
                '<' | '>' => self.redirect(&mut stage),
                _ => {
                    let word = self.word();
                    stage.words.push(word);
                }
            }
        }
        end(&mut stage, &mut pipe, &mut list);
        list
    }

    /// A redirection or a process substitution, from its `<` or `>`.
    fn redirect(&mut self, stage: &mut Stage) {
        let input = self.next() == Some('<');
        if self.eat('(') {
            stage.words.push(self.substituted());
            return;
        }
        if input && self.eat('<') && !self.eat('<') {
            let tabs = self.eat('-');
            self.skip_while(is_blank);
            let delimiter = self.word();
            let body = self.body(&delimiter.text, tabs);
            if !delimiter.quoted {
                stage.inputs.push(expanded(&body, self.depth));
            }
            stage.bodies.push(body.into_iter().collect());
            return;
        }
        self.skip_while(|c| matches!(c, '>' | '&' | '|'));
        self.skip_while(is_blank);
        let target = if self.peek(0) == Some('<') && self.peek(1) == Some('(') {
            self.next();
            self.next();
            self.substituted()
        } else {
            self.word()
        };
        if input {
            stage.inputs.push(target);
        }
    }

    fn substituted(&mut self) -> Word {
        Word {
            subs: vec![self.list()],
            ..Word::default()
        }
    }

    /// The heredoc body that ends at a line equal to `delimiter`.
    fn body(&mut self, delimiter: &str, tabs: bool) -> Vec<char> {
        let end_of_line = |from: usize| {
            self.chars
                .iter()
                .skip(from)
                .position(|&c| c == '\n')
                .map_or(self.chars.len(), |length| from + length + 1)
        };
        let (line, start) = self.heredoc.unwrap_or_else(|| {
            let line = end_of_line(self.at);
            (line, line)
        });
        let mut at = start;
        let mut last = start;
        while at < self.chars.len() {
            last = at;
            at = end_of_line(at);
            let text: String = self
                .chars
                .get(last..at)
                .unwrap_or_default()
                .iter()
                .collect();
            let text = text.trim_end_matches(['\n', '\r']);
            if delimiter
                == if tabs {
                    text.trim_start_matches('\t')
                } else {
                    text
                }
            {
                break;
            }
            last = at;
        }
        self.heredoc = Some((line, at));
        self.chars.get(start..last).unwrap_or_default().to_vec()
    }

    fn word(&mut self) -> Word {
        let mut word = Word::default();
        while let Some(c) = self.peek(0) {
            match c {
                '(' if word.text.ends_with('=') => {
                    self.next();
                    self.deeper(|reader| reader.array(&mut word));
                }
                c if is_blank(c) || "\n;&|<>()".contains(c) => break,
                '\\' => {
                    self.next();
                    word.quoted = true;
                    word.text.extend(self.next().filter(|&c| c != '\n'));
                }
                '\'' => self.single(&mut word, false),
                '$' if self.peek(1) == Some('\'') => {
                    self.next();
                    self.single(&mut word, true);
                }
                '"' => {
                    self.next();
                    word.quoted = true;
                    self.double(&mut word, Some('"'));
                }
                '$' | '`' => self.deeper(|reader| reader.expansion(&mut word)),
                _ => word.text.extend(self.next()),
            }
        }
        word
    }

    /// The words of `name=( ... )`: what they expand counts, but they are not commands.
    fn array(&mut self, word: &mut Word) {
        while let Some(c) = self.peek(0) {
            if c == ')' {
                self.next();
                break;
            }
            if is_blank(c) || "\n;&|<>(".contains(c) {
                self.next();
            } else {
                let item = self.word();
                word.subs.extend(item.subs);
                word.vars.extend(item.vars);
            }
        }
    }

    /// A single-quoted text from its opening quote; `escapes` for the `$'...'` form.
    fn single(&mut self, word: &mut Word, escapes: bool) {
        self.next();
        word.quoted = true;
        while let Some(c) = self.next() {
            match c {
                '\'' => break,
                '\\' if escapes => word.text.extend(self.next()),
                _ => word.text.push(c),
            }
        }
    }

    /// Double-quoted text up to `close`, or to the end for a heredoc body.
    fn double(&mut self, word: &mut Word, close: Option<char>) {
        while let Some(c) = self.peek(0) {
            match c {
                c if Some(c) == close => {
                    self.next();
                    break;
                }
                '\\' => {
                    self.next();
                    match self.next() {
                        Some('\n') | None => {}
                        Some(c) => {
                            if !matches!(c, '$' | '`' | '"' | '\\') {
                                word.text.push('\\');
                            }
                            word.text.push(c);
                        }
                    }
                }
                '$' | '`' => self.deeper(|reader| reader.expansion(word)),
                _ => word.text.extend(self.next()),
            }
        }
    }

    /// A `$` or backtick expansion; its source text stays in the word.
    fn expansion(&mut self, word: &mut Word) {
        let start = self.at;
        if self.next() == Some('`') {
            let body = self.backticks();
            word.subs.push(nested(&body, self.depth));
        } else if self.eat('(') {
            if self.eat('(') {
                self.arithmetic();
            } else {
                word.subs.push(self.list());
            }
        } else if self.eat('{') {
            // `${#ids[@]}` is a count, not the ids.
            if !self.eat('#') {
                self.eat('!');
                word.vars.push(self.name());
            }
            let mut inner = Word::default();
            self.double(&mut inner, Some('}'));
            word.subs.extend(inner.subs);
            word.vars.extend(inner.vars);
        } else {
            word.vars.push(self.name());
        }
        word.text
            .extend(self.chars.get(start..self.at).unwrap_or_default());
    }

    fn name(&mut self) -> String {
        let start = self.at;
        self.skip_while(is_name);
        self.chars
            .get(start..self.at)
            .unwrap_or_default()
            .iter()
            .collect()
    }

    /// The command between backticks, one level of `\` removed.
    fn backticks(&mut self) -> String {
        let mut body = String::new();
        while let Some(c) = self.next() {
            match c {
                '`' => break,
                '\\' => {
                    if !matches!(self.peek(0), Some('`' | '$' | '\\')) {
                        body.push(c);
                    }
                    body.extend(self.next());
                }
                _ => body.push(c),
            }
        }
        body
    }

    /// Skips `$(( ... ))`, where `<<` is a shift and no heredoc.
    fn arithmetic(&mut self) {
        let mut open = 2_usize;
        while open > 0 {
            match self.next() {
                Some('(') => open += 1,
                Some(')') => open -= 1,
                Some(_) => {}
                None => break,
            }
        }
    }
}

impl Stage {
    fn is_empty(&self) -> bool {
        self.words.is_empty() && self.group.is_none() && self.inputs.is_empty()
    }
}

/// Ends the pipeline in progress.
fn end(stage: &mut Stage, pipe: &mut Vec<Stage>, list: &mut List) {
    if !stage.is_empty() {
        pipe.push(std::mem::take(stage));
    }
    if !pipe.is_empty() {
        list.push(std::mem::take(pipe));
    }
}

/// The body of an unquoted heredoc as a word: the shell runs the expansions in it.
fn expanded(body: &[char], depth: usize) -> Word {
    let mut word = Word::default();
    Reader::new(body, depth).double(&mut word, None);
    word
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `list` as text: words by spaces, stages by `|`, pipelines by `;`, substitutions in `<>`.
    fn show(list: &List) -> String {
        let word = |w: &Word| {
            let subs: Vec<String> = w
                .subs
                .iter()
                .map(|sub| format!("<{}>", show(sub)))
                .collect();
            w.text.clone() + &subs.concat()
        };
        let stage = |s: &Stage| {
            let group = s.group.iter().map(|group| format!("({})", show(group)));
            let words = s.words.iter().map(word);
            let inputs = s.inputs.iter().map(|w| format!("in:{}", word(w)));
            let parts: Vec<String> = group.chain(words).chain(inputs).collect();
            parts.join(" ")
        };
        let pipe = |p: &Vec<Stage>| p.iter().map(stage).collect::<Vec<_>>().join(" | ");
        list.iter().map(pipe).collect::<Vec<_>>().join(" ; ")
    }

    #[test]
    fn text_is_read_as_a_shell_reads_it() {
        for (text, want) in [
            ("a b; c && d || e & f\ng", "a b ; c ; d ; e ; f ; g"),
            ("a | b |& c", "a | b | c"),
            ("a |\n b", "a | b"),
            ("a \\\n b", "a b"),
            ("a # it's\nb#c", "a ; b#c"),
            ("a 'x y' \"z w\" $'it\\'s'", "a x y z w it's"),
            ("a >o 2>&1 &>p b <i", "a 2 b in:i"),
            ("a $(b | c) d", "a $(b | c)<b | c> d"),
            ("a \"x$(b \"c d\")\"", "a x$(b \"c d\")<b c d>"),
            ("a `b \\`c\\``", "a `b \\`c\\``<b `c`<c>>"),
            ("a < <(b)", "a in:<b>"),
            ("a <(b) <<< c", "a <b> in:c"),
            ("(a; b) | c", "(a ; b) | c"),
            ("a | (b; c)", "a | (b ; c)"),
            ("f() { a; }", "f ; () { a ; }"),
            ("x=(a $(b))", "x=<b>"),
            ("a $((1 << 2)) b", "a $((1 << 2)) b"),
            ("a ${x:-$(b)}", "a ${x:-$(b)}<b>"),
            ("x) a;; esac", "x ; a ; esac"),
        ] {
            assert_eq!(show(&parse(text)), want, "{text:?}");
        }
    }

    #[test]
    fn a_heredoc_body_is_data_and_only_an_unquoted_one_expands() {
        for (text, want) in [
            ("a <<'E' | b\nit's $(c)\nE\nd", "a | b ; d"),
            ("a <<E\nit's $(c)\nE\nd", "a in:it's $(c)\n<c> ; d"),
            ("a <<-'E'\n\tx\n\tE\nd", "a ; d"),
            ("a <<'E' <<'F'\nx\nE\ny\nF\nd", "a ; d"),
            (
                "a \"$(b <<'E'\n) it's\nE\n)\" c",
                "a $(b <<'E'\n) it's\nE\n)<b> c",
            ),
        ] {
            assert_eq!(show(&parse(text)), want, "{text:?}");
        }
        let list = parse("a <<'E' <<'F'\nx\nE\ny\nF\n");
        let bodies: Vec<&String> = list.iter().flatten().flat_map(|s| &s.bodies).collect();
        assert_eq!(bodies, ["x\n", "y\n"]);
    }

    #[test]
    fn a_word_lists_the_variables_it_expands() {
        let list = parse("a $x \"${y[@]}\" '$z' \\$w ${#n[@]} ${v:-$u}");
        let vars: Vec<&String> = list
            .iter()
            .flatten()
            .flat_map(|s| s.words.iter().flat_map(|w| &w.vars))
            .collect();
        assert_eq!(vars, ["x", "y", "v", "u"]);
    }
}
