//! The `config` scenario catalogue, one scenario per branch of
//! `hexlib/config.py`: the block carrier, the restricted YAML reader, each
//! vocabulary key with each source, every `config-*` and `workflow-*` id, and
//! the legacy readings of vocabularies v3 and v4. `--announce` is not covered.

use serde_json::json;

use super::calls;
use crate::fixture::FixtureSpec;
use crate::scenarios::{
    Divergence, Invocation, MEMORY, Mask, Mode, Scenario, commit, git, plain, write,
};

/// The runs every scenario makes: `config resolve` and `config check`, each in JSON and in text.
const RUNS: &[(&str, &[&str])] = &[
    ("resolve", &["--root", "{root}", "config", "resolve"]),
    ("check", &["--root", "{root}", "config", "check"]),
];

const HEAD: &str = "# hex\n\n## Pointers\n\n- Plans: `.agents/plans/`\n\n";

/// A `hex.md` whose first content under `## Preferences` is the yaml block `yaml`.
fn memory_with(yaml: &str) -> String {
    let body = yaml.trim_matches('\n');
    format!("{HEAD}## Preferences\n\n```yaml\n{body}\n```\n")
}

fn scenario(name: &str, spec: FixtureSpec) -> Scenario {
    calls(name, spec, RUNS)
}

fn repo(name: &str, files: &[(&str, &str)]) -> Scenario {
    scenario(name, git(vec![commit(files)]))
}

/// A repository whose `hex.md` carries `yaml` and which also holds `files`.
fn block_with(name: &str, yaml: &str, files: &[(&str, &str)]) -> Scenario {
    let memory = memory_with(yaml);
    let mut all = vec![(MEMORY, memory.as_str())];
    all.extend_from_slice(files);
    repo(name, &all)
}

fn block(name: &str, yaml: &str) -> Scenario {
    block_with(name, yaml, &[])
}

fn blocks(table: &[(&str, &str)]) -> Vec<Scenario> {
    table.iter().map(|(name, yaml)| block(name, yaml)).collect()
}

/// Every `config` scenario.
#[must_use]
pub fn all() -> Vec<Scenario> {
    [
        carriers(),
        blocks(READER_VALID),
        blocks(READER_ERRORS),
        blocks(DOTTED),
        blocks(VOCABULARY),
        blocks(MODELS),
        models_with_roles(),
        blocks(LIMITS),
        blocks(ADVERSARY_FINDER),
        finder_lengths(),
        blocks(AXES),
        blocks(ALWAYS),
        blocks(NEVER),
        blocks(TIERS),
        blocks(UNKNOWN_KEYS),
        long_key(),
        workflow_paths(),
        forks_valid(),
        forks_broken(),
        forks_other_skills(),
        forks_counts_and_gates(),
        forks_tables(),
        forks_with_rules(),
        vocabulary_with_files(),
        cli_shapes(),
    ]
    .concat()
    .into_iter()
    .map(declare_reader)
    .collect()
}

const READER_REASON: &str = "adr_0029 allows declared divergences; adr_0032 C-3204: config vocabulary 7 makes the binary report reader 7 where Python reports 6";

/// Declares that `config resolve` reports vocabulary reader 7: the JSON value
/// at `/vocabulary/reader`, and the `reader vN` words of the text header, which
/// a pointer divergence cannot reach.
fn declare_reader(mut scenario: Scenario) -> Scenario {
    let prints = |inv: &Invocation, mode: Mode| {
        inv.mode == mode && !inv.name.starts_with("bad-") && inv.argv.iter().any(|a| a == "resolve")
    };
    let text = scenario.invocations.iter().any(|i| prints(i, Mode::Text));
    for inv in &mut scenario.invocations {
        if prints(inv, Mode::Json) {
            inv.divergence = Some(Divergence::pointer(
                "/vocabulary/reader",
                json!(7),
                READER_REASON,
            ));
        }
    }
    if text {
        scenario.masks.push(Mask::Regex(r"reader v\d+".to_owned()));
    }
    scenario
}

// --- the carrier -------------------------------------------------------------

const CARRIERS: &[(&str, &str)] = &[
    (
        "config-no-preferences-section",
        "# hex\n\n## Memory\n\n- note\n",
    ),
    (
        "config-preferences-prose",
        "# hex\n\n## Preferences\n\nNothing configured here.\n",
    ),
    (
        "config-preferences-empty-section",
        "# hex\n\n## Preferences\n",
    ),
    (
        "config-preferences-heading-level",
        "# hex\n\n### Preferences\n\n```yaml\nlimits:\n  loop-rounds: 1\n```\n",
    ),
    (
        "config-fence-json",
        "# hex\n\n## Preferences\n\n```json\n{\"a\": 1}\n```\n",
    ),
    (
        "config-fence-no-language",
        "# hex\n\n## Preferences\n\n```\nlimits:\n  loop-rounds: 1\n```\n",
    ),
    (
        "config-fence-info-string",
        "# hex\n\n## Preferences\n\n```yaml title\nlimits:\n  loop-rounds: 1\n```\n",
    ),
    (
        "config-fence-unterminated",
        "# hex\n\n## Preferences\n\n```yaml\nlimits:\n  loop-rounds: 1\n",
    ),
    (
        "config-fence-not-first",
        "# hex\n\n## Preferences\n\nSome prose first.\n\n```yaml\nlimits:\n  loop-rounds: 1\n```\n",
    ),
    (
        "config-fence-tilde",
        "# hex\n\n## Preferences\n\n~~~yaml\nlimits:\n  loop-rounds: 1\n~~~\n",
    ),
    (
        "config-fence-yml",
        "# hex\n\n## Preferences\n\n```yml\nlimits:\n  loop-rounds: 1\n```\n",
    ),
    (
        "config-fence-uppercase",
        "# hex\n\n## Preferences\n\n```YAML\nlimits:\n  loop-rounds: 1\n```\n",
    ),
    (
        "config-fence-long-with-inner-short",
        "# hex\n\n## Preferences\n\n````yaml\nlimits:\n  loop-rounds: 1\n```\nmodels:\n  light: x\n````\n",
    ),
    (
        "config-fence-indented-open",
        "# hex\n\n## Preferences\n\n  ```yaml\nlimits:\n  loop-rounds: 1\n  ```\n",
    ),
    (
        "config-fence-indented-close",
        "# hex\n\n## Preferences\n\n```yaml\nlimits:\n  loop-rounds: 1\n   ```\n",
    ),
    (
        "config-fence-close-with-text",
        "# hex\n\n## Preferences\n\n```yaml\nlimits:\n  loop-rounds: 1\n``` x\n",
    ),
    (
        "config-fence-blank-lines-before",
        "# hex\n\n## Preferences\n\n\n\n```yaml\nlimits:\n  loop-rounds: 1\n```\n",
    ),
    (
        "config-heading-spaced",
        "# hex\n\n##   Preferences   \n\n```yaml\nlimits:\n  loop-rounds: 1\n```\n",
    ),
    (
        "config-heading-tab",
        "# hex\n\n##\tPreferences\n\n```yaml\nlimits:\n  loop-rounds: 1\n```\n",
    ),
    (
        "config-heading-inside-code-fence",
        "# hex\n\n```text\n## Preferences\n```\n\n## Preferences\n\n```yaml\nlimits:\n  loop-rounds: 2\n```\n",
    ),
    (
        "config-heading-after-unterminated-fence",
        "# hex\n\n```text\n\n## Preferences\n\n```yaml\nlimits:\n  loop-rounds: 1\n```\n",
    ),
    (
        "config-two-preferences-sections",
        "# hex\n\n## Preferences\n\n```yaml\nlimits:\n  loop-rounds: 1\n```\n\n## Preferences\n\n```yaml\nlimits:\n  loop-rounds: 2\n```\n",
    ),
    (
        "config-block-empty",
        "# hex\n\n## Preferences\n\n```yaml\n```\n",
    ),
    (
        "config-block-comments-only",
        "# hex\n\n## Preferences\n\n```yaml\n# nothing\n\n   # still nothing\n```\n",
    ),
    (
        "config-block-crlf",
        "# hex\r\n\r\n## Preferences\r\n\r\n```yaml\r\nlimits:\r\n  loop-rounds: 1\r\nmodels:\r\n  light: haiku\r\n```\r\n",
    ),
    (
        "config-block-lone-cr",
        "# hex\n\n## Preferences\n\n```yaml\nmodels:\n  light: a\r  deep: b\n```\n",
    ),
    (
        "config-block-exotic-line-breaks",
        "# hex\n\n## Preferences\n\n```yaml\n# note\u{2028}limits:\n  loop-rounds: 1\u{c}models:\n  light: x\u{85}  deep: y\u{b}adversary: z\n```\n",
    ),
    (
        "config-block-trailing-unicode-space",
        "# hex\n\n## Preferences\n\n```yaml\nmodels:\n  light: sonnet\u{a0}\n  standard: \u{3000}x\u{3000}\n```\n",
    ),
    (
        "config-block-nbsp-after-colon",
        "# hex\n\n## Preferences\n\n```yaml\nmodels:\n  deep:\u{a0}opus\n```\n",
    ),
    (
        "config-block-non-ascii-values",
        "# hex\n\n## Preferences\n\n```yaml\nmodels:\n  light: \"é😀\"\n  deep: ñandú\n```\n",
    ),
];

