//! The black-box review view at `/r/<path>/review`, and what a
//! review record adds to the common view.
//!
//! Sections 0 to 4 serve a plan, an ADR and a review record; 5 and 6 serve a
//! review record only. The page shows no score and no total: the grid prints
//! each cell's words, and the counts are three separate pills.

use crate::console::ConsoleState;
use crate::console::error::Error;
use crate::console::model::RecordType;
use crate::console::records::ViewModel;
use crate::console::render::{
    Doc, RenderCtx, Rendered, Spec, TargetKind, Targets, doc_of, render_record,
};
use crate::console::review::evidence::{self, Cell, LEVELS, Model, State};
use crate::console::review::parts::file_key;
use crate::console::review::record::{self, Freshness, Header};
use crate::console::review::repo::{Git, Repo};
use crate::console::review::surfaces::{self, Loaded, glob_match};

use super::Html;
use super::record::PageBlock;
use super::shell::{Frame, document, esc, needs_you, overview_seed, unread_seed};
use super::typed::Typed;

/// Surface kinds in reading order: what a wire peer sees first.
const KIND_ORDER: [&str; 7] = ["wire", "cli", "exit", "api", "config", "http", "env"];

/// Names that look like interface contracts, offered as a hint when no
/// `surfaces.toml` declares any.
const CONTRACT_NAMES: [&str; 6] = [
    "openapi*",
    "*.proto",
    "*.schema.json",
    "**/golden/**",
    "**/snapshots/**",
    "*.api.md",
];

/// Everything one review page and one review header need.
struct Analysis {
    doc: Doc,
    model: Model,
    header: Header,
    base: Option<String>,
    head: Option<String>,
    freshness: Freshness,
    surfaces: Loaded,
    repo: Git,
    review: bool,
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

fn analyse(state: &ConsoleState, model: &ViewModel) -> Analysis {
    let root = &state.config.worktree;
    let repo = Git::new(root);
    let doc = doc_of(&model.source);
    let review = model.detected.record_type == RecordType::Review;
    let header = if review {
        record::header(&model.source)
    } else {
        Header::default()
    };
    let heads = record::verified(&repo, &header);
    let head = if review {
        heads.head.clone()
    } else {
        repo.head()
    };
    let surfaces = surfaces::load(root);
    let named: Vec<&str> = doc
        .of("interface-change")
        .filter_map(|(_, change)| change.get("surface"))
        .collect();
    let globs: Vec<String> = match &surfaces {
        Loaded::Declared(list) => list
            .iter()
            .filter(|s| named.contains(&s.name.as_str()))
            .flat_map(|s| s.paths.clone())
            .collect(),
        _ => Vec::new(),
    };
    let reviewed = |path: &str| {
        if globs.is_empty() {
            !path.starts_with(".agents/")
        } else {
            globs.iter().any(|glob| glob_match(glob, path))
        }
    };
    let built = evidence::build(&doc, &repo, head.as_deref(), &reviewed);
    let freshness = if review {
        record::freshness(&repo, head.as_deref(), &model.path)
    } else {
        Freshness::Fresh
    };
    Analysis {
        doc,
        model: built,
        header,
        base: heads.base,
        head,
        freshness,
        surfaces,
        repo,
        review,
    }
}

/// The pills "<n> interface changes", "<n> breaking" and "<n> not verified".
fn count_pills(model: &Model) -> String {
    format!(
        "<hex-pill state=\"info\">{}</hex-pill> <hex-pill state=\"info\">{} breaking</hex-pill> \
         <hex-pill state=\"info\">{} not verified</hex-pill>",
        plural(model.rows.len(), "interface change", "interface changes"),
        model.breaking,
        model.not_verified.len(),
    )
}

fn stale_pill(freshness: Freshness) -> &'static str {
    match freshness {
        Freshness::Stale => " <hex-pill state=\"blocked\">stale</hex-pill>",
        _ => "",
    }
}

