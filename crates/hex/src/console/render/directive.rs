//! The directive layer: finds every directive in a record and validates it
//! against the manifest.
//!
//! A leaf is a fenced block ```` ```hex-<name> {attrs} ````, a container is
//! `:::name{attrs}` from comrak's `block_directive`. Inside the braces the
//! one `attrs` grammar of directives and fence info strings applies: `#id`
//! and `key=value` tokens, a value bare or double-quoted.
//!
//! The manifest's `leaf` and `fenced` forms are both written as the fenced
//! block: no parser reads a leaf from running text, so a fence stays
//! accepted for either.

use std::collections::BTreeSet;

use comrak::nodes::{Node, NodeValue};
use comrak::{Arena, Options, parse_document};
use hex_ui::{Attr, AttrType, Directive, Form, Manifest};

use super::super::model::{Finding, FindingClass};
use super::rules::Rule;
use super::rules::grammar::{
    self, ATTR_RANGE, BODY_LINE_DUP, MAX_DEPTH, NESTING_DEPTH, PLACEMENT, RESERVED_ID,
};

const MAX_ATTRS: usize = 16;
const MAX_VALUE_CHARS: usize = 512;
const MAX_NAME_CHARS: usize = 32;
const MAX_ID_CHARS: usize = 64;

/// Parsed attribute tokens of one directive.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Attrs {
    /// `(key, value)` in source order; `#id` is the key `id`.
    pub(super) pairs: Vec<(String, String)>,
    /// Tokens of the `.class` form, which the grammar forbids.
    dotted: Vec<String>,
    /// Number of tokens, for the 16-attribute limit.
    tokens: usize,
}

/// One directive found in a record.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Found {
    pub(super) line: u32,
    form: Form,
    pub(super) name: String,
    /// `Err` holds the reason the attribute list does not parse.
    pub(super) attrs: Result<Attrs, &'static str>,
    /// The parent node is a `choice` container.
    parent_is_choice: bool,
    /// Containers from the root down to this one, itself included.
    depth: usize,
    /// Colons of this container's opener; 0 for a fence.
    colons: usize,
    /// Colons of the nearest container above this directive.
    parent_colons: Option<usize>,
    /// Attributes the body lines `<Name>: <value>` at the top of the body set.
    body_names: Vec<String>,
    /// Direct children that are fences or paragraphs.
    children: usize,
}

/// What a record's directives have claimed so far.
#[derive(Default)]
struct Seen {
    ids: BTreeSet<String>,
    /// Ids of the record's `choice` containers.
    choices: BTreeSet<String>,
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

    /// A bare or a double-quoted value; a quote takes `\"` and `\\` escapes.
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

/// Parses the `{...}` of an attribute list; the cursor sits on `{`.
fn parse_braces(p: &mut Cursor<'_>) -> Result<Attrs, &'static str> {
    const BAD: &str = "an attribute does not follow the `#id` or `key=value` form";
    let mut attrs = Attrs::default();
    p.eat('{');
    loop {
        p.skip_blanks();
        if p.eat('}') {
            return Ok(attrs);
        }
        attrs.tokens += 1;
        if p.eat('#') {
            let id = p.ident(MAX_ID_CHARS).ok_or(BAD)?;
            attrs.pairs.push(("id".to_owned(), id));
        } else if p.peek() == Some('.') {
            let dotted = p.take_while(|c| !matches!(c, ' ' | '\t' | '}'));
            attrs.dotted.push(dotted);
        } else {
            let key = p.ident(MAX_NAME_CHARS).ok_or(BAD)?;
            if !p.eat('=') {
                return Err(BAD);
            }
            let value = p.value().ok_or(BAD)?;
            attrs.pairs.push((key, value));
        }
        if !p.at_token_end() {
            return Err(BAD);
        }
    }
}

/// Parses `[ws] [{attrs}] [ws]` up to the end of `rest`.
fn parse_attrs(rest: &str) -> Result<Attrs, &'static str> {
    let chars: Vec<char> = rest.trim().chars().collect();
    let mut p = Cursor {
        chars: &chars,
        at: 0,
    };
    let attrs = if p.peek() == Some('{') {
        parse_braces(&mut p)?
    } else {
        Attrs::default()
    };
    p.skip_blanks();
    if p.peek().is_some() {
        return Err("text follows the directive name that is not an attribute list");
    }
    Ok(attrs)
}

/// The text after a container's `[label]`, which sits right after the name;
/// `rest` itself when there is none. `[` and `]` nest and `\` escapes one.
fn after_label(rest: &str) -> Result<&str, &'static str> {
    let Some(inner) = rest.strip_prefix('[') else {
        return Ok(rest);
    };
    let (mut depth, mut escaped) = (1_u32, false);
    for (at, c) in inner.char_indices() {
        match (escaped, c) {
            (true, _) => escaped = false,
            (false, '\\') => escaped = true,
            (false, '[') => depth += 1,
            (false, ']') => {
                depth -= 1;
                if depth == 0 {
                    return inner.get(at + 1..).ok_or("the `[label]` is cut short");
                }
            }
            _ => {}
        }
    }
    Err("the `[label]` after the directive name is not closed")
}

