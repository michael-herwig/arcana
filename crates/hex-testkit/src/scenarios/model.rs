//! The types that describe one scenario: invocations, isolation, probes,
//! masks and declared divergences.

use serde_json::Value;

use crate::fixture::FixtureSpec;

/// Which output of the verb is compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// `--json` is appended (spine programs only); the parsed JSON is compared with key order kept.
    #[default]
    Json,
    /// No `--json`; stdout bytes are compared.
    Text,
}

/// Whether the two sides share one fixture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Isolation {
    /// One fixture; both sides run every invocation on it. Right for verbs that only read.
    #[default]
    Shared,
    /// One fixture per side, built from the same spec; each side runs the
    /// invocations in order on its own fixture. Right for verbs that write.
    PerSide,
}

/// The program an invocation runs: `hex`, `hex retro` or `hex guard`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Program {
    /// `hex`.
    #[default]
    Spine,
    /// `hex retro`.
    Retro,
    /// `hex guard`.
    Guard,
}

/// The implementation that runs a [`Invocation::setup`] call on both fixtures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Implementation {
    /// Replayed from the recorded snapshot. Named for the Python spine that
    /// recorded it; the `python` scenario label names golden directories.
    Python,
    /// The binary under test.
    Binary,
}

/// A known difference between the golden and the binary. `reason` is
/// one line and cites the `adr_0029` decision that allows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Divergence {
    /// The oracle's JSON value at `pointer` is replaced by `binary` before comparing.
    Pointer {
        /// RFC 6901 pointer into the JSON stdout.
        pointer: String,
        /// The value the binary is expected to print there.
        binary: Value,
        /// One line citing the `adr_0029` decision.
        reason: String,
    },
    /// The oracle's exit code and stdout are replaced by the binary's expected ones.
    Exit {
        /// Expected binary exit code.
        code: i32,
        /// Expected binary stdout.
        stdout: String,
        /// One line citing the `adr_0029` decision.
        reason: String,
    },
}

impl Divergence {
    /// The binary prints `binary` at `pointer`.
    #[must_use]
    pub fn pointer(pointer: &str, binary: Value, reason: &str) -> Self {
        Self::Pointer {
            pointer: pointer.to_owned(),
            binary,
            reason: reason.to_owned(),
        }
    }

    /// The binary exits `code` with `stdout`.
    #[must_use]
    pub fn exit(code: i32, stdout: &str, reason: &str) -> Self {
        Self::Exit {
            code,
            stdout: stdout.to_owned(),
            reason: reason.to_owned(),
        }
    }

    /// The one-line reason.
    #[must_use]
    pub fn reason(&self) -> &str {
        match self {
            Self::Pointer { reason, .. } | Self::Exit { reason, .. } => reason,
        }
    }

    /// Whether the reason is one non-empty line that cites `adr_0029`.
    #[must_use]
    pub fn reason_is_valid(&self) -> bool {
        let reason = self.reason();
        !reason.trim().is_empty() && !reason.contains('\n') && reason.contains("adr_0029")
    }
}

/// A declared difference inside one JSON probe: the value at `pointer` is
/// removed from both sides before the probe is compared, so every other part
/// of the probe is still compared.
///
/// Stricter than a [`Mask`]: the comparison fails when `probe` names no probe
/// of the scenario, when that probe is not [`ProbeKind::Json`] or not JSON on
/// both sides, or when `pointer` is absent from both sides. A stale declaration
/// therefore cannot hide a parity break silently.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeDivergence {
    /// Name of the probe it applies to.
    pub probe: String,
    /// RFC 6901 pointer into the probe's JSON; never the whole document.
    pub pointer: String,
    /// One non-empty line citing the decision record that allows it.
    pub reason: String,
}

impl ProbeDivergence {
    /// A divergence at `pointer` of the probe named `probe`.
    #[must_use]
    pub fn new(probe: &str, pointer: &str, reason: &str) -> Self {
        Self {
            probe: probe.to_owned(),
            pointer: pointer.to_owned(),
            reason: reason.to_owned(),
        }
    }

