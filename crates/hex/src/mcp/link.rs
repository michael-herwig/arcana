//! `hex_console_link`: exact console links, an anchor id from quoted text,
//! and the one-time first-hop form. Links are tokenless; only `first_hop_url` carries a token.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use super::schema::{
    ConsoleLinkInput, ConsoleLinkOutput, LinkAnchorState, LinkView, SCHEMA_VERSION,
};
use crate::console::ConsoleState;
use crate::console::error::Error;
use crate::console::http::Credentials;
use crate::console::render::{RenderCtx, Rendered, render_record};

/// Longest `quote`, in characters.
const MAX_QUOTE_CHARS: usize = 200;

/// The anchor ids of a record, and the id of the item or heading that holds a quote.
struct Scan {
    /// The text of the block, whitespace collapsed to single spaces.
    text: String,
    /// `(offset in text, id)` of every element that carries an id.
    marks: Vec<(usize, String)>,
}

/// Tags that end a word; an inline tag does not.
fn breaks_words(tag: &str) -> bool {
    let name = tag
        .trim_start_matches('/')
        .split([' ', '/'])
        .next()
        .unwrap_or("");
    matches!(
        name,
        "p" | "li"
            | "ul"
            | "ol"
            | "tr"
            | "td"
            | "th"
            | "table"
            | "div"
            | "br"
            | "pre"
            | "blockquote"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
    )
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let (_, after) = tag.split_once(&format!(" {name}=\""))?;
    after.split_once('"').map(|(value, _)| value.to_owned())
}

impl Scan {
    fn space(&mut self) {
        if !self.text.is_empty() && !self.text.ends_with(' ') {
            self.text.push(' ');
        }
    }

    fn push_text(&mut self, raw: &str) {
        let decoded = raw
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&#x27;", "'")
            .replace("&amp;", "&");
        for c in decoded.chars() {
            if c.is_whitespace() {
                self.space();
            } else {
                self.text.push(c);
            }
        }
    }

    /// Reads the server HTML of one block; attribute values are escaped, so
    /// the first `>` after a `<` closes the tag.
    fn of(html: &str) -> Self {
        let mut scan = Self {
            text: String::new(),
            marks: Vec::new(),
        };
        let mut rest = html;
        while let Some((text, after)) = rest.split_once('<') {
            scan.push_text(text);
            let Some((tag, tail)) = after.split_once('>') else {
                return scan;
            };
            if let Some(id) = attribute(tag, "id") {
                scan.marks.push((scan.text.len(), id));
            }
            if breaks_words(tag) {
                scan.space();
            }
            rest = tail;
        }
        scan.push_text(rest);
        scan
    }
}

/// Every anchor id the record carries.
fn anchor_ids(rendered: &Rendered) -> BTreeSet<String> {
    rendered
        .blocks
        .iter()
        .flat_map(|block| Scan::of(&block.html).marks)
        .map(|(_, id)| id)
        .collect()
}

/// The id of the item or heading that holds `quote`: the nearest id before
/// the text in its block, else the last heading before the block.
fn id_of_quote(rendered: &Rendered, quote: &str) -> Option<String> {
    let wanted = quote.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut heading: Option<String> = None;
    for block in &rendered.blocks {
        let scan = Scan::of(&block.html);
        if let Some(at) = scan.text.find(&wanted) {
            let own = scan.marks.iter().rev().find(|(offset, _)| *offset <= at);
            return own.map(|(_, id)| id.clone()).or(heading);
        }
        for (_, id) in &scan.marks {
            if rendered.headings.iter().any(|h| h.id == *id) {
                heading = Some(id.clone());
            }
        }
    }
    None
}