/// A `[label]` after the name is the attribute `label`, for a
/// directive that has one and has no `label=` already.
fn with_bracket_label(mut attrs: Attrs, name: &str, rest: &str) -> Attrs {
    let label = rest.strip_prefix('[').and_then(|inner| {
        let tail = after_label(rest).ok()?;
        inner.get(..inner.len().checked_sub(tail.len() + 1)?)
    });
    let takes_label = hex_ui::manifest().is_ok_and(|m| {
        m.directives
            .iter()
            .any(|d| d.name == name && d.attrs.iter().any(|a| a.name == "label"))
    });
    if let (Some(label), true) = (label, takes_label)
        && !attrs.pairs.iter().any(|(key, _)| key == "label")
    {
        attrs
            .pairs
            .push(("label".to_owned(), label.replace("\\]", "]")));
    }
    attrs
}

/// Parses a fence info string: `lang {attrs}`, `{attrs}` alone, or `lang`.
pub(super) fn parse_info(info: &str) -> Result<(Option<&str>, Attrs), &'static str> {
    let info = info.trim();
    let end = info
        .find(|c: char| c.is_whitespace() || c == '{')
        .unwrap_or(info.len());
    let (lang, rest) = info.split_at(end);
    Ok(((!lang.is_empty()).then_some(lang), parse_attrs(rest)?))
}

/// The info string of the fence opened on `raw`, read from the source because
/// comrak unescapes its own copy.
pub(super) fn fence_info(raw: &str) -> Option<&str> {
    let at = raw.find(['`', '~'])?;
    let marker = raw.as_bytes().get(at).copied()?;
    let run = raw
        .as_bytes()
        .iter()
        .skip(at)
        .take_while(|b| **b == marker)
        .count();
    raw.get(at + run..).map(str::trim)
}

/// Splits `name rest` where `name` is the name production of the grammar.
fn split_name(text: &str) -> Option<(&str, &str)> {
    let end = text
        .find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
        .unwrap_or(text.len());
    let (name, rest) = text.split_at(end);
    let valid = name.starts_with(|c: char| c.is_ascii_lowercase()) && name.len() <= MAX_NAME_CHARS;
    valid.then_some((name, rest))
}

fn line_of(node: Node<'_>) -> u32 {
    u32::try_from(node.data().sourcepos.start.line).unwrap_or(u32::MAX)
}

/// The text a paragraph or heading shows, one `\n` per source line; code and
/// raw HTML become `\0` so a directive-looking span inside them never matches.
fn inline_text(node: Node<'_>) -> String {
    let mut text = String::new();
    for child in node.descendants().skip(1) {
        match &child.data().value {
            NodeValue::Text(t) => text.push_str(t),
            NodeValue::SoftBreak | NodeValue::LineBreak => text.push('\n'),
            NodeValue::Code(_) | NodeValue::HtmlInline(_) => text.push('\0'),
            _ => {}
        }
    }
    text
}

/// Every `:name[` or `:name{` in running text, one or two colons, as names.
fn inline_directives(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut names = Vec::new();
    for (i, c) in chars.iter().enumerate() {
        let prev = i.checked_sub(1).and_then(|k| chars.get(k)).copied();
        if *c != ':' || prev.is_some_and(|p| p == ':' || p == '\\' || p.is_alphanumeric()) {
            continue;
        }
        let from = chars.get(i + 1..).unwrap_or_default();
        let skip = usize::from(from.first() == Some(&':'));
        let name: String = from
            .iter()
            .skip(skip)
            .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || **c == '-')
            .collect();
        let after = from.get(skip + name.chars().count()).copied();
        if name.starts_with(|c: char| c.is_ascii_lowercase()) && matches!(after, Some('[' | '{')) {
            names.push(name);
        }
    }
    names
}

/// The explicit `{#id}` that ends a heading's text, if any.
pub(super) fn heading_id(text: &str) -> Option<&str> {
    let body = text.trim_end().strip_suffix('}')?;
    let id = body.get(body.rfind("{#")? + 2..)?;
    let mut chars = id.chars();
    let valid = chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    valid.then_some(id)
}

fn container_name(info: &str) -> &str {
    split_name(info.trim_start()).map_or("", |(name, _)| name)
}