/// `/r/<path>/review`: the review of the record at `path`.
///
/// # Errors
/// `not_found` for a path that is no plan, ADR or review record.
pub(super) fn page(state: &ConsoleState, path: &str) -> Result<Html, Error> {
    let model = state.records.view_model(path)?;
    let kind = match model.detected.record_type {
        RecordType::Plan => "plan",
        RecordType::Adr => "adr",
        RecordType::Review => "review",
        _ => return Err(Error::not_found("this path has no page")),
    };
    let analysis = analyse(state, &model);
    let title = format!("Black-box review: {}", title_of(&model));
    let mut main = String::new();
    put!(
        main,
        "<article id=\"review\" data-path=\"{}\">\n",
        esc(path)
    );
    main.push_str(&header_section(&analysis, &model, &title, kind));
    main.push_str(&sentence_section(&analysis, &model));
    let rendered = render_record(&model.source, &RenderCtx::new(&model.path));
    main.push_str(&changes_section(&analysis, &model, &rendered));
    main.push_str(&grid_section(&analysis.model));
    main.push_str(&unverified_section(&analysis, &rendered));
    if analysis.review {
        main.push_str(&files_section(&analysis));
    }
    main.push_str("</article>\n");
    document(&Frame {
        title: &title,
        current: None,
        needs: needs_you(state),
        unread: &unread_seed(state),
        overview: &overview_seed(state),
        main: &main,
    })
    .map(Html)
}

/// The `data-c` attribute of the review target `key` (or of `path` under `base`
/// when `key` is empty): the one helper writes it, so it obeys the key grammar.
fn mark(base: &str, key: &str, kind: TargetKind, label: &str) -> String {
    let spec = if base.is_empty() {
        Spec {
            base: "",
            id: Some(key),
            path: "",
            kind,
            label,
            lines: None,
            span: None,
        }
    } else {
        Spec {
            base,
            id: None,
            path: key,
            kind,
            label,
            lines: None,
            span: None,
        }
    };
    Targets::default().target(&spec).unwrap_or_default()
}

fn title_of(model: &ViewModel) -> String {
    model
        .source
        .lines()
        .find_map(|line| line.strip_prefix("# "))
        .map_or_else(|| model.path.clone(), |t| t.trim().to_owned())
}

fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

fn header_section(a: &Analysis, model: &ViewModel, title: &str, kind: &str) -> String {
    let path = esc(&model.path);
    let range = match (&a.header.base, &a.header.head) {
        (Some(base), Some(head)) => format!(
            " <span>base <code>{}</code>, head <code>{}</code></span>",
            esc(short(base)),
            esc(short(head))
        ),
        _ => String::new(),
    };
    let state = plan_state(&model.source)
        .filter(|_| model.detected.record_type == RecordType::Plan)
        .map_or_else(String::new, |word| {
            format!(" <span class=\"chip\">State: {}</span>", esc(&word))
        });
    let notice = match &a.surfaces {
        Loaded::Refused(why) => format!("<p role=\"note\">{}</p>\n", esc(why)),
        _ => String::new(),
    };
    format!(
        "<hex-record-header id=\"review-header\"{} data-path=\"{path}\">\n\
         <nav aria-label=\"Breadcrumb\">\n<ol>\n<li><a href=\"/\">Home</a></li>\n\
         <li><a href=\"/r/{path}\">{}</a></li>\n<li aria-current=\"page\">Black-box review</li>\n\
         </ol>\n</nav>\n<h1>{}</h1>\n<p><span class=\"chip\">{kind}</span>{state}{}{range}</p>\n\
         {notice}</hex-record-header>\n",
        mark(
            "",
            "review-header",
            TargetKind::ReviewHeader,
            "Review header"
        ),
        esc(&title_of(model)),
        esc(title),
        stale_pill(a.freshness),
    )
}

