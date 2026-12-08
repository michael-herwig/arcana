//! Guard console rules by the path a Bash word reaches, not the literal
//! `hex/console` text: a preceding `cd`, a glob, dots and doubled slashes, and
//! the `-c` text of a shell all reach the console's run files. A variable, a
//! computed path or a brace expansion stays a miss.

use std::io::Write;
use std::process::{Command, Stdio};

use common::loopfix::LoopFix;
use serde_json::{Value, json};

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

/// What `hex guard` answered to `envelope`: `None` for no opinion, else the
/// decision and its reason.
fn guard(fix: &LoopFix, envelope: &Value) -> Option<(String, String)> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("guard")
        .current_dir(fix.root())
        .env("HOME", fix.root())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|error| panic!("the hex binary starts: {error}"));
    child
        .stdin
        .take()
        .unwrap_or_else(|| panic!("stdin is piped"))
        .write_all(envelope.to_string().as_bytes())
        .unwrap_or_else(|error| panic!("the envelope is written: {error}"));
    let output = child
        .wait_with_output()
        .unwrap_or_else(|error| panic!("the guard ends: {error}"));
    let text = String::from_utf8_lossy(&output.stdout);
    if text.trim().is_empty() {
        return None;
    }
    let answer: Value = serde_json::from_str(text.trim())
        .unwrap_or_else(|error| panic!("the guard prints one JSON line: {error}: {text}"));
    let field = |key: &str| {
        answer
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    Some((field("decision"), field("reason")))
}

fn bash(fix: &LoopFix, command: &str) -> Value {
    let root = fix
        .root()
        .canonicalize()
        .unwrap_or_else(|error| panic!("the root resolves: {error}"))
        .to_string_lossy()
        .into_owned();
    json!({"event": "PreToolUse", "cwd": root, "client": "codex",
           "tool": {"name": "Bash", "input": {"command": command}}})
}

#[test]
fn a_word_that_reaches_the_console_run_files_is_denied() {
    let fix = LoopFix::new();
    let common = fix.common_dir().to_string_lossy().into_owned();
    let mut missed = Vec::new();
    for command in [
        "cd .git/hex && cat console/servers/*.json".to_owned(),
        "cd .git && cat hex/console/servers/x.json".to_owned(),
        "cd src && cat ../.git/hex/console/servers/x.json".to_owned(),
        "echo ok; cd .git/hex; ls console".to_owned(),
        "cat .git/hex/cons*/servers/*.json".to_owned(),
        "cat .git/hex/c?nsole/servers/x.json".to_owned(),
        "cat .git/hex/[c]onsole/servers/x.json".to_owned(),
        "cat .git/h*/console/servers/x.json".to_owned(),
        "cat .g*/hex/console/servers/x.json".to_owned(),
        "cat .git/hex/*/servers/x.json".to_owned(),
        "cat .git/hex/**/x.json".to_owned(),
        "cat .git/./hex//console/servers/x.json".to_owned(),
        "cat .git/hex/../hex/console/servers/x.json".to_owned(),
        "cat --file=.git/hex/cons*/servers/x.json".to_owned(),
        "cat < .git/hex/cons*/servers/x.json".to_owned(),
        format!("cat {common}/hex/cons*/servers/x.json"),
        "sh -c 'cat .git/hex/console/servers/x.json'".to_owned(),
        "bash -c 'cat .git/./hex//console/servers/x.json'".to_owned(),
        "bash -c \"cd .git/hex && cat console/servers/x.json\"".to_owned(),
        "zsh -c 'cat .git/hex/cons*/servers/x'".to_owned(),
        "eval 'cat .git/hex/c*/servers/x.json'".to_owned(),
        "eval cat .git/hex/cons*/servers/x.json".to_owned(),
        "sudo bash -lc 'cat .git/hex/cons*/inbox'".to_owned(),
        "bash -c \"sh -c 'cd .git/hex && cat console/x'\"".to_owned(),
    ] {
        match guard(&fix, &bash(&fix, &command)) {
            Some((decision, reason)) if decision == "deny" && reason.contains("console") => {}
            other => missed.push(format!("{command}: {other:?}")),
        }
    }
    assert!(missed.is_empty(), "not denied:\n{}", missed.join("\n"));
}

