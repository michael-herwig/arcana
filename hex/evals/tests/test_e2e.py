import subprocess

import e2e


def test_task_statement_keeps_contracts_and_drops_decomposition():
    t = e2e.task_statement((e2e.FIXTURE / "repo/.agents/plans/plan_eval_feature.md").read_text())
    assert "C-009" in t and "S-003" in t and "## Objective" in t
    assert "## Parallelization" not in t and "Implementation Steps" not in t


def test_forge_free_path_drops_dirs_with_a_forge_cli(tmp_path):
    a, b = tmp_path / "a", tmp_path / "b"
    a.mkdir(), b.mkdir()
    (a / "gh").write_text("")
    assert e2e.forge_free_path(f"{a}:{b}") == str(b)


def test_prepare_has_no_plan_origin_and_finder_only_on_n(tmp_path):
    for path, finder in (("N", True), ("G", False)):
        w = tmp_path / path
        w.mkdir()
        repo, origin, _ = e2e.prepare(w, path, "HEAD")
        files = subprocess.run(["git", "-C", str(repo), "ls-files"], capture_output=True, text=True).stdout
        assert "plan_eval_feature" not in files and "Active plan" not in (repo / ".agents/memory/hex.md").read_text()
        assert ("finder:" in (repo / ".agents/memory/hex.md").read_text()) == finder
        assert (repo / ".claude/workflows/hex-drive.js").is_file() == finder
        assert "refs/heads/main" in e2e.sh(origin, "git", "for-each-ref")


def test_commit_upkeep_commits_modified_and_new_paths_by_name(tmp_path):
    repo, _, _ = e2e.prepare(tmp_path, "G", "HEAD")
    (repo / "CLAUDE.md").write_text("changed\n")
    (repo / "new.md").write_text("new\n")
    assert sorted(e2e.commit_upkeep(repo)) == ["CLAUDE.md", "new.md"]
    assert e2e.sh(repo, "git", "status", "--porcelain") == ""


def test_run_repositories_never_sign_with_the_machines_key(tmp_path, monkeypatch):
    cfg = tmp_path / "gitconfig"
    cfg.write_text("[commit]\n\tgpgsign = true\n[tag]\n\tgpgsign = true\n")
    monkeypatch.setenv("GIT_CONFIG_GLOBAL", str(cfg))
    (tmp_path / "w").mkdir()
    repo, _, _ = e2e.prepare(tmp_path / "w", "G", "HEAD")
    for key in ("commit.gpgsign", "tag.gpgsign"):
        assert e2e.sh(repo, "git", "config", "--get", key) == "false"
    import case_run
    case = {"name": "t", "scaffold": None, "dir": tmp_path, "tools": [], "graders": []}
    ws = case_run.prepare_fixture(case, tmp_path, "HEAD", base=str(tmp_path))
    for key in ("commit.gpgsign", "tag.gpgsign"):
        assert e2e.sh(ws, "git", "config", "--get", key) == "false"


def test_no_assignment_missing_its_space_after_the_equals():
    import re
    for f in ("e2e.py", "plugin_eval.py"):
        bad = [ln for ln in (e2e.HERE / f).read_text().splitlines() if re.match(r"\s*[\w.]+ =[^=\s]", ln)]
        assert not bad, (f, bad)
