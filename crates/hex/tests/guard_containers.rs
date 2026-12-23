//! Guard rule J: a container command may act only on containers the run named.
//! Each command string goes to the built `hex guard` as a hook envelope; nothing
//! here runs a container tool. The guard is a safety net: the documented misses
//! are asserted as allowed.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

/// What `hex guard` answered for `command` in `cwd`: `None` for no opinion, else the decision and its reason.
fn guard_as(cwd: &Path, client: &str, command: &str) -> Option<(String, String)> {
    let envelope = json!({"event": "PreToolUse", "cwd": cwd, "client": client,
        "tool": {"name": "Bash", "input": {"command": command}}});
    let mut child = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("guard")
        .current_dir(cwd)
        .env("HOME", cwd)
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
        .unwrap_or_else(|error| panic!("the guard prints one JSON line: {error}"));
    let field = |key: &str| {
        answer
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    Some((field("decision"), field("reason")))
}

/// A directory with the memory file that makes it a hex project.
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("tempdir: {error}"));
    let memory = dir.path().join(".agents/memory");
    fs::create_dir_all(&memory).unwrap_or_else(|error| panic!("mkdir: {error}"));
    fs::write(memory.join("hex.md"), "# hex\n").unwrap_or_else(|error| panic!("write: {error}"));
    dir
}

#[track_caller]
fn denied(commands: &[&str], needles: &[&str]) {
    let dir = project();
    for command in commands {
        let (decision, reason) = guard_as(dir.path(), "claude", command)
            .unwrap_or_else(|| panic!("no opinion, a deny was expected: {command}"));
        assert_eq!(decision, "deny", "{command}: {reason}");
        for needle in needles {
            assert!(reason.contains(needle), "{command}: {reason}");
        }
    }
}

#[track_caller]
fn allowed(commands: &[&str]) {
    let dir = project();
    for command in commands {
        let answer = guard_as(dir.path(), "claude", command);
        assert_eq!(answer, None, "{command}");
    }
}

#[test]
fn an_act_fed_by_an_unfiltered_listing_is_denied() {
    denied(
        &[
            // Pipes into xargs, the shape that stopped every container of a host.
            "docker ps -q | xargs -r docker stop",
            "docker ps -q | xargs docker kill",
            "docker ps -aq | xargs -r docker rm -f",
            "docker ps -q | xargs -I{} docker restart {}",
            "docker ps -q | xargs -n1 -P4 docker pause",
            "docker ps -q |\n  xargs -r docker stop",
            "docker container ls -q | xargs docker container stop",
            "podman ps -q | xargs podman stop",
            "sudo docker ps -q | sudo xargs -r docker stop",
            "/usr/bin/docker ps -q | xargs /usr/bin/docker stop",
            "docker --context default ps -q | xargs docker -H unix:///x.sock stop",
            "docker ps --format '{{.ID}} {{.Image}}' | grep postgres | awk '{print $1}' | xargs docker rm -f",
            "docker ps -q | xargs -I{} sh -c 'docker stop {} && docker rm {}'",
            "docker ps -q | tee /tmp/ids | xargs docker stop",
            "(docker ps -q) | xargs docker stop",
            "docker ps -q | (xargs docker stop)",
            "docker ps -q | ( while read x; do docker stop $x; done )",
            // Option groups whose last letter takes the next word.
            "docker ps -q | xargs -rI {} docker stop {}",
            "docker ps -aq | xargs -rP 4 docker rm -f",
            // Substitutions, quoted or not.
            "docker stop $(docker ps -q)",
            "docker stop \"$(docker ps -q)\"",
            "docker rm -f $(docker ps -aq) 2>/dev/null || true",
            "docker stop `docker ps -q`",
            "docker stop -t 1 hex-e2e $(docker ps -q)",
            "docker inspect -f '{{.Name}}' $(docker ps -q) | xargs docker stop",
            "docker stop ${ids:-$(docker ps -q)}",
            // Loops and variables.
            "for c in $(docker ps -q); do docker stop \"$c\"; done",
            "docker ps -q | while read -r c; do docker stop \"$c\"; done",
            "while IFS= read -r c; do docker stop $c; done < <(docker ps -q)",
            "ids=$(docker ps -q); docker stop $ids",
            "ids=$(docker ps -q)\nfor c in $ids; do\n  docker rm -f $c\ndone",
            "ids=$(docker ps -q); echo \"$ids\" | xargs docker stop",
            "ids=($(docker ps -q)); docker stop \"${ids[@]}\"",
            "ids+=($(docker ps -q)); docker stop \"${ids[@]}\"",
            "mapfile -t ids < <(docker ps -q); docker stop \"${ids[@]}\"",
            "if [ -n \"$(docker ps -q)\" ]; then docker stop $(docker ps -q); fi",
            // Text a shell is given to run.
            "bash -c 'docker ps -q | xargs docker stop'",
            "bash -lc \"docker stop \\$(docker ps -q)\"",
            "bash -euo pipefail -c 'docker ps -q | xargs -r docker stop'",
            "bash --norc -eo pipefail <<'EOF'\ndocker ps -q | xargs docker stop\nEOF",
            "eval 'docker stop $(docker ps -q)'",
            "bash <<'EOF'\ndocker ps -q | xargs docker stop\nEOF",
            "trap 'docker rm -f $(docker ps -aq)' EXIT",
            "cleanup() { docker stop $(docker ps -q); }; cleanup",
            "echo \"$(docker stop $(docker ps -q))\"",
            // A filter that names nothing of the run.
            "docker stop $(docker ps -q --filter status=running)",
            "docker rm $(docker ps -aq -f status=exited)",
            "docker stop $(docker ps -q --filter name=)",
            "docker stop $(docker ps -q --filter 'name=.*')",
            "docker stop $(docker ps -q --filter ancestor=postgres:16)",
            // Text around it does not hide it.
            "# don't leave containers behind\ndocker ps -q | xargs -r docker stop",
            "cat > notes.md <<'EOF'\nit's a note\nEOF\ndocker ps -q | xargs docker stop",
            "cd /srv && docker ps -q | xargs docker stop; echo done",
        ],
        &["hex-guard: ", "on this machine", "--filter name="],
    );
}

