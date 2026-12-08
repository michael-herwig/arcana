import json

import plugin_eval


def test_stage_builds_wrapper_plugin(tmp_path):
    dest = plugin_eval.stage(plugin_eval.run.resolve_commit(plugin_eval.run.BASELINE_COMMIT), tmp_path / "w")
    assert json.loads((dest / ".claude-plugin" / "plugin.json").read_text())["name"] == "hex-evals"
    skills = sorted(p.name for p in (dest / "skills").iterdir())
    assert "hex-plan" in skills and "hex-core" in skills
    assert all((dest / "skills" / s / "SKILL.md").is_file() for s in skills)
    assert (dest / "evals" / "execute-dry-run" / "repo" / ".agents" / "plans" / "plan_eval_feature.md").is_file()
    assert (dest / "evals" / "trigger-plan" / "prompt.md").is_file()