/// Percent-encodes what a URL path cannot carry; `/` stays when `keep_slash`.
fn encode(text: &str, keep_slash: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) || (keep_slash && byte == b'/') {
            out.push(char::from(byte));
        } else {
            // Writing to a String cannot fail.
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn valid_anchor(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_lowercase())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The view the call asks for, after the cross-field rules.
fn view_of(input: &ConsoleLinkInput) -> Result<LinkView, Error> {
    let view = input.view.unwrap_or(if input.record.is_some() {
        LinkView::Record
    } else {
        LinkView::Home
    });
    let on_record = !matches!(view, LinkView::Home | LinkView::Inbox);
    if on_record != input.record.is_some() {
        return Err(Error::invalid_input(if on_record {
            "this view needs record"
        } else {
            "this view takes no record"
        }));
    }
    if view == LinkView::Step && input.step.as_deref().is_none_or(str::is_empty) {
        return Err(Error::invalid_input("view step needs step"));
    }
    if input.anchor.is_some() && input.quote.is_some() {
        return Err(Error::invalid_input("give anchor or quote, not both"));
    }
    if let Some(anchor) = &input.anchor
        && !valid_anchor(anchor)
    {
        return Err(Error::invalid_input("an anchor id matches [a-z][a-z0-9-]*"));
    }
    if let Some(quote) = &input.quote
        && (quote.trim().is_empty() || quote.chars().count() > MAX_QUOTE_CHARS)
    {
        return Err(Error::invalid_input(format!(
            "quote is 1 to {MAX_QUOTE_CHARS} characters"
        )));
    }
    Ok(view)
}

/// The anchor id and how it was found, for the record at `path`.
fn anchor_for(
    state: &ConsoleState,
    path: &str,
    input: &ConsoleLinkInput,
) -> Result<(Option<String>, LinkAnchorState), Error> {
    let model = state.records.view_model(path)?;
    if input.anchor.is_none() && input.quote.is_none() {
        return Ok((None, LinkAnchorState::NoAnchor));
    }
    let rendered = render_record(&model.source, &RenderCtx::new(path));
    Ok(match (&input.anchor, &input.quote) {
        (Some(anchor), _) if anchor_ids(&rendered).contains(anchor) => {
            (Some(anchor.clone()), LinkAnchorState::Exact)
        }
        (None, Some(quote)) => id_of_quote(&rendered, quote)
            .map_or((None, LinkAnchorState::Unresolved), |id| {
                (Some(id), LinkAnchorState::FromQuote)
            }),
        _ => (None, LinkAnchorState::Unresolved),
    })
}

/// Runs the tool. Blocking: it reads and renders the record.
pub(super) fn run(
    state: &ConsoleState,
    credentials: &Credentials,
    input: &ConsoleLinkInput,
) -> Result<ConsoleLinkOutput, Error> {
    if state.config.no_console {
        return Err(Error::unavailable(
            "the console is not running (--no-console)",
        ));
    }
    let view = view_of(input)?;
    let (anchor, anchor_state) = match &input.record {
        Some(path) => anchor_for(state, path, input)?,
        None => (None, LinkAnchorState::NoAnchor),
    };
    let record = input.record.as_deref().map(|path| encode(path, true));
    let mut target = match (view, record, &input.step) {
        (LinkView::Record, Some(path), _) => format!("/r/{path}"),
        (LinkView::Dag, Some(path), _) => format!("/r/{path}/dag"),
        (LinkView::Threads, Some(path), _) => format!("/r/{path}/threads"),
        (LinkView::Step, Some(path), Some(step)) => {
            format!("/r/{path}/step/{}", encode(step, false))
        }
        (LinkView::Inbox, ..) => "/inbox".to_owned(),
        _ => "/".to_owned(),
    };
    if let Some(id) = &anchor {
        target.push('#');
        target.push_str(id);
    }
    let base = state.base_url();
    let first_hop_url = input.first_hop.unwrap_or(false).then(|| {
        let token = credentials.mint_first_hop();
        format!("{base}/auth?t={token}&next={}", encode(&target, true))
    });
    Ok(ConsoleLinkOutput {
        schema_version: SCHEMA_VERSION,
        url: format!("{base}{target}"),
        first_hop_url,
        anchor,
        anchor_state,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::Config;

    const PLAN: &str = "# Plan\n\n## Steps\n\n- [ ] **Step P1.1:** Parse the header.\n- [ ] **Step P1.2:** Render the header & footer.\n\nA closing remark.\n";

    fn rendered() -> Rendered {
        render_record(PLAN, &RenderCtx::new("docs/plan.md"))
    }

    fn repo() -> (tempfile::TempDir, ConsoleState) {
        let dir = tempfile::tempdir().expect("a temp dir");
        // The record read asks git whether a file is ignored.
        assert_eq!(crate::git::run(dir.path(), &["init", "-q"]).code, 0);
        std::fs::create_dir_all(dir.path().join("docs")).expect("docs");
        std::fs::write(dir.path().join("docs/plan.md"), PLAN).expect("a record");
        let state = ConsoleState::new(Config::new(dir.path(), dir.path().join(".git")));
        state.set_port(4321);
        (dir, state)
    }

    fn ask(state: &ConsoleState, json: serde_json::Value) -> Result<ConsoleLinkOutput, Error> {
        let input = serde_json::from_value(json)
            .map_err(|error| Error::invalid_input(format!("an input: {error}")))?;
        run(state, &Credentials::new(), &input)
    }

    #[test]
    fn a_quote_resolves_to_the_item_or_heading_that_holds_it() {
        let found = rendered();
        assert_eq!(
            id_of_quote(&found, "Render the header & footer").as_deref(),
            Some("step-p1-2")
        );
        assert_eq!(
            id_of_quote(&found, "Parse   the\nheader").as_deref(),
            Some("step-p1-1")
        );
        assert_eq!(
            id_of_quote(&found, "A closing remark").as_deref(),
            Some("steps")
        );
        assert_eq!(id_of_quote(&found, "not in the record"), None);
        assert!(anchor_ids(&found).contains("step-p1-1"));
    }

    #[test]
    fn urls_follow_the_view_and_carry_no_token() {
        let (_dir, state) = repo();
        let base = "http://127.0.0.1:4321";
        let url = |json| ask(&state, json).expect("a link").url;
        assert_eq!(url(serde_json::json!({})), format!("{base}/"));
        assert_eq!(
            url(serde_json::json!({"view": "inbox"})),
            format!("{base}/inbox")
        );
        let path = "docs/plan.md";
        assert_eq!(
            url(serde_json::json!({"record": path, "anchor": "step-p1-2"})),
            format!("{base}/r/{path}#step-p1-2")
        );
        assert_eq!(
            url(serde_json::json!({"record": path, "view": "dag"})),
            format!("{base}/r/{path}/dag")
        );
        assert_eq!(
            url(serde_json::json!({"record": path, "view": "step", "step": "P1.2"})),
            format!("{base}/r/{path}/step/P1.2")
        );
        let out = ask(
            &state,
            serde_json::json!({"record": path, "view": "threads", "first_hop": true}),
        )
        .expect("a link");
        assert!(
            !out.url.contains("t=") && !out.url.contains("/auth"),
            "{}",
            out.url
        );
    }

    #[test]
    fn anchor_state_says_how_the_anchor_was_found() {
        let (_dir, state) = repo();
        let state_of = |extra: serde_json::Value| {
            let mut input = serde_json::json!({"record": "docs/plan.md"});
            input
                .as_object_mut()
                .expect("an object")
                .extend(extra.as_object().expect("an object").clone());
            ask(&state, input).expect("a link")
        };
        assert_eq!(
            state_of(serde_json::json!({})).anchor_state,
            LinkAnchorState::NoAnchor
        );
        assert_eq!(
            state_of(serde_json::json!({"anchor": "steps"})).anchor_state,
            LinkAnchorState::Exact
        );
        let gone = state_of(serde_json::json!({"anchor": "nope"}));
        assert_eq!(
            (gone.anchor_state, gone.anchor.clone()),
            (LinkAnchorState::Unresolved, None)
        );
        assert!(
            !gone.url.contains('#'),
            "an unresolved anchor leaves no fragment"
        );
        let quoted = state_of(serde_json::json!({"quote": "Parse the header"}));
        assert_eq!(
            (quoted.anchor_state, quoted.anchor.as_deref()),
            (LinkAnchorState::FromQuote, Some("step-p1-1"))
        );
        assert!(quoted.url.ends_with("#step-p1-1"));
    }

    #[test]
    fn first_hop_adds_a_link_that_names_the_target() {
        let (_dir, state) = repo();
        let plain = ask(
            &state,
            serde_json::json!({"record": "docs/plan.md", "anchor": "steps"}),
        )
        .expect("a link");
        assert_eq!(plain.first_hop_url, None);
        let hop = ask(
            &state,
            serde_json::json!({"record": "docs/plan.md", "anchor": "steps", "first_hop": true}),
        )
        .expect("a link")
        .first_hop_url
        .expect("a first-hop link");
        assert!(hop.starts_with("http://127.0.0.1:4321/auth?t="), "{hop}");
        assert!(hop.ends_with("&next=/r/docs/plan.md%23steps"), "{hop}");
    }

    #[test]
    fn cross_field_rules_are_invalid_input() {
        let (_dir, state) = repo();
        let cases = [
            serde_json::json!({"view": "dag"}),
            serde_json::json!({"record": "docs/plan.md", "view": "step"}),
            serde_json::json!({"record": "docs/plan.md", "view": "home"}),
            serde_json::json!({"record": "docs/plan.md", "anchor": "steps", "quote": "x"}),
            serde_json::json!({"record": "docs/plan.md", "anchor": "Bad Anchor"}),
            serde_json::json!({"record": "docs/plan.md", "quote": "x".repeat(201)}),
        ];
        for case in cases {
            let error = ask(&state, case.clone()).expect_err("refused");
            assert_eq!(
                error.class,
                crate::console::error::ErrorClass::InvalidInput,
                "{case}"
            );
        }
        let missing =
            ask(&state, serde_json::json!({"record": "docs/none.md"})).expect_err("missing");
        assert_eq!(missing.class, crate::console::error::ErrorClass::NotFound);
    }

    #[test]
    fn no_console_means_unavailable() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let mut config = Config::new(dir.path(), dir.path().join(".git"));
        config.no_console = true;
        let state = ConsoleState::new(config);
        let error = ask(&state, serde_json::json!({})).expect_err("refused");
        assert!(error.retryable() && error.message.contains("--no-console"));
    }
}