fn carriers() -> Vec<Scenario> {
    let mut out: Vec<Scenario> = CARRIERS
        .iter()
        .map(|(name, text)| repo(name, &[(MEMORY, text)]))
        .collect();
    out.push(repo("config-no-memory", &[("a.txt", "1\n")]));
    out.push(scenario(
        "config-no-memory-no-git",
        plain(vec![write("a.txt", "1\n")]),
    ));
    out.push(scenario(
        "config-memory-not-git",
        plain(vec![write(
            MEMORY,
            &memory_with("limits:\n  loop-rounds: 1"),
        )]),
    ));
    out
}

// --- the restricted YAML reader ---------------------------------------------

const READER_VALID: &[(&str, &str)] = &[
    (
        "config-reader-comments",
        r#"
# leading comment
limits:   # trailing on a key
  loop-rounds: 1   # trailing on a value
  # indented comment line
  adversary-timeout: 3
models:
  light: "claude # not a comment"
  standard: a#b
  deep: 'it''s # kept'
"#,
    ),
    (
        "config-reader-quotes",
        r#"
models:
  "light": haiku
  'standard': "sonnet \"x\" \u00e9\\"
  standard-high: 'single ''quoted'''
  deep: "tab\tnew\nline"
"#,
    ),
    (
        "config-reader-scalars",
        r"
limits:
  max-workers: 4
  loop-rounds: +1
  artifact-loop-rounds: 007
  adversary-timeout: -2
",
    ),
    (
        "config-reader-null-forms",
        r"
models:
  light: ~
  standard: null
  standard-high:
  deep: Null
",
    ),
    (
        "config-reader-bool-words",
        r"
adversary: on
limits:
  max-workers: true
  loop-rounds: off
",
    ),
    (
        "config-reader-flow-list",
        r#"
research-axes: [alpha, 'be, ta', "ga, mma", 4]
"#,
    ),
    ("config-reader-flow-list-empty", "research-axes: []"),
    ("config-reader-flow-list-blank", "research-axes: [ ]"),
    (
        "config-reader-flow-list-trailing-comma",
        "research-axes: [a, b, ]",
    ),
    (
        "config-reader-flow-list-comment",
        "research-axes: [a, 'b # c']  # real comment",
    ),
    (
        "config-reader-block-list",
        r"
research-axes:
  - one
  - 'two words'
  - 3
",
    ),
    (
        "config-reader-list-same-indent",
        r"
research-axes:
- one
- two
limits:
  loop-rounds: 1
",
    ),
    (
        "config-reader-dash-alone",
        r#"
perspectives:
  always:
    -
      role: reviewer:security
      when: "src/**"
"#,
    ),
    (
        "config-reader-list-of-mappings",
        r#"
perspectives:
  always:
    - role: reviewer:quality
      when: "**/*.py"
    -   role: tester:validation
        skills: [hex-plan, hex-review]
    - role: simulator
      phase: Discover
"#,
    ),
    (
        "config-reader-colons-in-values",
        r#"
models:
  light: a: b
  standard: "c: d"
  deep: http://host:80/x
"#,
    ),
    (
        "config-reader-empty-flow-maps",
        r"
limits: {}
models: { }
tiers: {}
workflows: {}
finder: {}
perspectives:
  never: []
  always: []
",
    ),
    (
        "config-reader-indent-widths",
        r"
limits:
    loop-rounds: 1
    adversary-timeout: 2
models:
   light: x
",
    ),
    (
        "config-reader-blank-lines",
        "limits:   \n\n\n  loop-rounds: 1   \n\n   \n  adversary-timeout: 2\n",
    ),
    (
        "config-reader-quoted-key-with-colon",
        r#"
models:
  overrides:
    "reviewer:security": deep
"#,
    ),
    (
        "config-reader-key-trailing-spaces",
        "models  :   \n  light  :   haiku   \n",
    ),
];

const READER_ERRORS: &[(&str, &str)] = &[
    ("config-yaml-tab-indent", "limits:\n\tloop-rounds: 1"),
    ("config-yaml-first-dash", "- a\n- b"),
    (
        "config-yaml-dash-in-mapping",
        "limits:\n  loop-rounds: 1\n  - x",
    ),
    (
        "config-yaml-dash-after-mapping",
        "limits:\n  loop-rounds: 1\n- x",
    ),
    ("config-yaml-bare-word", "limits\n"),
    (
        "config-yaml-no-space-after-colon",
        "limits:\n  loop-rounds:1",
    ),
    ("config-yaml-empty-key", ": x"),
    ("config-yaml-empty-quoted-key", "\"\": x"),
    ("config-yaml-unterminated-quoted-key", "\"light: x"),
    (
        "config-yaml-over-indent",
        "limits:\n    loop-rounds: 1\n  adversary-timeout: 2",
    ),
    (
        "config-yaml-first-line-indented",
        "  limits:\n    loop-rounds: 1\nmodels:\n  light: x",
    ),
    (
        "config-yaml-multi-line-value",
        "models:\n  light: a\n    continued",
    ),
    (
        "config-yaml-multi-line-list-item",
        "research-axes:\n  - a\n    continued",
    ),
    ("config-yaml-list-then-key", "research-axes:\n  - a\n  b: c"),
    ("config-yaml-dq-unterminated", "models:\n  light: \"abc"),
    ("config-yaml-dq-trailing-text", "models:\n  light: \"a\" b"),
    ("config-yaml-dq-bad-escape", "models:\n  light: \"a\\x41\""),
    ("config-yaml-dq-raw-tab", "models:\n  light: \"a\tb\""),
    ("config-yaml-sq-unterminated", "models:\n  light: 'abc"),
    ("config-yaml-sq-inner-quote", "models:\n  light: 'a'b'"),
    ("config-yaml-flow-unterminated", "research-axes: [a, b"),
    ("config-yaml-flow-nested-list", "research-axes: [[a], b]"),
    ("config-yaml-flow-nested-map", "research-axes: [a, {b}]"),
    ("config-yaml-flow-empty-item", "research-axes: [a,,b]"),
    ("config-yaml-flow-leading-comma", "research-axes: [,a]"),
    ("config-yaml-flow-bad-quote", "research-axes: [a, 'b]"),
    ("config-yaml-flow-map", "limits: {loop-rounds: 1}"),
    ("config-yaml-anchor", "adversary: &a x"),
    ("config-yaml-alias", "adversary: *a"),
    ("config-yaml-tag", "adversary: !tag x"),
    ("config-yaml-literal-block", "adversary: |"),
    ("config-yaml-folded-block", "adversary: >"),
    ("config-yaml-directive", "adversary: %x"),
    ("config-yaml-at", "adversary: @x"),
    ("config-yaml-backtick", "adversary: `x`"),
    (
        "config-yaml-late-error",
        "limits:\n  loop-rounds: 1\nmodels:\n  light: haiku\nbroken line",
    ),
    (
        "config-yaml-error-after-vocabulary",
        "# hex config, vocabulary v3\ntiers:\n  hex-plan:\n    low:\n      inherits: high\nbroken",
    ),
];

const DOTTED: &[(&str, &str)] = &[
    (
        "config-dup-maps-merge",
        r"
limits:
  loop-rounds: 1
limits:
  adversary-timeout: 3
",
    ),
    (
        "config-dup-leaf-in-merged-map",
        r"
limits:
  loop-rounds: 1
limits:
  loop-rounds: 2
",
    ),
    ("config-dup-scalar", "adversary: a\nadversary: b"),
    ("config-dup-scalar-equal", "adversary: a\nadversary: a"),
    (
        "config-dotted-keys",
        r"
limits.loop-rounds: 1
limits.adversary-timeout: 3
models.light: haiku
",
    ),
    (
        "config-dotted-and-nested-differ",
        r"
limits:
  loop-rounds: 1
limits.loop-rounds: 2
",
    ),
    (
        "config-dotted-and-nested-equal",
        r"
limits:
  loop-rounds: 1
limits.loop-rounds: 1
",
    ),
    (
        "config-dotted-scalar-then-map",
        "limits: 3\nlimits.loop-rounds: 1",
    ),
    (
        "config-dotted-map-then-scalar",
        "limits.loop-rounds: 1\nlimits: 3",
    ),
    (
        "config-dotted-deep",
        r"
tiers.hex-plan.high.counts.Discover.explorer: 2
tiers.hex-plan.high.inherits: medium
",
    ),
    (
        "config-dotted-inside-nested",
        r"
models:
  overrides.reviewer: deep
limits:
  loop-rounds: 1
",
    ),
    ("config-dotted-empty-segment", "limits..loop-rounds: 1"),
    ("config-dotted-leading-dot", ".limits: 1"),
    ("config-dotted-quoted-key", "\"limits.loop-rounds\": 1"),
];

// --- vocabulary versions and legacy readings ----------------------------------

const TIER_BLOCK: &str = "tiers:
  hex-plan:
    low:
      counts:
        Discover:
          explorer: 1
    medium:
      overlays:
        a: b
    high:
      counts:
        Review:
          reviewer: 2
    xhigh:
      overlays:
        c: d
    max:
      overlays:
        e: f
";