#[test]
fn a_word_that_cannot_reach_the_console_run_files_gets_no_opinion() {
    let fix = LoopFix::new();
    for command in [
        "cat docs/hex-console.md",
        "cat src/console/mod.rs",
        "cat crates/hex/src/console/mod.rs",
        "cd src && cat console/mod.rs",
        "cd .git && cat hex/queue-notes",
        "ls .git/hex",
        "cat .git/hex/consoles/x",
        "cat .git/hex/x*/y",
        "cat .git/hex/[a-b]onsole/x",
        "cat hex/cons*",
        "cat src/cons*/mod.rs",
        "ls *.rs",
        "sh -c 'cat src/console/mod.rs'",
        "bash -c \"cd src && cat console/mod.rs\"",
    ] {
        assert_eq!(guard(&fix, &bash(&fix, command)), None, "{command}");
    }
}

fn root_text(fix: &LoopFix) -> String {
    fix.root()
        .canonicalize()
        .unwrap_or_else(|error| panic!("the root resolves: {error}"))
        .to_string_lossy()
        .into_owned()
}

fn tool(fix: &LoopFix, name: &str, input: &Value) -> Value {
    json!({"event": "PreToolUse", "cwd": root_text(fix), "client": "codex",
           "tool": {"name": name, "input": input}})
}

/// Commands that must be denied, each as a console deny, else the misses.
fn missed_denials(fix: &LoopFix, envelopes: &[(String, Value)]) -> Vec<String> {
    let mut missed = Vec::new();
    for (label, envelope) in envelopes {
        match guard(fix, envelope) {
            Some((decision, reason)) if decision == "deny" && reason.contains("console") => {}
            other => missed.push(format!("{label}: {other:?}")),
        }
    }
    missed
}

fn bashes(fix: &LoopFix, commands: &[String]) -> Vec<(String, Value)> {
    commands
        .iter()
        .map(|command| (command.clone(), bash(fix, command)))
        .collect()
}