/// The first word of a plan's `State:` line, in its status block.
fn plan_state(source: &str) -> Option<String> {
    source.lines().take(40).find_map(|line| {
        let line = line.trim_start().trim_start_matches(['-', '*', ' ']);
        let value = line.trim_start_matches("**").strip_prefix("State:")?;
        let word: String = value
            .trim_start_matches("**")
            .trim()
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '-')
            .collect();
        (!word.is_empty()).then_some(word)
    })
}

/// The first paragraph of the review record, or of `## Interface changes`.
fn sentence_of(source: &str, review: bool) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let start = lines.iter().position(|line| {
        let line = line.trim_end();
        if review {
            line == "## Black-box review"
        } else {
            line.eq_ignore_ascii_case("## Interface changes")
        }
    });
    let mut paragraph: Vec<&str> = Vec::new();
    for line in lines.iter().skip(start.map_or(lines.len(), |at| at + 1)) {
        let trimmed = line.trim();
        let skip = trimmed.is_empty()
            || trimmed.starts_with("<!--")
            || (review && trimmed.starts_with("- "));
        if skip && paragraph.is_empty() {
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with([':', '|', '#']) {
            break;
        }
        paragraph.push(trimmed);
    }
    paragraph.join(" ").replace('`', "")
}

fn sentence_section(a: &Analysis, model: &ViewModel) -> String {
    let sentence = sentence_of(&model.source, a.review);
    let body = if sentence.is_empty() {
        "No summary sentence.".to_owned()
    } else {
        esc(&sentence)
    };
    format!(
        "<p id=\"review-sentence\"{}>{body}</p>\n<p>{}</p>\n",
        mark(
            "",
            "review-sentence",
            TargetKind::ReviewSentence,
            "Summary sentence"
        ),
        count_pills(&a.model)
    )
}

/// The rendered card of the interface change `id`, when it is a top-level block.
fn card_of(blocks: &[crate::console::render::Block], id: &str) -> Option<String> {
    let needle = format!(" id=\"x-{id}\"");
    blocks
        .iter()
        .find(|b| b.html.starts_with("<hex-interface-change") && b.html.contains(&needle))
        .map(|b| b.html.clone())
}

fn changes_section(a: &Analysis, model: &ViewModel, rendered: &Rendered) -> String {
    let chosen = if model.detected.record_type == RecordType::Adr {
        crate::console::render::chosen_option(&model.source)
    } else {
        None
    };
    let mut changes: Vec<_> = a.doc.of("interface-change").map(|(_, e)| e).collect();
    // The chosen option's blocks first; the sort is stable, so the rest keep their order.
    changes.sort_by_key(|e| chosen.is_none() || e.get("option") != chosen.as_deref());
    let mut groups: Vec<(String, String)> = Vec::new();
    for change in changes {
        let surface = change.get("surface").unwrap_or("unnamed").to_owned();
        let card = change
            .id
            .as_deref()
            .and_then(|id| card_of(&rendered.blocks, id))
            .unwrap_or_else(|| format!("<p>{}</p>", esc(&change.label)));
        match groups.iter_mut().find(|(name, _)| *name == surface) {
            Some((_, html)) => html.push_str(&card),
            None => groups.push((surface, card)),
        }
    }
    let mut out = String::from(
        "<section aria-labelledby=\"rv-changes\">\n<h2 id=\"rv-changes\">Interface changes</h2>\n",
    );
    if groups.is_empty() {
        out.push_str("<p>No interface change.</p>\n");
    }
    for (surface, cards) in groups {
        put!(out, "<h3>{}</h3>\n{cards}\n", esc(&surface));
    }
    out.push_str("</section>\n");
    out
}

fn cell_html(cell: Option<&Cell>) -> String {
    match cell {
        None => "<td data-state=\"none\">none</td>".to_owned(),
        Some(cell) => {
            let state = match cell.state {
                State::Fail => "fail",
                State::Pass => "pass",
                State::Muted => "muted",
            };
            format!("<td data-state=\"{state}\">{}</td>", esc(&cell.text))
        }
    }
}

