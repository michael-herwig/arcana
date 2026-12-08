//! The manifest against the directive table of the console record, and the
//! gallery builder against its section rules.

use std::path::Path;

use hex_ui::{
    Attr, AttrType, Form, GalleryError, Manifest, ManifestError, gallery_html, manifest,
    render_gallery,
};

type AttrRow = (
    &'static str,
    AttrType,
    bool,
    &'static [&'static str],
    Option<&'static str>,
);
/// Name, primary form, accepted forms, element, attributes, child targets.
type Row = (
    &'static str,
    Form,
    &'static [Form],
    &'static str,
    &'static [AttrRow],
    &'static [&'static str],
);

const NONE: &[&str] = &[];
const STR: AttrType = AttrType::String;
const ENUM: AttrType = AttrType::Enum;
const INT: AttrType = AttrType::Int;
const ID: AttrType = AttrType::Id;

/// The directive table of the console record, one row per directive. A leaf
/// is `Form::Leaf` here; `want` swaps in the probe verdict.
const TABLE: &[Row] = &[
    (
        "callout",
        Form::Container,
        &[Form::Container],
        "hex-callout",
        &[
            (
                "kind",
                ENUM,
                false,
                &["note", "tip", "important", "warning", "caution"],
                Some("note"),
            ),
            ("title", STR, false, NONE, None),
        ],
        NONE,
    ),
    (
        "button",
        Form::Leaf,
        &[Form::Leaf],
        "hex-button",
        &[
            ("id", ID, true, NONE, None),
            ("label", STR, true, NONE, None),
            ("tone", ENUM, false, &["neutral", "primary", "danger"], None),
        ],
        NONE,
    ),
    (
        "choice",
        Form::Container,
        &[Form::Container],
        "hex-choice",
        &[
            ("id", ID, true, NONE, None),
            ("multiple", AttrType::Bool, false, NONE, None),
            ("submit", STR, false, NONE, None),
            ("label", STR, false, NONE, None),
            (
                "layout",
                ENUM,
                false,
                &["explore", "stack"],
                Some("explore"),
            ),
            ("against", STR, false, NONE, None),
            ("other", AttrType::Bool, false, NONE, Some("true")),
        ],
        &[
            "option:x-<id>",
            "option:option-<n>",
            "option:x-<choice id>-<n>",
        ],
    ),
    (
        "option",
        Form::Container,
        &[Form::Container, Form::Leaf],
        "hex-option",
        &[
            ("value", STR, true, NONE, None),
            ("label", STR, false, NONE, None),
            ("recommended", AttrType::Bool, false, NONE, None),
            ("effort", ENUM, false, &["S", "M", "L"], None),
            ("door", ENUM, false, &["one-way", "two-way"], None),
            ("id", ID, false, NONE, None),
        ],
        &["facet:<key>/li<n>", "code:x-<id>"],
    ),
    (
        "decision",
        Form::Leaf,
        &[Form::Leaf],
        "hex-decision",
        &[("ref", AttrType::QueueRef, true, NONE, None)],
        NONE,
    ),
    (
        "diagram",
        Form::Container,
        &[Form::Container],
        "hex-diagram",
        &[
            ("id", ID, false, NONE, None),
            ("caption", STR, false, NONE, None),
        ],
        &["diagram:x-<id>/n-<node id>"],
    ),
    (
        "dag",
        Form::Leaf,
        &[Form::Leaf],
        "hex-dag",
        &[
            (
                "plan",
                AttrType::RecordRef,
                false,
                NONE,
                Some("this record"),
            ),
            ("focus", STR, false, NONE, None),
        ],
        &["step:step-<id>"],
    ),
    (
        "step",
        Form::Leaf,
        &[Form::Leaf],
        "hex-step",
        &[
            ("ref", AttrType::StepRef, true, NONE, None),
            ("plan", AttrType::RecordRef, false, NONE, None),
        ],
        NONE,
    ),
    (
        "pill",
        Form::Leaf,
        &[Form::Leaf],
        "hex-pill",
        &[
            (
                "state",
                ENUM,
                false,
                &[
                    "pending", "active", "done", "failed", "blocked", "parked", "info",
                ],
                None,
            ),
            ("label", STR, false, NONE, None),
        ],
        NONE,
    ),
    (
        "tabs",
        Form::Container,
        &[Form::Container],
        "hex-tabs",
        &[
            ("id", ID, true, NONE, None),
            ("label", STR, false, NONE, None),
        ],
        &["tab:x-<id>/tab<n>"],
    ),
    (
        "formats",
        Form::Container,
        &[Form::Container],
        "hex-formats",
        &[
            ("id", ID, true, NONE, None),
            ("label", STR, false, NONE, None),
            ("show", STR, false, NONE, Some("json,toml,yaml")),
            (
                "default",
                ENUM,
                false,
                &["source", "json", "toml", "yaml"],
                Some("source"),
            ),
        ],
        &["lines:x-<id>-l<n>"],
    ),
    (
        "compare",
        Form::Container,
        &[Form::Container],
        "hex-compare",
        &[
            ("id", ID, true, NONE, None),
            ("label", STR, false, NONE, None),
            ("view", ENUM, false, &["side", "diff"], Some("side")),
            ("base", INT, false, NONE, Some("1")),
        ],
        &["side:x-<id>/side<n>"],
    ),
    (
        "matrix",
        Form::Container,
        &[Form::Container],
        "hex-matrix",
        &[
            ("id", ID, true, NONE, None),
            ("label", STR, false, NONE, None),
            ("for", STR, false, NONE, None),
            ("scale", INT, false, NONE, Some("5")),
        ],
        &[
            "matrix-row:x-<id>/r-<criterion slug>",
            "matrix-cell:x-<id>/r-<criterion slug>/c-<option value>",
        ],
    ),
    (
        "interface-change",
        Form::Container,
        &[Form::Container],
        "hex-interface-change",
        &[
            ("id", ID, true, NONE, None),
            ("label", STR, true, NONE, None),
            ("surface", STR, true, NONE, None),
            (
                "kind",
                ENUM,
                true,
                &["added", "changed", "removed", "deprecated"],
                None,
            ),
            (
                "compat",
                ENUM,
                false,
                &["compatible", "breaking", "unknown"],
                Some("unknown"),
            ),
            ("ref", STR, false, NONE, None),
            ("option", STR, false, NONE, None),
        ],
        &["example:<key>/ex<n>"],
    ),
    (
        "example",
        Form::Container,
        &[Form::Container],
        "hex-example",
        &[
            ("id", ID, false, NONE, None),
            ("label", STR, false, NONE, None),
            ("mode", ENUM, true, &["pseudo", "executed"], None),
            (
                "side",
                ENUM,
                false,
                &["before", "after", "only"],
                Some("only"),
            ),
            (
                "shape",
                ENUM,
                false,
                &["cli", "config", "http", "code"],
                Some("cli"),
            ),
            ("exit", INT, false, NONE, None),
            ("at", STR, false, NONE, None),
            ("ev", STR, false, NONE, None),
        ],
        &["code:x-<id>"],
    ),
    (
        "evidence",
        Form::Container,
        &[Form::Container],
        "hex-evidence",
        &[
            ("id", ID, true, NONE, None),
            ("label", STR, false, NONE, None),
            (
                "level",
                ENUM,
                true,
                &[
                    "none",
                    "static",
                    "unit",
                    "contract",
                    "black-box",
                    "real-env",
                    "probe",
                ],
                None,
            ),
            (
                "source",
                ENUM,
                true,
                &["ran", "ci", "cited", "planned"],
                None,
            ),
            (
                "result",
                ENUM,
                true,
                &["pass", "fail", "not-run", "unknown"],
                None,
            ),
            ("covers", STR, false, NONE, None),
            ("test", STR, false, NONE, None),
            ("cmd", STR, false, NONE, None),
            ("at", STR, false, NONE, None),
            ("run", STR, false, NONE, None),
            ("step", AttrType::StepRef, false, NONE, None),
            ("by", ENUM, false, &["author", "review"], Some("author")),
        ],
        NONE,
    ),
    (
        "not-verified",
        Form::Container,
        &[Form::Container],
        "hex-not-verified",
        &[
            ("id", ID, false, NONE, None),
            ("covers", STR, false, NONE, None),
        ],
        NONE,
    ),
    (
        "relations",
        Form::Leaf,
        &[Form::Leaf],
        "hex-relations",
        &[
            ("of", STR, false, NONE, Some("this record")),
            ("depth", INT, false, NONE, Some("1")),
            ("kinds", STR, false, NONE, None),
            ("view", ENUM, false, &["list", "trace"], Some("list")),
        ],
        &["relation:<key>/<record ref>"],
    ),
    (
        "records",
        Form::Leaf,
        &[Form::Leaf],
        "hex-records",
        &[
            ("kinds", STR, false, NONE, None),
            (
                "status",
                ENUM,
                false,
                &["open", "all", "needs-you"],
                Some("open"),
            ),
            (
                "group",
                ENUM,
                false,
                &["program", "kind", "none"],
                Some("program"),
            ),
            ("limit", INT, false, NONE, Some("50")),
        ],
        &[
            "records-row:rec-<kind>-<file slug>",
            "records-cell:rec-<plan slug>--pipe-<id lower>",
        ],
    ),
];