    /// Whether the reason is one non-empty line.
    #[must_use]
    pub fn reason_is_valid(&self) -> bool {
        !self.reason.trim().is_empty() && !self.reason.contains('\n')
    }
}

/// A machine fact replaced by `<MASKED>` on both sides before comparing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mask {
    /// The JSON value at this pointer; ignored in text mode and where the pointer is absent.
    Pointer(String),
    /// Every match of this regex in text, and in every JSON string value.
    Regex(String),
    /// A key only the binary prints: removed from the binary's JSON stdout (never a probe),
    /// so the oracle's keys and every other key of the binary still compare. Absent keys are ignored.
    /// A pointer ending in an array index removes that element and shifts the later ones down;
    /// an index out of range is ignored. Use [`Mask::BinaryOnlyItems`] to drop elements by id.
    BinaryOnly(String),
    /// A key only the oracle prints, such as one the binary retired: removed from the
    /// oracle's JSON stdout (never a probe). Absent keys are ignored.
    OracleOnly(String),
    /// Array elements only the binary lists: those of the array at `pointer` whose string `id`
    /// starts with one of `id_prefixes`, removed from the binary's JSON stdout (never a probe).
    /// The oracle's own elements and every other element of the binary still compare.
    BinaryOnlyItems {
        /// The array's JSON pointer; ignored where it is absent or not an array.
        pointer: String,
        /// Element ids that mark a binary-only element.
        id_prefixes: Vec<String>,
    },
}

/// What a probe reads from a side's fixture after the last invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeKind {
    /// A file's bytes, relative to the fixture root; `<absent>` when it does not exist.
    File(String),
    /// A JSON file compared as a value with key order kept; `<absent>` when it does not exist.
    Json(String),
    /// `git for-each-ref` in the fixture root.
    Refs,
    /// `git log --format=%H %s` in the fixture root.
    Log,
    /// The sorted entry names of a directory (a trailing `/` marks a directory); `<absent>` when it does not exist.
    Dir(String),
}

/// A named read of a fixture, compared after normalisation. The name is a
/// `[a-z0-9-]+` slug and names the golden `<scenario>/<name>.txt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    /// Slug.
    pub name: String,
    /// What to read.
    pub kind: ProbeKind,
}

impl Probe {
    /// Bytes of `path`.
    #[must_use]
    pub fn file(name: &str, path: &str) -> Self {
        Self::new(name, ProbeKind::File(path.to_owned()))
    }

    /// `path` as a JSON value.
    #[must_use]
    pub fn json(name: &str, path: &str) -> Self {
        Self::new(name, ProbeKind::Json(path.to_owned()))
    }

    /// `git for-each-ref`.
    #[must_use]
    pub fn refs(name: &str) -> Self {
        Self::new(name, ProbeKind::Refs)
    }

    /// `git log --format=%H %s`.
    #[must_use]
    pub fn log(name: &str) -> Self {
        Self::new(name, ProbeKind::Log)
    }

    /// The entries of directory `path`.
    #[must_use]
    pub fn dir(name: &str, path: &str) -> Self {
        Self::new(name, ProbeKind::Dir(path.to_owned()))
    }

    fn new(name: &str, kind: ProbeKind) -> Self {
        Self {
            name: name.to_owned(),
            kind,
        }
    }
}

/// One call of the binary and the oracle on a built fixture.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Invocation {
    /// File-name slug matching `[a-z0-9-]+`; names the golden file, so no argv text reaches a path.
    pub name: String,
    /// Arguments after the program name, without `--json`. `{root}` stands for the fixture root.
    pub argv: Vec<String>,
    /// Working directory relative to the fixture root; `None` runs in the root.
    pub cwd: Option<String>,
    /// JSON or text comparison.
    pub mode: Mode,
    /// Bytes written to the program's standard input; `None` gives it none.
    pub stdin: Option<String>,
    /// Variables added to the fixture environment for this call, on both sides.
    pub env: Vec<(String, String)>,
    /// Which program runs.
    pub program: Program,
    /// `Some`: the call runs on both fixtures through this implementation and is not compared.
    pub setup: Option<Implementation>,
    /// A declared difference between the oracle and the binary.
    pub divergence: Option<Divergence>,
}