/// The directive a node declares, if it declares one.
pub(super) fn found_at(node: Node<'_>, lines: &[&str]) -> Option<Found> {
    let ast = node.data();
    let form = match &ast.value {
        NodeValue::BlockDirective(_) => Form::Container,
        NodeValue::CodeBlock(cb) if cb.fenced && cb.info.trim().starts_with("hex-") => Form::Fenced,
        _ => return None,
    };
    // comrak unescapes an info string, which would eat the `\"` of a quoted value.
    let raw = lines.get(ast.sourcepos.start.line.checked_sub(1)?)?;
    let text = if form == Form::Container {
        raw.split_once(":::")?.1.trim_start_matches(':')
    } else {
        raw.split_once("hex-")?.1
    };
    let (name, rest) = split_name(text.trim_start())?;
    let parent_is_choice = node.parent().is_some_and(|p| {
        matches!(&p.data().value, NodeValue::BlockDirective(bd) if container_name(&bd.info) == "choice")
    });
    let colons_of = |n: Node<'_>| match &n.data().value {
        NodeValue::BlockDirective(bd) => Some(bd.fence_length),
        _ => None,
    };
    let container = form == Form::Container;
    Some(Found {
        line: line_of(node),
        form,
        name: name.to_owned(),
        attrs: if container {
            after_label(rest)
                .and_then(parse_attrs)
                .map(|attrs| with_bracket_label(attrs, name, rest))
        } else {
            parse_attrs(rest)
        },
        parent_is_choice,
        depth: node
            .ancestors()
            .filter(|a| matches!(a.data().value, NodeValue::BlockDirective(_)))
            .count(),
        colons: colons_of(node).unwrap_or(0),
        parent_colons: node.ancestors().skip(1).find_map(colons_of),
        body_names: if container {
            body_names(node)
        } else {
            Vec::new()
        },
        children: node
            .children()
            .filter(|c| {
                matches!(
                    c.data().value,
                    NodeValue::CodeBlock(_) | NodeValue::Paragraph
                )
            })
            .count(),
    })
}

/// The attributes the top of a container's body sets: consecutive lines of
/// its first paragraph that read `<Name>: <value>`.
fn body_names(node: Node<'_>) -> Vec<String> {
    let Some(first) = node
        .first_child()
        .filter(|c| matches!(c.data().value, NodeValue::Paragraph))
    else {
        return Vec::new();
    };
    inline_text(first)
        .lines()
        .map_while(grammar::body_line)
        .collect()
}

fn push(out: &mut Vec<Finding>, f: &Found, class: FindingClass, message: String) {
    out.push(Finding::new(f.line, f.name.clone(), class, message));
}

fn push_rule(out: &mut Vec<Finding>, f: &Found, rule: &Rule, message: String) {
    out.push(rule.finding(f.line, &f.name, message));
}

/// `Some(reason)` when `value` is not a valid value of `attr`.
fn type_fault(attr: &Attr, value: &str) -> Option<String> {
    let fault = value_need(attr, value)?;
    Some(format!(
        "`{}` of `{{name}}` must be {fault}, not `{value}`.",
        attr.name
    ))
}

/// What `attr` needs when `value` is not its type: the one check directives and fences share.
/// A string has no type to fail and an int is only checked to parse; ranges are the caller's.
pub(super) fn value_need(attr: &Attr, value: &str) -> Option<String> {
    let token = |extra: &str| {
        value.starts_with(|c: char| c.is_ascii_alphanumeric())
            && value
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
    };
    match attr.ty {
        AttrType::String => None,
        AttrType::Enum => (!attr.values.iter().any(|v| v == value))
            .then(|| format!("one of {}", attr.values.join(", "))),
        AttrType::Bool => (!matches!(value, "true" | "false")).then(|| "true or false".to_owned()),
        AttrType::Int => value
            .parse::<i64>()
            .is_err()
            .then(|| "a whole number".to_owned()),
        AttrType::Id => {
            let mut chars = value.chars();
            let ok = chars.next().is_some_and(|c| c.is_ascii_lowercase())
                && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
                && value.len() <= MAX_ID_CHARS;
            (!ok).then(|| "an id of lowercase letters, digits and `-`".to_owned())
        }
        AttrType::StepRef => (!token("._-")).then(|| "a step reference such as `P1.1`".to_owned()),
        AttrType::QueueRef => (!token("._:-")).then(|| "a queue item reference".to_owned()),
        AttrType::RecordRef => value.trim().is_empty().then(|| "a record path".to_owned()),
    }
}

fn forbidden_key(key: &str) -> bool {
    matches!(key, "class" | "style") || key.starts_with("on")
}

/// Validates one found directive against the manifest.
fn check(f: &Found, manifest: &Manifest, seen: &mut Seen, out: &mut Vec<Finding>) {
    let Some(def) = manifest.directives.iter().find(|d| d.name == f.name) else {
        let message = format!("`{}` is not a directive of the console.", f.name);
        return push(out, f, FindingClass::UnknownDirective, message);
    };
    let written_container = f.form == Form::Container;
    if !def
        .forms
        .iter()
        .any(|form| (*form == Form::Container) == written_container)
    {
        let way = if def.form == Form::Container {
            format!("a container, written `:::{}`", f.name)
        } else {
            format!("a fenced block, written ```` ```hex-{} ````", f.name)
        };
        let message = format!("`{}` is {way}.", f.name);
        return push(out, f, FindingClass::Misplaced, message);
    }
    if written_container {
        check_nesting(f, out);
    }
    if f.name == "option" && !f.parent_is_choice {
        let message = "`option` stands only directly inside a `choice` container.".to_owned();
        push_rule(out, f, &PLACEMENT, message);
    }
    let attrs = match &f.attrs {
        Ok(attrs) => attrs,
        Err(reason) => {
            let message = format!("The attributes of `{}` do not parse: {reason}.", f.name);
            return push(out, f, FindingClass::BadType, message);
        }
    };
    if attrs.tokens > MAX_ATTRS {
        let message = format!("`{}` has more than {MAX_ATTRS} attributes.", f.name);
        return push(out, f, FindingClass::UnknownAttribute, message);
    }
    check_attrs(f, def, attrs, seen, out);
}

