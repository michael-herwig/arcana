import json

import run


def test_native_driver_setup_saves_the_workflow_and_allows_it(tmp_path, monkeypatch):
    src = tmp_path / ".claude" / "skills" / "hex-core" / "workflows"
    src.mkdir(parents=True)
    (src / "drive.js").write_text("export const meta = {}\n")
    run.case_setup({"name": "x"}, tmp_path)
    assert not (tmp_path / ".claude" / "settings.local.json").exists()
    monkeypatch.setenv("HEX_SHIM_VERSION", "1.2.3")
    run.case_setup({"name": "x", "setup": "native-driver"}, tmp_path)
    assert (tmp_path / ".claude" / "workflows" / "hex-drive.js").read_text() == "export const meta = {}\n"
    allow = json.loads((tmp_path / ".claude" / "settings.local.json").read_text())["permissions"]["allow"]
    call = "ocx package exec ocx.sh/arcana/hex:1.2.3 -- hex *"
    assert allow == ["Workflow(hex-drive)", f"Bash({call})", f"Bash(ocx --offline {call[4:]})"]


def test_nox_review_setup_installs_the_skill_and_the_built_pyz(tmp_path):
    main = tmp_path / "main"
    (main / "nox" / "nox-review" / "scripts").mkdir(parents=True)
    (main / "nox" / "nox-review" / "SKILL.md").write_text("---\nname: nox-review\n---\n")
    (main / "nox" / "nox-review" / "scripts" / "nox.pyz").write_bytes(b"PK")
    repo = tmp_path / "repo"
    repo.mkdir()
    run.case_setup({"name": "x", "setup": "nox-review"}, repo, main=main)
    dest = repo / ".claude" / "skills" / "nox-review"
    assert (dest / "SKILL.md").read_text() == "---\nname: nox-review\n---\n"
    assert (dest / "scripts" / "nox.pyz").read_bytes() == b"PK"
    assert not (repo / ".claude" / "settings.local.json").exists()