const VOCABULARY: &[(&str, &str)] = &[
    (
        "config-vocab-v6",
        "# hex config, vocabulary v6\nfinder:\n  skill: sweep\n  high: a\n  xhigh: b\nlimits:\n  loop-rounds: 2",
    ),
    (
        "config-vocab-v5-finder",
        "# hex config, vocabulary v5\nfinder:\n  skill: sweep\n  high: a\n  xhigh: b",
    ),
    (
        "config-vocab-no-comma",
        "# hex config vocabulary v5\nlimits:\n  loop-rounds: 1",
    ),
    (
        "config-vocab-malformed-header",
        "#hex config,vocabulary v6\nlimits:\n  loop-rounds: 1",
    ),
    (
        "config-vocab-future",
        "# hex config, vocabulary v12\nlimits:\n  loop-rounds: 1",
    ),
    (
        "config-vocab-v0",
        "# hex config, vocabulary v0\nlimits:\n  loop-rounds: 1",
    ),
    (
        "config-vocab-header-last",
        "limits:\n  loop-rounds: 1\n# hex config, vocabulary v4",
    ),
    (
        "config-vocab-two-headers",
        "# hex config, vocabulary v2\n# hex config, vocabulary v6\nmodels:\n  fast-balanced: sonnet",
    ),
    (
        "config-vocab-header-in-string",
        "models:\n  light: \"# hex config, vocabulary v2\"\n  fast-balanced: x",
    ),
    (
        "config-vocab-v3-no-tier-keys",
        "# hex config, vocabulary v3\nlimits:\n  loop-rounds: 1",
    ),
    (
        "config-vocab-v3-flat-keys",
        "# hex config, vocabulary v3\ntiers.hex-plan.low.inherits: high\ntiers.hex-plan.high.overlays.a: b",
    ),
    (
        "config-vocab-v3-collision",
        "# hex config, vocabulary v3\ntiers:\n  hex-plan:\n    high:\n      overlays:\n        a: 1\n    xhigh:\n      overlays:\n        a: 2",
    ),
    (
        "config-vocab-v3-with-models",
        "# hex config, vocabulary v3\nmodels:\n  fast-balanced: sonnet\n  deep-reasoning: opus\ntiers:\n  hex-review:\n    medium:\n      overlays:\n        a: b",
    ),
    (
        "config-vocab-v4-renames",
        "# hex config, vocabulary v4\nmodels:\n  fast-balanced: sonnet\n  deep-reasoning: opus",
    ),
    (
        "config-vocab-v4-renames-flat",
        "# hex config, vocabulary v4\nmodels.fast-balanced: sonnet\nmodels.deep-reasoning: opus",
    ),
    (
        "config-vocab-v4-one-rename",
        "# hex config, vocabulary v4\nmodels:\n  deep-reasoning: opus\n  light: haiku",
    ),
    (
        "config-vocab-v4-rename-conflict",
        "# hex config, vocabulary v4\nmodels:\n  fast-balanced: sonnet\n  standard: other",
    ),
    (
        "config-vocab-v4-rename-bad-value",
        "# hex config, vocabulary v4\nmodels:\n  fast-balanced: 7",
    ),
    (
        "config-vocab-v4-rename-map-valued",
        "# hex config, vocabulary v4\nmodels:\n  fast-balanced:\n    a: b",
    ),
    (
        "config-vocab-v4-keeps-tiers",
        "# hex config, vocabulary v4\ntiers:\n  hex-plan:\n    low:\n      overlays:\n        a: b",
    ),
    (
        "config-vocab-v5-old-names-unknown",
        "# hex config, vocabulary v5\nmodels:\n  fast-balanced: sonnet\n  deep-reasoning: opus",
    ),
    (
        "config-vocab-unversioned-old-names",
        "models:\n  fast-balanced: sonnet",
    ),
    (
        "config-vocab-removed-keys",
        "review:\n  x: 1\nlimits:\n  heavy: 3\n  loop-rounds: 1",
    ),
];

fn vocabulary_with_files() -> Vec<Scenario> {
    let tiers = format!("# hex config, vocabulary v3\n{TIER_BLOCK}");
    let workflows = "# hex config, vocabulary v3\nworkflows:\n  hex-plan:\n    low: .agents/workflows/plan.md\n    high: .agents/workflows/missing.md\n    max: .agents/workflows/plan.md";
    let fork_text = fork(true, PLAN_ROWS, PLAN_PHASES);
    vec![
        block("config-vocab-v3-tier-shift", &tiers),
        block_with(
            "config-vocab-v3-workflows-shift",
            workflows,
            &[(".agents/workflows/plan.md", &fork_text)],
        ),
    ]
}

// --- models -------------------------------------------------------------------

const MODELS: &[(&str, &str)] = &[
    (
        "config-models-all-set",
        "models:\n  light: claude-haiku-4-5\n  standard: claude-sonnet-4-5\n  standard-high: claude-sonnet-4-5\n  deep: claude-opus-4-5",
    ),
    ("config-models-partial", "models:\n  standard: Mine-Model"),
    (
        "config-models-non-string",
        "models:\n  light: 5\n  deep: [a]",
    ),
    (
        "config-models-empty-string",
        "models:\n  light: \"\"\n  deep: \"  \"",
    ),
    ("config-models-map-value", "models:\n  light:\n    a: b"),
    ("config-models-not-a-map", "models: haiku"),
    ("config-models-list", "models: [a]"),
    (
        "config-models-empty",
        "models: {}\nlimits:\n  loop-rounds: 1",
    ),
    (
        "config-models-unknown-key",
        "models:\n  fast: x\n  light: y",
    ),
    (
        "config-models-overrides",
        "models:\n  overrides:\n    reviewer: standard-high\n    reviewer:security: deep\n    builder:stub: light\n    explorer: light",
    ),
    (
        "config-models-overrides-errors",
        "models:\n  overrides:\n    wizard: deep\n    reviewer: huge\n    builder: 3\n    architect:\n      a: b",
    ),
    (
        "config-models-overrides-partly-kept",
        "models:\n  overrides:\n    wizard: deep\n    tester: light",
    ),
    (
        "config-models-overrides-empty-map",
        "models:\n  overrides: {}",
    ),
    (
        "config-models-overrides-null",
        "models:\n  overrides:\n  light: x",
    ),
    (
        "config-models-overrides-scalar",
        "models:\n  overrides: deep",
    ),
    ("config-models-overrides-list", "models:\n  overrides: [a]"),
    (
        "config-models-overrides-odd-roles",
        "models:\n  overrides:\n    \"bad role\": deep\n    \"../x\": deep\n    \"a:b:c\": deep",
    ),
    (
        "config-models-overrides-dotted",
        "models.overrides.reviewer: deep\nmodels.overrides.nobody: light",
    ),
    (
        "config-models-unicode-name",
        "models:\n  light: \"modèle-ü\"",
    ),
];

fn models_with_roles() -> Vec<Scenario> {
    let yaml = "models:\n  overrides:\n    dba: deep\n    dba:focus: light\n    dir: light";
    vec![block_with(
        "config-models-overrides-project-role",
        yaml,
        &[
            (".agents/workers/dba.md", "# dba\n"),
            (".agents/workers/dir.md/keep.txt", "x\n"),
        ],
    )]
}

// --- limits -------------------------------------------------------------------

const LIMITS: &[(&str, &str)] = &[
    (
        "config-limits-all-valid",
        "limits:\n  max-workers: 3\n  loop-rounds: 1\n  artifact-loop-rounds: 4\n  adversary-timeout: 2",
    ),
    (
        "config-limits-max-workers-auto",
        "limits:\n  max-workers: auto",
    ),
    (
        "config-limits-max-workers-quoted-auto",
        "limits:\n  max-workers: \"auto\"",
    ),
    (
        "config-limits-max-workers-capital-auto",
        "limits:\n  max-workers: Auto",
    ),
    (
        "config-limits-max-workers-large",
        "limits:\n  max-workers: 12",
    ),
    (
        "config-limits-max-workers-zero",
        "limits:\n  max-workers: 0",
    ),
    (
        "config-limits-max-workers-negative",
        "limits:\n  max-workers: -1",
    ),
    (
        "config-limits-max-workers-word",
        "limits:\n  max-workers: many",
    ),
    (
        "config-limits-max-workers-quoted-int",
        "limits:\n  max-workers: \"4\"",
    ),
    (
        "config-limits-max-workers-decimal",
        "limits:\n  max-workers: 2.5",
    ),
    (
        "config-limits-max-workers-list",
        "limits:\n  max-workers: [4]",
    ),
    (
        "config-limits-loop-rounds-ceiling",
        "limits:\n  loop-rounds: 2",
    ),
    (
        "config-limits-loop-rounds-clamped",
        "limits:\n  loop-rounds: 3",
    ),
    (
        "config-limits-loop-rounds-zero",
        "limits:\n  loop-rounds: 0",
    ),
    (
        "config-limits-loop-rounds-word",
        "limits:\n  loop-rounds: x",
    ),
    (
        "config-limits-artifact-rounds-high",
        "limits:\n  artifact-loop-rounds: 9",
    ),
    (
        "config-limits-artifact-rounds-zero",
        "limits:\n  artifact-loop-rounds: 0",
    ),
    (
        "config-limits-artifact-rounds-bool",
        "limits:\n  artifact-loop-rounds: true",
    ),
    (
        "config-limits-timeout-ceiling",
        "limits:\n  adversary-timeout: 5",
    ),
    (
        "config-limits-timeout-floor",
        "limits:\n  adversary-timeout: 1",
    ),
    (
        "config-limits-timeout-clamped",
        "limits:\n  adversary-timeout: 6",
    ),
    (
        "config-limits-timeout-zero",
        "limits:\n  adversary-timeout: 0",
    ),
    (
        "config-limits-both-clamped",
        "limits:\n  loop-rounds: 7\n  adversary-timeout: 99",
    ),
    (
        "config-limits-null-values",
        "limits:\n  max-workers:\n  loop-rounds:\n  adversary-timeout:\n  artifact-loop-rounds:",
    ),
    (
        "config-limits-map-value",
        "limits:\n  loop-rounds:\n    a: 1",
    ),
    (
        "config-limits-unknown-near-miss",
        "limits:\n  max-worker: 3\n  loop-round: 1",
    ),
    ("config-limits-unknown-far", "limits:\n  zzz: 3"),
    ("config-limits-not-a-map", "limits: 3"),
    ("config-limits-list", "limits: [1]"),
    (
        "config-limits-big-integer",
        "limits:\n  loop-rounds: 99999999999999999999999\n  max-workers: 99999999999999999999999",
    ),
    (
        "config-limits-unicode-digit",
        "limits:\n  loop-rounds: \u{662}\n  artifact-loop-rounds: \u{663}",
    ),
    (
        "config-limits-signed-and-padded",
        "limits:\n  loop-rounds: +2\n  adversary-timeout: 0004\n  artifact-loop-rounds: -0",
    ),
];