/// Value bounds of C-3404 and C-3406, keyed `directive.attr` or
/// `fence <lang>.attr`: (min, max). An attribute not listed has none.
const BOUNDS: &[(&str, Option<i64>, Option<i64>)] = &[
    ("compare.base", Some(1), None),
    ("matrix.scale", Some(2), Some(10)),
    ("relations.depth", Some(1), Some(2)),
    ("records.limit", Some(1), Some(200)),
    ("fence *.hl", None, Some(8)),
    ("fence *.start", Some(1), None),
    ("fence *.fold", Some(0), None),
    ("fence console.exit", Some(0), Some(255)),
    ("fence http.status", Some(100), Some(599)),
    ("fence tree.open", Some(0), None),
    ("fence mermaid.desc", None, Some(200)),
];

/// The `[[fence]]` table of C-3406: language, then its attributes.
const FENCES: &[(&str, &[AttrRow])] = &[
    (
        "*",
        &[
            ("id", ID, false, NONE, None),
            ("title", STR, false, NONE, None),
            ("hl", STR, false, NONE, None),
            ("start", INT, false, NONE, Some("1")),
            ("fold", INT, false, NONE, Some("30")),
            ("copy", AttrType::Bool, false, NONE, Some("true")),
            ("formats", STR, false, NONE, None),
        ],
    ),
    ("console", &[("exit", INT, false, NONE, None)]),
    ("http", &[("status", INT, false, NONE, None)]),
    ("tree", &[("open", INT, false, NONE, Some("2"))]),
    (
        "mermaid",
        &[
            ("id", ID, false, NONE, None),
            ("title", STR, false, NONE, None),
            ("desc", STR, false, NONE, None),
            ("render", AttrType::Bool, false, NONE, Some("true")),
        ],
    ),
];