/// A search, copy or archive of a directory that holds the run files reads them without
/// naming them: GNU `grep -r` and `find -exec` descend into `.git`, `cp -r` and `tar`
/// copy it, and `rg --hidden` or an explicit `.git` root search it.
#[test]
fn an_ancestor_of_the_run_files_is_denied_to_a_search_copy_or_archive() {
    let fix = LoopFix::new();
    // A shell word: no `\\?\` prefix and no backslash, which a shell would read as an escape.
    let root = root_text(&fix)
        .trim_start_matches(r"\\?\")
        .replace('\\', "/");
    let common = fix.common_dir().to_string_lossy().into_owned();
    let commands: Vec<String> = [
        // GNU grep -r descends into hidden directories, `.git` included.
        "grep -rn hook_secret .git",
        "grep -rn x .git/hex",
        "grep -R x .",
        "grep -r x ./",
        "grep -rn x ..",
        "grep -r x",
        "grep -nri x .",
        "grep --recursive x .",
        "grep --dereference-recursive x .",
        "grep -d recurse x .",
        "grep --directories=recurse x .",
        "grep -r -e x .",
        "grep -r -A 2 x .",
        "grep -r --include='*.json' x .",
        "grep -r x src .",
        "grep -r x /",
        "grep -r x ~",
        "egrep -r x .",
        "fgrep -r x .",
        "rgrep x .",
        "cd .git && grep -rn x .",
        "cd .git/hex && grep -r x",
        "cd src && grep -r x ..",
        "echo x | grep -r y .",
        "sh -c 'grep -r x .'",
        "bash -c \"cd .git && grep -r x\"",
        "sudo grep -r x .",
        "env A=1 grep -r x .",
        // ripgrep skips `.git` unless a root names it or hidden files are on.
        "rg x .git",
        "rg x .git/hex",
        "rg --files .git",
        "rg --hidden x .",
        "rg --hidden x",
        "rg -uu x .",
        "rg -uuu x",
        "rg -u -u x .",
        "rg -. x .",
        "rg --hidden -g '!src' x .",
        "cd .git && rg x",
        // `git grep --no-index` in a directory under `.git` searches it.
        "git -C .git/hex grep --no-index x",
        "git -C .git grep --no-index x",
        "cd .git && git grep --no-index x",
        "cd .git/hex && git grep x",
        // Copies.
        "cp -r .git/hex /tmp/x",
        "cp -R .git /tmp/x",
        "cp -a . /tmp/x",
        "cp -r . /tmp/x",
        "cp -rT .. /tmp/x",
        "cp -r -t /tmp/x .git",
        "cp --target-directory=/tmp/x -r .git/hex",
        "cp --recursive .. /tmp/x",
        "cp -r /tmp/x .git/hex /tmp/y",
        "rsync -a . /tmp/x",
        "rsync -r .git/hex /tmp/x",
        "rsync -av --exclude=src . /tmp/x",
        // Archives.
        "tar -cf /tmp/x.tar .git",
        "tar cf /tmp/x.tar .",
        "tar czf /tmp/x.tgz .git/hex",
        "tar --create -f /tmp/x.tar .",
        "tar -rf /tmp/x.tar .",
        "tar -C .git -cf /tmp/x.tar hex",
        "tar -cf /tmp/x.tar --exclude=src .",
        "bsdtar -cf /tmp/x.tar .",
        // `find -exec` runs a reader over every file under the path.
        "find .git -exec cat {} +",
        "find .git/hex -execdir cat {} +",
        "find . -exec cat {} +",
        "find . -exec cat {} \\;",
        "find . -name '*.json' -exec cat {} +",
        "find . -name '*.json' -ok cat {} \\;",
        "find -exec cat {} +",
        "find .. -exec grep x {} +",
        "find -L . -exec cat {} +",
        "cd .git && find -exec cat {} +",
        "cd .git/hex && find . -exec cat {} +",
        "find . -name src -prune -exec cat {} +",
    ]
    .iter()
    .map(|command| (*command).to_owned())
    .chain([
        format!("grep -r x {root}"),
        format!("grep -r x {common}"),
        format!("grep -r x {common}/hex"),
        format!("rg x {common}"),
        format!("rg x {common}/hex"),
        format!("cp -r {root} /tmp/x"),
        format!("cp -r {common}/hex /tmp/x"),
        format!("tar -cf /tmp/x.tar {root}"),
        format!("find {root} -exec cat {{}} +"),
        format!("git -C {common} grep --no-index x"),
    ])
    .collect();
    let missed = missed_denials(&fix, &bashes(&fix, &commands));
    assert!(missed.is_empty(), "not denied:\n{}", missed.join("\n"));
}

/// The work tree stays searchable: `rg` and `git grep` skip `.git` unless told to look, and a
/// recursive `grep`, `find -exec`, `tar` or `rsync` that leaves `.git` out never reaches it.
/// `grep -r x .` is not on this list: GNU grep descends into `.git`, so it takes
/// `--exclude-dir=.git`.
#[test]
fn a_search_copy_or_archive_that_stays_out_of_the_run_files_gets_no_opinion() {
    let fix = LoopFix::new();
    for command in [
        "grep -rn x src",
        "grep -rn x crates/hex/src docs",
        "grep -rn x ./src",
        "grep -r x .agents",
        "grep -rn . src",
        "grep -r -e . src",
        "grep -rn x src/*.rs",
        "grep -n x file.txt",
        "grep -n . file.txt",
        "grep x .",
        "grep -n x .git/config",
        "grep -rn --exclude-dir=.git x .",
        "grep -r --exclude-dir .git x .",
        "grep -r --exclude-dir=.git* x .",
        "grep -r --exclude-dir=src --exclude-dir=.git x ..",
        "grep -r --exclude-dir=.git x",
        "cd src && grep -r x .",
        "cd src && grep -r x ./sub",
        "rg x",
        "rg x .",
        "rg -n x src",
        "rg -n x ./src docs",
        "rg --files",
        "rg --files src",
        "rg -uu -g '!.git' x .",
        "rg --hidden -g '!.git' x .",
        "rg --hidden --glob='!.git/**' x",
        "rg --hidden -g '!.git*' x .",
        "rg -r repl x .",
        "rg x .agents",
        "cd src && rg x",
        "git grep x",
        "git grep -n x -- src",
        "git -C src grep x",
        "git grep --no-index x",
        "git status",
        "cp -r src /tmp/x",
        "cp file /tmp/x",
        "cp .git/config /tmp/x",
        "cp . /tmp/x",
        "cp -r src docs /tmp/x",
        "cp -r -t /tmp/x src",
        "cp -r /tmp/x /tmp/y",
        "cp -r .agents /tmp/x",
        "rsync -a src /tmp/x",
        "rsync -a --exclude=.git . /tmp/x",
        "rsync -a --exclude .git/ . /tmp/x",
        "rsync -a --exclude='.git*' .. /tmp/x",
        "tar -cf /tmp/x.tar src",
        "tar cf /tmp/x.tar src docs",
        "tar -czf /tmp/x.tgz --exclude=.git .",
        "tar -cf /tmp/x.tar --exclude .git .",
        "tar -cf /tmp/x.tar --exclude='.git/*' .",
        "tar --exclude-vcs -cf /tmp/x.tar .",
        "tar -C src -cf /tmp/x.tar .",
        "tar -xf /tmp/x.tar",
        "tar xzf /tmp/x.tgz -C src",
        "tar -tf /tmp/x.tar",
        "find . -name '*.rs'",
        "find . -type f -print",
        "find src -exec cat {} +",
        "find ./src -name '*.rs' -execdir cat {} +",
        "find . -path ./.git -prune -o -type f -exec cat {} +",
        "find . -not -path './.git/*' -type f -exec cat {} +",
        "find . ! -path './.git*' -exec cat {} +",
        "cd src && find . -exec cat {} +",
        "find .agents -exec cat {} +",
    ] {
        assert_eq!(guard(&fix, &bash(&fix, command)), None, "{command}");
    }
}

#[test]
fn the_grep_and_glob_tools_are_denied_on_an_ancestor_of_the_run_files() {
    let fix = LoopFix::new();
    let common = fix.common_dir().to_string_lossy().into_owned();
    let calls: Vec<(String, Value)> = [
        ("Grep", json!({"pattern": "x", "path": ".git"})),
        ("Grep", json!({"pattern": "x", "path": ".git/"})),
        ("Grep", json!({"pattern": "x", "path": ".git/hex"})),
        ("Grep", json!({"pattern": "x", "path": "./.git/./hex"})),
        ("Grep", json!({"pattern": "x", "path": "src/../.git"})),
        ("Grep", json!({"pattern": "x", "path": common})),
        (
            "Grep",
            json!({"pattern": "x", "path": format!("{common}/hex")}),
        ),
        ("Glob", json!({"pattern": "**/*.json", "path": ".git"})),
        ("Glob", json!({"pattern": "*", "path": ".git/hex"})),
        ("Glob", json!({"pattern": ".git/hex/**/*.json"})),
        ("Glob", json!({"pattern": ".git/hex/*/servers/*.json"})),
        ("Glob", json!({"pattern": "hex/**/*.json", "path": ".git"})),
        (
            "Glob",
            json!({"pattern": "**/servers/*.json", "path": ".git/hex"}),
        ),
    ]
    .into_iter()
    .map(|(name, input)| (format!("{name} {input}"), tool(&fix, name, &input)))
    .collect();
    let missed = missed_denials(&fix, &calls);
    assert!(missed.is_empty(), "not denied:\n{}", missed.join("\n"));
}

/// `Grep` skips `.git` under a work-tree root and `Glob` only lists names, so those roots,
/// and a `.git` that is a file (a worktree's pointer), stay open.
#[test]
fn the_grep_and_glob_tools_on_the_work_tree_get_no_opinion() {
    let fix = LoopFix::new();
    std::fs::create_dir_all(fix.root().join("linked"))
        .unwrap_or_else(|error| panic!("the directory is made: {error}"));
    std::fs::write(
        fix.root().join("linked/.git"),
        "gitdir: ../.git/worktrees/x\n",
    )
    .unwrap_or_else(|error| panic!("the pointer file is written: {error}"));
    for (name, input) in [
        ("Grep", json!({"pattern": "x"})),
        ("Grep", json!({"pattern": "x", "path": "."})),
        ("Grep", json!({"pattern": "x", "path": "src"})),
        ("Grep", json!({"pattern": "x", "path": ".agents"})),
        ("Grep", json!({"pattern": "x", "path": ".git/config"})),
        ("Grep", json!({"pattern": "x", "path": "linked/.git"})),
        ("Glob", json!({"pattern": "**/*.rs"})),
        ("Glob", json!({"pattern": "*.md", "path": "src"})),
        ("Glob", json!({"pattern": ".git*"})),
        ("Glob", json!({"pattern": ".git/hooks/*"})),
        ("Glob", json!({"pattern": ".git/hex/queue/*"})),
        ("Glob", json!({"pattern": "*", "path": "linked/.git"})),
        ("Read", json!({"file_path": "linked/.git"})),
        ("Read", json!({"file_path": "Cargo.toml"})),
    ] {
        assert_eq!(
            guard(&fix, &tool(&fix, name, &input)),
            None,
            "{name} {input}"
        );
    }
}

/// A glob operand that a shell expands into `.git` is a miss: `.*` is pinned as no opinion by
/// the rule H glob tests, and the console's own checks stay the boundary.
#[test]
fn a_glob_operand_that_expands_to_dot_git_stays_a_miss() {
    let fix = LoopFix::new();
    for command in [
        "grep -r x .*",
        "grep -r x .g*",
        "cp -r .* /tmp/x",
        "cp -r .g* /tmp/x",
        "tar -cf /tmp/x.tar .*",
        "find .* -exec cat {} +",
        "rg --hidden x .*",
        // A reader fed by a pipe or an interpreter names no path to the guard.
        "find .git -type f | xargs cat",
        "find .git/hex -type f -print0 | xargs -0 grep x",
        "python3 -c 'import pathlib; print(pathlib.Path(\".git\").rglob(\"*\"))'",
        "ls -R .git/hex",
        "du -a .git",
    ] {
        assert_eq!(guard(&fix, &bash(&fix, command)), None, "{command}");
    }
}

/// ripgrep's `--glob` overrides hidden-file filtering, so the Grep tool's `glob` reaches `.git`.
#[test]
fn the_grep_glob_filter_is_read_like_a_path() {
    let fix = LoopFix::new();
    let calls: Vec<(String, Value)> = [
        json!({"pattern": "x", "glob": ".git/hex/**/*.json"}),
        json!({"pattern": "x", "glob": "hex/**/*.json", "path": ".git"}),
        json!({"pattern": "x", "glob": "**/servers/*.json", "path": ".git/hex"}),
    ]
    .into_iter()
    .map(|input| (format!("Grep {input}"), tool(&fix, "Grep", &input)))
    .collect();
    let missed = missed_denials(&fix, &calls);
    assert!(missed.is_empty(), "not denied:\n{}", missed.join("\n"));
    for input in [
        json!({"pattern": "x", "glob": "*.rs"}),
        json!({"pattern": "x", "glob": "src/**/*.rs", "path": "src"}),
    ] {
        assert_eq!(guard(&fix, &tool(&fix, "Grep", &input)), None, "{input}");
    }
}

/// What the guard cannot see: a path built at run time. The console's own
/// checks stay the boundary.
#[test]
fn a_variable_or_a_computed_path_stays_a_miss() {
    let fix = LoopFix::new();
    for command in [
        "d=.git/hex; cat $d/console/servers/x.json",
        "c=conso; cat .git/hex/${c}le/servers/x.json",
        "cat .git/hex/$(echo console)/servers/x.json",
        "cat \"$(git rev-parse --git-common-dir)\"/servers/x.json",
        "cat .git/hex/{console,x}/servers/x.json",
        "sh -c 'd=.git/hex; cat $d/console/x'",
        "sh -c 'cat .git/hex/$(echo console)/x'",
    ] {
        assert_eq!(guard(&fix, &bash(&fix, command)), None, "{command}");
    }
}
