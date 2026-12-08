//! The `formats` conversions: one source parsed into
//! `serde_json::Value` and written as JSON, TOML and YAML, each loss stated.

use std::collections::BTreeMap;
use std::fmt;

use serde::Deserialize;
use serde::de::{self, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};

/// The source is at most 16 KiB, 2,000 nodes and 32 levels deep.
const MAX_BYTES: usize = 16 * 1024;
const MAX_NODES: usize = 2_000;
const MAX_DEPTH: usize = 32;
/// The key `toml` gives a datetime when it is read into a generic value.
const TOML_DATE_KEY: &str = "$__toml_private_datetime";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::console::render) enum Format {
    Json,
    Toml,
    Yaml,
}

impl Format {
    pub(in crate::console::render) fn from_lang(lang: &str) -> Option<Self> {
        match lang.to_ascii_lowercase().as_str() {
            "json" => Some(Self::Json),
            "toml" => Some(Self::Toml),
            "yaml" | "yml" => Some(Self::Yaml),
            _ => None,
        }
    }

    pub(in crate::console::render) fn word(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Toml => "toml",
            Self::Yaml => "yaml",
        }
    }

    pub(in crate::console::render) fn upper(self) -> &'static str {
        match self {
            Self::Json => "JSON",
            Self::Toml => "TOML",
            Self::Yaml => "YAML",
        }
    }
}

/// Why a source is refused.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::console::render) enum Fault {
    /// `formats-limits`.
    Limits(String),
    /// `formats-parse`.
    Parse(String),
}

/// A parsed source and what its format holds that the others cannot.
#[derive(Debug)]
pub(in crate::console::render) struct Source {
    pub(in crate::console::render) format: Format,
    value: Value,
    comments: bool,
    tags: usize,
    dates: usize,
    nonfinite: usize,
}

/// One written panel: the text and the losses it states.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::console::render) struct Written {
    pub(in crate::console::render) text: String,
    pub(in crate::console::render) notes: Vec<String>,
}

/// The `show` list of a `formats` container or fence: 1 to 3 distinct formats.
pub(in crate::console::render) fn parse_show(value: &str) -> Option<Vec<Format>> {
    let mut out: Vec<Format> = Vec::new();
    for word in value.split(',') {
        let format = match word.trim() {
            "json" => Format::Json,
            "toml" => Format::Toml,
            "yaml" => Format::Yaml,
            _ => return None,
        };
        if out.contains(&format) {
            return None;
        }
        out.push(format);
    }
    (1..=3).contains(&out.len()).then_some(out)
}

/// A value read with the facts a generic value forgets.
struct Seen {
    value: Value,
    dates: usize,
    nonfinite: usize,
}

impl<'de> Deserialize<'de> for Seen {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(SeenVisitor)
    }
}

struct SeenVisitor;

impl SeenVisitor {
    fn plain(value: Value) -> Seen {
        Seen {
            value,
            dates: 0,
            nonfinite: 0,
        }
    }
}