/// Containers nest at most [`MAX_DEPTH`] deep, each with fewer colons than the
/// one around it.
fn check_nesting(f: &Found, out: &mut Vec<Finding>) {
    if f.depth > MAX_DEPTH {
        let message = format!(
            "`{}` sits {} containers deep; the limit is {MAX_DEPTH}.",
            f.name, f.depth
        );
        push_rule(out, f, &NESTING_DEPTH, message);
    }
    if let Some(parent) = f.parent_colons.filter(|parent| f.colons >= *parent) {
        let message = format!(
            "`{}` opens with {} colons inside a container of {parent}; use fewer.",
            f.name, f.colons
        );
        push_rule(out, f, &NESTING_DEPTH, message);
    }
}

/// Whether the body-line form of `name` is open to `def`: a string attribute
/// other than `id` and `label`.
fn body_settable(def: &Directive, name: &str) -> bool {
    !matches!(name, "id" | "label")
        && def
            .attrs
            .iter()
            .any(|a| a.name == name && a.ty == AttrType::String)
}

fn check_attrs(f: &Found, def: &Directive, attrs: &Attrs, seen: &mut Seen, out: &mut Vec<Finding>) {
    let body: Vec<&String> = f
        .body_names
        .iter()
        .filter(|n| body_settable(def, n))
        .collect();
    for dotted in &attrs.dotted {
        let message = format!(
            "`{dotted}` on `{}` is a class, which is not allowed.",
            f.name
        );
        push(out, f, FindingClass::ForbiddenKey, message);
    }
    let mut keys = BTreeSet::new();
    for (key, value) in &attrs.pairs {
        // Lookups take the first value, so a second one would be ignored without a word.
        if !keys.insert(key.as_str()) {
            let message = format!("`{key}` is written twice on `{}`; write it once.", f.name);
            push(out, f, FindingClass::BadType, message);
            continue;
        }
        if forbidden_key(key) {
            let message = format!("`{key}` on `{}` is not allowed.", f.name);
            push(out, f, FindingClass::ForbiddenKey, message);
        } else if let Some(attr) = def.attrs.iter().find(|a| a.name == *key) {
            check_value(f, attr, value, seen, out);
            if body.iter().any(|name| **name == *key) {
                let message = format!(
                    "`{key}` of `{}` is set twice: in the braces and as the body line `{}:`.",
                    f.name,
                    capitalised(key)
                );
                push_rule(out, f, &BODY_LINE_DUP, message);
            }
        } else {
            let message = format!("`{}` has no attribute `{key}`.", f.name);
            push(out, f, FindingClass::UnknownAttribute, message);
        }
    }
    for attr in def.attrs.iter().filter(|a| a.required) {
        let given = attrs.pairs.iter().any(|(key, _)| *key == attr.name)
            || body.iter().any(|name| **name == attr.name);
        if !given {
            let message = format!("`{}` needs the attribute `{}`.", f.name, attr.name);
            push(out, f, FindingClass::MissingAttribute, message);
        }
    }
    if f.name == "compare"
        && let Some((_, base)) = attrs.pairs.iter().find(|(key, _)| key == "base")
        && base.parse::<usize>().is_ok_and(|n| n > f.children)
    {
        let message = format!(
            "`base` of `compare` must be from 1 to its {} children, not `{base}`.",
            f.children
        );
        push_rule(out, f, &ATTR_RANGE, message);
    }
}

fn capitalised(name: &str) -> String {
    let mut chars = name.chars();
    chars.next().map_or_else(String::new, |c| {
        c.to_ascii_uppercase().to_string() + chars.as_str()
    })
}

fn check_value(f: &Found, attr: &Attr, value: &str, seen: &mut Seen, out: &mut Vec<Finding>) {
    if value.chars().count() > MAX_VALUE_CHARS {
        let message = format!(
            "`{}` of `{}` is over {MAX_VALUE_CHARS} characters.",
            attr.name, f.name
        );
        return push(out, f, FindingClass::BadType, message);
    }
    if f.name == "choice" && attr.name == "layout" {
        // `auto` is the old name of `explore`; `compare` is a toggle, not a layout.
        match value {
            "auto" => return,
            "compare" => {
                let message = "`layout` of `choice` is `explore` or `stack`; Compare is a toggle in the explorer, not a layout.".to_owned();
                return push_rule(out, f, &ATTR_RANGE, message);
            }
            _ => {}
        }
    }
    if let Some(message) = type_fault(attr, value) {
        let message = message.replace("{name}", &f.name);
        return push(out, f, FindingClass::BadType, message);
    }
    match attr.ty {
        AttrType::Int => {
            if let Some(range) = grammar::range_fault(attr, value) {
                let message = format!(
                    "`{}` of `{}` must be {range}, not `{value}`.",
                    attr.name, f.name
                );
                push_rule(out, f, &ATTR_RANGE, message);
            }
        }
        AttrType::String => {
            if let Some((rule, message)) = grammar::value_fault(&f.name, &attr.name, value) {
                push_rule(out, f, &rule, message);
            }
        }
        AttrType::Id => check_id(f, value, seen, out),
        _ => {}
    }
}