/// The closed kind list of C-3434: a target's `<kind>` is one of these.
const KINDS: &[&str] = &[
    "record",
    "section",
    "paragraph",
    "quote",
    "list",
    "table",
    "image",
    "html",
    "item",
    "row",
    "cell",
    "code",
    "lines",
    "tree",
    "diagram",
    "callout",
    "choice",
    "option",
    "facet",
    "decision",
    "dag",
    "step",
    "tabs",
    "tab",
    "formats",
    "compare",
    "side",
    "matrix",
    "matrix-row",
    "matrix-cell",
    "interface-change",
    "example",
    "evidence",
    "not-verified",
    "relations",
    "relation",
    "records-row",
    "records-cell",
    "header",
    "outcome",
    "ledger",
    "ledger-item",
    "contract",
    "scenario",
    "clarify",
    "amendment",
    "overview",
    "slot",
    "review-header",
    "review-sentence",
    "review-grid",
    "review-file",
];

const CHROME: &[&str] = &[
    "hex-shell",
    "hex-record-header",
    "hex-palette",
    "hex-inbox",
    "hex-thread",
    "hex-composer",
    "hex-activity",
    "hex-status",
    "hex-time",
];

const PARTS: &[&str] = &[
    "prose",
    "table",
    "code",
    "tasklist",
    "chip",
    "heading-link",
    "kbd",
    "empty",
    "loading",
    "tabs",
    "trade-offs",
    "line-notes",
    "file-tree",
    "outcome",
    "ledger",
    "contract-card",
    "clarify",
    "timeline",
    "confidence",
    "explorer",
    "decisions",
    "slot-ruler",
    "slot-empty",
    "contract-index",
];