// --- adversary, finder, research axes -------------------------------------------

const ADVERSARY_FINDER: &[(&str, &str)] = &[
    ("config-adversary-name", "adversary: codex"),
    ("config-adversary-list", "adversary: [codex, other]"),
    ("config-adversary-none", "adversary: none"),
    ("config-adversary-empty-string", "adversary: \"\""),
    ("config-adversary-blank-string", "adversary: \"  \""),
    ("config-adversary-int", "adversary: 5"),
    ("config-adversary-empty-list", "adversary: []"),
    ("config-adversary-list-with-int", "adversary: [a, 3]"),
    ("config-adversary-list-with-empty", "adversary: [a, \"\"]"),
    ("config-adversary-map", "adversary:\n  a: b"),
    (
        "config-adversary-null",
        "adversary:\nlimits:\n  loop-rounds: 1",
    ),
    (
        "config-finder-valid",
        "finder:\n  skill: sweep\n  high: \"--depth 2\"\n  xhigh: --depth=3 --wide_x.y-z",
    ),
    (
        "config-finder-skill-with-odd-chars",
        "finder:\n  skill: \"a b/c\"\n  high: x\n  xhigh: y",
    ),
    (
        "config-finder-missing-xhigh",
        "finder:\n  skill: sweep\n  high: a",
    ),
    ("config-finder-skill-only", "finder:\n  skill: sweep"),
    (
        "config-finder-arguments-only",
        "finder:\n  high: a\n  xhigh: b",
    ),
    (
        "config-finder-bad-characters",
        "finder:\n  skill: sweep\n  high: \"a;b\"\n  xhigh: b",
    ),
    (
        "config-finder-trailing-newline",
        "finder:\n  skill: sweep\n  high: \"a\\n\"\n  xhigh: b",
    ),
    (
        "config-finder-control-character",
        "finder:\n  skill: sweep\n  high: \"a\\u0007b\"\n  xhigh: b",
    ),
    (
        "config-finder-non-ascii-argument",
        "finder:\n  skill: sweep\n  high: \"é\"\n  xhigh: b",
    ),
    (
        "config-finder-empty-skill",
        "finder:\n  skill: \"\"\n  high: a\n  xhigh: b",
    ),
    (
        "config-finder-int-skill",
        "finder:\n  skill: 5\n  high: a\n  xhigh: b",
    ),
    (
        "config-finder-int-argument",
        "finder:\n  skill: sweep\n  high: 5\n  xhigh: b",
    ),
    (
        "config-finder-null-leaf",
        "finder:\n  skill:\n  high: a\n  xhigh: b",
    ),
    (
        "config-finder-map-leaf",
        "finder:\n  skill:\n    a: b\n  high: a\n  xhigh: b",
    ),
    ("config-finder-not-a-map", "finder: sweep"),
    ("config-finder-list", "finder: [a]"),
    ("config-finder-empty-map", "finder: {}"),
    ("config-finder-null", "finder:\nlimits:\n  loop-rounds: 1"),
    (
        "config-finder-unknown-key",
        "finder:\n  skil: x\n  skill: y\n  high: a\n  xhigh: b",
    ),
    (
        "config-finder-unknown-tie",
        "finder:\n  skxig: x\n  skill: y\n  high: a\n  xhigh: b",
    ),
];

fn finder_lengths() -> Vec<Scenario> {
    let finder = |len: usize| {
        let high = "a".repeat(len);
        format!("finder:\n  skill: sweep\n  high: {high}\n  xhigh: b")
    };
    vec![
        block("config-finder-argument-200", &finder(200)),
        block("config-finder-argument-201", &finder(201)),
    ]
}

const AXES: &[(&str, &str)] = &[
    ("config-axes-list", "research-axes: [security, perf]"),
    ("config-axes-ints", "research-axes: [1, two]"),
    ("config-axes-empty", "research-axes: []"),
    (
        "config-axes-null",
        "research-axes:\nlimits:\n  loop-rounds: 1",
    ),
    ("config-axes-scalar", "research-axes: security"),
    ("config-axes-map", "research-axes:\n  a: b"),
    ("config-axes-map-items", "research-axes:\n  - a: b"),
    ("config-axes-null-item", "research-axes: [a, ~]"),
    (
        "config-axes-dash-alone",
        "research-axes:\n  -\nlimits:\n  loop-rounds: 1",
    ),
    (
        "config-axes-booleans-stay-strings",
        "research-axes: [true, off]",
    ),
];

// --- perspectives ---------------------------------------------------------------

const ALWAYS: &[(&str, &str)] = &[
    (
        "config-always-valid",
        r#"
perspectives:
  always:
    - role: reviewer:security
      when: "src/auth/**"
      skills: [hex-review]
      phase: Stage 1
    - role: doc-reviewer
    - role: simulator:first-time
      when: "docs/**/*.md"
    - role: reviewer:quality
      skills: [hex-plan, hex-architect]
      phase: discover
"#,
    ),
    (
        "config-always-missing-role",
        r#"
perspectives:
  always:
    - when: "x/**"
    - role: ""
    - role: 5
    - role:
    - just-a-string
    - 7
"#,
    ),
    (
        "config-always-extra-key",
        r"
perspectives:
  always:
    - role: builder
      whenn: x
      extra: y
",
    ),
    (
        "config-always-unknown-role",
        "perspectives:\n  always:\n    - role: wizard\n    - role: wizard:focus",
    ),
    (
        "config-always-glob-problems",
        r#"
perspectives:
  always:
    - role: builder
      when: ""
    - role: builder
      when: "  "
    - role: builder
      when: "/abs/**"
    - role: builder
      when: "./rel"
    - role: builder
      when: "!neg"
    - role: builder
      when: "a/../b"
    - role: builder
      when: ".."
    - role: builder
      when: "[abc"
    - role: builder
      when: "a]"
    - role: builder
      when: "{a,b"
    - role: builder
      when: "a}"
    - role: builder
      when: "{a,b}/[x-z]/**"
    - role: builder
      when: "..hidden"
    - role: builder
      when:
"#,
    ),
    (
        "config-always-glob-not-a-string",
        r"
perspectives:
  always:
    - role: builder
      when: 5
    - role: builder
      when: [a, 'b c']
    - role: builder
      when: [1, ~]
",
    ),
    (
        "config-always-glob-map",
        "perspectives:\n  always:\n    - role: builder\n      when:\n        a: b",
    ),
    (
        "config-always-glob-repr",
        r#"
perspectives:
  always:
    - role: builder
      when: "/it's"
    - role: builder
      when: "/a'b\"c"
    - role: builder
      when: "/tab\there"
    - role: builder
      when: "/é"
    - role: builder
      when: "/\u0007x"
"#,
    ),
    (
        "config-always-skills-problems",
        r"
perspectives:
  always:
    - role: builder
      skills: hex-plan
    - role: builder
      skills: []
    - role: builder
      skills: [hex-plan, nope]
    - role: builder
      skills: [3]
    - role: builder
      skills: [hex-plan]
",
    ),
    (
        "config-always-phases",
        r#"
perspectives:
  always:
    - role: builder
      phase: "  STAGE   1 "
    - role: builder
      phase: Nope
    - role: builder
      phase: 3
    - role: builder
      phase: [a]
    - role: builder
      phase: Reason & Design
      skills: [hex-architect]
    - role: builder
      phase: Stage 1
      skills: [hex-plan]
    - role: builder
      phase: Verdict & Output
"#,
    ),
    ("config-always-not-a-list", "perspectives:\n  always: x"),
    ("config-always-map", "perspectives:\n  always:\n    a: b"),
    ("config-always-empty-map", "perspectives:\n  always: {}"),
    (
        "config-always-null",
        "perspectives:\n  always:\n  never: []",
    ),
    ("config-always-empty-list", "perspectives:\n  always: []"),
    (
        "config-security-paths-none",
        "perspectives:\n  security-sensitive-paths: none",
    ),
    (
        "config-security-paths-quoted",
        "perspectives:\n  security-sensitive-paths: \"none\"",
    ),
    (
        "config-security-paths-capital",
        "perspectives:\n  security-sensitive-paths: None",
    ),
    (
        "config-security-paths-null",
        "perspectives:\n  security-sensitive-paths:\n  never: []",
    ),
    (
        "config-security-paths-list",
        "perspectives:\n  security-sensitive-paths: [none]",
    ),
    (
        "config-security-paths-other",
        "perspectives:\n  security-sensitive-paths: maybe",
    ),
    (
        "config-security-paths-map",
        "perspectives:\n  security-sensitive-paths:\n    a: b",
    ),
    ("config-perspectives-not-a-map", "perspectives: x"),
    (
        "config-perspectives-unknown-keys",
        "perspectives:\n  alway: []\n  sometimes: x",
    ),
];

