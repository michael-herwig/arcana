//! Rule J, the machine: a container command acts only on containers the run named. Two workers once
//! ran `docker ps -q | xargs -r docker stop` on a shared host and cut its owner off.
//!
//! The rule follows where the output of an unfiltered listing goes inside one command: through
//! pipes, substitutions, variables and loops. It is a safety net and no sandbox: a file in between, a
//! script and another program's API calls pass.

use std::collections::BTreeSet;

use super::Decision;
use super::bash::MAX_COMMAND;
use super::queue::{MAX_SHELL_DEPTH, SHELLS};
use super::script::{List, Stage, Word, parse};
use super::segments::{is_assignment, skip_options, strip};

/// Words that may stand before a command.
const KEYWORDS: [&str; 9] = [
    "do", "then", "else", "elif", "if", "while", "until", "!", "{",
];
/// Builtins whose arguments may be assignments.
const DECLARE: [&str; 5] = ["export", "local", "declare", "typeset", "readonly"];
/// Global options of `docker` and `podman` that take their value as the next word.
const GLOBAL_VALUE: [&str; 14] = [
    "-H",
    "--host",
    "-c",
    "--context",
    "--config",
    "-l",
    "--log-level",
    "--tlscacert",
    "--tlscert",
    "--tlskey",
    "--connection",
    "--url",
    "--root",
    "--runroot",
];
/// Options of `compose` that take their value as the next word.
const COMPOSE_VALUE: [&str; 11] = [
    "-f",
    "--file",
    "-p",
    "--project-name",
    "--project-directory",
    "--profile",
    "--env-file",
    "--parallel",
    "--ansi",
    "--progress",
    "--podman-args",
];
/// Options of a shell that take their value as the next word.
const SHELL_VALUE: [&str; 4] = ["-o", "-O", "--rcfile", "--init-file"];
/// Objects whose own verb follows, as in `docker container stop`.
const OBJECTS: [&str; 7] = [
    "container",
    "volume",
    "network",
    "image",
    "system",
    "builder",
    "buildx",
];

/// Rule J for a `Bash` command.
pub(super) fn bash(command: &str) -> Option<Decision> {
    // Most commands name no container tool; they never reach the reader.
    if !(command.contains("docker") || command.contains("podman")) || command.len() > MAX_COMMAND {
        return None;
    }
    let list = parse(command);
    let mut flow = Flow::default();
    flow.list(&list, false);
    if flow.loop_input && flow.hit.is_none() {
        // The input of a `while read` loop stands after its body, so the body is read again.
        flow.listed.clear();
        flow.list(&list, false);
    }
    flow.hit.map(Decision::deny)
}

/// Where listed containers can be while a command is read.
#[derive(Default)]
struct Flow {
    /// Variables that hold the output of an unfiltered listing.
    listed: BTreeSet<String>,
    /// True once a loop reads such an output as its redirected input.
    loop_input: bool,
    /// True inside the text of a shell that `xargs` hands listed containers to.
    handed: bool,
    /// True once a variable names the compose project or file.
    project: bool,
    /// Shells the text being read is nested in.
    shells: usize,
    /// The first reason to deny.
    hit: Option<String>,
}

impl Flow {
    /// Reads `list` with `input` on standard input; true when it can print listed containers.
    fn list(&mut self, list: &List, input: bool) -> bool {
        let mut out = false;
        for pipe in list {
            out |= pipe.iter().fold(input, |fed, stage| self.stage(stage, fed));
        }
        out
    }

    fn word(&mut self, word: &Word) -> bool {
        let held = word.vars.iter().any(|name| self.listed.contains(name));
        word.subs
            .iter()
            .fold(held, |hot, sub| self.list(sub, false) || hot)
    }

    fn set(&mut self, name: &str, hot: bool) {
        if hot {
            self.listed.insert(name.to_owned());
        } else {
            self.listed.remove(name);
        }
    }