/// The form a leaf directive takes: `leaf` while the probe records a pass
/// (`leaf_pass`), the fenced form when it records that the leaf pass fails.
fn expected_leaf_form() -> Form {
    let verdict =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../hex/tests/probes/results/p-10.json");
    let text = std::fs::read_to_string(&verdict)
        .unwrap_or_else(|e| panic!("the P-10 verdict {} is unreadable: {e}", verdict.display()));
    let json: serde_json::Value =
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("p-10.json is not JSON: {e}"));
    match json.get("decision").and_then(serde_json::Value::as_str) {
        Some("fenced") => Form::Fenced,
        Some("leaf_pass") => Form::Leaf,
        other => panic!("p-10.json decision is {other:?}, not \"leaf_pass\" or \"fenced\""),
    }
}

fn want(form: Form, leaf: Form) -> Form {
    if form == Form::Leaf { leaf } else { form }
}

/// One attribute list against its table rows; `owner` keys `BOUNDS`.
fn assert_attrs(owner: &str, got: &[Attr], rows: &[AttrRow]) {
    assert_eq!(got.len(), rows.len(), "attribute count of {owner}");
    for (attr, (aname, ty, required, values, default)) in got.iter().zip(rows) {
        let at = format!("{owner}.{aname}");
        assert_eq!(attr.name, *aname, "attribute name at {at}");
        assert_eq!(attr.ty, *ty, "type of {at}");
        assert_eq!(attr.required, *required, "required of {at}");
        assert_eq!(attr.values, *values, "values of {at}");
        assert_eq!(attr.default.as_deref(), *default, "default of {at}");
        let (min, max) = BOUNDS
            .iter()
            .find(|(key, ..)| *key == at)
            .map_or((None, None), |(_, min, max)| (*min, *max));
        assert_eq!((attr.min, attr.max), (min, max), "bounds of {at}");
    }
}

#[test]
fn directives_equal_the_record_table_row_by_row() {
    let manifest = manifest().expect("components.toml is valid");
    let leaf = expected_leaf_form();
    assert_eq!(
        manifest.directives.len(),
        TABLE.len(),
        "directive names: {:?}",
        manifest
            .directives
            .iter()
            .map(|d| d.name.as_str())
            .collect::<Vec<_>>()
    );
    for (directive, (name, form, forms, element, attrs, targets)) in
        manifest.directives.iter().zip(TABLE)
    {
        assert_eq!(directive.name, *name, "directive name");
        assert_eq!(directive.form, want(*form, leaf), "form of {name}");
        let want_forms: Vec<Form> = forms.iter().map(|f| want(*f, leaf)).collect();
        assert_eq!(directive.forms, want_forms, "forms of {name}");
        assert_eq!(directive.element, *element, "element of {name}");
        assert_attrs(name, &directive.attrs, attrs);
        let got: Vec<String> = directive
            .targets
            .iter()
            .flatten()
            .map(|t| format!("{}:{}", t.kind, t.key))
            .collect();
        assert_eq!(got, *targets, "targets of {name}");
    }
}

#[test]
fn every_directive_declares_targets() {
    let manifest = manifest().expect("components.toml is valid");
    let undeclared: Vec<&str> = manifest
        .directives
        .iter()
        .filter(|d| d.targets.is_none())
        .map(|d| d.name.as_str())
        .collect();
    assert!(
        undeclared.is_empty(),
        "rows without `targets`: {undeclared:?}"
    );
    for directive in &manifest.directives {
        for target in directive.targets.iter().flatten() {
            assert!(
                KINDS.contains(&target.kind.as_str()),
                "{}: `{}` is not a kind of the closed list",
                directive.name,
                target.kind
            );
        }
    }
}