impl Invocation {
    /// A plain spine call.
    #[must_use]
    pub fn new(name: &str, argv: &[&str], mode: Mode) -> Self {
        Self {
            name: name.to_owned(),
            argv: argv.iter().map(|a| (*a).to_owned()).collect(),
            mode,
            ..Self::default()
        }
    }

    /// Runs in `cwd`, relative to the fixture root.
    #[must_use]
    pub fn in_dir(mut self, cwd: &str) -> Self {
        self.cwd = Some(cwd.to_owned());
        self
    }

    /// Feeds `stdin` to the program.
    #[must_use]
    pub fn with_stdin(mut self, stdin: &str) -> Self {
        self.stdin = Some(stdin.to_owned());
        self
    }

    /// Adds one environment variable.
    #[must_use]
    pub fn with_env(mut self, key: &str, value: &str) -> Self {
        self.env.push((key.to_owned(), value.to_owned()));
        self
    }

    /// Runs `program`.
    #[must_use]
    pub fn with_program(mut self, program: Program) -> Self {
        self.program = program;
        self
    }

    /// Makes the call an uncompared setup run through `implementation`.
    #[must_use]
    pub fn as_setup(mut self, implementation: Implementation) -> Self {
        self.setup = Some(implementation);
        self
    }

    /// Declares a divergence.
    #[must_use]
    pub fn diverging(mut self, divergence: Divergence) -> Self {
        self.divergence = Some(divergence);
        self
    }
}

/// A repository plus the invocations run against it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Scenario {
    /// Directory name of the scenario's goldens; matches `[a-z0-9-]+`.
    pub name: String,
    /// The repository to build.
    pub spec: FixtureSpec,
    /// Calls made on it, in order.
    pub invocations: Vec<Invocation>,
    /// One shared fixture or one per side.
    pub isolation: Isolation,
    /// Reads of the fixtures after the last invocation.
    pub probes: Vec<Probe>,
    /// Machine facts replaced by `<MASKED>` on both sides.
    pub masks: Vec<Mask>,
    /// Declared differences inside a JSON probe.
    pub probe_divergences: Vec<ProbeDivergence>,
    /// Replace UTC `%Y-%m-%dT%H:%M:%SZ` stamps with `<TS>` on both sides.
    pub timestamps: bool,
}

impl Scenario {
    /// A shared-fixture scenario without probes or masks.
    #[must_use]
    pub fn new(name: &str, spec: FixtureSpec, invocations: Vec<Invocation>) -> Self {
        Self {
            name: name.to_owned(),
            spec,
            invocations,
            ..Self::default()
        }
    }

    /// One fixture per side.
    #[must_use]
    pub fn per_side(mut self) -> Self {
        self.isolation = Isolation::PerSide;
        self
    }

    /// Adds probes.
    #[must_use]
    pub fn with_probes(mut self, probes: Vec<Probe>) -> Self {
        self.probes = probes;
        self
    }

    /// Adds masks.
    #[must_use]
    pub fn with_masks(mut self, masks: Vec<Mask>) -> Self {
        self.masks = masks;
        self
    }

    /// Declares differences inside JSON probes.
    #[must_use]
    pub fn with_probe_divergences(mut self, divergences: Vec<ProbeDivergence>) -> Self {
        self.probe_divergences = divergences;
        self
    }

    /// Opts in to `<TS>`.
    #[must_use]
    pub fn with_timestamps(mut self) -> Self {
        self.timestamps = true;
        self
    }
}
