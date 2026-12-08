//! The hex console component library: the directive manifest, the embedded
//! stylesheet, script and icons, and the gallery page built from them.

pub mod frame;
pub mod gate;

use std::collections::BTreeSet;
use std::sync::OnceLock;

use rust_embed::RustEmbed;
use serde::Deserialize;

/// The built script, stylesheet and icon sprite.
#[derive(RustEmbed)]
#[folder = "assets/"]
#[include = "*.js"]
#[include = "*.css"]
#[include = "*.svg"]
pub struct Assets;

/// The gallery page frame and its fragments.
#[derive(RustEmbed)]
#[folder = "gallery/"]
#[include = "*.html"]
pub struct Gallery;

const MANIFEST_SOURCE: &str = include_str!("../components.toml");

/// How a directive is written in a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// A single line, `::name[label]{attrs}`.
    Leaf,
    /// A block with children, `:::name{attrs}`.
    Container,
    /// A leaf written as a fenced block, the fallback when the leaf pass fails.
    Fenced,
}

/// The value type of a directive attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttrType {
    String,
    Enum,
    Bool,
    Int,
    Id,
    StepRef,
    RecordRef,
    QueueRef,
}

/// One attribute of a directive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attr {
    pub name: String,
    pub ty: AttrType,
    /// The allowed values of an enum; empty for every other type.
    pub values: Vec<String>,
    pub required: bool,
    pub default: Option<String>,
    /// The lowest value of an int.
    pub min: Option<i64>,
    /// The highest value of an int, or the most items of a list-valued string.
    pub max: Option<i64>,
}

/// A child comment target of a directive: `<kind>:<key pattern>` in the manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub kind: String,
    pub key: String,
}

/// One directive and the element it renders to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directive {
    pub name: String,
    /// The primary form; the first entry of `forms`.
    pub form: Form,
    /// Every accepted form.
    pub forms: Vec<Form>,
    pub element: String,
    pub attrs: Vec<Attr>,
    /// `None` when the row declares no `targets`; `Some(vec![])` means the
    /// directive is the only target.
    pub targets: Option<Vec<Target>>,
}

/// The attributes of one fence language; `*` applies to every fence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fence {
    pub lang: String,
    pub attrs: Vec<Attr>,
}

/// The parsed `components.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub directives: Vec<Directive>,
    pub fences: Vec<Fence>,
    /// Content elements the renderer emits without a directive.
    pub content_extra: Vec<String>,
    pub chrome: Vec<String>,
    pub parts: Vec<String>,
    /// Gallery fragment file names in display order.
    pub fragments: Vec<String>,
}