#[test]
fn a_row_without_targets_is_undeclared_and_an_empty_list_is_declared() {
    let row = |targets: &str| {
        format!(
            "[[directive]]\nname = \"pill\"\nform = \"leaf\"\nelement = \"hex-pill\"\n{targets}\n\
[gallery]\nfragments = []\n"
        )
    };
    let missing = Manifest::parse(&row("")).expect("a row may omit targets");
    assert_eq!(missing.directives[0].targets, None);
    let empty = Manifest::parse(&row("targets = []")).expect("an empty list parses");
    assert_eq!(empty.directives[0].targets, Some(Vec::new()));
    for bad in [
        "targets = [\"nokind\"]",
        "targets = [\"Tab:x\"]",
        "targets = [\"tab:\"]",
    ] {
        assert!(
            matches!(
                Manifest::parse(&row(bad)),
                Err(ManifestError::BadTarget { .. })
            ),
            "{bad}"
        );
    }
}

#[test]
fn forms_start_with_form_and_hold_no_form_twice() {
    let row = |forms: &str| {
        format!(
            "[[directive]]\nname = \"pill\"\nform = \"container\"\n{forms}\nelement = \"hex-pill\"\n\
[gallery]\nfragments = []\n"
        )
    };
    let parsed = Manifest::parse(&row("")).expect("forms default to [form]");
    assert_eq!(parsed.directives[0].forms, [Form::Container]);
    let two = Manifest::parse(&row("forms = [\"container\", \"leaf\"]")).expect("two forms");
    assert_eq!(two.directives[0].forms, [Form::Container, Form::Leaf]);
    for bad in [
        "forms = [\"leaf\", \"container\"]",
        "forms = [\"container\", \"container\"]",
    ] {
        assert_eq!(
            Manifest::parse(&row(bad)),
            Err(ManifestError::BadForms("pill".to_owned())),
            "{bad}"
        );
    }
}

#[test]
fn fence_section_equals_the_record() {
    let manifest = manifest().expect("components.toml is valid");
    let langs: Vec<&str> = manifest.fences.iter().map(|f| f.lang.as_str()).collect();
    let want_langs: Vec<&str> = FENCES.iter().map(|(lang, _)| *lang).collect();
    assert_eq!(langs, want_langs, "fence languages");
    for (fence, (lang, rows)) in manifest.fences.iter().zip(FENCES) {
        assert_attrs(&format!("fence {lang}"), &fence.attrs, rows);
    }
}

#[test]
fn a_fence_language_cannot_appear_twice() {
    let source = "[[fence]]\nlang = \"http\"\n\n[[fence]]\nlang = \"http\"\n\n\
[gallery]\nfragments = []\n";
    assert_eq!(
        Manifest::parse(source),
        Err(ManifestError::DuplicateFence("http".to_owned()))
    );
}

#[test]
fn chrome_extra_and_parts_equal_the_record() {
    let manifest = manifest().expect("components.toml is valid");
    assert_eq!(manifest.content_extra, ["hex-error"]);
    assert_eq!(manifest.chrome, CHROME);
    assert_eq!(manifest.parts, PARTS);
    assert_eq!(
        manifest.fragments,
        [
            "runtime.html",
            "hex-shell.html",
            "hex-palette.html",
            "basics.html",
            "hex-button.html",
            "parts.html",
            "choice.html",
            "graph.html",
            "comments.html",
            "hex-inbox.html",
            "header.html",
            "code.html",
            "blocks.html",
            "adr.html",
            "records.html",
            "review.html",
            "comments-gate.html",
            "diagrams.html",
        ]
    );
}

const MINIMAL: &str = "
[gallery]
fragments = []
";

#[test]
fn parses_a_minimal_manifest() {
    let parsed = Manifest::parse(MINIMAL).expect("a manifest may be empty");
    assert_eq!(parsed.directives.len(), 0);
}