fn check_id(f: &Found, value: &str, seen: &mut Seen, out: &mut Vec<Finding>) {
    if let Some(reason) = grammar::reserved_fault(value, &seen.choices) {
        let message = format!("The id `{value}` {reason}.");
        push_rule(out, f, &RESERVED_ID, message);
    } else if !seen.ids.insert(value.to_owned()) {
        let message = format!("The id `{value}` is already used in this record.");
        push(out, f, FindingClass::DuplicateId, message);
    }
}

/// Prose findings: inline directives and reserved heading ids.
fn check_text(node: Node<'_>, choices: &BTreeSet<String>, out: &mut Vec<Finding>) {
    let heading = matches!(node.data().value, NodeValue::Heading(_));
    let text = inline_text(node);
    let start = line_of(node);
    if heading
        && let Some(id) = heading_id(&text)
        && let Some(reason) = grammar::reserved_fault(id, choices)
    {
        let message = format!("The heading id `{id}` {reason}.");
        out.push(RESERVED_ID.finding(start, "heading", message));
    }
    for (offset, line) in (0_u32..).zip(text.split('\n')) {
        for name in inline_directives(line) {
            let message = format!("`:{name}` in running text stays literal; use a block.");
            let at = start.saturating_add(offset);
            out.push(Finding::new(
                at,
                name,
                FindingClass::InlineDirective,
                message,
            ));
        }
    }
}

/// The reserved-id finding of a plain fence's authored `id`, if it has one.
fn check_fence(node: Node<'_>, lines: &[&str], choices: &BTreeSet<String>, out: &mut Vec<Finding>) {
    let NodeValue::CodeBlock(cb) = &node.data().value else {
        return;
    };
    let raw = node
        .data()
        .sourcepos
        .start
        .line
        .checked_sub(1)
        .and_then(|at| lines.get(at));
    let info = raw.and_then(|raw| fence_info(raw));
    if !cb.fenced || info.is_none_or(|info| info.starts_with("hex-")) {
        return;
    }
    // A bad attribute list is the fence rules' to report, not the id rule's.
    let Some(Ok((_, attrs))) = info.map(parse_info) else {
        return;
    };
    let id = attrs.pairs.iter().find(|(key, _)| key == "id");
    if let Some((_, id)) = id
        && let Some(reason) = grammar::reserved_fault(id, choices)
    {
        let message = format!("The id `{id}` {reason}.");
        out.push(RESERVED_ID.finding(line_of(node), "code", message));
    }
}

/// The options every parse of a record uses, so lint and render see one tree.
pub(super) fn options() -> Options<'static> {
    let mut options = Options::default();
    options.extension.block_directive = true;
    options.extension.table = true;
    options.extension.strikethrough = true;
    options.extension.tasklist = true;
    options.extension.autolink = true;
    options.extension.alerts = true;
    options
}

/// Every directive finding of the parsed record `root`, in line order.
pub(super) fn findings_in(root: Node<'_>, source: &str, record: Option<&str>) -> Vec<Finding> {
    let manifest = match hex_ui::manifest() {
        Ok(manifest) => manifest,
        Err(error) => {
            let message = format!("The component manifest is invalid: {error}.");
            return vec![Finding::new(
                1,
                "manifest",
                FindingClass::UnknownDirective,
                message,
            )];
        }
    };
    let lines: Vec<&str> = source.lines().collect();
    let mut seen = Seen::default();
    // The choice ids are known before the first check, since an option may name one further down.
    for found in root.descendants().filter_map(|node| found_at(node, &lines)) {
        let id = found.attrs.as_ref().ok().and_then(|attrs| {
            attrs
                .pairs
                .iter()
                .find(|(key, _)| key == "id")
                .map(|(_, id)| id)
        });
        if let (true, Some(id)) = (found.name == "choice" && found.form == Form::Container, id) {
            seen.choices.insert(id.clone());
        }
    }
    let mut out = Vec::new();
    for node in root.descendants() {
        if let Some(found) = found_at(node, &lines) {
            check(&found, manifest, &mut seen, &mut out);
        } else if matches!(
            node.data().value,
            NodeValue::Paragraph | NodeValue::Heading(_)
        ) {
            check_text(node, &seen.choices, &mut out);
        } else {
            check_fence(node, &lines, &seen.choices, &mut out);
            super::rules::code::check(node, &lines, &mut out);
        }
    }
    out.extend(grammar::review_header(source));
    out.extend(super::rules::blocks::findings(root, source));
    out.extend(super::rules::choice::findings(root, source));
    out.extend(super::rules::review::findings(root, source));
    out.extend(super::rules::slots::findings(root, source));
    out.extend(super::rules::derived::findings(root, source));
    out.extend(super::rules::hygiene::findings(source));
    out.extend(super::rules::diagram::findings(root, source, record));
    out.sort_by_key(|f| f.line);
    out
}