    /// One command of a pipeline; true when it can print listed containers.
    fn stage(&mut self, stage: &Stage, fed: bool) -> bool {
        let mut input = fed;
        if let Some(group) = &stage.group {
            input = self.list(group, fed);
        }
        for word in &stage.inputs {
            input |= self.word(word);
        }
        let hot: Vec<bool> = stage.words.iter().map(|word| self.word(word)).collect();
        let texts: Vec<String> = stage.words.iter().map(|word| word.text.clone()).collect();
        let keywords = texts
            .iter()
            .take_while(|text| KEYWORDS.contains(&text.as_str()))
            .count();
        let command = strip(texts.get(keywords..).unwrap_or_default());
        let (before, _) = texts.split_at(texts.len() - command.len());
        let hot_args = hot.get(before.len()..).unwrap_or_default();
        let name = command.first().map_or("", |first| basename(first));

        let declares = DECLARE.contains(&name);
        for (at, text) in texts.iter().enumerate() {
            if (at < before.len() || declares)
                && is_assignment(text)
                && let Some((variable, _)) = text.split_once('=')
            {
                self.set(variable, hot.get(at) == Some(&true));
                self.project |= matches!(variable, "COMPOSE_PROJECT_NAME" | "COMPOSE_FILE");
            }
        }
        let Some((first, args)) = command.split_first() else {
            return stage.group.is_some() && input;
        };
        if let Some((variable, _)) = first.split_once("+=")
            && hot_args.contains(&true)
        {
            self.set(variable, true);
        }
        let xargs = input && before.iter().any(|word| basename(word) == "xargs");
        let mut out = input || hot_args.contains(&true);
        match name {
            "for" | "select" => {
                if let Some(variable) = args.first() {
                    self.set(variable, hot_args.contains(&true));
                }
            }
            "done" => self.loop_input |= input,
            // A count names no container.
            "wc" => out = false,
            "read" | "mapfile" | "readarray" => {
                for variable in args.iter().filter(|arg| !arg.starts_with('-')) {
                    self.set(variable, input || self.loop_input);
                }
            }
            "docker" | "podman" => {
                let fed = xargs || self.handed || hot_args.contains(&true);
                out |= self.tool(name, args, fed);
            }
            "docker-compose" | "podman-compose" => self.compose(name, args),
            _ => {
                for text in shell_texts(name, args, &stage.bodies) {
                    out |= self.shell(&text, input, xargs);
                }
            }
        }
        out
    }

    /// Text a shell in the command runs.
    fn shell(&mut self, text: &str, input: bool, xargs: bool) -> bool {
        if self.shells >= MAX_SHELL_DEPTH {
            return false;
        }
        let handed = self.handed;
        self.handed |= xargs;
        self.shells += 1;
        let out = self.list(&parse(text), input);
        self.shells -= 1;
        self.handed = handed;
        out
    }

    /// A `docker` or `podman` command; true for a listing that names nothing of the run. `fed`
    /// when listed containers are among its targets.
    fn tool(&mut self, tool: &str, args: &[String], fed: bool) -> bool {
        let mut rest = args;
        skip_options(&mut rest, &GLOBAL_VALUE);
        let Some((mut verb, mut rest)) = rest.split_first() else {
            return false;
        };
        if verb == "compose" {
            self.compose(&format!("{tool} compose"), rest);
            return false;
        }
        let mut object = "";
        if OBJECTS.contains(&verb.as_str()) {
            object = verb;
            skip_options(&mut rest, &[]);
            let Some((own, tail)) = rest.split_first() else {
                return false;
            };
            (verb, rest) = (own, tail);
        }
        if rest.iter().any(|arg| arg == "--help") {
            return false;
        }
        let what = if object.is_empty() {
            format!("{tool} {verb}")
        } else {
            format!("{tool} {object} {verb}")
        };
        let named = filtered(rest, &["name", "label", "id"]);
        match (object, verb.as_str()) {
            ("" | "container", "ps") | ("container" | "volume" | "network", "ls" | "list") => {
                return !named;
            }
            ("" | "container", "stop" | "kill" | "rm" | "restart" | "pause")
            | ("volume" | "network", "rm")
                if fed || (all(rest) && !named) =>
            {
                let list = if matches!(object, "" | "container") {
                    // A stopped container shows only with `-a`.
                    format!("{tool} ps -{}q", if verb == "rm" { "a" } else { "" })
                } else {
                    format!("{tool} {object} ls -q")
                };
                self.deny(format!(
                    "hex-guard: this `{what}` takes its targets from an unfiltered list, so it hits every one on this machine, the owner's and other runs' too. Name yours: `{what} <name>`, or filter the list: `{list} --filter name=<run prefix>`."
                ));
            }
            ("builder" | "buildx", "prune") => self.deny(format!(
                "hex-guard: `{what}` deletes the build cache of every build on this machine. Leave it, and report the disk use instead."
            )),
            (_, "prune") if !filtered(rest, &["label"]) => self.deny(format!(
                "hex-guard: `{what}` without a label filter deletes from everything on this machine, the owner's and other runs' too. Remove yours by name, or add `--filter label=<run label>`."
            )),
            _ => {}
        }
        false
    }