#[test]
fn an_unknown_type_names_its_entry() {
    let source = r#"
[[directive]]
name = "pill"
form = "leaf"
element = "hex-pill"

[[directive.attr]]
name = "state"
type = "colour"

[gallery]
fragments = []
"#;
    let error = Manifest::parse(source).expect_err("colour is not a type");
    assert_eq!(
        error,
        ManifestError::UnknownType {
            entry: "pill.state".to_owned(),
            ty: "colour".to_owned()
        }
    );
    assert!(error.to_string().contains("pill.state"), "{error}");
}

#[test]
fn a_duplicate_element_names_its_entry() {
    let source = r#"
[[directive]]
name = "first"
form = "leaf"
element = "hex-same"

[[directive]]
name = "second"
form = "leaf"
element = "hex-same"

[gallery]
fragments = []
"#;
    let error = Manifest::parse(source).expect_err("an element belongs to one directive");
    assert_eq!(
        error,
        ManifestError::DuplicateElement {
            entry: "second".to_owned(),
            element: "hex-same".to_owned()
        }
    );
    assert!(error.to_string().contains("second"), "{error}");
}

#[test]
fn a_chrome_element_cannot_reuse_a_directive_element() {
    let source = r#"
chrome = ["hex-same"]

[[directive]]
name = "first"
form = "leaf"
element = "hex-same"

[gallery]
fragments = []
"#;
    let error = Manifest::parse(source).expect_err("duplicate across lists");
    assert!(matches!(&error, ManifestError::DuplicateElement { entry, .. } if entry == "chrome"));
}

#[test]
fn an_enum_without_values_and_a_stray_value_list_are_refused() {
    let enum_without = r#"
[[directive]]
name = "pill"
form = "leaf"
element = "hex-pill"

[[directive.attr]]
name = "state"
type = "enum"

[gallery]
fragments = []
"#;
    assert_eq!(
        Manifest::parse(enum_without).expect_err("empty enum"),
        ManifestError::EmptyEnum("pill.state".to_owned())
    );
    let stray = enum_without.replace("type = \"enum\"", "type = \"string\"\nvalues = [\"a\"]");
    assert_eq!(
        Manifest::parse(&stray).expect_err("values on a string"),
        ManifestError::StrayValues("pill.state".to_owned())
    );
}

#[test]
fn an_unknown_form_names_its_directive() {
    let source = r#"
[[directive]]
name = "pill"
form = "inline"
element = "hex-pill"

[gallery]
fragments = []
"#;
    assert_eq!(
        Manifest::parse(source).expect_err("inline is not a form"),
        ManifestError::UnknownForm {
            entry: "pill".to_owned(),
            form: "inline".to_owned()
        }
    );
}

const SHELL: &str = "<hex-shell{{ws}}><link href=\"{{asset:hex.css}}\"><nav><!--hex:index--></nav>\
<main><!--hex:fragments--></main></hex-shell>";

fn all_sections(manifest: &Manifest) -> Vec<String> {
    manifest
        .elements()
        .chain(manifest.parts.iter().map(String::as_str))
        .map(|name| format!("<section id=\"g-{name}\"><h2 id=\"g-{name}-h\">{name}</h2></section>"))
        .collect()
}

#[test]
fn a_missing_section_is_an_error_naming_it() {
    let manifest = manifest().expect("components.toml is valid");
    let mut sections = all_sections(manifest);
    sections.retain(|html| !html.contains("id=\"g-hex-dag\""));
    let refs: Vec<&str> = sections.iter().map(String::as_str).collect();
    assert_eq!(
        render_gallery(manifest, SHELL, &refs, false),
        Err(GalleryError::Missing("hex-dag".to_owned()))
    );
}

#[test]
fn a_missing_part_section_is_an_error_naming_it() {
    let manifest = manifest().expect("components.toml is valid");
    let mut sections = all_sections(manifest);
    sections.retain(|html| !html.contains("id=\"g-heading-link\""));
    let refs: Vec<&str> = sections.iter().map(String::as_str).collect();
    assert_eq!(
        render_gallery(manifest, SHELL, &refs, false),
        Err(GalleryError::Missing("heading-link".to_owned()))
    );
}

