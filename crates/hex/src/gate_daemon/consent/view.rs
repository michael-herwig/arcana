//! The confirm view: spine facts first, the agent's words in one labelled
//! box, and the controls the page script arms.

use std::fmt::Write as _;
use std::sync::Arc;

use crate::queue::types::{Artifact, Question};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use base64::Engine as _;
use base64::prelude::BASE64_URL_SAFE_NO_PAD as B64;

use super::Consent;
use super::nonces::Shown;
use super::reply::{error, html, internal, not_found};
use super::subject::{self, Failure, Subject};

const MAX_QUESTION: usize = 2_000;
const MAX_RATIONALE: usize = 2_000;
const MAX_LABEL: usize = 200;
const MAX_CONSEQUENCE: usize = 500;
const LABEL: &str = "Written by the agent, not verified";

/// `GET /confirm/<server id>/<decision id>`.
pub(super) async fn confirm(
    State(consent): State<Arc<Consent>>,
    Path((server_id, decision)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let on_gate = consent.on_gate(&headers);
    if !on_gate {
        return error(
            StatusCode::FORBIDDEN,
            "policy",
            "the confirm view is served on the gate origin only",
        );
    }
    let Some(pairing) = consent.browsers.authenticate(&headers) else {
        return match hex_ui::gate::unauthorised_page() {
            Ok(body) => html(StatusCode::UNAUTHORIZED, body),
            Err(_) => super::reply::unauthorized(),
        };
    };
    if !crate::ulid::valid_record_id(&decision) {
        return not_found("no such decision");
    }
    let Some(client) = consent.sessions.client(&server_id) else {
        return not_found("no such session");
    };
    let subject = match subject::fetch(&client, &decision).await {
        Ok(subject) => subject,
        Err(Failure::Gone) => return not_found("the session has no such decision"),
        Err(Failure::Unavailable) => {
            return error(
                StatusCode::BAD_GATEWAY,
                "unavailable",
                "the session did not answer",
            );
        }
        Err(Failure::Unshowable(why)) => return refusal_page(&why),
    };
    if !subject.is_open() {
        return error(
            StatusCode::CONFLICT,
            "conflict",
            "the decision is no longer open",
        );
    }

    let now = consent.clock.now();
    let Ok(nonce) = random_nonce() else {
        return internal("no random bytes");
    };
    consent.nonces().issue(
        nonce.clone(),
        Shown {
            pairing,
            server_id: server_id.clone(),
            decision,
            subject_sha256: subject.sha256.clone(),
            at: now,
            unix: std::time::SystemTime::now()
                .duration_since(std::time::SystemTime::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_secs()),
        },
        now,
    );
    let Ok(frame) = hex_ui::gate::confirm_page() else {
        return internal("the page is not available");
    };
    let tags = format!(
        "<meta name=\"hex-display-nonce\" content=\"{}\">",
        escape(&nonce)
    );
    let page = frame
        .replacen("</head>", &format!("{tags}</head>"), 1)
        .replacen(
            "</main>",
            &format!("{}</main>", body(&server_id, &subject)),
            1,
        );
    html(StatusCode::OK, page)
}

fn random_nonce() -> Result<String, getrandom::Error> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)?;
    Ok(B64.encode(bytes))
}

/// The page of a record that cannot be shown. It names the field, never its
/// text, and carries no display nonce, so nothing can be confirmed on it.
fn refusal_page(why: &str) -> Response {
    match hex_ui::gate::confirm_page() {
        Ok(frame) => {
            let note = format!(
                "<p role=\"alert\">This question cannot be shown, so it cannot be \
confirmed here: {}.</p><p>Answer it in the session.</p>",
                escape(why)
            );
            let page = frame.replacen("</main>", &format!("{note}</main>"), 1);
            html(StatusCode::UNPROCESSABLE_ENTITY, page)
        }
        Err(_) => internal("the page is not available"),
    }
}

/// HTML text with the five characters that open markup or an attribute
/// replaced.
pub(super) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Escaped text with its line breaks kept.
fn lines(text: &str) -> String {
    escape(text).replace('\n', "<br>").replace('\t', "&emsp;")
}

