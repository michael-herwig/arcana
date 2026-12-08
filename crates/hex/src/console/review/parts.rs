//! The comment targets of the review view. They are stored on the record the
//! view renders, so its parts index lists them beside the record's own.

use std::fmt::Write as _;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::console::model::RecordType;
use crate::console::records::type_of;
use crate::console::render::{Part, TargetKind, doc_of};

use super::record;
use super::repo::{Git, Repo};

/// The key tail of a changed file: `f-` and the first 8 hex digits of the
/// SHA-256 of its path.
pub(crate) fn file_key(path: &str) -> String {
    let hex = Sha256::digest(path.as_bytes())
        .iter()
        .take(4)
        .fold(String::new(), |mut acc, b| {
            // Writing to a String cannot fail.
            let _ = write!(acc, "{b:02x}");
            acc
        });
    format!("f-{hex}")
}

fn part(key: &str, kind: TargetKind, label: &str) -> Part {
    Part {
        key: key.to_owned(),
        kind,
        label: label.chars().take(80).collect(),
        path: String::new(),
        lines: None,
        span: None,
    }
}

/// The review view's targets for the record `record` with text `source`;
/// empty for a record that has no review view. A review record also lists its
/// changed files, which needs the repository at `root`.
pub(crate) fn parts(source: &str, record: &str, root: Option<&Path>) -> Vec<Part> {
    let kind = type_of(record, source);
    if !matches!(
        kind,
        RecordType::Plan | RecordType::Adr | RecordType::Review
    ) {
        return Vec::new();
    }
    let mut out = vec![
        part("review-header", TargetKind::ReviewHeader, "Review header"),
        part(
            "review-sentence",
            TargetKind::ReviewSentence,
            "Summary sentence",
        ),
    ];
    // The grid has a row for each interface change that has an id.
    // A directive's name is written in the source: no mention, no parse.
    if source.contains("interface-change")
        && doc_of(source)
            .of("interface-change")
            .any(|(_, change)| change.id.is_some())
    {
        out.push(part(
            "review-grid",
            TargetKind::ReviewGrid,
            "Confidence grid",
        ));
    }
    if kind == RecordType::Review
        && let Some(root) = root
    {
        let git = Git::new(root);
        let heads = record::verified(&git, &record::header(source));
        if let (Some(base), Some(head)) = (heads.base, heads.head)
            && let Some(stat) = git.numstat(&base, &head)
        {
            out.push(part(
                "review-files",
                TargetKind::ReviewFile,
                "Reading order",
            ));
            for (path, _, _) in stat {
                let key = format!("review-files/{}", file_key(&path));
                out.push(part(&key, TargetKind::ReviewFile, &path));
            }
        }
    }
    out
}
