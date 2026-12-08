//! The gallery fragments are the server-HTML contract: every `hex-*` tag and
//! every directive-element attribute in them is declared in `components.toml`.

use std::path::Path;

use hex_ui::{Manifest, manifest};

struct Tag {
    name: String,
    attrs: Vec<String>,
}

/// Every opening `hex-*` tag in `html` with its attribute names.
fn hex_tags(html: &str) -> Vec<Tag> {
    let mut tags = Vec::new();
    let mut rest = html;
    while let Some((_, after)) = rest.split_once("<hex-") {
        let (tag, tail) = read_tag(after);
        tags.push(tag);
        rest = tail;
    }
    tags
}

/// Reads one tag from the text after `<hex-`; returns it and the text after it.
fn read_tag(after: &str) -> (Tag, &str) {
    let name_end = after
        .find(|c: char| c.is_whitespace() || matches!(c, '>' | '/'))
        .unwrap_or(after.len());
    let (name, mut rest) = after.split_at(name_end);
    let mut attrs = Vec::new();
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        if let Some(tail) = rest.strip_prefix('>') {
            rest = tail;
            break;
        }
        if rest.is_empty() {
            break;
        }
        let end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '=' | '>' | '/'))
            .unwrap_or(rest.len());
        let (attr, tail) = rest.split_at(end);
        rest = tail;
        if attr.is_empty() {
            rest = rest.get(1..).unwrap_or("");
            continue;
        }
        attrs.push(attr.to_owned());
        if let Some(value) = rest.strip_prefix('=') {
            rest = match value.chars().next() {
                Some(quote @ ('"' | '\'')) => value
                    .get(1..)
                    .and_then(|quoted| quoted.split_once(quote))
                    .map_or("", |(_, tail)| tail),
                _ => value
                    .find(|c: char| c.is_whitespace() || c == '>')
                    .map_or("", |at| value.split_at(at).1),
            };
        }
    }
    (
        Tag {
            name: format!("hex-{name}"),
            attrs,
        },
        rest,
    )
}

fn is_global(attr: &str) -> bool {
    matches!(attr, "id" | "class" | "role" | "hidden" | "tabindex")
        || attr.starts_with("data-")
        || attr.starts_with("aria-")
}

/// Faults of `html` against `manifest`, one line each.
fn faults(manifest: &Manifest, html: &str) -> Vec<String> {
    let known: Vec<&str> = manifest.elements().collect();
    let mut found = Vec::new();
    for tag in hex_tags(html) {
        let element = tag.name.as_str();
        if !known.contains(&element) {
            found.push(format!("unknown element <{element}>"));
            continue;
        }
        let Some(directive) = manifest.directive_for(element) else {
            continue;
        };
        for attr in tag.attrs.iter().filter(|attr| !is_global(attr)) {
            if !directive
                .attrs
                .iter()
                .any(|declared| declared.name == *attr)
            {
                found.push(format!(
                    "<{element}> has `{attr}`, which the `{}` directive does not declare",
                    directive.name
                ));
            }
        }
    }
    found
}

/// The page frame carries `{{...}}` placeholders, one of them inside a tag.
fn without_placeholders(html: &str) -> String {
    let mut text = String::new();
    let mut rest = html;
    while let Some((before, after)) = rest.split_once("{{") {
        text.push_str(before);
        rest = after.split_once("}}").map_or("", |(_, tail)| tail);
    }
    text.push_str(rest);
    text
}

#[test]
fn every_fragment_uses_only_declared_elements_and_attributes() {
    let manifest = manifest().expect("components.toml is valid");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("gallery");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("gallery directory")
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "html"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no gallery files in {}", dir.display());

    let mut all = Vec::new();
    for file in &files {
        let html = without_placeholders(&std::fs::read_to_string(file).expect("readable fragment"));
        let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("?");
        all.extend(
            faults(manifest, &html)
                .into_iter()
                .map(|fault| format!("{name}: {fault}")),
        );
    }
    assert!(
        all.is_empty(),
        "gallery drifted from components.toml:\n{}",
        all.join("\n")
    );
}

#[test]
fn the_manifest_declares_exactly_the_fragment_files() {
    let manifest = manifest().expect("components.toml is valid");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("gallery");
    let mut on_disk: Vec<String> = std::fs::read_dir(&dir)
        .expect("gallery directory")
        .filter_map(|entry| {
            entry
                .expect("directory entry")
                .file_name()
                .into_string()
                .ok()
        })
        .filter(|name| {
            Path::new(name).extension().is_some_and(|ext| ext == "html") && name != "shell.html"
        })
        .collect();
    on_disk.sort();
    let mut declared = manifest.fragments.clone();
    declared.sort();
    assert_eq!(declared, on_disk, "gallery/ against [gallery] fragments");
}

#[test]
fn the_checker_finds_an_unknown_element_and_an_undeclared_attribute() {
    let manifest = manifest().expect("components.toml is valid");
    let found = faults(
        manifest,
        "<hex-nothing></hex-nothing>\n<hex-pill state=\"done\" data-s=\"done\" id=x>ok</hex-pill>\n\
<hex-pill colour='red' aria-label=\"x\">no</hex-pill>\n<hex-shell data-ws=\"/ws/v1\" whatever>\
</hex-shell>",
    );
    assert_eq!(
        found,
        [
            "unknown element <hex-nothing>".to_owned(),
            "<hex-pill> has `colour`, which the `pill` directive does not declare".to_owned(),
        ]
    );
}

#[test]
fn global_attributes_are_allowed_everywhere() {
    for attr in [
        "id",
        "class",
        "role",
        "hidden",
        "tabindex",
        "data-act",
        "aria-live",
    ] {
        assert!(is_global(attr), "{attr}");
    }
    for attr in ["state", "tone", "style", "onclick"] {
        assert!(!is_global(attr), "{attr}");
    }
}