    /// The words after `docker compose`, `what` being the program as typed.
    fn compose(&mut self, what: &str, args: &[String]) {
        let mut rest = args;
        skip_options(&mut rest, &COMPOSE_VALUE);
        let explicit = self.project
            || args.iter().take(args.len() - rest.len()).any(|arg| {
                ["-p", "-f", "--project", "--file"]
                    .iter()
                    .any(|o| arg.starts_with(o))
            });
        if rest.first().is_some_and(|verb| verb == "down")
            && !explicit
            && !rest.iter().any(|arg| arg == "--help")
        {
            self.deny(format!(
                "hex-guard: `{what} down` without a project or file stops whatever project this directory belongs to, which may be the owner's. Name yours: `{what} -p <project> down`."
            ));
        }
    }

    fn deny(&mut self, reason: String) {
        self.hit.get_or_insert(reason);
    }
}

fn basename(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

/// The texts `name` with `args` runs as shell commands: `-c` text, what `eval` and `trap` are
/// given, and the heredoc of a shell that runs no file.
fn shell_texts(name: &str, args: &[String], bodies: &[String]) -> Vec<String> {
    match name {
        "eval" => vec![args.join(" ")],
        "trap" => args.first().cloned().into_iter().collect(),
        _ if SHELLS.contains(&name) => {
            let mut rest = args;
            skip_options(&mut rest, &SHELL_VALUE);
            let text = args
                .iter()
                .take(args.len() - rest.len())
                .any(|arg| arg.starts_with('-') && !arg.starts_with("--") && arg.contains('c'));
            match rest.first() {
                Some(given) if text => vec![given.clone()],
                Some(_) => Vec::new(),
                None => bodies.to_vec(),
            }
        }
        _ => Vec::new(),
    }
}

/// True for `--all` or a short option group with `a`: `podman stop -a` takes every container.
fn all(args: &[String]) -> bool {
    args.iter().any(|arg| {
        arg == "--all" || (arg.starts_with('-') && !arg.starts_with("--") && arg.contains('a'))
    })
}

/// True when `args` hold a `--filter` on one of `keys` with a value that names something.
fn filtered(args: &[String], keys: &[&str]) -> bool {
    args.iter().enumerate().any(|(at, arg)| {
        let joined = ["--filter=", "-f="]
            .iter()
            .find_map(|o| arg.strip_prefix(o));
        let short = arg.starts_with('-') && !arg.starts_with("--") && arg.ends_with('f');
        let value = joined.or_else(|| {
            (short || arg == "--filter")
                .then(|| args.get(at + 1).map(String::as_str))
                .flatten()
        });
        value
            .and_then(|filter| filter.split_once('='))
            .is_some_and(|(key, value)| {
                // `name=` and `name=.*` match everything.
                keys.contains(&key) && value.contains(|c: char| c.is_alphanumeric() || c == '$')
            })
    })
}