const NEVER: &[(&str, &str)] = &[
    (
        "config-never-valid",
        "perspectives:\n  never: [simulator, doc-reviewer, reviewer:quality]",
    ),
    (
        "config-never-spec",
        "perspectives:\n  never: [reviewer:spec, simulator]",
    ),
    (
        "config-never-security-unattested",
        "perspectives:\n  never: [reviewer:security]",
    ),
    (
        "config-never-security-attested",
        "perspectives:\n  security-sensitive-paths: none\n  never: [reviewer:security, reviewer:security]",
    ),
    (
        "config-never-security-contradicted",
        "perspectives:\n  security-sensitive-paths: none\n  always:\n    - role: reviewer:security\n      when: \"src/**\"\n  never: [reviewer:security]",
    ),
    (
        "config-never-security-attested-always-without-glob",
        "perspectives:\n  security-sensitive-paths: none\n  always:\n    - role: reviewer:security\n  never: [reviewer:security]",
    ),
    (
        "config-never-security-attested-always-other-role",
        "perspectives:\n  security-sensitive-paths: none\n  always:\n    - role: reviewer:quality\n      when: \"src/**\"\n  never: [reviewer:security]",
    ),
    (
        "config-never-unknown-role",
        "perspectives:\n  never: [wizard, builder]",
    ),
    (
        "config-never-not-a-list",
        "perspectives:\n  never: reviewer",
    ),
    (
        "config-never-map-items",
        "perspectives:\n  never:\n    - k: v",
    ),
    (
        "config-never-int-items",
        "perspectives:\n  never: [3, builder]",
    ),
    ("config-never-null", "perspectives:\n  never:\n  always: []"),
    ("config-never-empty", "perspectives:\n  never: []"),
    (
        "config-never-block-list",
        "perspectives:\n  never:\n    - tester\n    - simulator:adversarial",
    ),
];

// --- tiers ----------------------------------------------------------------------

const TIERS: &[(&str, &str)] = &[
    (
        "config-tiers-valid",
        r"
tiers:
  hex-plan:
    high:
      inherits: medium
      counts:
        Discover:
          explorer: 2
          architecture-explorer: 0
        Review:
          reviewer:quality: 2
          reviewer:spec: 1
      overlays:
        security: strict
        depth: 3
  hex-review:
    low:
      counts:
        Stage 1:
          reviewer: 1
    max:
      counts:
        Verdict & Output:
          reviewer: 1
  hex-architect:
    max:
      overlays:
        a: b
",
    ),
    (
        "config-tiers-unknown-skill",
        "tiers:\n  hex-foo:\n    high:\n      inherits: low\n  hex-plans:\n    low: x",
    ),
    (
        "config-tiers-order-tier-before-skill",
        "tiers:\n  hex-plan:\n    bogus:\n      inherits: low\n  nosuchskill:\n    low:\n      inherits: high",
    ),
    (
        "config-tiers-order-skill-between-tiers",
        "tiers:\n  hex-plan:\n    bogus: x\n  nosuchskill: y\n  hex-review:\n    ultra: z\n    low: w",
    ),
    (
        "config-tiers-skill-forms",
        "tiers:\n  hex-plan: {}\n  hex-review:\n  hex-architect: x",
    ),
    ("config-tiers-skill-list", "tiers:\n  hex-plan: [a]"),
    (
        "config-tiers-unknown-tier",
        "tiers:\n  hex-plan:\n    ultra:\n      inherits: low",
    ),
    (
        "config-tiers-tier-forms",
        "tiers:\n  hex-plan:\n    low:\n    medium: {}\n    high: x\n    xhigh: [a]",
    ),
    ("config-tiers-not-a-map", "tiers: x"),
    ("config-tiers-list", "tiers: [a]"),
    (
        "config-tiers-unknown-field",
        "tiers:\n  hex-plan:\n    high:\n      count:\n        Discover:\n          explorer: 1\n      overlay: x\n      zzz: y",
    ),
    (
        "config-tiers-unknown-field-tie",
        "tiers:\n  hex-plan:\n    high:\n      herys: x",
    ),
    (
        "config-tiers-inherits-self",
        "tiers:\n  hex-plan:\n    high:\n      inherits: high",
    ),
    (
        "config-tiers-inherits-unknown",
        "tiers:\n  hex-plan:\n    high:\n      inherits: ultra",
    ),
    (
        "config-tiers-inherits-int",
        "tiers:\n  hex-plan:\n    high:\n      inherits: 5",
    ),
    (
        "config-tiers-inherits-map",
        "tiers:\n  hex-plan:\n    high:\n      inherits:\n        a: b",
    ),
    (
        "config-tiers-inherits-null",
        "tiers:\n  hex-plan:\n    high:\n      inherits:\n      overlays:\n        a: b",
    ),
    (
        "config-tiers-inherits-each",
        "tiers:\n  hex-plan:\n    low:\n      inherits: max\n    medium:\n      inherits: low\n    xhigh:\n      inherits: high",
    ),
    (
        "config-tiers-counts-forms",
        "tiers:\n  hex-plan:\n    low:\n      counts: 3\n    medium:\n      counts: {}\n    high:\n      counts:\n    xhigh:\n      counts: [a]",
    ),
    (
        "config-tiers-count-without-role",
        "tiers:\n  hex-plan:\n    high:\n      counts:\n        Discover: 2",
    ),
    (
        "config-tiers-count-unknown-phase",
        "tiers:\n  hex-plan:\n    high:\n      counts:\n        Nope:\n          explorer: 1",
    ),
    (
        "config-tiers-count-values",
        r"
tiers:
  hex-plan:
    high:
      counts:
        Discover:
          wizard: 1
          explorer: -1
          researcher: x
          builder: true
          tester: 1.5
          simulator:
            a: 1
          architect: 0
          doc-reviewer: 3
",
    ),
    (
        "config-tiers-count-spec-zero",
        "tiers:\n  hex-plan:\n    high:\n      counts:\n        Review:\n          reviewer:spec: 0\n          reviewer:quality: 0",
    ),
    (
        "config-tiers-count-phase-case",
        "tiers:\n  hex-plan:\n    high:\n      counts:\n        discover:\n          explorer: 1\n        \"  DESIGN  \":\n          architect: 2",
    ),
    (
        "config-tiers-counts-dotted",
        "tiers.hex-plan.high.counts.Discover.explorer: 2\ntiers.hex-plan.high.counts.Review.reviewer:spec: 1",
    ),
    (
        "config-tiers-counts-architect-phase",
        "tiers:\n  hex-architect:\n    medium:\n      counts:\n        Reason & Design:\n          architect: 1",
    ),
    (
        "config-tiers-counts-inherited-phases",
        "tiers:\n  hex-review:\n    low:\n      inherits: high\n      counts:\n        Root-cause analysis:\n          reviewer: 1",
    ),
    (
        "config-tiers-overlays-forms",
        "tiers:\n  hex-plan:\n    low:\n      overlays: x\n    medium:\n      overlays: []\n    high:\n      overlays: {}\n    xhigh:\n      overlays:",
    ),
    (
        "config-tiers-overlays-values",
        "tiers:\n  hex-plan:\n    high:\n      overlays:\n        a:\n        b:\n          c: d\n        e: [1, 2]\n        f: 7",
    ),
    (
        "config-tiers-overlays-dotted",
        "tiers.hex-plan.high.overlays.axis: v",
    ),
    (
        "config-tiers-empty-entry-dropped",
        "tiers:\n  hex-plan:\n    high:\n      counts: {}\n      overlays: {}",
    ),
    (
        "config-tiers-two-skills",
        "tiers:\n  hex-plan:\n    low:\n      overlays:\n        a: 1\n  hex-review:\n    low:\n      overlays:\n        a: 2\n    high:\n      inherits: max",
    ),
];

// --- unknown keys and near misses -------------------------------------------------

const UNKNOWN_KEYS: &[(&str, &str)] = &[
    ("config-unknown-top-leaf-path", "limit:\n  loop-rounds: 1"),
    ("config-unknown-top-scalar", "model: x"),
    ("config-unknown-ratio-exactly-06", "ligt: 1"),
    ("config-unknown-ratio-wins-over-better-spelling", "persp: 1"),
    ("config-unknown-ratio-below-cutoff", "adv: 1"),
    ("config-unknown-far", "zzz: 1"),
    ("config-unknown-tie-takes-larger-name", "imde: 1"),
    (
        "config-unknown-first-leaf-of-map",
        "modls:\n  zeta: 1\n  light: x",
    ),
    ("config-unknown-empty-map", "modls: {}"),
    ("config-unknown-null", "modls:"),
    ("config-unknown-list", "modls: [a]"),
    (
        "config-unknown-models-ratio-exactly-06",
        "models:\n  limit: x",
    ),
    (
        "config-unknown-nested-tail",
        "models:\n  standrd:\n    deep: x",
    ),
    ("config-unknown-finder-tie", "finder:\n  skxig: x"),
    ("config-unknown-unicode", "modèls: x"),
    ("config-unknown-quoted", "\"limit\": 1"),
    ("config-unknown-dotted", "limit.loop-rounds: 1"),
    (
        "config-unknown-several",
        "zzz: 1\nlimit:\n  loop-rounds: 1\nmodels:\n  fast: x\nperspective:\n  never: []\nmodel: y",
    ),
    (
        "config-unknown-mixed-with-valid",
        "limits:\n  loop-rounds: 1\nwrong: 2\nmodels:\n  light: haiku",
    ),
    ("config-unknown-research-axis", "research-axis: [a]"),
    (
        "config-unknown-workflow-singular",
        "workflow:\n  hex-plan:\n    high: x",
    ),
];