/// A stopped container is only in the list with `-a`, so a reason for `rm` must offer that.
#[test]
fn the_offered_replacement_fits_the_verb_and_passes() {
    denied(
        &["docker rm -f $(docker ps -aq)"],
        &["`docker ps -aq --filter name="],
    );
    denied(
        &["docker stop $(docker ps -q)"],
        &["`docker ps -q --filter name="],
    );
    allowed(&[
        "docker rm -f $(docker ps -aq --filter name=run7)",
        "docker compose -p run7 down",
        "docker system prune -f --filter label=run7",
    ]);
}

#[test]
fn the_same_shapes_on_volumes_and_networks_are_denied() {
    denied(
        &[
            "docker volume rm $(docker volume ls -q)",
            "docker network ls -q | xargs docker network rm",
        ],
        &["on this machine", "--filter name="],
    );
}

#[test]
fn podman_all_is_every_container() {
    denied(
        &[
            "podman stop --all",
            "podman stop -a",
            "podman rm -af",
            "podman kill --all",
        ],
        &["on this machine", "podman"],
    );
}

#[test]
fn a_prune_without_a_label_filter_is_denied() {
    denied(
        &[
            "docker system prune -f",
            "docker system prune -af --volumes",
            "docker container prune -f",
            "docker image prune -a -f",
            "docker volume prune -f",
            "docker network prune -f",
            "podman system prune -f",
            "docker container prune -f --filter until=24h",
            "docker container prune -f --filter label!=keep",
            "docker rm -f hex-e2e && docker system prune -f",
            "yes | docker system prune",
        ],
        &["on this machine", "--filter label="],
    );
    // The build cache takes no label filter, so the reason offers none.
    denied(
        &["docker builder prune -f", "docker buildx prune -af"],
        &["on this machine", "Leave it"],
    );
}

#[test]
fn a_compose_down_without_a_project_or_file_is_denied() {
    denied(
        &[
            "docker compose down",
            "docker compose down -v --remove-orphans",
            "docker compose --profile dev down",
            "docker-compose down",
            "podman compose down",
            "podman-compose down",
            "cd /srv/proxy && docker compose down",
        ],
        &["compose", "-p <project>"],
    );
}

#[test]
fn commands_that_name_their_containers_get_no_opinion() {
    allowed(&[
        "docker stop hex-e2e",
        "docker stop hex-e2e-1 hex-e2e-2",
        "docker rm -f 4f1c2ab9d0e1",
        "docker kill \"$NAME\"",
        "docker container rm -f hex-e2e",
        "cid=$(docker run -d --rm nginx); docker stop \"$cid\"",
        "docker stop $(cat /tmp/run/cid)",
        "for c in hex-1 hex-2; do docker stop $c; done",
        "echo hex-1 hex-2 | xargs docker stop",
        "trap 'docker rm -f \"$NAME\"' EXIT",
        // A listing next to a named act.
        "docker ps; docker stop hex-e2e",
        "docker ps -a | grep hex; docker rm -f \"$NAME\"",
        "docker ps -a --format '{{.Names}}' | grep -q \"^$NAME$\" && docker rm -f \"$NAME\"",
        "if [ -n \"$(docker ps -q)\" ]; then docker stop hex-e2e; fi",
        "before=$(docker ps -q | wc -l); docker rm -f \"$NAME\"; echo $before",
        "n=$(docker ps -q | wc -l); docker rm -f \"job-$n\"",
        "ids=$(docker ps -q); ids=hex-1; docker stop $ids",
        // A listing narrowed to a name, a label or an id.
        "docker ps -q --filter name=hex-e2e | xargs -r docker stop",
        "docker rm -f $(docker ps -aq --filter label=hex.run=42)",
        "docker rm -f $(docker ps -aqf name=hex-e2e)",
        "docker stop $(docker ps -q --filter=\"name=$RUN\")",
        "docker ps -q -f 'label=run=42' | while read c; do docker stop $c; done",
        "podman ps -aq --filter name=hex | xargs podman rm -f",
        // Reads and starts.
        "docker ps",
        "docker ps -a | head",
        "docker inspect $(docker ps -q)",
        "docker logs hex-e2e",
        "docker run --rm -v \"$PWD:/w\" alpine sh -c 'rm -rf /w/tmp'",
        "docker exec hex-e2e sh -c 'kill 1'",
        "docker images",
        "docker build -t hex:test .",
    ]);
}