#[test]
fn the_page_has_an_index_the_fragments_and_ws_only_when_asked() {
    let manifest = manifest().expect("components.toml is valid");
    let sections = all_sections(manifest);
    let refs: Vec<&str> = sections.iter().map(String::as_str).collect();

    let plain = render_gallery(manifest, SHELL, &refs, false).expect("complete");
    assert!(
        plain.starts_with("<hex-shell><link href=\"/assets/"),
        "{plain}"
    );
    assert!(plain.contains("/hex.css\">"), "{plain}");
    assert!(plain.contains("<nav><ul><li><a href=\"#g-hex-callout\">hex-callout</a></li>"));
    assert!(plain.contains("<main><section id=\"g-hex-callout\">"));
    assert!(!plain.contains("data-ws"));

    let live = render_gallery(manifest, SHELL, &refs, true).expect("complete");
    assert!(live.starts_with("<hex-shell data-ws=\"/ws/v1\">"), "{live}");
}

#[test]
fn the_diagram_stylesheet_is_linked_only_for_a_page_that_holds_a_block() {
    let manifest = manifest().expect("components.toml is valid");
    let shell = "<head><!--hex:diagram-css--></head><!--hex:fragments-->";
    let sections = all_sections(manifest);
    let plain: Vec<&str> = sections.iter().map(String::as_str).collect();
    let page = render_gallery(manifest, shell, &plain, false).expect("complete");
    assert!(!page.contains("hex-diagram.css"), "{page}");

    let mut with_block = sections.clone();
    with_block.push("<hex-diagram id=\"ex\"></hex-diagram>".to_owned());
    let refs: Vec<&str> = with_block.iter().map(String::as_str).collect();
    let page = render_gallery(manifest, shell, &refs, false).expect("complete");
    assert!(page.contains("/hex-diagram.css\">"), "{page}");

    let mut with_off = sections;
    with_off.push("<figure class=\"dg-off\"></figure>".to_owned());
    let refs: Vec<&str> = with_off.iter().map(String::as_str).collect();
    let page = render_gallery(manifest, shell, &refs, false).expect("complete");
    assert!(page.contains("/hex-diagram.css\">"), "{page}");

    let page = gallery_html(false).expect("the embedded gallery builds");
    assert!(
        page.contains("/hex-diagram.css\">"),
        "the diagram section is in the gallery"
    );
}

#[test]
fn an_unknown_placeholder_is_an_error_not_text() {
    let manifest = manifest().expect("components.toml is valid");
    let sections = all_sections(manifest);
    let refs: Vec<&str> = sections.iter().map(String::as_str).collect();
    for shell in [
        "<p>{{nope}}</p>",
        "<!--hex:nope-->",
        "{{asset:missing.js}}",
        "{{ws",
    ] {
        let result = render_gallery(manifest, shell, &refs, false);
        assert!(result.is_err(), "{shell} gave {result:?}");
    }
}

#[test]
fn the_embedded_gallery_builds_and_is_deterministic() {
    for ws in [false, true] {
        let first = gallery_html(ws).expect("every manifest section exists in the fragments");
        let second = gallery_html(ws).expect("a second build");
        assert_eq!(first, second, "ws={ws}");
    }
    let shell_tag = |page: &str| {
        let (_, from) = page
            .split_once("<hex-shell")
            .expect("the page opens a hex-shell");
        from.split_once('>').expect("a closed tag").0.to_owned()
    };
    assert_eq!(
        shell_tag(&gallery_html(true).expect("builds")),
        " data-ws=\"/ws/v1\""
    );
    assert_eq!(shell_tag(&gallery_html(false).expect("builds")), "");
}

#[test]
fn asset_urls_carry_a_stable_sixteen_digit_hash() {
    let url = hex_ui::asset_url("hex.js").expect("hex.js is embedded");
    let (_, rest) = url.split_once("/assets/").expect("prefix");
    let (hash, file) = rest.split_once('/').expect("hash then file");
    assert_eq!(file, "hex.js");
    assert_eq!(hash.len(), 16);
    assert!(hash.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(hex_ui::asset_url("hex.js"), Some(url));
    assert_eq!(hex_ui::asset_url("nothing.js"), None);
}
