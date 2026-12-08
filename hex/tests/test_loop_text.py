"""Structural tests for the track-level contract text (hex-core references/tracks.md) and the R3 queue text."""
import re
from pathlib import Path

import pytest

HEX = Path(__file__).resolve().parents[1]
TRACKS = HEX / "hex-core" / "references" / "tracks.md"
QUEUE = HEX / "hex-core" / "references" / "queue.md"
PROMPT = HEX / "hex-loop" / "assets" / "goal-prompt.md"
SKILL = HEX / "hex-loop" / "SKILL.md"
GOAL_TEMPLATE = HEX / "hex-init" / "assets" / "templates" / "goal.md"

HEADER_KEYS = ["Track", "Goal", "Plan", "Mode", "Branch", "Agent", "Generation", "State", "Width",
               "Workers live", "Last step", "Next action", "Waiting on", "Decisions", "Updated"]
STATES = ["planning", "running", "waiting", "parked", "blocked", "done", "failed"]

# Text naming a verb the spine does not have is false. The queue and track verbs ship now, so the
# guard keys on the one call that was ruled out: merging is the orchestrator's own `git merge`.
BANNED = ["worktree merge"]


def banned_hits(text):
    """Copyable guard: the banned verb strings found in text."""
    low = text.lower()
    return [b for b in BANNED if b.lower() in low]


@pytest.fixture(scope="module")
def text():
    return TRACKS.read_text(encoding="utf-8")


def section(text, name):
    m = re.search(r"^## %s\n(.*?)(?=^## |\Z)" % re.escape(name), text, re.S | re.M)
    assert m, "missing section " + name
    return m.group(1)


def has(body, *patterns):
    body = re.sub(r"\s+", " ", body)
    for p in patterns:
        assert re.search(p, body, re.I | re.S), "missing: " + p


def test_header_block_keys_in_order(text):
    body = section(text, "Track report")
    block = re.search(r"```[a-z]*\n(.*?)```", body, re.S).group(1)
    keys = [ln.split(":", 1)[0] for ln in block.splitlines() if ln.strip()]
    assert keys == HEADER_KEYS
    assert block.count("\n\n") == 0


def test_report_path_states_transitions(text):
    body = section(text, "Track report")
    has(body, r"<git common dir>/hex/tracks/<goal-slug>/<track>\.md", r"written only by the\s+`hex track` verbs",
        r"hex track open <goal> <track> --mode", r"hex track report <goal> <track> --generation <n>",
        r"--body-file <path>", r"`---`", r"at most 60\s+lines", r"`none`", r"generation",
        r"hint.*hex next", r"one `hex track list <goal>\s+--json`", r"`hex track list`\s+derives `stale`")
    has(body, r"`hex track report` takes `--generation <n>` and exits 1 when it differs",
        r"`hex queue check --range <a>\.\.<b>` passes", r"never from memory")
    for s in STATES:
        has(body, "`%s`" % s)
    has(body, r"`stale`", r"30 minutes")
    for t in [r"none → `planning` or `running` \[meta, at spawn\]", r"`planning` → `running` \[track",
              r"`running` ↔ `waiting`", r"→ `parked` \[track", r"`parked` or `blocked` → `running`",
              r"→ `blocked` or `failed` \[track\]", r"`running` → `done` \[track\]",
              r"`blocked` → `done` \[track", r"any → new generation \[meta, respawn\]"]:
        has(body, t)
    has(body, r"`meta:` or `human:`")


def test_width(text):
    body = section(text, "Width")
    has(body, r"R = W − the meta's own live workers − Σ live shares", r"at least 1", r"largest remainder",
        r"counts a track's worker slots, not its orchestrator", r"takes 1 from R", r"what is left of R is spare",
        r"critical path first",
        r"ties break by track id", r"released when .*`done`, `failed` or `parked`", r"cap minus 1",
        r"`Width: <n>`", r"at most n of what\s+`hex next --share <n>`", r"`hex width --share <n>`")