#[test]
fn a_scoped_prune_or_compose_down_gets_no_opinion() {
    allowed(&[
        "docker container prune -f --filter label=hex.run=42",
        "docker system prune -f --filter=label=hex.run=42",
        "docker volume prune --filter \"label=$RUN\" -f",
        "docker system prune --help",
        "docker compose -p hex-e2e down",
        "docker compose --project-name=hex-e2e down -v",
        "docker compose -f tests/compose.yml down",
        "docker-compose -f tests/compose.yml down",
        "COMPOSE_PROJECT_NAME=hex-e2e docker compose down",
        "export COMPOSE_PROJECT_NAME=hex-e2e; docker compose up -d; docker compose down",
        "docker compose up -d",
        "docker compose logs down",
    ]);
}

#[test]
fn text_that_only_mentions_a_command_gets_no_opinion() {
    allowed(&[
        "grep -rn 'docker ps -q | xargs docker stop' .",
        "rg \"docker system prune\" docs",
        "grep -rnE 'docker (stop|rm)|compose down' hex",
        "echo 'docker stop $(docker ps -q)'",
        "echo \"docker compose down\"",
        "echo \"docker stop \\$(docker ps -q)\"",
        "git commit -m 'fix: deny docker ps -q | xargs docker stop'",
        "git commit -m \"fix: deny \\`docker system prune\\` and docker compose down\"",
        "git commit -m \"$(cat <<'EOF'\nfix: deny `docker stop $(docker ps -q)`\n\nIt's :) docker system prune\nEOF\n)\"",
        "cat > notes.md <<'EOF'\ndocker ps -q | xargs docker stop\ndocker system prune -f\nEOF",
        "cat <<-EOF > notes.md\n\tdocker system prune -f\n\tEOF\necho done",
        "# docker ps -q | xargs docker stop\nls",
        "ls # docker compose down",
        "man docker system prune",
        "python3 - <<'EOF'\nprint('docker system prune')\nEOF",
        "cmd=(docker system prune -f); echo \"${cmd[@]}\"",
        "echo $((1 << 2)) docker",
        "bash scripts/note.sh 'docker system prune -f'",
        "bash scripts/note.sh -c 'docker system prune -f'",
    ]);
}

/// The misses the README names: another machine, a file in between, a program that builds the call.
#[test]
fn the_documented_misses_get_no_opinion() {
    allowed(&[
        "docker ps -q > /tmp/ids; xargs docker stop < /tmp/ids",
        "ssh host 'docker system prune -f'",
        "bash cleanup-docker.sh",
        "python3 -c \"import os; os.system('docker system prune -f')\"",
    ]);
}

#[test]
fn every_client_gets_a_deny_and_outside_a_hex_project_there_is_no_opinion() {
    let dir = project();
    let command = "docker ps -q | xargs -r docker stop";
    for client in ["claude", "copilot", "codex", "opencode"] {
        let answer = guard_as(dir.path(), client, command);
        assert!(
            answer.as_ref().is_some_and(|(kind, _)| kind == "deny"),
            "{client}: {answer:?}"
        );
    }
    let bare = tempfile::tempdir().expect("tempdir");
    assert_eq!(guard_as(bare.path(), "claude", command), None);
}

/// The hook answers inside its deadline whatever the text: deep nesting, open quotes, a long command.
#[test]
fn hostile_text_neither_crashes_nor_stalls_the_guard() {
    let dir = project();
    let start = std::time::Instant::now();
    for command in [
        format!("docker {}", "$(".repeat(40_000)),
        format!("docker {}", "(".repeat(90_000)),
        format!("docker {}", "`".repeat(90_001)),
        format!("docker {}", "${a:-".repeat(18_000)),
        format!("docker {}", "<<A ".repeat(20_000)),
        format!("docker {}", "\"$(".repeat(30_000)),
        "docker stop 'open".to_owned(),
        "docker stop $(".to_owned(),
        "docker \\".to_owned(),
        ")))) docker".to_owned(),
    ] {
        let answer = guard_as(dir.path(), "claude", &command);
        assert_eq!(answer, None, "{command:.40}");
    }
    assert!(
        start.elapsed() < std::time::Duration::from_secs(8),
        "{:?}",
        start.elapsed()
    );
    denied(
        &[&format!(
            "{}docker system prune -f",
            "true; ".repeat(10_000)
        )],
        &[],
    );
}