/// A manifest that does not hold together; every variant names its entry.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ManifestError {
    #[error("components.toml does not parse: {0}")]
    Parse(String),
    #[error("directive `{entry}`: unknown form `{form}`")]
    UnknownForm { entry: String, form: String },
    #[error("attribute `{entry}`: unknown type `{ty}`")]
    UnknownType { entry: String, ty: String },
    #[error("`{entry}`: element `{element}` is already used")]
    DuplicateElement { entry: String, element: String },
    #[error("directive `{0}` appears twice")]
    DuplicateDirective(String),
    #[error("attribute `{0}` appears twice")]
    DuplicateAttr(String),
    #[error("attribute `{0}`: an enum needs values")]
    EmptyEnum(String),
    #[error("attribute `{0}`: only an enum takes values")]
    StrayValues(String),
    #[error("attribute `{0}`: the default is not one of the values")]
    DefaultNotInValues(String),
    #[error("directive `{0}`: `forms` must start with `form` and hold no form twice")]
    BadForms(String),
    #[error("directive `{entry}`: target `{target}` is not `<kind>:<key pattern>`")]
    BadTarget { entry: String, target: String },
    #[error("fence `{0}` appears twice")]
    DuplicateFence(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawManifest {
    #[serde(default)]
    directive: Vec<RawDirective>,
    #[serde(default)]
    fence: Vec<RawFence>,
    #[serde(default)]
    content_extra: Vec<String>,
    #[serde(default)]
    chrome: Vec<String>,
    #[serde(default)]
    parts: Vec<String>,
    gallery: RawGallery,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDirective {
    name: String,
    form: String,
    #[serde(default)]
    forms: Vec<String>,
    element: String,
    #[serde(default)]
    attr: Vec<RawAttr>,
    targets: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFence {
    lang: String,
    #[serde(default)]
    attr: Vec<RawAttr>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAttr {
    name: String,
    #[serde(rename = "type")]
    ty: String,
    #[serde(default)]
    values: Vec<String>,
    #[serde(default)]
    required: bool,
    default: Option<String>,
    min: Option<i64>,
    max: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGallery {
    fragments: Vec<String>,
}

fn parse_form(entry: &str, form: &str) -> Result<Form, ManifestError> {
    match form {
        "leaf" => Ok(Form::Leaf),
        "container" => Ok(Form::Container),
        "fenced" => Ok(Form::Fenced),
        other => Err(ManifestError::UnknownForm {
            entry: entry.to_owned(),
            form: other.to_owned(),
        }),
    }
}

fn parse_type(entry: &str, ty: &str) -> Result<AttrType, ManifestError> {
    match ty {
        "string" => Ok(AttrType::String),
        "enum" => Ok(AttrType::Enum),
        "bool" => Ok(AttrType::Bool),
        "int" => Ok(AttrType::Int),
        "id" => Ok(AttrType::Id),
        "step-ref" => Ok(AttrType::StepRef),
        "record-ref" => Ok(AttrType::RecordRef),
        "queue-ref" => Ok(AttrType::QueueRef),
        other => Err(ManifestError::UnknownType {
            entry: entry.to_owned(),
            ty: other.to_owned(),
        }),
    }
}

fn parse_attr(directive: &str, raw: RawAttr) -> Result<Attr, ManifestError> {
    let entry = format!("{directive}.{}", raw.name);
    let ty = parse_type(&entry, &raw.ty)?;
    if ty == AttrType::Enum {
        if raw.values.is_empty() {
            return Err(ManifestError::EmptyEnum(entry));
        }
        if raw
            .default
            .as_ref()
            .is_some_and(|d| !raw.values.contains(d))
        {
            return Err(ManifestError::DefaultNotInValues(entry));
        }
    } else if !raw.values.is_empty() {
        return Err(ManifestError::StrayValues(entry));
    }
    Ok(Attr {
        name: raw.name,
        ty,
        values: raw.values,
        required: raw.required,
        default: raw.default,
        min: raw.min,
        max: raw.max,
    })
}

fn parse_attrs(owner: &str, raw: Vec<RawAttr>) -> Result<Vec<Attr>, ManifestError> {
    let mut seen = BTreeSet::new();
    let mut attrs = Vec::with_capacity(raw.len());
    for attr in raw {
        if !seen.insert(attr.name.clone()) {
            return Err(ManifestError::DuplicateAttr(format!(
                "{owner}.{}",
                attr.name
            )));
        }
        attrs.push(parse_attr(owner, attr)?);
    }
    Ok(attrs)
}

fn parse_forms(raw: &RawDirective, form: Form) -> Result<Vec<Form>, ManifestError> {
    if raw.forms.is_empty() {
        return Ok(vec![form]);
    }
    let mut forms = Vec::with_capacity(raw.forms.len());
    for name in &raw.forms {
        let parsed = parse_form(&raw.name, name)?;
        if forms.contains(&parsed) {
            return Err(ManifestError::BadForms(raw.name.clone()));
        }
        forms.push(parsed);
    }
    if forms.first() == Some(&form) {
        Ok(forms)
    } else {
        Err(ManifestError::BadForms(raw.name.clone()))
    }
}

fn parse_targets(entry: &str, raw: Vec<String>) -> Result<Vec<Target>, ManifestError> {
    raw.into_iter()
        .map(|target| {
            let valid = target.split_once(':').filter(|(kind, key)| {
                !key.is_empty()
                    && kind.starts_with(|c: char| c.is_ascii_lowercase())
                    && kind.chars().all(|c| c.is_ascii_lowercase() || c == '-')
            });
            match valid {
                Some((kind, key)) => Ok(Target {
                    kind: kind.to_owned(),
                    key: key.to_owned(),
                }),
                None => Err(ManifestError::BadTarget {
                    entry: entry.to_owned(),
                    target,
                }),
            }
        })
        .collect()
}

fn parse_directive(
    raw: RawDirective,
    names: &mut BTreeSet<String>,
    elements: &mut BTreeSet<String>,
) -> Result<Directive, ManifestError> {
    if !names.insert(raw.name.clone()) {
        return Err(ManifestError::DuplicateDirective(raw.name));
    }
    let form = parse_form(&raw.name, &raw.form)?;
    let forms = parse_forms(&raw, form)?;
    claim_element(elements, &raw.name, &raw.element)?;
    let attrs = parse_attrs(&raw.name, raw.attr)?;
    let targets = raw
        .targets
        .map(|targets| parse_targets(&raw.name, targets))
        .transpose()?;
    Ok(Directive {
        name: raw.name,
        form,
        forms,
        element: raw.element,
        attrs,
        targets,
    })
}

fn claim_element(
    elements: &mut BTreeSet<String>,
    entry: &str,
    element: &str,
) -> Result<(), ManifestError> {
    if elements.insert(element.to_owned()) {
        Ok(())
    } else {
        Err(ManifestError::DuplicateElement {
            entry: entry.to_owned(),
            element: element.to_owned(),
        })
    }
}

impl Manifest {
    /// Parses and validates a manifest.
    ///
    /// # Errors
    ///
    /// Returns [`ManifestError`] naming the entry for a TOML fault, an unknown
    /// form or attribute type, a duplicate directive, attribute, fence or
    /// element, an enum without values, a `forms` list that does not start
    /// with `form`, or a malformed target.
    pub fn parse(source: &str) -> Result<Self, ManifestError> {
        let raw: RawManifest =
            toml::from_str(source).map_err(|error| ManifestError::Parse(error.to_string()))?;
        let mut names = BTreeSet::new();
        let mut elements = BTreeSet::new();
        let mut directives = Vec::with_capacity(raw.directive.len());
        for directive in raw.directive {
            directives.push(parse_directive(directive, &mut names, &mut elements)?);
        }
        let mut langs = BTreeSet::new();
        let mut fences = Vec::with_capacity(raw.fence.len());
        for fence in raw.fence {
            if !langs.insert(fence.lang.clone()) {
                return Err(ManifestError::DuplicateFence(fence.lang));
            }
            let attrs = parse_attrs(&format!("fence {}", fence.lang), fence.attr)?;
            fences.push(Fence {
                lang: fence.lang,
                attrs,
            });
        }
        for element in &raw.content_extra {
            claim_element(&mut elements, "content_extra", element)?;
        }
        for element in &raw.chrome {
            claim_element(&mut elements, "chrome", element)?;
        }
        let mut parts = BTreeSet::new();
        for part in &raw.parts {
            if !parts.insert(part.as_str()) {
                return Err(ManifestError::DuplicateElement {
                    entry: "parts".to_owned(),
                    element: part.clone(),
                });
            }
        }
        Ok(Self {
            directives,
            fences,
            content_extra: raw.content_extra,
            chrome: raw.chrome,
            parts: raw.parts,
            fragments: raw.gallery.fragments,
        })
    }

    /// Every element: the directive elements, `content_extra`, then `chrome`.
    pub fn elements(&self) -> impl Iterator<Item = &str> {
        self.directives
            .iter()
            .map(|directive| directive.element.as_str())
            .chain(self.content_extra.iter().map(String::as_str))
            .chain(self.chrome.iter().map(String::as_str))
    }

    /// The directive that renders to `element`, if any.
    #[must_use]
    pub fn directive_for(&self, element: &str) -> Option<&Directive> {
        self.directives
            .iter()
            .find(|directive| directive.element == element)
    }
}

/// The manifest embedded in this crate, parsed once.
///
/// # Errors
///
/// Returns the [`ManifestError`] of `components.toml` when it is invalid.
pub fn manifest() -> Result<&'static Manifest, ManifestError> {
    static PARSED: OnceLock<Result<Manifest, ManifestError>> = OnceLock::new();
    PARSED
        .get_or_init(|| Manifest::parse(MANIFEST_SOURCE))
        .as_ref()
        .map_err(Clone::clone)
}

/// The cache-busting URL of an embedded asset: `/assets/<hash>/<file>`, the
/// hash being the first 16 hex digits of its SHA-256.
#[must_use]
pub fn asset_url(file: &str) -> Option<String> {
    let embedded = Assets::get(file)?;
    let digest = embedded.metadata.sha256_hash();
    let head = digest.first_chunk::<8>()?;
    Some(format!("/assets/{:016x}/{file}", u64::from_be_bytes(*head)))
}

/// A gallery page that cannot be built.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GalleryError {
    #[error("no gallery section `g-{0}`")]
    Missing(String),
    #[error(transparent)]
    Manifest(#[from] ManifestError),
    #[error("gallery file `{0}` is not embedded or not UTF-8")]
    File(String),
    #[error("asset `{0}` is not embedded")]
    Asset(String),
    #[error("unknown placeholder `{0}`")]
    Placeholder(String),
}

struct Section {
    id: String,
    heading: String,
}

fn attr_value<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let (_, after) = tag.split_once(&format!(" {name}=\""))?;
    after.split_once('"').map(|(value, _)| value)
}

fn strip_tags(html: &str) -> String {
    let mut text = String::new();
    let mut rest = html;
    while let Some((before, after)) = rest.split_once('<') {
        text.push_str(before);
        rest = after.split_once('>').map_or("", |(_, tail)| tail);
    }
    text.push_str(rest);
    text
}

/// The `g-` sections of one fragment in document order, each with the text of
/// its first `h2`.
fn sections(html: &str) -> Vec<Section> {
    let mut found = Vec::new();
    let mut rest = html;
    while let Some((_, after)) = rest.split_once("<section") {
        let Some((tag, body)) = after.split_once('>') else {
            break;
        };
        rest = body;
        let Some(id) = attr_value(tag, "id").filter(|id| id.starts_with("g-")) else {
            continue;
        };
        let own = body.split_once("<section").map_or(body, |(head, _)| head);
        let heading = own
            .split_once("<h2")
            .and_then(|(_, tail)| tail.split_once('>'))
            .and_then(|(_, tail)| tail.split_once("</h2>"))
            .map(|(text, _)| strip_tags(text).trim().to_owned())
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| id.to_owned());
        found.push(Section {
            id: id.to_owned(),
            heading,
        });
    }
    found
}

fn index_html(found: &[Section]) -> String {
    let mut html = String::from("<ul>");
    for section in found {
        for piece in [
            "<li><a href=\"#",
            &section.id,
            "\">",
            &section.heading,
            "</a></li>",
        ] {
            html.push_str(piece);
        }
    }
    html.push_str("</ul>");
    html
}

fn check_sections(manifest: &Manifest, found: &[Section]) -> Result<(), GalleryError> {
    let wanted = manifest
        .elements()
        .chain(manifest.parts.iter().map(String::as_str));
    for name in wanted {
        let id = format!("g-{name}");
        if !found.iter().any(|section| section.id == id) {
            return Err(GalleryError::Missing(name.to_owned()));
        }
    }
    Ok(())
}

/// Builds the gallery page from a manifest, a page frame and the fragments in
/// display order. [`gallery_html`] calls it with the embedded files.
///
/// # Errors
///
/// Returns [`GalleryError::Missing`] when a manifest element, chrome element or
/// part has no section, and [`GalleryError::Placeholder`] or
/// [`GalleryError::Asset`] when the frame holds a placeholder it cannot fill.
pub fn render_gallery(
    manifest: &Manifest,
    shell: &str,
    fragments: &[&str],
    ws: bool,
) -> Result<String, GalleryError> {
    let found: Vec<Section> = fragments.iter().flat_map(|html| sections(html)).collect();
    check_sections(manifest, &found)?;

    let mut page =
        String::with_capacity(shell.len() + fragments.iter().map(|f| f.len()).sum::<usize>());
    let mut rest = shell;
    while let Some(at) = next_placeholder(rest) {
        let (before, from) = rest.split_at(at);
        page.push_str(before);
        let (name, tail) = take_placeholder(from)?;
        match name {
            Placeholder::Ws => page.push_str(if ws { " data-ws=\"/ws/v1\"" } else { "" }),
            Placeholder::Asset(file) => {
                page.push_str(
                    &asset_url(file).ok_or_else(|| GalleryError::Asset(file.to_owned()))?,
                );
            }
            Placeholder::Index => page.push_str(&index_html(&found)),
            Placeholder::DiagramCss => {
                // Same rule as the console shell: link only for a page that holds a block.
                let drawn = fragments.iter().any(|html| {
                    html.contains("<hex-diagram") || html.contains(" class=\"dg-off\"")
                });
                if let (true, Some(css)) = (drawn, asset_url("hex-diagram.css")) {
                    page.push_str("<link rel=\"stylesheet\" href=\"");
                    page.push_str(&css);
                    page.push_str("\">");
                }
            }
            Placeholder::Fragments => fragments.iter().for_each(|html| page.push_str(html)),
        }
        rest = tail;
    }
    page.push_str(rest);
    Ok(page)
}

enum Placeholder<'a> {
    Ws,
    Asset(&'a str),
    Index,
    DiagramCss,
    Fragments,
}

const CURLY: &str = "{{";
const COMMENT: &str = "<!--hex:";

fn next_placeholder(text: &str) -> Option<usize> {
    match (text.find(CURLY), text.find(COMMENT)) {
        (Some(curly), Some(comment)) => Some(curly.min(comment)),
        (curly, comment) => curly.or(comment),
    }
}

/// Reads the placeholder `text` starts with and returns it with the text after it.
fn take_placeholder(text: &str) -> Result<(Placeholder<'_>, &str), GalleryError> {
    let (open, close) = if text.starts_with(CURLY) {
        (CURLY, "}}")
    } else {
        (COMMENT, "-->")
    };
    let inner = text.strip_prefix(open).unwrap_or(text);
    let (name, tail) = inner
        .split_once(close)
        .ok_or_else(|| GalleryError::Placeholder(format!("{open} without {close}")))?;
    let placeholder = match (open, name) {
        (CURLY, "ws") => Placeholder::Ws,
        (CURLY, _) if name.starts_with("asset:") => {
            Placeholder::Asset(name.strip_prefix("asset:").unwrap_or(name))
        }
        (COMMENT, "index") => Placeholder::Index,
        (COMMENT, "diagram-css") => Placeholder::DiagramCss,
        (COMMENT, "fragments") => Placeholder::Fragments,
        _ => return Err(GalleryError::Placeholder(format!("{open}{name}{close}"))),
    };
    Ok((placeholder, tail))
}

fn embedded_text(file: &str) -> Result<String, GalleryError> {
    Gallery::get(file)
        .and_then(|embedded| String::from_utf8(embedded.data.into_owned()).ok())
        .ok_or_else(|| GalleryError::File(file.to_owned()))
}

/// The gallery page: `shell.html` with the fragments inserted in manifest
/// order, a section index, asset links from [`asset_url`], and `data-ws` on
/// `hex-shell` only when `ws` is set. The same input gives the same bytes.
///
/// # Errors
///
/// Returns [`GalleryError`] when the manifest is invalid, a file is not
/// embedded, a section is missing or the frame holds an unknown placeholder.
pub fn gallery_html(ws: bool) -> Result<String, GalleryError> {
    let manifest = manifest()?;
    let shell = embedded_text("shell.html")?;
    let texts = manifest
        .fragments
        .iter()
        .map(|name| embedded_text(name))
        .collect::<Result<Vec<_>, _>>()?;
    let fragments: Vec<&str> = texts.iter().map(String::as_str).collect();
    render_gallery(manifest, &shell, &fragments, ws)
}