fn list(items: &[String]) -> String {
    if items.is_empty() {
        "none".to_owned()
    } else {
        escape(&items.join(", "))
    }
}

fn artifact(question: &Question) -> Option<String> {
    question.artifact.as_ref().map(|artifact| match artifact {
        Artifact::File { path, blob_sha } => format!("{path} at {blob_sha}"),
        Artifact::External { reference, version } => format!("{reference} version {version}"),
    })
}

fn facts(server_id: &str, subject: &Subject) -> String {
    let question = &subject.question;
    let blocks = &question.blocks;
    let mut out = String::from("<section id=\"facts\"><h2>Facts from hex</h2><dl>");
    let mut row = |name: &str, value: &str| {
        let _ = write!(out, "<dt>{name}</dt><dd>{value}</dd>");
    };
    row("Class", &escape(question.class.as_str()));
    row("Rules", &list(&question.class_reasons));
    row(
        "Blocks",
        &format!(
            "steps {}; tracks {}; paths {}; symbols {}",
            list(&blocks.steps),
            list(&blocks.tracks),
            list(&blocks.paths),
            list(&blocks.symbols)
        ),
    );
    row(
        "Recommended",
        &format!("option {}", escape(&question.recommended)),
    );
    if let Some(artifact) = artifact(question) {
        row("Artifact", &escape(&artifact));
    }
    row("Session", &escape(server_id));
    row("Worktree", &escape(&question.worktree));
    row("Branch", &escape(&question.branch));
    row(
        "Subject",
        &escape(&subject.sha256.chars().take(12).collect::<String>()),
    );
    row(
        "Sizes",
        &format!(
            "question {} of {MAX_QUESTION} characters; rationale {} of {MAX_RATIONALE}; \
{} options, labels up to {} of {MAX_LABEL}, consequences up to {} of {MAX_CONSEQUENCE}",
            question.question.chars().count(),
            question.rationale.chars().count(),
            question.options.len(),
            question
                .options
                .iter()
                .map(|option| option.label.chars().count())
                .max()
                .unwrap_or(0),
            question
                .options
                .iter()
                .map(|option| option.consequence.chars().count())
                .max()
                .unwrap_or(0),
        ),
    );
    out.push_str("</dl></section>");
    out
}

fn agent_box(question: &Question) -> String {
    let mut out = format!(
        "<section id=\"agent\" aria-labelledby=\"agent-label\"><p id=\"agent-label\" class=\"agent-label\">{LABEL}</p>\
<div id=\"agent-text\"><p id=\"question\">{}</p><ol>",
        lines(&question.question)
    );
    for option in &question.options {
        let _ = write!(
            out,
            "<li data-option=\"{key}\"><strong>{key}</strong> {label}<br>{consequence}</li>",
            key = escape(&option.key),
            label = lines(&option.label),
            consequence = lines(&option.consequence)
        );
    }
    let _ = write!(
        out,
        "</ol><p id=\"rationale\">{}</p></div></section>",
        lines(&question.rationale)
    );
    out
}

fn controls(question: &Question) -> String {
    let mut out = String::from(
        "<section id=\"controls\"><p><button type=\"button\" id=\"deny\">Deny</button>",
    );
    for option in &question.options {
        let _ = write!(
            out,
            " <button type=\"button\" class=\"approve\" data-option=\"{key}\" disabled>\
Approve option {key}</button>",
            key = escape(&option.key)
        );
    }
    out.push_str(
        "</p><p><label for=\"note\">Note (optional, sent with your answer)</label><br>\
<textarea id=\"note\" maxlength=\"2000\" rows=\"3\"></textarea></p>\
<p id=\"status\" role=\"status\">Approve arms after this page has been visible and in focus \
for a second.</p></section>",
    );
    out
}

fn body(server_id: &str, subject: &Subject) -> String {
    format!(
        "{}{}{}",
        facts(server_id, subject),
        agent_box(&subject.question),
        controls(&subject.question)
    )
}
