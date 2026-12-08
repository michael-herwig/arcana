//! Test fixture: stub `gh` and `glab` scripts in a temporary `bin` directory.
//!
//! The environment cannot change safely while tests share a process, so
//! [`redirect`] points a thread's `run` calls at the stub directory instead of
//! `PATH`. A program missing from that directory is missing, whatever the host
//! has installed. Scripts run through `sh`, so no executable bit or
//! just-written file ever needs exec'ing.

use std::cell::RefCell;
use std::path::PathBuf;

thread_local! {
    static BIN: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// A stub forge CLI answering by the longest matching argv prefix; the first
/// of equally long matches wins. Every call is logged.
const CLI: &str = r#"dir=$(dirname "$0")
cli=$(basename "$0")
printf '%s %s\n' "$cli" "$*" >> "$dir/calls"
us=$(printf '\037')
actual=""
for a in "$@"; do actual="$actual$a$us"; done
best=""
bestn=-1
for r in "$dir"/rules/"$cli".*; do
  [ -d "$r" ] || continue
  prefix=$(cat "$r/args")
  n=$(cat "$r/n")
  case "$actual" in
    "$prefix"*) if [ "$n" -gt "$bestn" ]; then best=$r; bestn=$n; fi ;;
  esac
done
if [ -z "$best" ]; then echo "no stub rule: $cli $*" >&2; exit 1; fi
cat "$best/out"
cat "$best/err" >&2
exit "$(cat "$best/code")"
"#;

/// The stub `bin` directory of the current thread; dropping it removes the redirect.
pub(super) struct Stub {
    dir: tempfile::TempDir,
    rules: RefCell<Vec<(String, Vec<String>)>>,
}

impl Stub {
    pub(super) fn new() -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        BIN.with(|bin| *bin.borrow_mut() = Some(dir.path().to_path_buf()));
        Self {
            dir,
            rules: RefCell::new(Vec::new()),
        }
    }

    /// Answers `cli args...` (a prefix match) with the given output and code,
    /// replacing an earlier answer for the same prefix.
    pub(super) fn respond(&self, cli: &str, args: &[&str], stdout: &str, stderr: &str, code: i32) {
        let script = self.dir.path().join(cli);
        if !script.exists() {
            std::fs::write(&script, CLI).expect("write stub");
        }
        let key: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        let mut rules = self.rules.borrow_mut();
        let at = rules
            .iter()
            .position(|(c, a)| c == cli && *a == key)
            .unwrap_or_else(|| {
                rules.push((cli.to_owned(), key));
                rules.len() - 1
            });
        let rule = self.dir.path().join("rules").join(format!("{cli}.{at:03}"));
        std::fs::create_dir_all(&rule).expect("mkdir rule");
        let joined = args.iter().fold(String::new(), |mut acc, a| {
            acc.push_str(a);
            acc.push('\u{1f}');
            acc
        });
        for (name, text) in [
            ("args", joined),
            ("n", args.len().to_string()),
            ("out", stdout.to_owned()),
            ("err", stderr.to_owned()),
            ("code", code.to_string()),
        ] {
            std::fs::write(rule.join(name), text).expect("write rule");
        }
    }

    /// An arbitrary program `name` whose body is a shell script.
    pub(super) fn script(&self, name: &str, body: &str) {
        std::fs::write(self.dir.path().join(name), body).expect("write script");
    }

    /// Every stub call so far, as `cli arg arg`.
    pub(super) fn calls(&self) -> Vec<String> {
        let log = std::fs::read_to_string(self.dir.path().join("calls"));
        log.map_or_else(
            |_| Vec::new(),
            |text| text.lines().map(str::to_owned).collect(),
        )
    }
}

impl Drop for Stub {
    fn drop(&mut self) {
        BIN.with(|bin| *bin.borrow_mut() = None);
    }
}

/// `argv` with its program looked up in the thread's stub directory, if one is set.
pub(super) fn redirect(argv: &[&str]) -> Vec<String> {
    let Some((program, rest)) = argv.split_first() else {
        return Vec::new();
    };
    let Some(dir) = BIN.with(|bin| bin.borrow().clone()) else {
        return argv.iter().map(|a| (*a).to_owned()).collect();
    };
    let path = dir.join(program);
    let mut out = Vec::new();
    if path.is_file() {
        out.push("sh".to_owned());
    }
    out.push(path.to_string_lossy().into_owned());
    out.extend(rest.iter().map(|a| (*a).to_owned()));
    out
}
