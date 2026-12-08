//! The oracle: what a recorded golden answers.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, UNIX_EPOCH};

use crate::fixture::{Fixture, FixtureError};
use crate::scenarios::{Invocation, Mode, Probe, ProbeKind, Program, Scenario};

/// The `HEX_INVOCATION` value the binary runs with. A debug build prints it
/// where it prints its own invocation, and the comparison turns it into `<HEX>`;
/// a word with no shell-special character survives any quoting the binary applies.
pub const BINARY_INVOCATION: &str = "hex-testkit-invocation";

/// What a probe of a file or directory that does not exist reads as.
pub const ABSENT: &str = "<absent>";

/// What one process answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// Exit code.
    pub code: i32,
    /// Standard output.
    pub stdout: String,
    /// Standard error.
    pub stderr: String,
}

/// The source of the expected answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Oracle {
    /// Reads `<dir>/<scenario>/<invocation>.json` (`.txt` in text mode) and
    /// `<invocation>.exit`.
    Golden {
        /// `crates/hex/tests/golden`.
        dir: PathBuf,
    },
}

/// Why an oracle could not answer.
#[derive(Debug, thiserror::Error)]
pub enum OracleError {
    /// The binary could not be started.
    #[error("cannot run {program}: {source}")]
    Spawn {
        /// The program that failed to start.
        program: String,
        /// The underlying error.
        source: std::io::Error,
    },
    /// No golden file exists for the invocation.
    #[error("no golden for {scenario}/{slug}")]
    MissingGolden {
        /// Scenario name.
        scenario: String,
        /// Invocation slug.
        slug: String,
    },
    /// A scenario or invocation name is not a `[a-z0-9-]+` slug, so it cannot name a golden path.
    #[error("`{name}` is not a [a-z0-9-]+ slug")]
    BadSlug {
        /// The offending name.
        name: String,
    },
    /// A probe's git call failed.
    #[error(transparent)]
    Fixture(#[from] FixtureError),
    /// A filesystem operation on a golden, a probe or stdin failed.
    #[error("golden io error at {path}: {source}")]
    Io {
        /// The path involved.
        path: PathBuf,
        /// The underlying error.
        source: std::io::Error,
    },
}

impl Oracle {
    /// The oracle `HEX_ORACLE` selects: unset or `golden`. Both variables are read here and nowhere else.
    ///
    /// # Panics
    /// On any other `HEX_ORACLE` value and on `HEX_BLESS=1`: the Python oracle was removed.
    #[must_use]
    pub fn from_env() -> Self {
        let oracle = std::env::var("HEX_ORACLE").ok();
        let bless = std::env::var("HEX_BLESS").ok();
        Self::from_vars(oracle.as_deref(), bless.as_deref(), &repo_root())
    }

    /// The selection logic of [`from_env`](Self::from_env) on explicit values.
    ///
    /// # Panics
    /// As [`from_env`](Self::from_env).
    #[must_use]
    pub fn from_vars(oracle: Option<&str>, bless: Option<&str>, repo: &Path) -> Self {
        assert!(
            bless != Some("1"),
            "HEX_BLESS=1 is not supported: the Python oracle was removed"
        );
        if let Some(name) = oracle {
            assert!(
                name == "golden",
                "HEX_ORACLE={name} is not supported: the Python oracle was removed"
            );
        }
        Self::Golden {
            dir: golden_dir(repo),
        }
    }

    /// Answers `invocation` of `scenario` from its recorded golden.
    ///
    /// # Errors
    /// Returns [`OracleError`] when a golden is absent or unreadable.
    pub fn answer(
        &self,
        scenario: &Scenario,
        invocation: &Invocation,
        _fixture: &Fixture,
    ) -> Result<Outcome, OracleError> {
        let Self::Golden { dir } = self;
        read_golden(dir, scenario, invocation)
    }

    /// Applies the recorded snapshot of a setup call of `scenario` to `fixture`:
    /// the files it created or changed, its created directories and `.deleted`
    /// listing, under `<dir>/<scenario>/setup/<invocation>/`. A symlink in a
    /// snapshot fails the apply: a snapshot has no representation for it.
    ///
    /// # Errors
    /// Returns [`OracleError`] when a file operation fails, the snapshot holds
    /// a symlink, or no snapshot exists.
    pub fn setup_for(
        &self,
        scenario: &Scenario,
        invocation: &Invocation,
        fixture: &Fixture,
    ) -> Result<(), OracleError> {
        let Self::Golden { dir } = self;
        apply_setup(dir, scenario, invocation, fixture)
    }