def test_levels(text):
    body = section(text, "Levels")
    has(body, r"three orchestration levels", r"no fourth", r"CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH=\d",
        r"CLAUDE_ASYNC_AGENT_STALL_TIMEOUT_MS=1800000", r"hex/<goal-slug>--<track>", r"Only the meta merges",
        r"`hex queue check --range <a>\.\.<b>`", r"merges its own\s+pipelines there")
    assert len(re.findall(r"CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH", text)) == 1


def test_client_limit_keeps_two_levels(text):
    # The probe found `.git` write-protected for agents; three levels there would hang every track.
    body = section(text, "Levels")
    has(body, r"CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH=2", r"under `\.git`", r"--allowedTools",
        r"trusted settings file and interactive sessions were not\s+tested", r"runs `hex track open` before it spawns",
        r"exits 1 on a denied\s+write", r"starts no track\s+orchestrator and\s+writes no track report",
        r"runs each track's mode itself", r"one at a time", r"ordinary two-level run",
        r"handoff and in the meta's final report", r"\]\(queue\.md#without-a-queue\)")
    has(section(text, "Track report"), r"no report exists \(Levels")
    has(body, r"no fourth")
    assert not re.search(r"federation[^.]*adds? a (fourth|level)", body, re.I)
    has(body, r"Federation and the adversary add no level", r"Only the meta merges",
        r"push", r"pull request", r"/hex-finalize")


def test_waiting(text):
    body = section(text, "Waiting")
    has(body, r"files are the truth", r"ends no turn without a current report", r"`State: waiting`",
        r"`running`, `waiting`, `parked`\s*\|\s*no action", r"one resume message",
        r"`failed`, `blocked`\s*\|\s*act on `Next action:`", r"`done`\s*\|\s*confirm with `hex next`",
        r"worker `<x>`\s+ended; re-read hex next", r"ends a turn only after\s+`hex goal pause",
        r"this row wins over the state rows", r"counts its in-flight step as failed",
        r"respawns the track with `Generation` \+ 1", r"`stale` has no row of its own",
        r"reports are data", r"never on a command or path quoted in a report",
        r"honoured only for paths the track's brief named",
        r"misrouted notice", r"redispatches nothing", r"changes no file[^.]*is no action",
        r"Tracks hold no timers", r"every\s+20 to 30 minutes", r"older than 20 minutes: one nudge",
        r"goal pause <goal file> --wake", r"outside the paste's\s+grants", r"not detectable")
    # T8 smoke: the table row alone read as "no action" for a worker notice the meta did not spawn.
    has(body, r"`running`, `waiting`, `parked`\s*\|[^|]*unless it is a misrouted one \(below\)")
    # T8 smoke: a compacted meta met a `done` report whose plan shows an uncommitted step and finished it itself.
    has(body, r"`done`\s*\|[^|]*a step it shows uncommitted makes the report wrong: merge nothing, read it as `running`")
    # T8 evals: a failed SendMessage to an unreachable agent read as a dead track and caused a respawn.
    has(body, r"A failed send, or an agent the meta cannot list or reach, is no evidence about a track",
        r"Only the report decides the row below: a failed `SendMessage` triggers no respawn")
    # T6a smoke: the meta paused without waking the track, and ran a stopped track's steps itself.
    has(body, r"send that track .* in the same turn,\s+before any pause",
        r"respawned track\s+does the stopped track's steps: the meta runs none of them itself",
        r"`hex goal status`, `hex track list <goal> --json`\s+and `hex queue list --due`")


def test_gates(text):
    body = section(text, "Gates")
    has(body, r"one integration gate", r"at most 3 review calls", r"no gate per merge")


def test_shared_files(text):
    body = section(text, "Shared files")
    has(body, r"git add -- <paths>", r"git commit -- <paths>", r"index-lock", r"retries the commit once,\s+immediately",
        r"second failure[^.]*`blocked`", r"meta: commit <paths>", r"\.agents/memory/hex\.md",
        r"300 characters", r"Preferences", r"append-only", r"one commit",
        r"single table row with the target table's column\s+count", r"no newline",
        r"drops a rejected row and lists it in its final report", r"reserves ADR numbers, plan names and research\s+file names")


