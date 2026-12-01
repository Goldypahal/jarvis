"""Tests for oblivion/evals/run_evals.py runner robustness and CI preflight."""

import importlib.util
import pathlib
import subprocess
import sys

import pytest

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent
RUN_EVALS_PATH = REPO_ROOT / "oblivion" / "evals" / "run_evals.py"


def load_run_evals():
    spec = importlib.util.spec_from_file_location("run_evals", RUN_EVALS_PATH)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def _write_fake_cli(tmp_path: pathlib.Path) -> str:
    """Create a tiny cross-platform Python CLI shim mimicking oblivion flags."""
    script = tmp_path / "fake_oblivion.py"
    script.write_text(
        """
import os
import pathlib
import sys

args = sys.argv[1:]
if "--version" in args:
    print("oblivion 0.1.0-test")
    sys.exit(0)
if "--init" in args:
    cfg = pathlib.Path(args[args.index("--config") + 1]) if "--config" in args else pathlib.Path(os.environ.get("OBLIVION_HOME", pathlib.Path.home() / ".oblivion")) / "oblivion.toml"
    cfg.parent.mkdir(parents=True, exist_ok=True)
    cfg.write_text("[agent]\\nmax_steps = 10\\n", encoding="utf-8")
    sys.exit(0)
if "--models" in args:
    if os.environ.get("FAKE_NO_MODELS") == "1":
        print("Models, in fallback order:")
        print("  - groq skipped: no API key")
        sys.exit(1)
    print("Models, in fallback order:")
    print("  ✓ groq/openai/gpt-oss-20b  0/1000 today · key: environment variable")
    sys.exit(0)

# Task run: verify OBLIVION_HOME has oblivion.toml when OBLIVION_HOME is set
obl_home = os.environ.get("OBLIVION_HOME")
if obl_home:
    cfg = pathlib.Path(obl_home) / "oblivion.toml"
    if not cfg.is_file():
        print(f"error: cannot read {cfg}", file=sys.stderr)
        sys.exit(1)

cwd = pathlib.Path(args[args.index("-C") + 1])
if (cwd / ".gitkeep").exists():
    print("error: .gitkeep leaked into workspace", file=sys.stderr)
    sys.exit(2)
(cwd / "result.txt").write_text("ok", encoding="utf-8")
sys.exit(0)
""".strip(),
        encoding="utf-8",
    )
    if sys.platform == "win32":
        wrapper = tmp_path / "fake_oblivion.cmd"
        wrapper.write_text(f'@echo off\r\n"{sys.executable}" "{script}" %*\r\n', encoding="utf-8")
        return str(wrapper)
    wrapper = tmp_path / "fake_oblivion.sh"
    wrapper.write_text(f'#!/bin/sh\nexec "{sys.executable}" "{script}" "$@"\n', encoding="utf-8")
    wrapper.chmod(0o755)
    return str(wrapper)


def test_run_task_handles_missing_workspace_dir(tmp_path):
    run_evals = load_run_evals()
    binary = _write_fake_cli(tmp_path)

    task = tmp_path / "31-no-workspace"
    (task / "hidden").mkdir(parents=True)
    (task / "prompt.txt").write_text("Write result.txt", encoding="utf-8")
    (task / "hidden" / "test_hidden.py").write_text(
        "import pathlib\ndef test_ok():\n    assert pathlib.Path('result.txt').read_text() == 'ok'\n",
        encoding="utf-8",
    )

    logs = tmp_path / "logs"
    logs.mkdir()
    res = run_evals.run_task(task, binary, None, 30, logs)
    assert res["passed"] is True, (logs / f"{task.name}.log").read_text(encoding="utf-8")


def test_run_task_ignores_gitkeep_and_initializes_eval_home_config(tmp_path):
    run_evals = load_run_evals()
    binary = _write_fake_cli(tmp_path)

    task = tmp_path / "32-memory-with-seed"
    (task / "workspace").mkdir(parents=True)
    (task / "workspace" / ".gitkeep").write_text("", encoding="utf-8")
    (task / "hidden").mkdir(parents=True)
    (task / "prompt.txt").write_text("Write result.txt", encoding="utf-8")
    (task / "seed.sql").write_text(
        "INSERT INTO memories(mem_type, text, created, last_used) VALUES ('fact', 'test', '2026-01-01', '2026-01-01');\n",
        encoding="utf-8",
    )
    (task / "hidden" / "test_hidden.py").write_text(
        "import pathlib\ndef test_ok():\n    assert not pathlib.Path('.gitkeep').exists()\n    assert pathlib.Path('result.txt').read_text() == 'ok'\n",
        encoding="utf-8",
    )

    logs = tmp_path / "logs"
    logs.mkdir()
    res = run_evals.run_task(task, binary, None, 30, logs)
    assert res["passed"] is True, (logs / f"{task.name}.log").read_text(encoding="utf-8")


def test_check_only_mode_validates_all_tasks_without_api_keys(tmp_path, monkeypatch):
    binary = _write_fake_cli(tmp_path)
    monkeypatch.setenv("FAKE_NO_MODELS", "1")
    proc = subprocess.run(
        [sys.executable, str(RUN_EVALS_PATH), "--oblivion", binary, "--check-only"],
        capture_output=True,
        text=True,
        encoding="utf-8",
    )
    assert proc.returncode == 0, proc.stdout + proc.stderr
    assert "100/100" in proc.stdout


def test_preflight_fails_fast_when_no_models_configured(tmp_path, monkeypatch):
    binary = _write_fake_cli(tmp_path)
    obl_home = tmp_path / "home"
    monkeypatch.setenv("OBLIVION_HOME", str(obl_home))
    monkeypatch.setenv("FAKE_NO_MODELS", "1")
    proc = subprocess.run(
        [sys.executable, str(RUN_EVALS_PATH), "--oblivion", binary, "--only", "01"],
        capture_output=True,
        text=True,
        encoding="utf-8",
    )
    assert proc.returncode == 2
    assert "no usable LLM models" in proc.stdout
    assert (obl_home / "oblivion.toml").is_file()