    /// The recorded `<scenario>/<probe>.txt`.
    ///
    /// # Errors
    /// Returns [`OracleError`] when the read fails or the golden is absent.
    pub fn probe(
        &self,
        scenario: &Scenario,
        probe: &Probe,
        _fixture: &Fixture,
    ) -> Result<String, OracleError> {
        let Self::Golden { dir } = self;
        let path = probe_path(dir, scenario, probe)?;
        fs::read_to_string(&path).map_err(|source| {
            if source.kind() == std::io::ErrorKind::NotFound {
                OracleError::MissingGolden {
                    scenario: scenario.name.clone(),
                    slug: probe.name.clone(),
                }
            } else {
                OracleError::Io { path, source }
            }
        })
    }
}

/// Reads `probe` from `fixture`: a file's bytes, a JSON file's text, git
/// refs, the commit log or a sorted directory listing. Missing files and
/// directories read as [`ABSENT`].
///
/// # Errors
/// Returns [`OracleError`] when a read fails for a reason other than absence.
pub fn read_probe(fixture: &Fixture, probe: &Probe) -> Result<String, OracleError> {
    let io = |path: &Path| {
        let path = path.to_path_buf();
        move |source| OracleError::Io { path, source }
    };
    match &probe.kind {
        ProbeKind::File(rel) | ProbeKind::Json(rel) => {
            let path = fixture.root().join(rel);
            match fs::read(&path) {
                Ok(bytes) => Ok(decode(bytes)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(ABSENT.to_owned()),
                Err(e) => Err(io(&path)(e)),
            }
        }
        ProbeKind::Refs => Ok(fixture.git(&["for-each-ref"])?),
        ProbeKind::Log => Ok(fixture.git(&["log", "--format=%H %s"])?),
        ProbeKind::Dir(rel) => {
            let path = fixture.root().join(rel);
            let entries = match fs::read_dir(&path) {
                Ok(entries) => entries,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    return Ok(ABSENT.to_owned());
                }
                Err(e) => return Err(io(&path)(e)),
            };
            let mut names = Vec::new();
            for entry in entries {
                let entry = entry.map_err(io(&path))?;
                let mut name = entry.file_name().to_string_lossy().into_owned();
                if entry.file_type().map_err(io(&path))?.is_dir() {
                    name.push('/');
                }
                names.push(name);
            }
            names.sort();
            Ok(names.join("\n"))
        }
    }
}

/// Runs the binary at `binary` for `invocation` on `fixture`.
///
/// # Errors
/// Returns [`OracleError::Spawn`] when the binary cannot be started.
pub fn run_binary(
    binary: &Path,
    invocation: &Invocation,
    fixture: &Fixture,
) -> Result<Outcome, OracleError> {
    run(binary, invocation, fixture)
}

pub(crate) fn repo_root() -> PathBuf {
    // crates/hex-testkit -> repository root.
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map_or_else(PathBuf::new, Path::to_path_buf)
}

/// Runs the binary, with `retro` or `guard` as its first argument for those
/// programs. It gets `HEX_INVOCATION`, and the invocation's own variables win.
fn run(program: &Path, invocation: &Invocation, fixture: &Fixture) -> Result<Outcome, OracleError> {
    let root = fixture.root().to_string_lossy();
    let mut command = Command::new(program);
    match invocation.program {
        Program::Spine => {}
        Program::Retro => {
            command.arg("retro");
        }
        Program::Guard => {
            command.arg("guard");
        }
    }
    command.args(
        invocation
            .argv
            .iter()
            .map(|arg| arg.replace("{root}", &root)),
    );
    if invocation.mode == Mode::Json && invocation.program == Program::Spine {
        command.arg("--json");
    }
    let cwd = invocation.cwd.as_ref().map_or_else(
        || fixture.root().to_path_buf(),
        |sub| fixture.root().join(sub),
    );
    command.current_dir(cwd).env_clear().envs(fixture.env());
    command.env("HEX_INVOCATION", BINARY_INVOCATION);
    command.envs(invocation.env.iter().map(|(k, v)| (k, v)));
    let spawn_error = |source| OracleError::Spawn {
        program: program.display().to_string(),
        source,
    };
    let mut child = command
        .stdin(if invocation.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(spawn_error)?;
    if let (Some(text), Some(mut pipe)) = (&invocation.stdin, child.stdin.take()) {
        // A program that never reads stdin closes it early; that is its answer, not an error.
        match pipe.write_all(text.as_bytes()) {
            Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => {
                return Err(OracleError::Io {
                    path: PathBuf::from("<stdin>"),
                    source: e,
                });
            }
            _ => {}
        }
    }
    let output = child.wait_with_output().map_err(spawn_error)?;
    Ok(Outcome {
        // A signal death has no code; -1 never equals a real exit code.
        code: output.status.code().unwrap_or(-1),
        stdout: decode(output.stdout),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// Standard output as text. Invalid UTF-8 is kept as its escaped bytes, not
/// replaced with U+FFFD, so two different invalid byte strings never compare equal.
fn decode(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap_or_else(|e| format!("<non-utf8 bytes {:?}>", e.into_bytes()))
}

fn is_slug(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// `<dir>/<scenario>/<invocation>.<json|txt>` and the matching `.exit`; both
/// names must be slugs so no name can leave `dir`.
fn golden_paths(
    dir: &Path,
    scenario: &Scenario,
    invocation: &Invocation,
) -> Result<(PathBuf, PathBuf), OracleError> {
    for name in [&scenario.name, &invocation.name] {
        if !is_slug(name) {
            return Err(OracleError::BadSlug { name: name.clone() });
        }
    }
    let extension = match invocation.mode {
        Mode::Json => "json",
        Mode::Text => "txt",
    };
    let base = dir.join(&scenario.name);
    Ok((
        base.join(format!("{}.{extension}", invocation.name)),
        base.join(format!("{}.exit", invocation.name)),
    ))
}

fn read_golden(
    dir: &Path,
    scenario: &Scenario,
    invocation: &Invocation,
) -> Result<Outcome, OracleError> {
    let missing = || OracleError::MissingGolden {
        scenario: scenario.name.clone(),
        slug: invocation.name.clone(),
    };
    let (output, exit) = golden_paths(dir, scenario, invocation)?;
    let read = |path: &Path| {
        fs::read_to_string(path).map_err(|source| {
            if source.kind() == std::io::ErrorKind::NotFound {
                missing()
            } else {
                OracleError::Io {
                    path: path.to_path_buf(),
                    source,
                }
            }
        })
    };
    let stdout = read(&output)?;
    // A golden without `.exit` is a success: recorded goldens carry one, a
    // hand-written golden may omit it.
    let code = match fs::read_to_string(&exit) {
        Ok(text) => text.trim().parse().map_err(|_| OracleError::Io {
            path: exit.clone(),
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "exit code is not a number",
            ),
        })?,
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => 0,
        Err(source) => return Err(OracleError::Io { path: exit, source }),
    };
    Ok(Outcome {
        code,
        stdout,
        stderr: String::new(),
    })
}

/// `<dir>/<scenario>/<probe>.txt`; both names must be slugs.
fn probe_path(dir: &Path, scenario: &Scenario, probe: &Probe) -> Result<PathBuf, OracleError> {
    for name in [&scenario.name, &probe.name] {
        if !is_slug(name) {
            return Err(OracleError::BadSlug { name: name.clone() });
        }
    }
    Ok(dir.join(&scenario.name).join(format!("{}.txt", probe.name)))
}

/// `<repo>/crates/hex/tests/golden`, where the golden oracle reads.
pub(crate) fn golden_dir(repo: &Path) -> PathBuf {
    repo.join("crates/hex/tests/golden")
}

/// The directory holding one snapshot per setup invocation, and the file
/// inside a snapshot that marks it as recorded even when the setup wrote nothing.
const SETUP: &str = "setup";
const DELETED: &str = ".deleted";

/// One snapshot per setup invocation: a later setup's files must not exist
/// before it runs, so each is recorded and applied at its own call.
fn setup_snapshot_dir(
    dir: &Path,
    scenario: &Scenario,
    invocation: &Invocation,
) -> Result<PathBuf, OracleError> {
    for name in [&scenario.name, &invocation.name] {
        if !is_slug(name) {
            return Err(OracleError::BadSlug { name: name.clone() });
        }
    }
    Ok(dir.join(&scenario.name).join(SETUP).join(&invocation.name))
}

fn io_at(path: &Path) -> impl FnOnce(std::io::Error) -> OracleError + '_ {
    move |source| OracleError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// What a fixture holds, as `/`-joined paths relative to the fixture base.
#[derive(Default)]
struct Tree {
    /// Regular file paths and their bytes.
    files: BTreeMap<String, Vec<u8>>,
    /// Directory paths, so an empty one survives a snapshot.
    dirs: BTreeSet<String>,
    /// Symlink paths and targets; a snapshot cannot hold one, so applying one fails.
    links: BTreeMap<String, PathBuf>,
}

/// Git's own directory name, and what a snapshot path spells it as: git
/// refuses to track a path with a `.git` component, so a golden cannot hold one.
const GIT: &str = ".git";
const GIT_SPELLING: &str = "@git";
/// A program's own `.gitignore` (the retro inbox writes `*`) would hide its
/// siblings from the commit that carries the snapshot, so it is spelled differently too.
const GITIGNORE: &str = ".gitignore";
const GITIGNORE_SPELLING: &str = "@gitignore";
/// The one directory below `.git` that is state (`<git-common-dir>/hex`, where
/// the goal session and the review ledger live); the rest is git's.
const GIT_STATE: &str = "hex";
/// What the fixture root spelled as a path-safe word (`/a/b` as `-a-b`) becomes in a snapshot.
const ROOT_WORD: &str = "@fixture-root@";
/// The snapshot file that lists the directories a setup created.
const DIRS: &str = ".dirs";
/// The snapshot file of `<path>\t<nanoseconds>` lines: files whose mtime another captured file records.
const MTIMES: &str = ".mtimes";

/// Every regular file and directory below `root`, and every symlink with its
/// target. Below a `.git` directory only [`GIT_STATE`] is read. File mode bits
/// are not recorded: a replayed file gets the default mode, so a setup whose
/// effect is an exec bit is not representable in a snapshot.
fn read_tree(root: &Path) -> Result<Tree, OracleError> {
    fn walk(root: &Path, dir: &Path, out: &mut Tree) -> Result<(), OracleError> {
        let entries = match fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(io_at(dir)(e)),
        };
        for entry in entries {
            let entry = entry.map_err(io_at(dir))?;
            let path = entry.path();
            let kind = entry.file_type().map_err(io_at(&path))?;
            let rel = || {
                path.strip_prefix(root)
                    .unwrap_or(&path)
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/")
            };
            if entry.file_name() == GIT {
                if kind.is_dir() {
                    let state = path.join(GIT_STATE);
                    if state.is_dir() {
                        out.dirs.insert(format!("{}/{GIT_STATE}", rel()));
                        walk(root, &state, out)?;
                    }
                }
            } else if kind.is_dir() {
                out.dirs.insert(rel());
                walk(root, &path, out)?;
            } else if kind.is_symlink() {
                out.links
                    .insert(rel(), fs::read_link(&path).map_err(io_at(&path))?);
            } else if kind.is_file() {
                out.files
                    .insert(rel(), fs::read(&path).map_err(io_at(&path))?);
            }
        }
        Ok(())
    }
    let mut out = Tree::default();
    walk(root, root, &mut out)?;
    Ok(out)
}

/// The fixture root as the path-safe word a program derives from it: every
/// character outside `[A-Za-z0-9]` is `-`. The canonical spelling comes first.
fn root_words(fixture: &Fixture) -> Vec<String> {
    let word = |path: &Path| {
        path.to_string_lossy()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
    };
    let mut words = Vec::new();
    for path in [
        fixture.root().canonicalize().ok(),
        Some(fixture.root().to_path_buf()),
    ]
    .into_iter()
    .flatten()
    {
        let word = word(&path);
        if !words.contains(&word) {
            words.push(word);
        }
    }
    words
}

/// A snapshot text on a new fixture: `<FIXTURE>` as the base, [`ROOT_WORD`] as the root's path-safe word.
fn local(text: &str, fixture: &Fixture) -> String {
    let word = root_words(fixture).swap_remove(0);
    text.replace("<FIXTURE>", &fixture.base().to_string_lossy())
        .replace(ROOT_WORD, &word)
}

/// A snapshot path on a new fixture: `@git` and `@gitignore` spelled as git's own names.
fn local_rel(rel: &str, fixture: &Fixture) -> String {
    let parts: Vec<String> = rel
        .split('/')
        .map(|part| {
            if part == GIT_SPELLING {
                GIT.to_owned()
            } else if part == GITIGNORE_SPELLING {
                GITIGNORE.to_owned()
            } else {
                local(part, fixture)
            }
        })
        .collect();
    parts.join("/")
}

/// Snapshot `bytes` on a new fixture; non-UTF-8 content is kept as is.
fn without_placeholder(bytes: &[u8], fixture: &Fixture) -> Vec<u8> {
    std::str::from_utf8(bytes)
        .map_or_else(|_| bytes.to_vec(), |text| local(text, fixture).into_bytes())
}

/// A path below the fixture base, or an error: a path leaving it would write or delete outside.
fn below_base(listing: &Path, rel: &str) -> Result<(), OracleError> {
    if Path::new(rel)
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
    {
        return Ok(());
    }
    Err(io_at(listing)(std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        format!("`{rel}` is not a path below the fixture base"),
    )))
}

/// `rel` from a snapshot listing as a path below the fixture base. The check
/// runs after [`local_rel`]: that spells `<FIXTURE>` as the absolute base, which
/// a check of the raw text would let through as a `Normal` component.
fn below_fixture(listing: &Path, rel: &str, fixture: &Fixture) -> Result<PathBuf, OracleError> {
    let local = local_rel(rel, fixture);
    below_base(listing, &local)?;
    Ok(fixture.base().join(local))
}

/// A symlink in a snapshot or in a setup's effect, which a snapshot cannot record.
fn symlink_refused(at: &Path, rel: &str) -> OracleError {
    io_at(at)(std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        format!("`{rel}` is a symlink, which a setup snapshot cannot hold"),
    ))
}

/// Writes the invocation's recorded snapshot into `fixture`, then removes the
/// files listed in its `.deleted`. Fails when no snapshot was recorded.
fn apply_setup(
    dir: &Path,
    scenario: &Scenario,
    invocation: &Invocation,
    fixture: &Fixture,
) -> Result<(), OracleError> {
    let snapshot = setup_snapshot_dir(dir, scenario, invocation)?;
    let listing = fs::read_to_string(snapshot.join(DELETED)).map_err(|source| {
        if source.kind() == std::io::ErrorKind::NotFound {
            OracleError::MissingGolden {
                scenario: scenario.name.clone(),
                slug: format!("{SETUP}/{}", invocation.name),
            }
        } else {
            io_at(&snapshot.join(DELETED))(source)
        }
    })?;
    // A snapshot recorded without `.dirs` created no directory.
    let dirs = match fs::read_to_string(snapshot.join(DIRS)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(io_at(&snapshot.join(DIRS))(e)),
    };
    for rel in dirs.lines() {
        let path = below_fixture(&snapshot.join(DIRS), rel, fixture)?;
        fs::create_dir_all(&path).map_err(io_at(&path))?;
    }
    let tree = read_tree(&snapshot)?;
    if let Some(rel) = tree.links.keys().next() {
        return Err(symlink_refused(&snapshot, rel));
    }
    let mut files = tree.files;
    files.remove(DELETED);
    files.remove(DIRS);
    let mtimes = files.remove(MTIMES).unwrap_or_default();
    for (rel, bytes) in files {
        let path = below_fixture(&snapshot, &rel, fixture)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(io_at(parent))?;
        }
        fs::write(&path, without_placeholder(&bytes, fixture)).map_err(io_at(&path))?;
    }
    let invalid = |line: &str| {
        io_at(&snapshot.join(MTIMES))(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("`{line}` is not `<path>\\t<nanoseconds>`"),
        ))
    };
    for line in String::from_utf8_lossy(&mtimes).lines() {
        let (rel, ns) = line.split_once('\t').ok_or_else(|| invalid(line))?;
        let ns: u64 = ns.parse().map_err(|_| invalid(line))?;
        let path = below_fixture(&snapshot.join(MTIMES), rel, fixture)?;
        fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|file| file.set_modified(UNIX_EPOCH + Duration::from_nanos(ns)))
            .map_err(io_at(&path))?;
    }
    for rel in listing.lines() {
        let path = below_fixture(&snapshot.join(DELETED), rel, fixture)?;
        match fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(io_at(&path)(e)),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{FixtureOptions, FixtureSpec, RepoKind};
    use crate::scenarios::Implementation;

    fn plain() -> Fixture {
        let spec = FixtureSpec {
            kind: RepoKind::NotGit,
            ..FixtureSpec::default()
        };
        Fixture::build_with(&spec, FixtureOptions::default()).expect("build")
    }

    fn scenario(argv: &[&str], mode: Mode) -> Scenario {
        Scenario::new(
            "s",
            FixtureSpec::default(),
            vec![Invocation::new("i", argv, mode)],
        )
    }

    #[test]
    fn a_malformed_exit_file_is_an_error_naming_it() {
        let fixture = plain();
        let dir = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(dir.path().join("s")).expect("mkdir");
        fs::write(dir.path().join("s/i.txt"), "x").expect("write");
        fs::write(dir.path().join("s/i.exit"), "two\n").expect("write");
        let sc = scenario(&[], Mode::Text);
        let err = Oracle::Golden {
            dir: dir.path().to_path_buf(),
        }
        .answer(&sc, &sc.invocations[0], &fixture)
        .expect_err("not a number");
        assert!(matches!(&err, OracleError::Io { path, .. } if path.ends_with("s/i.exit")));
    }

    #[test]
    fn a_name_that_is_not_a_slug_never_reaches_a_path() {
        let fixture = plain();
        let dir = tempfile::tempdir().expect("tempdir");
        let golden = Oracle::Golden {
            dir: dir.path().to_path_buf(),
        };
        let mut sc = scenario(&[], Mode::Text);
        for bad in ["../x", "a/b", "A", ""] {
            sc.invocations[0].name = bad.into();
            let err = golden
                .answer(&sc, &sc.invocations[0], &fixture)
                .expect_err("bad invocation name");
            assert!(matches!(err, OracleError::BadSlug { .. }), "{bad}: {err:?}");
        }
        sc.invocations[0].name = "i".into();
        sc.name = "../escape".into();
        let err = golden
            .answer(&sc, &sc.invocations[0], &fixture)
            .expect_err("bad scenario name");
        assert!(matches!(err, OracleError::BadSlug { .. }), "{err:?}");
    }

    #[test]
    fn invalid_utf8_stays_distinguishable() {
        assert_eq!(decode(b"ok\n".to_vec()), "ok\n");
        assert_ne!(decode(vec![0xff]), decode(vec![0xfe]));
    }

    // The `sh` stand-ins and `$PWD` need a POSIX shell; the binary's
    // Windows behaviour is not part of the parity contract.
    #[cfg(unix)]
    #[test]
    fn the_binary_gets_root_substituted_json_appended_and_the_fixture_env() {
        let fixture = plain();
        let sc = scenario(
            &[
                "-c",
                "printf '%s|%s|%s' \"$PWD\" \"$HOME\" \"$1\"",
                "x",
                "{root}",
            ],
            Mode::Json,
        );
        let out = run_binary(Path::new("sh"), &sc.invocations[0], &fixture).expect("run");
        let root = fixture.root().display().to_string();
        // A shell reports `$PWD` physically; macOS temp dirs lie below the `/var` symlink.
        let cwd = fixture.root().canonicalize().expect("canonical root");
        assert_eq!(
            out.stdout,
            format!("{}|{}|{root}", cwd.display(), fixture.home().display())
        );
        assert_eq!(out.code, 0);
    }

    #[test]
    fn a_golden_without_its_exit_file_means_exit_zero() {
        let fixture = plain();
        let dir = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(dir.path().join("s")).expect("mkdir");
        fs::write(dir.path().join("s/i.txt"), "x").expect("write");
        let sc = scenario(&[], Mode::Text);
        let out = Oracle::Golden {
            dir: dir.path().to_path_buf(),
        }
        .answer(&sc, &sc.invocations[0], &fixture)
        .expect("read");
        assert_eq!((out.code, out.stdout.as_str()), (0, "x"));
    }

    #[cfg(unix)]
    fn sh(script: &str, configure: impl FnOnce(Invocation) -> Invocation) -> Outcome {
        let inv = configure(Invocation::new("i", &["-c", script], Mode::Text));
        run_binary(Path::new("sh"), &inv, &plain()).expect("run")
    }

    #[cfg(unix)]
    #[test]
    fn stdin_env_and_the_binary_invocation_reach_the_process() {
        assert_eq!(sh("cat", |i| i.with_stdin("hello\n")).stdout, "hello\n");
        assert_eq!(sh("cat", |i| i).stdout, "", "no stdin reads as empty");
        let env = sh("printf '%s|%s' \"$FOO\" \"$HEX_INVOCATION\"", |i| {
            i.with_env("FOO", "bar")
        });
        assert_eq!(env.stdout, format!("bar|{BINARY_INVOCATION}"));
        let own = sh("printf '%s' \"$HEX_INVOCATION\"", |i| {
            i.with_env("HEX_INVOCATION", "mine")
        });
        assert_eq!(own.stdout, "mine", "the invocation's own variable wins");
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_ignores_stdin_is_not_an_error() {
        let big = "x".repeat(1 << 20);
        assert_eq!(sh("exit 3", |i| i.with_stdin(&big)).code, 3);
    }

    #[test]
    fn the_binary_runs_retro_and_guard_as_subcommands() {
        let fixture = plain();
        for (program, word) in [
            (Program::Retro, "retro"),
            (Program::Guard, "guard"),
            (Program::Spine, ""),
        ] {
            let inv = Invocation::new("i", &["x", "{root}"], Mode::Json).with_program(program);
            let out = run_binary(Path::new("echo"), &inv, &fixture).expect("echo");
            let json = if program == Program::Spine {
                " --json"
            } else {
                ""
            };
            let root = fixture.root().display();
            let expected = if word.is_empty() {
                format!("x {root}{json}\n")
            } else {
                format!("{word} x {root}\n")
            };
            assert_eq!(
                out.stdout, expected,
                "{program:?}: `--json` goes to the spine only"
            );
        }
    }

    #[test]
    fn probes_read_files_directories_refs_and_the_log() {
        let spec = FixtureSpec {
            kind: RepoKind::Git,
            steps: vec![
                crate::fixture::Step::Commit {
                    message: "chore: one".into(),
                    files: vec![
                        ("d/b.txt".into(), "B\n".into()),
                        ("d/a.txt".into(), "A\n".into()),
                    ],
                },
                crate::fixture::Step::Write {
                    path: "d/sub/c.txt".into(),
                    content: "C".into(),
                },
            ],
            ..FixtureSpec::default()
        };
        let fixture = Fixture::build_with(&spec, FixtureOptions::default()).expect("build");
        let read = |probe: Probe| read_probe(&fixture, &probe).expect("probe");
        assert_eq!(read(Probe::file("f", "d/a.txt")), "A\n");
        assert_eq!(read(Probe::json("j", "d/a.txt")), "A\n");
        assert_eq!(read(Probe::file("f", "d/none")), ABSENT);
        assert_eq!(read(Probe::dir("d", "d")), "a.txt\nb.txt\nsub/");
        assert_eq!(read(Probe::dir("d", "nodir")), ABSENT);
        let sha = fixture.head_sha().expect("git").expect("commit");
        assert_eq!(read(Probe::log("l")), format!("{sha} chore: one"));
        assert_eq!(
            read(Probe::refs("r")),
            format!("{sha} commit\trefs/heads/main")
        );
    }

    #[test]
    fn a_golden_oracle_reads_a_recorded_probe() {
        let fixture = plain();
        fs::write(
            fixture.root().join("n.txt"),
            format!("at {}/repo\n", fixture.base().display()),
        )
        .expect("write");
        let sc = scenario(&[], Mode::Text);
        let probe = Probe::file("note", "n.txt");
        let dir = tempfile::tempdir().expect("tempdir");
        let golden = Oracle::Golden {
            dir: dir.path().to_path_buf(),
        };
        let missing = golden
            .probe(&sc, &probe, &fixture)
            .expect_err("nothing recorded yet");
        assert_eq!(missing.to_string(), "no golden for s/note");
        fs::create_dir_all(dir.path().join("s")).expect("mkdir");
        fs::write(dir.path().join("s/note.txt"), "at <FIXTURE>/repo\n").expect("write");
        assert_eq!(
            golden.probe(&sc, &probe, &fixture).expect("read"),
            "at <FIXTURE>/repo\n"
        );
        let bad = Probe::file("../x", "n.txt");
        assert!(matches!(
            golden.probe(&sc, &bad, &fixture),
            Err(OracleError::BadSlug { .. })
        ));
    }

    fn setup_scenario() -> (Scenario, Fixture) {
        use crate::fixture::Step;
        let write = |path: &str, content: &str| Step::Write {
            path: path.into(),
            content: content.into(),
        };
        let spec = FixtureSpec {
            kind: RepoKind::NotGit,
            steps: vec![
                write("same.txt", "same\n"),
                write("keep.txt", "old\n"),
                write("gone.txt", "bye\n"),
            ],
            ..FixtureSpec::default()
        };
        let sc = Scenario::new(
            "snap",
            spec.clone(),
            vec![
                Invocation::new("seed", &["{root}"], Mode::Text).as_setup(Implementation::Python),
                Invocation::new("read", &[], Mode::Text),
            ],
        );
        let fixture = Fixture::build_with(&spec, FixtureOptions::default()).expect("build");
        (sc, fixture)
    }

    #[test]
    fn golden_applies_the_invocations_snapshot_and_without_one_fails() {
        let (sc, fixture) = setup_scenario();
        let goldens = tempfile::tempdir().expect("tempdir");
        let golden = Oracle::Golden {
            dir: goldens.path().to_path_buf(),
        };
        let err = golden
            .setup_for(&sc, &sc.invocations[0], &fixture)
            .expect_err("no snapshot");
        assert_eq!(err.to_string(), "no golden for snap/setup/seed");
        let snapshot = goldens.path().join("snap/setup/seed");
        fs::create_dir_all(snapshot.join("repo")).expect("mkdir");
        fs::write(snapshot.join("repo/keep.txt"), "snap\n").expect("write");
        fs::write(snapshot.join(".deleted"), "repo/gone.txt\nrepo/never.txt\n").expect("write");
        golden
            .setup_for(&sc, &sc.invocations[0], &fixture)
            .expect("apply");
        let keep = fixture.root().join("keep.txt");
        assert_eq!(fs::read_to_string(&keep).expect("keep"), "snap\n");
        // Another invocation's snapshot is not this one's.
        let err = golden
            .setup_for(&sc, &sc.invocations[1], &fixture)
            .expect_err("read has no snapshot");
        assert!(matches!(err, OracleError::MissingGolden { .. }), "{err:?}");
    }

    #[test]
    fn a_deleted_listing_that_leaves_the_fixture_base_is_refused() {
        let (sc, fixture) = setup_scenario();
        let goldens = tempfile::tempdir().expect("tempdir");
        let snapshot = goldens.path().join("snap/setup/seed");
        fs::create_dir_all(&snapshot).expect("mkdir");
        fs::write(snapshot.join(".deleted"), "../escape\n").expect("write");
        let err = Oracle::Golden {
            dir: goldens.path().to_path_buf(),
        }
        .setup_for(&sc, &sc.invocations[0], &fixture)
        .expect_err("escapes");
        assert!(matches!(err, OracleError::Io { .. }), "{err:?}");
    }

    /// Applies a snapshot holding `files` (under `snap/setup/seed`) to a fresh fixture.
    fn apply(files: &[(&str, &str)]) -> (Fixture, Result<(), OracleError>) {
        let (sc, fixture) = setup_scenario();
        let goldens = tempfile::tempdir().expect("tempdir");
        let snapshot = goldens.path().join("snap/setup/seed");
        fs::create_dir_all(&snapshot).expect("mkdir");
        for (name, text) in files {
            fs::write(snapshot.join(name), text).expect("write");
        }
        let result = Oracle::Golden {
            dir: goldens.path().to_path_buf(),
        }
        .setup_for(&sc, &sc.invocations[0], &fixture);
        (fixture, result)
    }

    fn refused_below_base(files: &[(&str, &str)]) -> Fixture {
        let (fixture, result) = apply(files);
        let err = result.expect_err("refused");
        assert!(
            matches!(&err, OracleError::Io { .. })
                && err
                    .to_string()
                    .contains("not a path below the fixture base"),
            "{err}"
        );
        fixture
    }

    #[test]
    fn a_dirs_listing_that_leaves_the_fixture_base_is_refused() {
        let fixture = refused_below_base(&[(".deleted", ""), (".dirs", "../escape-dirs\n")]);
        assert!(!fixture.base().join("../escape-dirs").exists());
    }

    #[test]
    fn an_mtimes_listing_that_leaves_the_fixture_base_is_refused() {
        refused_below_base(&[(".deleted", ""), (".mtimes", "../escape\t1\n")]);
    }

    #[test]
    fn a_malformed_mtimes_line_is_refused() {
        for line in ["no-tab\n", "repo/x\tsoon\n"] {
            let (_, result) = apply(&[(".deleted", ""), (".mtimes", line)]);
            let err = result.expect_err("malformed");
            assert!(err.to_string().contains("is not `<path>"), "{err}");
        }
    }

    #[test]
    fn a_listing_path_is_checked_after_the_fixture_placeholder_is_substituted() {
        // `<FIXTURE>` is one normal component until it is spelled as the absolute base.
        refused_below_base(&[(".deleted", "<FIXTURE>\n")]);
        refused_below_base(&[(".deleted", ""), (".dirs", "<FIXTURE>\n")]);
        refused_below_base(&[(".deleted", ""), (".mtimes", "<FIXTURE>\t1\n")]);
    }

    // `<` and `>` are not valid in a Windows file name, so the snapshot cannot hold this file there.
    #[cfg(unix)]
    #[test]
    fn a_snapshot_file_named_by_the_fixture_placeholder_is_refused() {
        refused_below_base(&[(".deleted", ""), ("<FIXTURE>", "x")]);
    }

    #[cfg(unix)]
    #[test]
    fn a_snapshot_holding_a_symlink_is_refused_on_apply() {
        let (sc, fixture) = setup_scenario();
        let goldens = tempfile::tempdir().expect("tempdir");
        let snapshot = goldens.path().join("snap/setup/seed");
        fs::create_dir_all(&snapshot).expect("mkdir");
        fs::write(snapshot.join(".deleted"), "").expect("write");
        std::os::unix::fs::symlink("elsewhere", snapshot.join("link")).expect("link");
        let err = Oracle::Golden {
            dir: goldens.path().to_path_buf(),
        }
        .setup_for(&sc, &sc.invocations[0], &fixture)
        .expect_err("symlink");
        assert!(err.to_string().contains("is a symlink"), "{err}");
    }

    #[test]
    fn a_snapshot_spells_git_and_gitignore_so_golden_restores_them() {
        let (sc, fixture) = setup_scenario();
        let goldens = tempfile::tempdir().expect("tempdir");
        let root = goldens.path().join("snap/setup/seed");
        fs::create_dir_all(root.join("repo/inbox")).expect("mkdir");
        fs::write(root.join("repo/inbox/@gitignore"), "*\n").expect("write");
        fs::write(root.join("repo/inbox/a.json"), "{}").expect("write");
        fs::write(root.join("repo/@git"), "x").expect("write");
        fs::write(root.join(".deleted"), "").expect("write");
        Oracle::Golden {
            dir: goldens.path().to_path_buf(),
        }
        .setup_for(&sc, &sc.invocations[0], &fixture)
        .expect("apply");
        assert_eq!(
            fs::read_to_string(fixture.root().join(".git")).expect("git"),
            "x"
        );
        let ignore = fixture.root().join("inbox/.gitignore");
        assert_eq!(fs::read_to_string(ignore).expect("gitignore"), "*\n");
        assert!(fixture.root().join("inbox/a.json").is_file());
    }

    #[test]
    fn a_dirs_listing_recreates_an_empty_directory() {
        let (fixture, result) = apply(&[(".deleted", ""), (".dirs", "repo/empty/inner\n")]);
        result.expect("apply");
        assert!(fixture.base().join("repo/empty/inner").is_dir());
    }

    #[test]
    fn one_snapshot_applies_to_a_different_root_without_baking_in_either() {
        let (sc, first) = setup_scenario();
        let (_, second) = setup_scenario();
        assert_ne!(first.base(), second.base());
        let goldens = tempfile::tempdir().expect("tempdir");
        let snapshot = goldens.path().join("snap/setup/seed");
        fs::create_dir_all(snapshot.join("repo")).expect("mkdir");
        fs::write(snapshot.join("repo/at.txt"), "<FIXTURE>/repo\n").expect("write");
        fs::write(snapshot.join(".deleted"), "").expect("write");
        let golden = Oracle::Golden {
            dir: goldens.path().to_path_buf(),
        };
        for fixture in [&first, &second] {
            golden
                .setup_for(&sc, &sc.invocations[0], fixture)
                .expect("apply");
            let text = fs::read_to_string(fixture.root().join("at.txt")).expect("at");
            let want = format!("{}/repo\n", fixture.base().to_string_lossy());
            assert_eq!(text, want);
        }
    }

    #[test]
    fn golden_restores_the_mtime_a_snapshot_lists() {
        const NS: u64 = 1_700_000_000_123_456_789;
        let (sc, fixture) = setup_scenario();
        let goldens = tempfile::tempdir().expect("tempdir");
        let snapshot = goldens.path().join("snap/setup/seed");
        fs::create_dir_all(snapshot.join("repo")).expect("mkdir");
        fs::write(snapshot.join("repo/seen.txt"), "a").expect("write");
        fs::write(snapshot.join(".deleted"), "").expect("write");
        fs::write(snapshot.join(".mtimes"), format!("repo/seen.txt\t{NS}\n")).expect("write");
        Oracle::Golden {
            dir: goldens.path().to_path_buf(),
        }
        .setup_for(&sc, &sc.invocations[0], &fixture)
        .expect("apply");
        let modified = fs::metadata(fixture.root().join("seen.txt"))
            .and_then(|m| m.modified())
            .expect("mtime");
        assert_eq!(modified, UNIX_EPOCH + Duration::from_nanos(NS));
    }

    #[test]
    fn the_binary_runs_in_the_invocations_cwd() {
        let fixture = plain();
        fs::create_dir_all(fixture.root().join("sub")).expect("mkdir");
        let mut sc = scenario(&["-c", "printf '%s' \"$PWD\""], Mode::Text);
        sc.invocations[0].cwd = Some("sub".into());
        let out = run_binary(Path::new("sh"), &sc.invocations[0], &fixture).expect("run");
        assert!(out.stdout.ends_with("/sub"), "{}", out.stdout);
    }

    #[test]
    fn c001_unset_and_golden_select_the_golden_oracle() {
        let repo = Path::new("/r");
        for oracle in [None, Some("golden")] {
            let Oracle::Golden { dir } = Oracle::from_vars(oracle, None, repo);
            assert_eq!(dir, repo.join("crates/hex/tests/golden"));
        }
        // `HEX_BLESS=0` is not the bless switch.
        let _ = Oracle::from_vars(None, Some("0"), repo);
    }

    #[test]
    #[should_panic(expected = "HEX_ORACLE=python is not supported: the Python oracle was removed")]
    fn c001_the_python_oracle_is_refused() {
        let _ = Oracle::from_vars(Some("python"), None, Path::new("/r"));
    }

    #[test]
    #[should_panic(expected = "HEX_ORACLE=pyhton is not supported")]
    fn c001_an_unknown_oracle_is_refused() {
        let _ = Oracle::from_vars(Some("pyhton"), None, Path::new("/r"));
    }

    #[test]
    #[should_panic(expected = "HEX_BLESS=1 is not supported: the Python oracle was removed")]
    fn c001_bless_is_refused_even_with_golden_named() {
        let _ = Oracle::from_vars(Some("golden"), Some("1"), Path::new("/r"));
    }
}