fn long_key() -> Vec<Scenario> {
    let key = format!("limits{}", "s".repeat(250));
    vec![block("config-unknown-long-key", &format!("{key}: 1"))]
}

// --- workflow forks -----------------------------------------------------------------

const WORKFLOW: &str = ".agents/workflows/fork.md";

const PLAN_ROWS: &[&str] = &[
    "| Discover | — | explorer | 1 | scope listed |",
    "| Classify | Discover | — | — | tier chosen |",
    "| Design | Classify | architect | 1 | design written |",
    "| Decompose | Design | builder | 1 | steps listed |",
    "| Review | Decompose | reviewer | 1 | no blocking finding |",
];

const PLAN_PHASES: &[&str] = &["Discover", "Classify", "Design", "Decompose", "Review"];

const REVIEW_ROWS: &[&str] = &[
    "| Discover | — | explorer | 1 | scope listed |",
    "| Stage 1 | Discover | reviewer:quality | 2 | findings listed |",
    "| Verdict & Output | Stage 1 | — | — | verdict written |",
];

const REVIEW_PHASES: &[&str] = &["Discover", "Stage 1", "Verdict & Output"];

const ARCHITECT_ROWS: &[&str] = &[
    "| Discover | — | explorer | 1 | scope listed |",
    "| Classify | Discover | — | — | tier chosen |",
    "| Reason & Design | Classify | architect | 1 | adr written |",
    "| Review | Reason & Design | reviewer | 1 | no blocking finding |",
];

const ARCHITECT_PHASES: &[&str] = &["Discover", "Classify", "Reason & Design", "Review"];

const TABLE_HEAD: &str = "| Phase | Depends on | Roles | Count | Gate |\n|---|---|---|---|---|\n";

/// A workflow fork: the stamp (when `stamp`), the table of `rows` and one section per phase.
fn fork(stamp: bool, rows: &[&str], sections: &[&str]) -> String {
    let stamp = if stamp {
        "Forked from hex-plan/tier-high.md @ hex 0.1.0\n\n"
    } else {
        ""
    };
    let table = rows.join("\n");
    let sections = phase_sections(sections);
    format!("# Workflow fork\n\n{stamp}{TABLE_HEAD}{table}\n{sections}")
}

/// One `## Phase: <name>` section with a body for each of `names`.
fn phase_sections(names: &[&str]) -> String {
    names
        .iter()
        .map(|s| ["\n## Phase: ", s, "\n\nWork of ", s, ".\n"].concat())
        .collect()
}

/// A scenario whose block points `skill`/`tier` at the fork file holding `text`.
fn fork_case(name: &str, skill: &str, tier: &str, text: &str) -> Scenario {
    let yaml = format!("workflows:\n  {skill}:\n    {tier}: {WORKFLOW}");
    block_with(name, &yaml, &[(WORKFLOW, text)])
}

fn plan_case(name: &str, text: &str) -> Scenario {
    fork_case(name, "hex-plan", "high", text)
}

fn workflow_paths() -> Vec<Scenario> {
    let table: &[(&str, &str)] = &[
        (
            "config-workflows-missing-file",
            "workflows:\n  hex-plan:\n    high: .agents/workflows/none.md",
        ),
        (
            "config-workflows-path-is-directory",
            "workflows:\n  hex-plan:\n    high: .agents",
        ),
        (
            "config-workflows-empty-path",
            "workflows:\n  hex-plan:\n    high: \"\"",
        ),
        (
            "config-workflows-blank-path",
            "workflows:\n  hex-plan:\n    high: \"  \"",
        ),
        (
            "config-workflows-int-path",
            "workflows:\n  hex-plan:\n    high: 5",
        ),
        (
            "config-workflows-null-path",
            "workflows:\n  hex-plan:\n    high:\n    low: {}",
        ),
        (
            "config-workflows-map-path",
            "workflows:\n  hex-plan:\n    high:\n      a: b",
        ),
        (
            "config-workflows-unknown-skill",
            "workflows:\n  hex-foo:\n    high: x",
        ),
        (
            "config-workflows-unknown-tier",
            "workflows:\n  hex-plan:\n    ultra: x",
        ),
        (
            "config-workflows-order-tier-before-skill",
            "workflows:\n  hex-plan:\n    bogus: x\n  nosuchskill:\n    low: y",
        ),
        (
            "config-workflows-order-skill-between-tiers",
            "workflows:\n  hex-plan:\n    bogus: x\n  nosuchskill: y\n  hex-review:\n    ultra: z\n    low: w",
        ),
        (
            "config-workflows-skill-forms",
            "workflows:\n  hex-plan: {}\n  hex-review:\n  hex-architect: x",
        ),
        ("config-workflows-skill-list", "workflows:\n  hex-plan: [a]"),
        ("config-workflows-not-a-map", "workflows: x"),
        (
            "config-workflows-dotted",
            "workflows.hex-plan.high: .agents/workflows/none.md",
        ),
    ];
    blocks(table)
}

fn forks_valid() -> Vec<Scenario> {
    let yaml = "workflows:\n  hex-plan:\n    high: .agents/workflows/plan.md\n  hex-review:\n    medium: .agents/workflows/review.md\n  hex-architect:\n    low: .agents/workflows/architect.md";
    let (plan, review, architect) = (
        fork(true, PLAN_ROWS, PLAN_PHASES),
        fork(true, REVIEW_ROWS, REVIEW_PHASES),
        fork(true, ARCHITECT_ROWS, ARCHITECT_PHASES),
    );
    let extra_phase = [
        PLAN_ROWS,
        &["| Triage | Discover | explorer | 2 | triaged |"],
    ]
    .concat();
    let extra = fork(true, &extra_phase, &[PLAN_PHASES, &["Triage"]].concat());
    vec![
        block_with(
            "config-fork-valid-all-skills",
            yaml,
            &[
                (".agents/workflows/plan.md", &plan),
                (".agents/workflows/review.md", &review),
                (".agents/workflows/architect.md", &architect),
            ],
        ),
        plan_case("config-fork-extra-phase", &extra),
        plan_case(
            "config-fork-without-optional-research",
            &fork(true, PLAN_ROWS, PLAN_PHASES),
        ),
    ]
}

fn forks_broken() -> Vec<Scenario> {
    let rows = |edit: &[(&str, &str)]| -> Vec<String> {
        PLAN_ROWS
            .iter()
            .map(|row| {
                edit.iter()
                    .find(|(from, _)| row.starts_with(from))
                    .map_or_else(|| (*row).to_owned(), |(_, to)| (*to).to_owned())
            })
            .collect()
    };
    let text = |edit: &[(&str, &str)]| {
        let owned = rows(edit);
        let refs: Vec<&str> = owned.iter().map(String::as_str).collect();
        fork(true, &refs, PLAN_PHASES)
    };
    let duplicate = [PLAN_ROWS, &["| discover  | — | explorer | 1 | again |"]].concat();
    let self_loop = [PLAN_ROWS, &["| Loop | Loop | explorer | 1 | never |"]].concat();
    let missing_row: Vec<&str> = PLAN_ROWS
        .iter()
        .copied()
        .filter(|r| !r.contains("Classify"))
        .collect();
    let no_review_role = text(&[("| Review", "| Review | Decompose | architect | 1 | done |")]);
    let dash_review = text(&[("| Review", "| Review | Decompose | — | — | done |")]);
    vec![
        plan_case(
            "config-fork-duplicate-phase",
            &fork(true, &duplicate, PLAN_PHASES),
        ),
        plan_case(
            "config-fork-unknown-dependency",
            &text(&[(
                "| Design",
                "| Design | Classify, Missing, discover | architect | 1 | done |",
            )]),
        ),
        plan_case(
            "config-fork-cycle",
            &text(&[
                ("| Discover", "| Discover | Review | explorer | 1 | done |"),
                ("| Classify", "| Classify | Discover | — | — | done |"),
                ("| Design", "| Design | Classify | architect | 1 | done |"),
                ("| Decompose", "| Decompose | Design | builder | 1 | done |"),
                ("| Review", "| Review | Decompose | reviewer | 1 | done |"),
            ]),
        ),
        plan_case(
            "config-fork-self-loop",
            &fork(true, &self_loop, &[PLAN_PHASES, &["Loop"]].concat()),
        ),
        plan_case(
            "config-fork-unknown-role",
            &text(&[(
                "| Design",
                "| Design | Classify | wizard, architect:x, builder | 1 | done |",
            )]),
        ),
        plan_case(
            "config-fork-missing-required-row",
            &fork(true, &missing_row, PLAN_PHASES),
        ),
        plan_case(
            "config-fork-missing-and-empty-sections",
            &fork(
                true,
                PLAN_ROWS,
                &["Discover", "Design", "Decompose", "Review"],
            )
            .replace("Work of Design.", ""),
        ),
        plan_case("config-fork-review-without-reviewer", &no_review_role),
        plan_case("config-fork-review-roles-dash", &dash_review),
        plan_case("config-fork-no-stamp", &fork(false, PLAN_ROWS, PLAN_PHASES)),
        plan_case(
            "config-fork-stamp-spacing",
            &fork(true, PLAN_ROWS, PLAN_PHASES).replace(
                "Forked from hex-plan/tier-high.md @ hex 0.1.0",
                "Forked from  x.md  @   hex   v9",
            ),
        ),
        plan_case(
            "config-fork-stamp-incomplete",
            &fork(true, PLAN_ROWS, PLAN_PHASES).replace("@ hex 0.1.0", "@ 0.1.0"),
        ),
        plan_case(
            "config-fork-no-table",
            "# Fork\n\nForked from hex-plan/tier-high.md @ hex 0.1.0\n\nNo table at all.\n",
        ),
        plan_case("config-fork-empty-file", ""),
    ]
}

