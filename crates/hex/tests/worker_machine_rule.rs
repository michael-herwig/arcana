//! Every worker role that may run commands carries the machine-protection
//! paragraph in its role block, the only part of the protocol a spawn is sure to see.

use std::path::Path;

/// The paragraph `workers.md` rule 12 has the role blocks repeat.
const PARAGRAPH: &str =
    "\n\nProtect the machine: name each container you start with a run prefix and
stop only those; no unfiltered stop, rm or prune; no pkill or killall. Wait
on your own command through its completion notice or `tail --pid`, never a
`pgrep -f` loop. If a tool call is refused, take another route or return.\n\n";

#[test]
fn every_role_that_runs_commands_carries_the_machine_paragraph() {
    let agents = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../hex/agents");
    let mut runners = Vec::new();
    for entry in std::fs::read_dir(&agents).expect("hex/agents lists") {
        let path = entry.expect("an entry").path();
        let text = std::fs::read_to_string(&path).expect("a definition reads");
        let runs = text
            .lines()
            .any(|line| line.trim_start().starts_with("claude.tools:") && line.contains("Bash"));
        assert_eq!(text.contains(PARAGRAPH), runs, "{}", path.display());
        if runs {
            runners.push(path);
        }
    }
    assert_eq!(runners.len(), 5, "{runners:?}");
}