/// Every directive finding of `source`, in line order.
#[cfg(test)]
pub(super) fn findings(source: &str) -> Vec<Finding> {
    findings_for(source, None)
}

/// [`findings`] for a record whose repo-relative path is `record`.
pub(super) fn findings_for(source: &str, record: Option<&str>) -> Vec<Finding> {
    let arena = Arena::new();
    let root = parse_document(&arena, source, &options());
    findings_in(root, source, record)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOSTILE: &str = include_str!("../../../tests/fixtures/console/hostile/hostile.md");

    fn classes(source: &str) -> Vec<(u32, String, FindingClass)> {
        findings(source)
            .into_iter()
            .map(|f| (f.line, f.directive, f.class))
            .collect()
    }

    fn line(needle: &str) -> u32 {
        let index = HOSTILE.lines().position(|l| l.contains(needle));
        u32::try_from(index.map_or(0, |i| i + 1)).unwrap_or(0)
    }

    #[test]
    fn the_hostile_fixture_yields_exactly_its_eight_findings() {
        use FindingClass as C;
        let want = [
            (line("label=\"Duplicate id\""), "button", C::DuplicateId),
            (line("{#no-label}"), "button", C::MissingAttribute),
            (line("tone=explosive"), "button", C::BadType),
            (line("hex-nonesuch"), "nonesuch", C::UnknownDirective),
            (line("value=orphan"), "option", C::Misplaced),
            (line("hex-decision"), "decision", C::MissingAttribute),
            (line("colour=red"), "button", C::UnknownAttribute),
            (line(":::callout{kind=bogus}"), "callout", C::BadType),
        ];
        let got = classes(HOSTILE);
        let want: Vec<_> = want
            .into_iter()
            .map(|(l, d, c)| (l, d.to_owned(), c))
            .collect();
        assert_eq!(got, want);
        assert!(findings(HOSTILE).iter().all(|f| !f.message.is_empty()));
    }

    #[test]
    fn valid_leaves_and_containers_are_clean() {
        let source = "```hex-button {#approve label=\"Approve\" tone=primary}\n```\n\n\
:::callout{kind=warning title=\"Careful\"}\nBody.\n:::\n\n\
:::choice[Pick one?]{#pick submit=\"Send\"}\n```hex-option {value=a label=\"A\" recommended=true}\n```\n```hex-option {value=b label=\"B\"}\n```\n:::\n\n\
```hex-step {ref=P1.1}\n```\n\n```hex-dag {}\n```\n\n```hex-pill\n```\n";
        assert_eq!(findings(source), []);
    }

    #[test]
    fn leaves_in_lists_quotes_and_crlf_are_found() {
        for source in [
            "- item\n\n  ```hex-nonesuch\n  ```\n",
            "> ```hex-nonesuch\n> ```\n",
            "```hex-nonesuch\r\n```\r\n",
        ] {
            assert_eq!(classes(source).len(), 1, "{source:?}");
        }
    }

    #[test]
    fn directives_in_code_stay_literal() {
        let source =
            "````text\n```hex-nonesuch\n```\n````\n\nInline `:pill[a]{state=done}` code.\n";
        assert_eq!(findings(source), []);
    }

    #[test]
    fn an_inline_directive_is_reported_with_its_line() {
        let got = classes("one\nText with :pill[done]{state=done} inside.\n");
        assert_eq!(got, [(2, "pill".to_owned(), FindingClass::InlineDirective)]);
    }

    #[test]
    fn forbidden_keys_reserved_ids_and_limits() {
        use FindingClass as C;
        let many: String = (0..17)
            .map(|n| [" k", &n.to_string(), "=v"].concat())
            .collect();
        let long = "a".repeat(513);
        let cases = [
            (
                format!("```hex-pill {{{many}}}\n```\n"),
                C::UnknownAttribute,
            ),
            (
                format!("```hex-pill {{label=\"{long}\"}}\n```\n"),
                C::BadType,
            ),
            (
                "```hex-button {#b label=x class=wide}\n```\n".to_owned(),
                C::ForbiddenKey,
            ),
            (
                "```hex-button {#b label=x onclick=go}\n```\n".to_owned(),
                C::ForbiddenKey,
            ),
            (
                "```hex-button {#b label=x .wide}\n```\n".to_owned(),
                C::ForbiddenKey,
            ),
            (
                "```hex-button {#hx-chrome label=x}\n```\n".to_owned(),
                C::ReservedId,
            ),
            ("## Chrome {#hx-chrome}\n".to_owned(), C::ReservedId),
        ];
        for (source, class) in cases {
            let got: Vec<_> = findings(&source).into_iter().map(|f| f.class).collect();
            assert_eq!(got, [class], "{source}");
        }
    }

    #[test]
    fn a_quoted_value_keeps_its_escapes_and_bad_syntax_is_reported() {
        assert_eq!(
            findings("```hex-button {#say label=\"a \\\"b\\\" <c>\"}\n```\n"),
            []
        );
        assert_eq!(
            classes("```hex-button {#say label=\"open}\n```\n"),
            [(1, "button".to_owned(), FindingClass::BadType)]
        );
    }

    fn rules(source: &str) -> Vec<(u32, String)> {
        findings(source)
            .into_iter()
            .map(|f| (f.line, f.rule.unwrap_or_default()))
            .collect()
    }

    #[test]
    fn lint_colon_and_depth() {
        let three = ":::::choice[Q?]{#c}\n::::option{value=a}\n- Effect: x\n\n:::compare{#cm}\n```json\n{\n  \"a\": 1\n}\n```\n```json\n[\n  1\n]\n```\n:::\n::::\n::::option{value=b}\n- Effect: y\n::::\n:::::\n";
        assert_eq!(findings(three), []);
        let four = ":::::::tabs{#t}\n::::::choice{#c}\n:::::option{value=a}\n::::compare{#cm}\n::::\n:::::\n::::::\n:::::::\n";
        // `tabs-children` also fires on the one-panel `tabs`; this test is about depth.
        let depth: Vec<_> = rules(four)
            .into_iter()
            .filter(|(_, r)| r == "nesting-depth")
            .collect();
        assert_eq!(depth, [(4, "nesting-depth".to_owned())]);
        let flat = ":::choice{#c}\n:::option{value=a}\n:::\n:::\n";
        let depth: Vec<_> = rules(flat)
            .into_iter()
            .filter(|(_, r)| r == "nesting-depth")
            .collect();
        assert_eq!(depth, [(2, "nesting-depth".to_owned())]);
        // A colon in a label or a quoted value parses, so no rule names it.
        let colon =
            ":::callout{title=\"a: b\"}\nBody.\n:::\n\n:::callout[a: b]{kind=note}\nBody.\n:::\n";
        let got = findings(colon);
        assert!(
            got.iter()
                .all(|f| f.rule.as_deref() != Some("colon-in-opener")),
            "{got:?}"
        );
        assert!(!got.iter().any(|f| f.line == 1), "{got:?}");
    }

    #[test]
    fn lint_reserved_ids() {
        let reserved = [
            "hx-x",
            "decisions",
            "slots",
            "outcome",
            "ledger",
            "record-top",
            "record-header",
            "review-header",
            "review-sentence",
            "review-grid",
            "review-files",
            "comments",
            "cm-pos",
            "anything-l4",
            "anything-n2",
            "code-9",
            "pick-3",
            "cmp-pick",
            "slot-context",
            "sub-detail",
            "owner-12",
        ];
        for id in reserved {
            let source = format!(
                "::::choice[Q?]{{#pick}}\n```hex-option {{value=a}}\n```\n```hex-option {{value=b}}\n```\n```hex-button {{#{id} label=x}}\n```\n::::\n\n## H {{#{id}}}\n\n```rust {{#{id}}}\nfn a() {{}}\n```\n"
            );
            let got = findings(&source);
            let on = |directive: &str| {
                got.iter().filter(|f| f.directive == directive).all(|f| {
                    f.rule.as_deref() == Some("reserved-id") && f.class == FindingClass::ReservedId
                }) && got.iter().any(|f| f.directive == directive)
            };
            assert!(on("button") && on("heading") && on("code"), "{id}: {got:?}");
        }
        for id in ["pick", "pick-a", "cmp-other", "mine"] {
            let source = format!(
                "::::choice[Q?]{{#pick}}\n```hex-option {{value=a}}\n```\n```hex-option {{value=b}}\n```\n```hex-button {{#{id} label=x}}\n```\n::::\n"
            );
            let got: Vec<_> = findings(&source)
                .into_iter()
                .filter(|f| f.rule.is_some())
                .collect();
            assert_eq!(got, [], "{id}");
        }
    }

    #[test]
    fn the_body_line_form_sets_an_attribute_and_doubling_it_is_refused() {
        let body = ":::evidence{#e1 level=unit source=ran result=pass}\nTest: tests::a_b\nCmd: cargo test\n\nProse.\n:::\n";
        assert_eq!(findings(body), []);
        let dup =
            ":::evidence{#e1 level=unit source=ran result=pass test=x}\nTest: tests::a_b\n:::\n";
        assert_eq!(rules(dup), [(1, "body-line-dup".to_owned())]);
        let after = ":::evidence{#e1 level=unit source=ran result=pass test=x}\nProse first.\n\nTest: tests::a_b\n:::\n";
        assert_eq!(findings(after), []);
        let label = ":::interface-change{#i label=x kind=added}\nSurface: the cli\n:::\n";
        assert_eq!(findings(label), []);
        let id = ":::evidence{#e1 level=unit source=ran result=pass}\nId: nope\n:::\n";
        assert_eq!(findings(id), []);
    }

    #[test]
    fn placement_and_layout_follow_the_record() {
        let orphan = "```hex-option {value=a}\n```\n";
        assert_eq!(rules(orphan), [(1, "placement".to_owned())]);
        let two = "```hex-option {value=a}\n```\n```hex-option {value=b}\n```\n";
        let nested = format!(":::choice[Q?]{{#c}}\n{two}> ```hex-option {{value=c}}\n> ```\n:::\n");
        assert_eq!(rules(&nested), [(6, "placement".to_owned())]);
        let direct = format!(":::choice[Q?]{{#c}}\n{two}:::\n");
        assert_eq!(findings(&direct), []);
        for layout in ["auto", "explore", "stack"] {
            let source = format!(":::choice[Q?]{{#c layout={layout}}}\n{two}:::\n");
            assert_eq!(findings(&source), [], "{layout}");
        }
        let compare = format!(":::choice[Q?]{{#c layout=compare}}\n{two}:::\n");
        assert_eq!(rules(&compare), [(1, "attr-range".to_owned())]);
    }

    #[test]
    fn value_rules_report_their_slug_and_class() {
        let cases = [
            ("```hex-relations {depth=3}\n```\n", "attr-range"),
            ("```hex-relations {depth=0}\n```\n", "attr-range"),
            ("```hex-records {limit=201}\n```\n", "attr-range"),
            (":::matrix{#m scale=1}\n:::\n", "attr-range"),
            (
                ":::compare{#c base=0}\n```a\n```\n```b\n```\n:::\n",
                "attr-range",
            ),
            (
                ":::compare{#c base=3}\n```a\n```\n```b\n```\n:::\n",
                "attr-range",
            ),
            ("```hex-records {kinds=\"plan,wiki\"}\n```\n", "kinds-value"),
            ("```hex-relations {of=\"/etc/x\"}\n```\n", "relations-of"),
            (
                ":::interface-change{#i label=x surface=s kind=added ref=\"javascript:x\"}\n:::\n",
                "url-scheme",
            ),
            (
                ":::evidence{#e level=unit source=ran result=pass at=abc}\n:::\n",
                "commit-format",
            ),
            (
                ":::evidence{#e level=unit source=ran result=pass test=\"a;b\"}\n:::\n",
                "test-value",
            ),
        ];
        for (source, slug) in cases {
            let got = findings(source);
            assert!(
                got.len() == 1 && got[0].rule.as_deref() == Some(slug),
                "{slug}: {got:?}"
            );
        }
        let good = ":::compare{#c base=2}\n```a\n```\n```b\n```\n:::\n\n```hex-relations {depth=2 kinds=\"plan,adr\" of=\"pipe-p1\"}\n```\n";
        assert_eq!(findings(good), []);
    }

    #[test]
    fn one_parser_reads_directive_tails_and_fence_info() {
        let (lang, attrs) =
            parse_info("toml {#cfg title=\"hex md\" hl=\"2,4-6\" copy=false}").unwrap_or_default();
        assert_eq!(lang, Some("toml"));
        let pairs: Vec<_> = attrs
            .pairs
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        assert_eq!(
            pairs,
            [
                ("id", "cfg"),
                ("title", "hex md"),
                ("hl", "2,4-6"),
                ("copy", "false")
            ]
        );
        assert_eq!(
            parse_info("{hl=2}").map(|(l, a)| (l, a.pairs.len())),
            Ok((None, 1))
        );
        assert_eq!(
            parse_info("rust").map(|(l, a)| (l, a.pairs.len())),
            Ok((Some("rust"), 0))
        );
        assert!(parse_info("rust {hl=").is_err());
        // The quoted value keeps its space and escapes through comrak's info split.
        let source = "```toml {title=\"a \\\"b\\\" c\"}\nx = 1\n```\n";
        let lines: Vec<_> = source.lines().collect();
        assert_eq!(fence_info(lines[0]), Some("toml {title=\"a \\\"b\\\" c\"}"));
        assert_eq!(fence_info("> ```rust {hl=1}"), Some("rust {hl=1}"));
    }

    #[test]
    fn a_repeated_attribute_key_is_reported() {
        let got = classes("```hex-pill {state=done state=open}\n```\n");
        assert_eq!(got, [(1, "pill".to_owned(), FindingClass::BadType)]);
        let id = classes("```hex-button {#a id=b label=x}\n```\n");
        assert_eq!(id, [(1, "button".to_owned(), FindingClass::BadType)]);
    }

    #[test]
    fn a_leaf_written_as_a_container_and_the_reverse_are_misplaced() {
        let got = classes(":::pill{state=done}\n:::\n\n```hex-callout {}\n```\n");
        assert_eq!(
            got,
            [
                (1, "pill".to_owned(), FindingClass::Misplaced),
                (4, "callout".to_owned(), FindingClass::Misplaced),
            ]
        );
    }
}