impl<'de> Visitor<'de> for SeenVisitor {
    type Value = Seen;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a TOML value")
    }

    fn visit_bool<E: de::Error>(self, v: bool) -> Result<Seen, E> {
        Ok(Self::plain(Value::Bool(v)))
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<Seen, E> {
        Ok(Self::plain(Value::from(v)))
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<Seen, E> {
        Ok(Self::plain(Value::from(v)))
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Seen, E> {
        Ok(match serde_json::Number::from_f64(v) {
            Some(n) => Self::plain(Value::Number(n)),
            None => Seen {
                value: Value::Null,
                dates: 0,
                nonfinite: 1,
            },
        })
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<Seen, E> {
        Ok(Self::plain(Value::String(v.to_owned())))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Seen, A::Error> {
        let (mut items, mut dates, mut nonfinite) = (Vec::new(), 0, 0);
        while let Some(item) = seq.next_element::<Seen>()? {
            dates += item.dates;
            nonfinite += item.nonfinite;
            items.push(item.value);
        }
        Ok(Seen {
            value: Value::Array(items),
            dates,
            nonfinite,
        })
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Seen, A::Error> {
        let (mut object, mut dates, mut nonfinite) = (Map::new(), 0, 0);
        while let Some((key, item)) = map.next_entry::<String, Seen>()? {
            dates += item.dates;
            nonfinite += item.nonfinite;
            if key == TOML_DATE_KEY
                && let Value::String(text) = item.value
            {
                return Ok(Seen {
                    value: Value::String(text),
                    dates: 1,
                    nonfinite: 0,
                });
            }
            object.insert(key, item.value);
        }
        Ok(Seen {
            value: Value::Object(object),
            dates,
            nonfinite,
        })
    }
}

/// Parses `text` as `format` within the source limits.
pub(in crate::console::render) fn read(format: Format, text: &str) -> Result<Source, Fault> {
    if text.len() > MAX_BYTES {
        return Err(Fault::Limits(format!(
            "The source is {} bytes; the limit is 16 KiB.",
            text.len()
        )));
    }
    if format == Format::Yaml && has_anchor(text) {
        return Err(Fault::Limits(
            "YAML anchors and aliases are refused.".to_owned(),
        ));
    }
    let mut source = Source {
        format,
        value: Value::Null,
        comments: false,
        tags: 0,
        dates: 0,
        nonfinite: 0,
    };
    match format {
        Format::Json => {
            source.value = serde_json::from_str(text).map_err(|e| parse_fault(&e.to_string()))?;
        }
        Format::Toml => {
            let seen: Seen = toml::from_str(text).map_err(|e| parse_fault(&e.to_string()))?;
            source.value = seen.value;
            if let Ok(table) = toml::de::DeTable::parse(text) {
                reorder_table(&mut source.value, table.get_ref());
            }
            source.dates = seen.dates;
            source.nonfinite = seen.nonfinite;
        }
        Format::Yaml => {
            let value: yaml_serde::Value =
                yaml_serde::from_str(text).map_err(|e| parse_fault(&e.to_string()))?;
            source.value = from_yaml(value, &mut source)?;
        }
    }
    source.comments = has_comments(format, text);
    let (nodes, depth) = measure(&source.value);
    if nodes > MAX_NODES {
        return Err(Fault::Limits(format!(
            "The source has {nodes} nodes; the limit is {MAX_NODES}."
        )));
    }
    if depth > MAX_DEPTH {
        return Err(Fault::Limits(format!(
            "The source nests {depth} levels deep; the limit is {MAX_DEPTH}."
        )));
    }
    Ok(source)
}

/// `toml` keeps tables sorted; the key positions of the text put the source
/// order back, so a derived panel lists keys as the author wrote them.
fn reorder_table(value: &mut Value, table: &toml::de::DeTable<'_>) {
    let Value::Object(map) = value else {
        return;
    };
    let at: BTreeMap<&str, (usize, &toml::de::DeValue<'_>)> = table
        .iter()
        .map(|(key, item)| (key.get_ref().as_ref(), (key.span().start, item.get_ref())))
        .collect();
    let mut items: Vec<(String, Value)> = std::mem::take(map).into_iter().collect();
    items.sort_by_key(|(key, _)| at.get(key.as_str()).map_or(usize::MAX, |(start, _)| *start));
    for (key, mut item) in items {
        if let Some((_, de)) = at.get(key.as_str()) {
            reorder_value(&mut item, de);
        }
        map.insert(key, item);
    }
}

fn reorder_value(value: &mut Value, de: &toml::de::DeValue<'_>) {
    match (value, de) {
        (v @ Value::Object(_), toml::de::DeValue::Table(table)) => reorder_table(v, table),
        (Value::Array(items), toml::de::DeValue::Array(array)) => {
            for (item, de) in items.iter_mut().zip(array.iter()) {
                reorder_value(item, de.get_ref());
            }
        }
        _ => {}
    }
}

/// A parser's own recursion limit is the depth limit speaking.
fn parse_fault(message: &str) -> Fault {
    let first = message.lines().next().unwrap_or(message);
    if message.contains("recursion limit") {
        Fault::Limits(format!("The source nests deeper than {MAX_DEPTH} levels."))
    } else {
        Fault::Parse(first.to_owned())
    }
}

fn from_yaml(value: yaml_serde::Value, source: &mut Source) -> Result<Value, Fault> {
    Ok(match value {
        yaml_serde::Value::Null => Value::Null,
        yaml_serde::Value::Bool(b) => Value::Bool(b),
        yaml_serde::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::from(i)
            } else if let Some(u) = n.as_u64() {
                Value::from(u)
            } else if let Some(f) = n.as_f64().and_then(serde_json::Number::from_f64) {
                Value::Number(f)
            } else {
                source.nonfinite += 1;
                Value::Null
            }
        }
        yaml_serde::Value::String(s) => Value::String(s),
        yaml_serde::Value::Sequence(items) => Value::Array(
            items
                .into_iter()
                .map(|item| from_yaml(item, source))
                .collect::<Result<_, _>>()?,
        ),
        yaml_serde::Value::Mapping(map) => {
            let mut object = Map::new();
            for (key, item) in map {
                let key = match key {
                    yaml_serde::Value::String(s) => s,
                    yaml_serde::Value::Number(n) => n.to_string(),
                    yaml_serde::Value::Bool(b) => b.to_string(),
                    yaml_serde::Value::Null => "null".to_owned(),
                    _ => {
                        return Err(Fault::Parse("a mapping key is not a scalar".to_owned()));
                    }
                };
                object.insert(key, from_yaml(item, source)?);
            }
            Value::Object(object)
        }
        yaml_serde::Value::Tagged(tagged) => {
            source.tags += 1;
            from_yaml(tagged.value, source)?
        }
    })
}

/// Node count and depth of `value`; a scalar is one node at depth 1.
fn measure(value: &Value) -> (usize, usize) {
    match value {
        Value::Array(items) => fold(items.iter()),
        Value::Object(map) => fold(map.values()),
        _ => (1, 1),
    }
}

fn fold<'a>(children: impl Iterator<Item = &'a Value>) -> (usize, usize) {
    children.fold((1, 1), |(nodes, depth), child| {
        let (n, d) = measure(child);
        (nodes + n, depth.max(d + 1))
    })
}

/// Whether a quote after `prev` opens a scalar; an apostrophe inside a plain scalar (`it's`) does not.
fn scalar_start(prev: Option<char>) -> bool {
    prev.is_none_or(|p| p.is_whitespace() || "[{,=".contains(p))
}

/// True when YAML text carries an anchor (`&a`) or an alias (`*a`) outside
/// quotes, comments and block scalars.
fn has_anchor(text: &str) -> bool {
    let mut block: Option<usize> = None;
    for line in text.lines() {
        let indent = line.len() - line.trim_start().len();
        if let Some(parent) = block {
            if line.trim().is_empty() || indent > parent {
                continue;
            }
            block = None;
        }
        let chars: Vec<char> = line.chars().collect();
        let (mut single, mut double, mut escaped) = (false, false, false);
        for (at, c) in chars.iter().enumerate() {
            let prev = at.checked_sub(1).and_then(|p| chars.get(p)).copied();
            if std::mem::take(&mut escaped) {
                continue;
            }
            match c {
                '"' if !single && prev != Some('\\') => double = !double,
                '\'' if single && chars.get(at + 1) == Some(&'\'') => escaped = true,
                '\'' if !double && (single || scalar_start(prev)) => single = !single,
                '#' if !single && !double && prev.is_none_or(char::is_whitespace) => break,
                '&' | '*' if !single && !double => {
                    let opens = prev.is_none_or(|p| p.is_whitespace() || "[{,".contains(p));
                    let named = chars
                        .get(at + 1)
                        .is_some_and(|n| !n.is_whitespace() && !",]}".contains(*n));
                    if opens && named {
                        return true;
                    }
                }
                _ => {}
            }
        }
        let head = line.trim_end();
        let header = head.rsplit(' ').next().unwrap_or_default();
        let mut marks = header.chars();
        if matches!(marks.next(), Some('|' | '>'))
            && marks.all(|m| matches!(m, '+' | '-') || m.is_ascii_digit())
        {
            block = Some(indent);
        }
    }
    false
}

/// True when TOML or YAML text holds a `#` comment outside quotes.
fn has_comments(format: Format, text: &str) -> bool {
    if format == Format::Json {
        return false;
    }
    text.lines().any(|line| {
        let chars: Vec<char> = line.chars().collect();
        let (mut single, mut double, mut escaped) = (false, false, false);
        for (at, c) in chars.iter().enumerate() {
            let prev = at.checked_sub(1).and_then(|p| chars.get(p)).copied();
            if std::mem::take(&mut escaped) {
                continue;
            }
            match c {
                '"' if !single && prev != Some('\\') => double = !double,
                '\'' if single && chars.get(at + 1) == Some(&'\'') => escaped = true,
                '\'' if !double && (single || scalar_start(prev)) => single = !single,
                '#' if !single && !double && prev.is_none_or(char::is_whitespace) => return true,
                _ => {}
            }
        }
        false
    })
}

/// Writes `source` as `target`; `Err` is the sentence that tells why the
/// panel is omitted.
pub(in crate::console::render) fn write(
    source: &Source,
    target: Format,
) -> Result<Written, String> {
    let mut notes = Vec::new();
    if source.comments {
        notes.push("Comments exist only in the source".to_owned());
    }
    if source.tags > 0 {
        notes.push("YAML tags dropped".to_owned());
    }
    if source.dates > 0 && target != Format::Toml {
        notes.push("TOML dates written as strings".to_owned());
    }
    let text = match target {
        Format::Json => {
            if source.nonfinite > 0 {
                notes.push(format!(
                    "JSON has no NaN or infinity; values written as null: {}",
                    source.nonfinite
                ));
            }
            serde_json::to_string_pretty(&source.value).map_err(|e| e.to_string())?
        }
        Format::Yaml => yaml_serde::to_string(&source.value).map_err(|e| e.to_string())?,
        Format::Toml => {
            if !source.value.is_object() {
                return Err("TOML needs a table at the top".to_owned());
            }
            if let Some(big) = beyond_i64(&source.value) {
                return Err(format!("TOML cannot hold {big}"));
            }
            let mut dropped = 0;
            let clean = without_nulls(&source.value, &mut dropped);
            if dropped > 0 {
                notes.push(format!("TOML has no null; null values dropped: {dropped}"));
            }
            if source.format != Format::Toml && table_after_key(&clean) {
                notes.push("TOML puts tables after plain keys: key order differs".to_owned());
            }
            toml::to_string(&clean).map_err(|e| format!("TOML cannot write this value: {e}"))?
        }
    };
    Ok(Written { text, notes })
}

/// The first integer too large for TOML's i64.
fn beyond_i64(value: &Value) -> Option<String> {
    match value {
        Value::Number(n) if n.is_u64() && n.as_i64().is_none() => Some(n.to_string()),
        Value::Array(items) => items.iter().find_map(beyond_i64),
        Value::Object(map) => map.values().find_map(beyond_i64),
        _ => None,
    }
}

fn without_nulls(value: &Value, dropped: &mut usize) -> Value {
    match value {
        Value::Array(items) => Value::Array(
            items
                .iter()
                .filter_map(|item| keep(item, dropped))
                .collect(),
        ),
        Value::Object(map) => Value::Object(
            map.iter()
                .filter_map(|(k, v)| keep(v, dropped).map(|v| (k.clone(), v)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn keep(value: &Value, dropped: &mut usize) -> Option<Value> {
    if value.is_null() {
        *dropped += 1;
        None
    } else {
        Some(without_nulls(value, dropped))
    }
}

/// True when a table sits before a plain key anywhere, so TOML moves it.
fn table_after_key(value: &Value) -> bool {
    let is_table = |v: &Value| {
        v.is_object()
            || v.as_array()
                .is_some_and(|a| !a.is_empty() && a.iter().all(Value::is_object))
    };
    match value {
        Value::Object(map) => {
            let mut seen_table = false;
            for child in map.values() {
                if is_table(child) {
                    seen_table = true;
                } else if seen_table {
                    return true;
                }
            }
            map.values().any(table_after_key)
        }
        Value::Array(items) => items.iter().any(table_after_key),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(source: &str, from: Format, to: Format) -> Result<Written, String> {
        write(
            &read(from, source).map_err(|fault| format!("{fault:?}"))?,
            to,
        )
    }

    #[test]
    fn show_is_one_to_three_distinct_formats() {
        assert_eq!(
            parse_show("toml,json"),
            Some(vec![Format::Toml, Format::Json])
        );
        assert_eq!(parse_show("json,json"), None);
        assert_eq!(parse_show("json,xml"), None);
        assert_eq!(parse_show(""), None);
    }

    #[test]
    fn a_toml_source_keeps_its_key_order_and_dates_become_strings() {
        let got = written(
            "z = 1\na = 2\nd = 1979-05-27T07:32:00Z\n",
            Format::Toml,
            Format::Json,
        )
        .expect("writes");
        let z = got.text.find("\"z\"").expect("z");
        let a = got.text.find("\"a\"").expect("a");
        assert!(z < a, "{}", got.text);
        assert!(
            got.text.contains("\"1979-05-27T07:32:00Z\""),
            "{}",
            got.text
        );
        assert_eq!(got.notes, ["TOML dates written as strings"]);
    }

    #[test]
    fn yaml_nulls_tags_and_comments_are_stated() {
        let got = written(
            "# c\na: null\nb: !t 1\nc: [1, null]\n",
            Format::Yaml,
            Format::Toml,
        )
        .expect("writes");
        assert_eq!(
            got.notes,
            [
                "Comments exist only in the source",
                "YAML tags dropped",
                "TOML has no null; null values dropped: 2"
            ]
        );
        assert!(!got.text.contains("null"), "{}", got.text);
    }

    #[test]
    fn a_table_before_a_key_reorders_in_toml() {
        let got =
            written(r#"{"t": {"x": 1}, "k": 2}"#, Format::Json, Format::Toml).expect("writes");
        assert!(
            got.notes
                .contains(&"TOML puts tables after plain keys: key order differs".to_owned())
        );
        assert!(
            got.text.find("k = 2") < got.text.find("[t]"),
            "{}",
            got.text
        );
    }

    #[test]
    fn toml_refuses_a_big_integer_and_a_root_that_is_no_table() {
        assert_eq!(
            written("a: 18446744073709551615\n", Format::Yaml, Format::Toml),
            Err("TOML cannot hold 18446744073709551615".to_owned())
        );
        assert_eq!(
            written("[1, 2]", Format::Json, Format::Toml),
            Err("TOML needs a table at the top".to_owned())
        );
    }

    #[test]
    fn json_states_a_value_it_writes_as_null() {
        let got = written("a: .nan\nb: .inf\n", Format::Yaml, Format::Json).expect("writes");
        assert_eq!(
            got.notes,
            ["JSON has no NaN or infinity; values written as null: 2"]
        );
    }

    #[test]
    fn the_limits_refuse_size_nodes_depth_and_anchors() {
        let big = format!("{{\"a\": \"{}\"}}", "x".repeat(MAX_BYTES));
        assert!(matches!(read(Format::Json, &big), Err(Fault::Limits(_))));
        let wide = format!("[{}]", vec!["1"; MAX_NODES].join(","));
        assert!(matches!(read(Format::Json, &wide), Err(Fault::Limits(_))));
        let ok = format!("[{}]", vec!["1"; MAX_NODES - 1].join(","));
        assert!(read(Format::Json, &ok).is_ok());
        let deep = format!(
            "{}1{}",
            "[".repeat(MAX_DEPTH + 1),
            "]".repeat(MAX_DEPTH + 1)
        );
        assert!(matches!(read(Format::Json, &deep), Err(Fault::Limits(_))));
        let edge = format!(
            "{}1{}",
            "[".repeat(MAX_DEPTH - 1),
            "]".repeat(MAX_DEPTH - 1)
        );
        assert!(read(Format::Json, &edge).is_ok());
        let deeper = format!("{}1{}", "[".repeat(500), "]".repeat(500));
        assert!(matches!(read(Format::Json, &deeper), Err(Fault::Limits(_))));
        let anchor = "a: &x 1\nb: *x\n";
        assert!(matches!(read(Format::Yaml, anchor), Err(Fault::Limits(_))));
        assert!(matches!(
            read(Format::Yaml, "a: [&x 1, *x]\n"),
            Err(Fault::Limits(_))
        ));
        let toml_deep = format!("a = {}1{}", "[".repeat(40), "]".repeat(40));
        assert!(matches!(
            read(Format::Toml, &toml_deep),
            Err(Fault::Limits(_))
        ));
    }

    #[test]
    fn a_quoted_or_commented_ampersand_is_no_anchor() {
        for text in [
            "a: \"x &y\"\n",
            "a: 'x *y'\n",
            "a: b # &c\n",
            "a: |\n  &c *d\nb: 1\n",
            "a: x&y\n",
        ] {
            assert!(read(Format::Yaml, text).is_ok(), "{text}");
        }
    }

    #[test]
    fn a_doubled_single_quote_stays_inside_its_scalar() {
        for text in ["a: 'it''s # c'\n", "a: 'it''s &x *y'\n", "a: ''''\n"] {
            let source = read(Format::Yaml, text).expect(text);
            assert!(!source.comments, "{text}");
        }
        assert!(read(Format::Yaml, "a: 'it''s' # c\n").unwrap().comments);
    }

    #[test]
    fn broken_text_is_a_parse_fault() {
        assert!(matches!(
            read(Format::Toml, "[a\nb = = 1"),
            Err(Fault::Parse(_))
        ));
        assert!(matches!(read(Format::Json, "{"), Err(Fault::Parse(_))));
        assert!(matches!(read(Format::Yaml, "a: [1"), Err(Fault::Parse(_))));
    }
}