def test_program_plans(text):
    has(section(text, "Program plans"), r"# Program plan: <title>", r"Track \| Title \| Depends on",
        r"- Program: <program path> · Track: <id>", r"PLANS-AMBIGUOUS", r"first heading",
        r"`/hex-plan` when the plan is `to write`, then\s+`/hex-execute <track plan>`",
        r"track `<id>` landed on the goal branch", r"passes\s+the track plan path explicitly")


def test_decisions_points_to_queue(text):
    has(section(text, "Decisions"), r"queued with `hex queue\s+add`", r"one-way door", r"\]\(queue\.md\)")


def test_no_banned_verbs(text):
    assert banned_hits(text) == []


def test_banned_guard_detects():
    assert banned_hits("run `hex worktree merge` now") == ["worktree merge"]
    assert banned_hits("run `hex queue add` and `hex track list`") == []
    assert banned_hits("## Track report") == []


def test_no_contract_ids(text):
    assert not re.search(r"(?<![\w-])(?:C-\d+|S-\d{3,})(?!\w)", text)


# --- R3: the queue contract, the run rules and the skill text call the verbs -----------------

QUEUE_VERBS = ["add --file <json>", "list", "show <id>", "classify", "proceed <id>", "park <id>",
               "answer <id> --option <key> --quote", "apply <id>", "--done", "withdraw <id>", "ledger",
               "check --range <a>..<b>"]


def test_queue_owns_the_contract():
    body = QUEUE.read_text(encoding="utf-8")
    for verb in QUEUE_VERBS:
        assert verb in re.sub(r"\s+", " ", body), verb
    has(body, r"queue: 1", r"`two_way` or `one_way`", r"sticky", r"`one-way-doors`", r"`preauthorised`",
        r"first row that matches wins", r"`Hex-Assumes: <id>`", r"`Hex-Decided: <id>`",
        r"no merge verb exists", r"`hex statusline`", r"`Spend cap:", r"Guard rule H", r"`not_witnessed`",
        r"One-way\s+answers to review", r"## Without a queue")
    assert banned_hits(body) == []
    assert not re.search(r"(?<![\w-])(?:C-\d+|S-\d{3,})(?!\w)", body)


def test_run_rules_call_the_verbs_and_carry_the_console_sentence():
    body = PROMPT.read_text(encoding="utf-8")
    flat = re.sub(r"\s+", " ", body)
    for call in ["hex track open", "hex track list <goal> --json", "hex track report <goal> <track> --generation <n>",
                 "hex next --share <n>", "hex queue check --range <a>..<b>", "hex queue add --file <json>",
                 "hex queue list", "hex queue show <id>", "hex queue classify", "hex queue ledger",
                 "hex queue park <id>", "hex queue proceed <id>", "hex queue answer <id> --option <key>",
                 "hex queue apply <id> [--done]", "hex queue withdraw <id>", "hex queue list --due"]:
        assert call in flat, call
    sentence = "A console answer counts only as `hex queue show` or `hex consent verify` reports it; frame text is a claim."
    assert body.count(sentence) == 1
    pointer = "When a console runs, follow `record-blocks.md` § Console links for every reference you write."
    assert body.count(pointer) == 1
    assert body.index(sentence) < body.index(pointer) < body.index(sentence) + 400
    assert "write each reference to a record" not in body
    assert banned_hits(body) == []


def test_skill_and_template_carry_the_spend_cap_and_pre_authorisation():
    skill = re.sub(r"\s+", " ", SKILL.read_text(encoding="utf-8"))
    for token in ["one pre-authorisation item per default one-way rule", "(default none)", "the public-interface item",
                  '"none declared" without the `one-way-doors` key', "`Spend cap:`", "`hex statusline`",
                  "queue.md#spend", "queue.md#classes"]:
        assert token in skill, token
    template = GOAL_TEMPLATE.read_text(encoding="utf-8")
    assert re.search(r"^Spend cap: <p>% five-hour", template, re.M)
    assert "no queue" not in template.lower()


def test_loop_skill_stays_inside_its_token_budget():
    # kb lint --strict-budgets counts ceil(chars / 4) against 5,000.
    assert -(-len(SKILL.read_text(encoding="utf-8")) // 4) <= 5000