fn forks_other_skills() -> Vec<Scenario> {
    vec![
        fork_case(
            "config-fork-architect-forbidden-phase",
            "hex-architect",
            "high",
            &fork(
                true,
                &[
                    ARCHITECT_ROWS,
                    &["| Decompose | Review | builder | 1 | done |"],
                ]
                .concat(),
                &[ARCHITECT_PHASES, &["Decompose"]].concat(),
            ),
        ),
        fork_case(
            "config-fork-architect-missing-phases",
            "hex-architect",
            "high",
            &fork(
                true,
                &ARCHITECT_ROWS.iter().copied().take(2).collect::<Vec<_>>(),
                &ARCHITECT_PHASES.iter().copied().take(2).collect::<Vec<_>>(),
            ),
        ),
        fork_case(
            "config-fork-review-missing-reviewer",
            "hex-review",
            "high",
            &fork(
                true,
                &[
                    "| Discover | — | explorer | 1 | ok |",
                    "| Stage 1 | Discover | explorer | 1 | ok |",
                    "| Verdict & Output | Stage 1 | — | — | ok |",
                ],
                REVIEW_PHASES,
            ),
        ),
        fork_case(
            "config-fork-review-valid",
            "hex-review",
            "high",
            &fork(true, REVIEW_ROWS, REVIEW_PHASES),
        ),
    ]
}

fn forks_counts_and_gates() -> Vec<Scenario> {
    let with = |design: &str| {
        let rows: Vec<String> = PLAN_ROWS
            .iter()
            .map(|r| {
                if r.starts_with("| Design") {
                    design.to_owned()
                } else {
                    (*r).to_owned()
                }
            })
            .collect();
        let refs: Vec<&str> = rows.iter().map(String::as_str).collect();
        fork(true, &refs, PLAN_PHASES)
    };
    let counts = [
        "| Discover | — | explorer | 0 | zero |",
        "| Classify | Discover | explorer | 1-3 | range |",
        "| Design | Classify | architect | 2 – 4 | en dash range |",
        "| Decompose | Design | builder | x | word |",
        "| Review | Decompose | reviewer | | empty |",
        "| Extra1 | Review | builder | ٣ | arabic digit |",
        "| Extra2 | Review | builder | — | dash with roles |",
        "| Extra3 | Review | builder | 3—5 | em dash range |",
        "| Extra4 | Review | builder | 1.5 | decimal |",
        "| Extra5 | Review | builder | -1 | negative |",
        "| Extra6 | Review | — | — | fine |",
        "| Extra7 | Review | — | 2 | roles dash but a count |",
    ];
    let gates = [
        "| Discover | — | explorer | 1 | scope listed |",
        "| Classify | Discover | — | — | ready? |",
        "| Design | Classify | architect | 1 | ask the user |",
        "| Decompose | Design | builder | 1 | Approval granted |",
        "| Review | Decompose | reviewer | 1 | the owner must approve |",
        "| G1 | Review | builder | 1 | await the owner |",
        "| G2 | Review | builder | 1 | confirm with the operator |",
        "| G3 | Review | builder | 1 | asks for confirmation |",
        "| G4 | Review | builder | 1 | human sign-off |",
        "| G5 | Review | builder | 1 | human must sign off |",
        "| G6 | Review | builder | 1 | operator decides |",
        "| G7 | Review | builder | 1 | ask for approval |",
        "| G8 | Review | builder | 1 | ask the team |",
        "| G9 | Review | builder | 1 | approved by CI |",
        "| G10 | Review | builder | 1 | disapproval or approvals |",
        "| G11 | Review | builder | 1 | _approval and éapproval |",
        "| G12 | Review | builder | 1 | asked nothing |",
        "| G13 | Review | builder | 1 | ask\u{a0}the user |",
        "| G14 | Review | builder | 1 | USER MUST CONFIRM |",
        "| G15 | Review | builder | 1 | the user to decide |",
        "| G16 | Review | builder | 1 | user story is closed |",
    ];
    vec![
        plan_case("config-fork-counts", &fork(true, &counts, PLAN_PHASES)),
        plan_case("config-fork-gates", &fork(true, &gates, PLAN_PHASES)),
        plan_case(
            "config-fork-design-all-roles-fine",
            &with("| Design | Classify | architect, builder:stub | 2 | done |"),
        ),
        plan_case(
            "config-fork-many-errors",
            &fork(
                false,
                &[
                    "| Discover | Nowhere | wizard | 0 | ask the user |",
                    "| discover | — | explorer | 1 | dup |",
                    "| Review | Review | architect | q | ? |",
                ],
                &["Discover"],
            ),
        ),
    ]
}

fn forks_tables() -> Vec<Scenario> {
    let body = |table: &str| {
        let sections = phase_sections(PLAN_PHASES);
        format!("# Fork\n\nForked from a.md @ hex 1\n\n{table}\n{sections}")
    };
    let reordered = "| gate | PHASE | Roles | COUNT | depends on |\n|:--|:-:|--:|---|---|\n| ok | Discover | explorer | 1 | — |\n| ok | `Classify` | — | — | `Discover` |\n| ok | Design | architect | 1 | Classify |\n| ok | Decompose | builder | 1 | Design |\n| ok | Review | reviewer | 1 | Decompose |\n";
    let short_rows = "| Phase | Depends on | Roles | Count | Gate |\n|---|---|---|---|---|\n| Discover |\n| Classify | Discover |\n| Design | Classify | architect | 1\n| Decompose | Design | builder | 1 | ok |\n| Review | Decompose | reviewer | 1 | ok |\n";
    let other_table_first = "| Step | Note |\n|---|---|\n| a | b |\n\n| Phase | Depends on | Roles | Count | Gate |\n|---|---|---|---|---|\n| Discover | — | explorer | 1 | ok |\n| Classify | Discover | — | — | ok |\n| Design | Classify | architect | 1 | ok |\n| Decompose | Design | builder | 1 | ok |\n| Review | Decompose | reviewer | 1 | ok |\n";
    let second_table = format!(
        "{TABLE_HEAD}{}\n\nprose ends the table\n\n{TABLE_HEAD}| Ignored | — | wizard | x | ? |\n",
        PLAN_ROWS.join("\n")
    );
    let no_separator = format!(
        "| Phase | Depends on | Roles | Count | Gate |\n{}\n",
        PLAN_ROWS.join("\n")
    );
    let nbsp = PLAN_ROWS
        .iter()
        .map(|r| r.replace("| Discover", "|\u{a0}Discover\u{a0}"))
        .collect::<Vec<_>>()
        .join("\n");
    let indented = PLAN_ROWS
        .iter()
        .map(|r| format!("   {r}"))
        .collect::<Vec<_>>()
        .join("\n");
    vec![
        plan_case("config-fork-table-reordered-columns", &body(reordered)),
        plan_case("config-fork-table-short-rows", &body(short_rows)),
        plan_case("config-fork-table-other-table-first", &body(other_table_first)),
        plan_case("config-fork-table-second-table-ignored", &body(&second_table)),
        plan_case("config-fork-table-no-separator", &body(&no_separator)),
        plan_case("config-fork-table-nbsp-cells", &body(&format!("{TABLE_HEAD}{nbsp}\n"))),
        plan_case("config-fork-table-indented-rows", &body(&format!("{TABLE_HEAD}{indented}\n"))),
        plan_case("config-fork-sections-heading-forms", &fork(true, PLAN_ROWS, &[]).replace("\n\n| Phase", "\n\n## Phase:  DISCOVER  \n\nx\n\n## Phase:   classify\n\ny\n\n## Other\n\nz\n\n## Phase: Design\n\nd\n\n## Phase: Decompose\n\n## Other heading\n\ntext\n\n## Phase: Review\n\nr\n\n| Phase")),
    ]
}

fn forks_with_rules() -> Vec<Scenario> {
    let all_tiers: String = ["low", "medium", "high", "xhigh", "max"]
        .iter()
        .map(|t| ["    ", t, ": ", WORKFLOW, "\n"].concat())
        .collect();
    let rows = [
        PLAN_ROWS,
        &["| Triage | Discover | explorer | 2 | triaged |"],
    ]
    .concat();
    let text = fork(true, &rows, &[PLAN_PHASES, &["Triage"]].concat());
    let rules = "perspectives:\n  always:\n    - role: reviewer:security\n      phase: Research\n      skills: [hex-plan]\n    - role: explorer\n      phase: Triage\n      skills: [hex-plan]\n    - role: explorer\n      phase: Nonexistent\n      skills: [hex-plan]\n    - role: explorer\n      phase: Research\n    - role: explorer\n      phase: Discover\n      skills: [hex-plan]\n";
    let counts = "tiers:\n  hex-plan:\n    high:\n      counts:\n        Research:\n          explorer: 1\n        Triage:\n          explorer: 2\n        Nope:\n          explorer: 1\n        Discover:\n          explorer: 3\n    medium:\n      counts:\n        Research:\n          explorer: 1\n";
    let all = format!("workflows:\n  hex-plan:\n{all_tiers}{rules}{counts}");
    let high_only = format!("workflows:\n  hex-plan:\n    high: {WORKFLOW}\n{rules}{counts}");
    let broken = fork(false, &rows, &[PLAN_PHASES, &["Triage"]].concat());
    let broken_yaml = format!("workflows:\n  hex-plan:\n    high: {WORKFLOW}\n{counts}");
    vec![
        block_with("config-fork-index-every-tier", &all, &[(WORKFLOW, &text)]),
        block_with(
            "config-fork-index-one-tier",
            &high_only,
            &[(WORKFLOW, &text)],
        ),
        block_with(
            "config-fork-index-broken-fork",
            &broken_yaml,
            &[(WORKFLOW, &broken)],
        ),
    ]
}