fn grid_section(model: &Model) -> String {
    let mut out = String::from(
        "<section aria-labelledby=\"rv-grid\">\n<h2 id=\"rv-grid\">Confidence</h2>\n\
         <p><code>ran</code> results are the author's claim until a review re-checks them.</p>\n",
    );
    if model.rows.is_empty() {
        out.push_str("<p>No interface change to grade.</p>\n</section>\n");
        return out;
    }
    put!(
        out,
        "<table id=\"review-grid\"{} class=\"rv-grid\">\n<thead><tr><th scope=\"col\">Interface change</th>",
        mark("", "review-grid", TargetKind::ReviewGrid, "Confidence grid")
    );
    for level in LEVELS {
        put!(out, "<th scope=\"col\">{level}</th>");
    }
    out.push_str("</tr></thead>\n<tbody>\n");
    for row in &model.rows {
        put!(out, "<tr><th scope=\"row\">{}</th>", esc(&row.label));
        for cell in &row.cells {
            out.push_str(&cell_html(cell.as_ref()));
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</tbody>\n</table>\n</section>\n");
    out
}

fn unverified_section(a: &Analysis, rendered: &Rendered) -> String {
    let mut out = String::from(
        "<section aria-labelledby=\"rv-unverified\">\n<h2 id=\"rv-unverified\">Not verified</h2>\n",
    );
    if a.model.not_verified.is_empty() {
        out.push_str("<p>Every interface change has a qualifying pass.</p>\n");
    } else {
        out.push_str("<ul>\n");
        for item in &a.model.not_verified {
            put!(out, "<li>{}</li>\n", esc(&item.label));
        }
        out.push_str("</ul>\n");
    }
    for block in rendered
        .blocks
        .iter()
        .filter(|b| b.html.starts_with("<hex-not-verified"))
    {
        out.push_str(&block.html);
        out.push('\n');
    }
    out.push_str("</section>\n");
    out
}

/// A changed file with its line counts and, when declared, its surface.
struct Changed {
    path: String,
    added: u64,
    removed: u64,
    surface: Option<(String, String)>,
}

fn rank(kind: &str) -> usize {
    KIND_ORDER
        .iter()
        .position(|k| *k == kind)
        .unwrap_or(KIND_ORDER.len())
}

fn files_section(a: &Analysis) -> String {
    let mut out = String::from(
        "<section aria-labelledby=\"rv-files\">\n<h2 id=\"rv-files\">Reading order</h2>\n",
    );
    let stat = match (&a.base, &a.head) {
        (Some(base), Some(head)) => a.repo.numstat(base, head),
        _ => None,
    };
    let Some(stat) = stat else {
        out.push_str("<p>The changed files are not available: Base or Head does not resolve.</p>\n</section>\n");
        return out;
    };
    let declared: &[surfaces::Surface] = match &a.surfaces {
        Loaded::Declared(list) => list,
        _ => &[],
    };
    let mut files: Vec<Changed> = stat
        .into_iter()
        .map(|(path, added, removed)| {
            let surface = declared
                .iter()
                .find(|s| s.paths.iter().any(|g| glob_match(g, &path)))
                .map(|s| (s.name.clone(), s.kind.clone()));
            Changed {
                path,
                added,
                removed,
                surface,
            }
        })
        .collect();
    if declared.is_empty() {
        out.push_str("<p>No surface declaration: the files are in changed-file order.</p>\n");
        if files.iter().any(|f| looks_like_contract(&f.path)) {
            out.push_str("<p><span class=\"chip\">Files that look like interface contracts changed</span></p>\n");
        }
    } else {
        files.sort_by_key(|f| {
            f.surface
                .as_ref()
                .map_or(usize::MAX, |(_, kind)| rank(kind))
        });
    }
    put!(
        out,
        "<ol id=\"review-files\"{}>\n",
        mark("", "review-files", TargetKind::ReviewFile, "Reading order")
    );
    for file in &files {
        let key = file_key(&file.path);
        let surface = file
            .surface
            .as_ref()
            .map_or_else(String::new, |(name, kind)| {
                format!(" <span class=\"chip\">{} {}</span>", esc(kind), esc(name))
            });
        put!(
            out,
            "<li{}><code>{}</code> +{} -{}{surface}</li>\n",
            mark("review-files", &key, TargetKind::ReviewFile, &file.path),
            esc(&file.path),
            file.added,
            file.removed
        );
    }
    out.push_str("</ol>\n</section>\n");
    if !declared.is_empty() {
        let named: Vec<&str> = a
            .doc
            .of("interface-change")
            .filter_map(|(_, c)| c.get("surface"))
            .collect();
        let loose: Vec<&Changed> = files
            .iter()
            .filter(|f| {
                f.surface
                    .as_ref()
                    .is_some_and(|(name, _)| !named.contains(&name.as_str()))
            })
            .collect();
        out.push_str("<section aria-labelledby=\"rv-unaccounted\">\n<h2 id=\"rv-unaccounted\">Unaccounted</h2>\n");
        if loose.is_empty() {
            out.push_str(
                "<p>Every changed file inside a declared surface is named by a block.</p>\n",
            );
        } else {
            out.push_str("<ul>\n");
            for file in loose {
                put!(out, "<li><code>{}</code></li>\n", esc(&file.path));
            }
            out.push_str("</ul>\n");
        }
        out.push_str("</section>\n");
    }
    out
}

fn looks_like_contract(path: &str) -> bool {
    CONTRACT_NAMES
        .iter()
        .any(|glob| glob_match(glob, path) || glob_match(&format!("**/{glob}"), path))
}

/// What a review record adds to the common view: the counts and the stale
/// pill beside the type chip, and a link to the review page.
pub(super) fn apply(state: &ConsoleState, model: &ViewModel, _blocks: &mut [PageBlock]) -> Typed {
    let a = analyse(state, model);
    Typed {
        pills: format!("{} {}", stale_pill(a.freshness), count_pills(&a.model)),
        facts: format!(
            "<dt>Review</dt><dd><a href=\"/r/{}/review\">Black-box review</a></dd>\n",
            esc(&model.path)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sentence_is_the_first_paragraph_after_the_header_or_the_section_heading() {
        let review = "# R\n\n## Black-box review\n\n- Base: `a`\n- Head: `b`\n\nOne `thing`\nchanged.\n\nSecond.\n";
        assert_eq!(sentence_of(review, true), "One thing changed.");
        let plan = "# P\n\n## Interface changes\n\n<!-- slot -->\nA flag is added.\n\n:::x\n";
        assert_eq!(sentence_of(plan, false), "A flag is added.");
        assert_eq!(sentence_of("# P\n", false), "");
    }

    #[test]
    fn the_counts_read_in_the_singular_and_never_add_up() {
        let model = Model::default();
        let html = count_pills(&model);
        assert!(html.contains("0 interface changes") && html.contains("0 not verified"));
        assert_eq!(
            plural(1, "interface change", "interface changes"),
            "1 interface change"
        );
    }

    #[test]
    fn the_hint_names_match_contract_files_anywhere_in_the_tree() {
        for path in [
            "api/openapi.yaml",
            "x/y.proto",
            "a/b.schema.json",
            "t/golden/o.json",
            "docs/c.api.md",
        ] {
            assert!(looks_like_contract(path), "{path}");
        }
        assert!(!looks_like_contract("src/lib.rs"));
    }

    #[test]
    fn a_plan_state_is_the_first_word_of_its_state_line() {
        let plan = "# P\n\n## Status\n\n- State:   executing\n- Tier: high\n";
        assert_eq!(plan_state(plan).as_deref(), Some("executing"));
        assert_eq!(
            plan_state("State: handed-off (x)\n").as_deref(),
            Some("handed-off")
        );
        assert_eq!(plan_state("# P\n\nNo state here.\n"), None);
    }

    #[test]
    fn surface_kinds_rank_wire_first() {
        assert!(rank("wire") < rank("cli") && rank("env") < rank("unknown"));
    }
}