// --- shapes of the command line ---------------------------------------------------------

fn cli_shapes() -> Vec<Scenario> {
    let yaml = memory_with("limits:\n  loop-rounds: 1");
    let spec = || {
        git(vec![commit(&[
            (MEMORY, &yaml),
            ("sub/dir/keep.txt", "x\n"),
        ])])
    };
    let discovery = Scenario::new(
        "config-root-discovery",
        spec(),
        [
            ("resolve", Mode::Json),
            ("resolve", Mode::Text),
            ("check", Mode::Json),
            ("check", Mode::Text),
        ]
        .into_iter()
        .map(|(verb, mode)| {
            let suffix = if mode == Mode::Json { "json" } else { "text" };
            Invocation::new(
                &format!("{verb}-from-subdirectory-{suffix}"),
                &["config", verb],
                mode,
            )
            .in_dir("sub/dir")
        })
        .collect(),
    );
    let plan_flag = calls(
        "config-resolve-plan-flag-ignored",
        spec(),
        &[(
            "plan",
            &["--root", "{root}", "config", "resolve", "--plan", "x.md"],
        )],
    );
    let usage = Scenario::new(
        "config-usage-errors",
        spec(),
        [
            ("bad-usage-bare", &["--root", "{root}", "config"][..]),
            (
                "bad-usage-unknown-verb",
                &["--root", "{root}", "config", "bogus"],
            ),
            (
                "bad-usage-unknown-flag",
                &["--root", "{root}", "config", "resolve", "--bogus"],
            ),
            (
                "bad-usage-check-plan",
                &["--root", "{root}", "config", "check", "--plan", "x"],
            ),
        ]
        .into_iter()
        .flat_map(|(name, argv)| {
            [
                Invocation::new(&format!("{name}-json"), argv, Mode::Json),
                Invocation::new(&format!("{name}-text"), argv, Mode::Text),
            ]
        })
        .collect(),
    );
    let divergence = Divergence::exit(
        2,
        "",
        "adr_0029 C-2906: a --root that is no directory is a usage error, exit 2 with empty stdout, where Python exits 1",
    );
    let dangling = Scenario::new(
        "config-dangling-root",
        git(vec![
            commit(&[("a.txt", "1\n")]),
            crate::scenarios::symlink("dangling-root", "no-such-dir"),
        ]),
        ["json", "text"]
            .into_iter()
            .map(|suffix| {
                let mode = if suffix == "json" {
                    Mode::Json
                } else {
                    Mode::Text
                };
                Invocation::new(
                    &format!("bad-root-{suffix}"),
                    &["--root", "{root}/dangling-root", "config", "resolve"],
                    mode,
                )
                .diverging(divergence.clone())
            })
            .collect(),
    );
    vec![discovery, plan_flag, usage, dangling]
}

#[cfg(all(test, unix))]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::Value;

    use super::*;
    use crate::{Fixture, Oracle};

    /// Every `config-*` and `workflow-*` id `config check` can report.
    const IDS: [&str; 13] = [
        "config-yaml",
        "config-key",
        "config-value",
        "config-never-spec",
        "config-security",
        "config-role",
        "workflow-1",
        "workflow-2",
        "workflow-3",
        "workflow-4",
        "workflow-5",
        "workflow-6",
        "workflow-7",
    ];

    /// Every key of `values`, each of which the catalogue sets from the block.
    const KEYS: [&str; 17] = [
        "models.light",
        "models.standard",
        "models.standard-high",
        "models.deep",
        "models.overrides",
        "adversary",
        "finder",
        "limits.max-workers",
        "limits.loop-rounds",
        "limits.artifact-loop-rounds",
        "limits.adversary-timeout",
        "perspectives.always",
        "perspectives.never",
        "perspectives.security-sensitive-paths",
        "research-axes",
        "tiers",
        "workflows",
    ];

    /// What the oracle's JSON answers showed across the catalogue.
    #[derive(Default)]
    struct Seen {
        ids: BTreeSet<String>,
        sources: BTreeSet<String>,
        levels: BTreeSet<String>,
        states: BTreeSet<String>,
        invocations: usize,
    }

    impl Seen {
        fn merge(&mut self, other: Self) {
            self.ids.extend(other.ids);
            self.sources.extend(other.sources);
            self.levels.extend(other.levels);
            self.states.extend(other.states);
            self.invocations += other.invocations;
        }
    }

    /// The string at `key` of the JSON object `v`, or the empty string.
    fn text<'a>(v: &'a Value, key: &str) -> &'a str {
        v.get(key).and_then(Value::as_str).unwrap_or_default()
    }

    /// Runs the compared invocations of `sc` through the oracle and checks the
    /// exit code and shape of each answer; text runs only ask the usage errors.
    fn scan(oracle: &Oracle, sc: &Scenario) -> Seen {
        let mut seen = Seen::default();
        let fixture =
            Fixture::build(&sc.spec).unwrap_or_else(|e| panic!("{}: fixture: {e}", sc.name));
        for inv in &sc.invocations {
            let usage = inv.name.starts_with("bad-usage");
            let root = inv.name.starts_with("bad-root");
            if inv.mode == Mode::Text && !usage && !root {
                continue;
            }
            seen.invocations += 1;
            let out = oracle
                .answer(sc, inv, &fixture)
                .unwrap_or_else(|e| panic!("{}/{}: {e}", sc.name, inv.name));
            let what = format!("{}/{} -> {} {}", sc.name, inv.name, out.code, out.stderr);
            if usage || root {
                let expected = if usage { 2 } else { 1 };
                assert_eq!((out.code, out.stdout.as_str()), (expected, ""), "{what}");
                continue;
            }
            let v: Value = serde_json::from_str(&out.stdout)
                .unwrap_or_else(|e| panic!("{what}: not JSON: {e}"));
            let resolving = inv.argv.iter().any(|a| a == "resolve");
            let command = if resolving {
                "config resolve"
            } else {
                "config check"
            };
            assert_eq!(text(&v, "command"), command, "{what}");
            let failed = !resolving && v.get("ok") == Some(&Value::Bool(false));
            assert_eq!(out.code, i32::from(failed), "{what}");
            if resolving {
                seen.states.insert(text(&v, "block").to_owned());
                let values = v.get("values").and_then(Value::as_object);
                let values = values.unwrap_or_else(|| panic!("{what}: no values"));
                for (key, value) in values {
                    seen.sources
                        .insert(format!("{key} {}", text(value, "source")));
                }
            }
            for list in ["errors", "warnings"] {
                let items = v.get(list).and_then(Value::as_array);
                for item in items.into_iter().flatten() {
                    seen.ids.insert(text(item, "check").to_owned());
                    if let Some(level) = item.get("level").and_then(Value::as_str) {
                        seen.levels.insert(level.to_owned());
                    }
                }
            }
        }
        seen
    }

    /// The oracle answers every invocation, and the answers together reach every
    /// check id, every key from the block, and the clamped and legacy sources.
    #[test]
    fn the_oracle_answers_each_invocation_and_the_catalogue_reaches_every_branch() {
        let oracle = Oracle::from_env();
        let scenarios = all();
        let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        let chunk = scenarios.len().div_ceil(threads).max(1);
        let oracle = &oracle;
        let mut seen = Seen::default();
        std::thread::scope(|scope| {
            let workers: Vec<_> = scenarios
                .chunks(chunk)
                .map(|part| {
                    scope.spawn(move || {
                        let mut seen = Seen::default();
                        for sc in part {
                            seen.merge(scan(oracle, sc));
                        }
                        seen
                    })
                })
                .collect();
            for worker in workers {
                seen.merge(worker.join().expect("scenario worker panicked"));
            }
        });
        println!(
            "catalogue: {} scenarios, {} oracle runs",
            scenarios.len(),
            seen.invocations
        );
        for id in IDS {
            assert!(seen.ids.contains(id), "no scenario reaches {id}");
        }
        for key in KEYS {
            let set = format!("{key} block");
            assert!(
                seen.sources.contains(&set),
                "no scenario sets {key} from the block"
            );
        }
        for source in ["clamped", "legacy"] {
            assert!(
                seen.sources.iter().any(|s| s.ends_with(source)),
                "no scenario reads a {source} value"
            );
        }
        assert_eq!(
            seen.levels,
            BTreeSet::from(["error".to_owned(), "warning".to_owned()])
        );
        for state in ["absent", "present", "unparseable"] {
            assert!(
                seen.states.contains(state),
                "no scenario resolves to block {state}"
            );
        }
    }
}
