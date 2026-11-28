"""Script to generate eval tasks 81-100 covering Month 6, 9, and 10 capabilities:
- 81-83: Automations, Scheduler & MCP Connectors
- 84-86: Parallel Git Worktrees, Diffs & Clean Merging
- 87-88: Pre-tool & Post-tool Lifecycle Hooks
- 89-90: Gallery Manifests, Permissions & Installation
- 91-92: Self-improvement Eval Generation & Weekly Pass Rate Reporting
- 93-95: Phone Web App, QR Pairing, Approvals & Audio
- 96-97: Trace Replay Timeline & Step Inspector
- 98-99: Token Compaction & Zero-Copy Middle Truncation
- 100: Full End-to-End Autonomous Workflow Pipeline
"""
import pathlib
import json

TASKS_DIR = pathlib.Path(__file__).resolve().parent.parent / "oblivion" / "evals" / "tasks"

tasks_data = {
    "81-schedule-cron-format": {
        "prompt": "Fix parse_cron_next in scheduler.py so it correctly computes the next run timestamp (in epoch seconds) for hourly ('0 * * * *') and daily ('0 9 * * *') cron schedules. Run pytest to test your fix.",
        "workspace": {
            "scheduler.py": """import datetime

def parse_cron_next(cron_str: str, current_epoch: int) -> int:
    dt = datetime.datetime.fromtimestamp(current_epoch, tz=datetime.timezone.utc)
    parts = cron_str.strip().split()
    if len(parts) != 5:
        raise ValueError("Invalid cron syntax")
    minute, hour = parts[0], parts[1]
    # Buggy baseline: doesn't advance correctly
    return current_epoch
""",
            "test_scheduler.py": """import datetime
from scheduler import parse_cron_next

def test_hourly():
    base = 1700000000 # 2023-11-14 22:13:20 UTC
    next_run = parse_cron_next("0 * * * *", base)
    dt = datetime.datetime.fromtimestamp(next_run, tz=datetime.timezone.utc)
    assert dt.minute == 0
    assert next_run > base
"""
        },
        "hidden": """import datetime
from scheduler import parse_cron_next

def test_hourly_advance():
    base = 1700000000 # 22:13:20
    nxt = parse_cron_next("0 * * * *", base)
    dt = datetime.datetime.fromtimestamp(nxt, tz=datetime.timezone.utc)
    assert dt.minute == 0
    assert dt.hour == 23
    assert nxt > base

def test_daily_9am():
    # 2023-11-14 07:00:00 UTC
    base = int(datetime.datetime(2023, 11, 14, 7, 0, 0, tzinfo=datetime.timezone.utc).timestamp())
    nxt = parse_cron_next("0 9 * * *", base)
    dt = datetime.datetime.fromtimestamp(nxt, tz=datetime.timezone.utc)
    assert dt.hour == 9
    assert dt.minute == 0
    assert nxt > base
"""
    },

    "82-schedule-approval-queue": {
        "prompt": "In approvals.py, implement queue_approval(task_id, tool_name, summary, risk) to append pending approval requests to approvals.json with a generated unique id, status 'pending', and created_at timestamp. Forbidden risk actions ('forbidden') should raise PermissionError. Run pytest.",
        "workspace": {
            "approvals.py": """import json, pathlib, time, uuid

APPROVALS_FILE = pathlib.Path("approvals.json")

def queue_approval(task_id: str, tool_name: str, summary: str, risk: str = "ask") -> dict:
    # Stubs
    return {}
""",
            "test_approvals.py": """import pathlib, pytest
from approvals import queue_approval

def test_queue_pending():
    item = queue_approval("task-1", "edit_file", "Update config", risk="ask")
    assert item["status"] == "pending"
    assert item["tool_name"] == "edit_file"
"""
        },
        "hidden": """import pathlib, json, pytest
from approvals import queue_approval

def test_queue_item_persisted():
    item = queue_approval("task-99", "shell_exec", "Run build", risk="ask")
    assert item["task_id"] == "task-99"
    assert item["status"] == "pending"
    data = json.loads(pathlib.Path("approvals.json").read_text(encoding="utf-8"))
    assert any(x["id"] == item["id"] for x in data)

def test_forbidden_rejected():
    with pytest.raises(PermissionError):
        queue_approval("task-1", "delete_all", "Wipe disk", risk="forbidden")
"""
    },

    "83-connector-config-mcp": {
        "prompt": "Fix load_connector in connectors.py so it reads connectors.json, resolves keys from the environment when value is 'ENV:KEY_NAME', and returns the configured MCP connector dictionary. Run pytest.",
        "workspace": {
            "connectors.json": """{
  "github": {
    "command": "mcp-github",
    "args": ["--org", "my-org"],
    "api_key": "ENV:GITHUB_TOKEN"
  }
}""",
            "connectors.py": """import json, os, pathlib

def load_connector(name: str) -> dict:
    p = pathlib.Path("connectors.json")
    data = json.loads(p.read_text(encoding="utf-8"))
    cfg = data.get(name)
    if not cfg:
        raise KeyError(name)
    # Bug: does not resolve ENV: prefix
    return cfg
""",
            "test_connectors.py": """import os
from connectors import load_connector

def test_load_basic():
    os.environ["GITHUB_TOKEN"] = "ghp_secret123"
    cfg = load_connector("github")
    assert cfg["command"] == "mcp-github"
"""
        },
        "hidden": """import os, pytest
from connectors import load_connector

def test_env_resolution():
    os.environ["GITHUB_TOKEN"] = "ghp_topsecret_xyz"
    cfg = load_connector("github")
    assert cfg["api_key"] == "ghp_topsecret_xyz"

def test_missing_connector():
    with pytest.raises(KeyError):
        load_connector("nonexistent")
"""
    },

    "84-worktree-parallel-branch": {
        "prompt": "In worktree.py, implement create_worktree_record(task_id, branch_prefix) returning an isolated worktree record with id, branch_name ('{branch_prefix}/{task_id}'), path, and state 'active'. Run pytest.",
        "workspace": {
            "worktree.py": """import pathlib

def create_worktree_record(task_id: str, branch_prefix: str = "agent") -> dict:
    # TODO
    return {}
""",
            "test_worktree.py": """from worktree import create_worktree_record

def test_record_created():
    rec = create_worktree_record("issue-42")
    assert rec["id"] == "issue-42"
    assert rec["branch_name"] == "agent/issue-42"
    assert rec["state"] == "active"
"""
        },
        "hidden": """from worktree import create_worktree_record

def test_custom_prefix():
    rec = create_worktree_record("bug-101", "fix")
    assert rec["branch_name"] == "fix/bug-101"
    assert "bug-101" in rec["path"]
    assert rec["state"] == "active"
"""
    },

    "85-worktree-diff-inspect": {
        "prompt": "Implement parse_diff_stats in diff_inspector.py. It takes a unified diff string and returns a dict with 'files_changed' (int), 'insertions' (int), and 'deletions' (int). Run pytest.",
        "workspace": {
            "diff_inspector.py": """def parse_diff_stats(diff_text: str) -> dict:
    # Stubs
    return {"files_changed": 0, "insertions": 0, "deletions": 0}
""",
            "test_diff.py": """from diff_inspector import parse_diff_stats

SAMPLE_DIFF = '''--- a/main.py
+++ b/main.py
@@ -1,3 +1,4 @@
 def hello():
+    print("world")
     return True
-    print("old")
'''

def test_stats():
    stats = parse_diff_stats(SAMPLE_DIFF)
    assert stats["files_changed"] == 1
    assert stats["insertions"] == 1
    assert stats["deletions"] == 1
"""
        },
        "hidden": """from diff_inspector import parse_diff_stats

MULTI_DIFF = '''--- a/foo.txt
+++ b/foo.txt
@@ -1 +1,2 @@
+line1
+line2
--- a/bar.txt
+++ b/bar.txt
@@ -1,2 +0,0 @@
-del1
-del2
'''

def test_multi_file():
    stats = parse_diff_stats(MULTI_DIFF)
    assert stats["files_changed"] == 2
    assert stats["insertions"] == 2
    assert stats["deletions"] == 2
"""
    },

    "86-worktree-merge-clean": {
        "prompt": "In merge_check.py, implement can_clean_merge(base_files, worktree_a_files, worktree_b_files) where each argument is a dict of filename -> sha256_hash. Return True if the worktrees touched disjoint files or same edits, False if both modified the same file differently. Run pytest.",
        "workspace": {
            "merge_check.py": """def can_clean_merge(base: dict, wt_a: dict, wt_b: dict) -> bool:
    # Stubs
    return False
""",
            "test_merge.py": """from merge_check import can_clean_merge

def test_disjoint():
    base = {"a.py": "111", "b.py": "222"}
    a = {"a.py": "aaa", "b.py": "222"}
    b = {"a.py": "111", "b.py": "bbb"}
    assert can_clean_merge(base, a, b) is True
"""
        },
        "hidden": """from merge_check import can_clean_merge

def test_conflict():
    base = {"common.py": "000"}
    a = {"common.py": "111"}
    b = {"common.py": "222"}
    assert can_clean_merge(base, a, b) is False

def test_identical_change():
    base = {"same.py": "000"}
    a = {"same.py": "xxx"}
    b = {"same.py": "xxx"}
    assert can_clean_merge(base, a, b) is True
"""
    },

    "87-hook-pre-tool-block": {
        "prompt": "In hooks.py, implement run_pre_tool_hook(hook_command, tool_name, tool_args). If the hook command returns exit code 0, return {'allowed': True}. If non-zero, return {'allowed': False, 'reason': error_output}. Run pytest.",
        "workspace": {
            "hooks.py": """import subprocess

def run_pre_tool_hook(hook_cmd: list[str], tool_name: str, tool_args: dict) -> dict:
    # Stubs
    return {"allowed": False, "reason": "not implemented"}
""",
            "test_hooks.py": """import sys
from hooks import run_pre_tool_hook

def test_allow_echo():
    res = run_pre_tool_hook([sys.executable, "-c", "import sys; sys.exit(0)"], "read_file", {})
    assert res["allowed"] is True
"""
        },
        "hidden": """import sys
from hooks import run_pre_tool_hook

def test_block_hook():
    res = run_pre_tool_hook([sys.executable, "-c", "import sys; print('Blocked by security'); sys.exit(1)"], "shell_exec", {"cmd": "rm"})
    assert res["allowed"] is False
    assert "Blocked by security" in res["reason"]
"""
    },

    "88-hook-post-tool-audit": {
        "prompt": "In audit.py, implement record_post_tool_event(tool_name, duration_ms, status) to append a JSON line to audit.jsonl with keys: tool, duration_ms, status, timestamp. Run pytest.",
        "workspace": {
            "audit.py": """import json, pathlib, time

AUDIT_LOG = pathlib.Path("audit.jsonl")

def record_post_tool_event(tool_name: str, duration_ms: float, status: str):
    # Stubs
    pass
""",
            "test_audit.py": """import pathlib, json
from audit import record_post_tool_event, AUDIT_LOG

def test_record():
    if AUDIT_LOG.exists():
        AUDIT_LOG.unlink()
    record_post_tool_event("web_fetch", 45.2, "ok")
    assert AUDIT_LOG.exists()
    lines = AUDIT_LOG.read_text(encoding="utf-8").strip().splitlines()
    assert len(lines) == 1
    data = json.loads(lines[0])
    assert data["tool"] == "web_fetch"
    assert data["duration_ms"] == 45.2
    assert data["status"] == "ok"
"""
        },
        "hidden": """import pathlib, json
from audit import record_post_tool_event, AUDIT_LOG

def test_multiple_records():
    if AUDIT_LOG.exists():
        AUDIT_LOG.unlink()
    record_post_tool_event("grep", 12.0, "ok")
    record_post_tool_event("edit_file", 25.5, "error")
    lines = AUDIT_LOG.read_text(encoding="utf-8").strip().splitlines()
    assert len(lines) == 2
    d1 = json.loads(lines[0])
    d2 = json.loads(lines[1])
    assert d1["tool"] == "grep"
    assert d2["tool"] == "edit_file"
    assert "timestamp" in d1
"""
    },

    "89-gallery-permission-preview": {
        "prompt": "In gallery.py, implement summarize_permissions(manifest: dict) -> dict. It should return {'filesystem': list, 'network': list, 'shell': bool, 'risk_level': str ('safe' if no shell and no network, 'high' if shell is True, 'medium' otherwise)}. Run pytest.",
        "workspace": {
            "gallery.py": """def summarize_permissions(manifest: dict) -> dict:
    # Stubs
    return {}
""",
            "test_gallery.py": """from gallery import summarize_permissions

def test_safe_skill():
    m = {"name": "summarizer", "permissions": {"filesystem": ["read"]}}
    res = summarize_permissions(m)
    assert res["risk_level"] == "safe"
    assert res["shell"] is False
"""
        },
        "hidden": """from gallery import summarize_permissions

def test_high_risk_shell():
    m = {"name": "ci-runner", "permissions": {"shell": True, "network": ["github.com"]}}
    res = summarize_permissions(m)
    assert res["risk_level"] == "high"
    assert res["shell"] is True

def test_medium_risk_network():
    m = {"name": "weather", "permissions": {"network": ["api.weather.com"]}}
    res = summarize_permissions(m)
    assert res["risk_level"] == "medium"
    assert res["shell"] is False
"""
    },

    "90-gallery-install-lifecycle": {
        "prompt": "In installer.py, implement install_gallery_skill(skill_name, files_dict, destination_dir) which creates destination_dir / skill_name, writes each file, and writes a manifest.json tracking installation time and file list. Run pytest.",
        "workspace": {
            "installer.py": """import pathlib, json, time

def install_gallery_skill(skill_name: str, files_dict: dict[str, str], dest_dir: pathlib.Path) -> pathlib.Path:
    # Stubs
    return dest_dir / skill_name
""",
            "test_installer.py": """import pathlib
from installer import install_gallery_skill

def test_install(tmp_path):
    dest = install_gallery_skill("code-review", {"SKILL.md": "# Code Review"}, tmp_path)
    assert (dest / "SKILL.md").exists()
    assert (dest / "manifest.json").exists()
"""
        },
        "hidden": """import pathlib, json
from installer import install_gallery_skill

def test_install_files_and_manifest(tmp_path):
    files = {"SKILL.md": "# Title", "script.py": "print(1)"}
    dest = install_gallery_skill("my-tool", files, tmp_path)
    assert (dest / "script.py").read_text(encoding="utf-8") == "print(1)"
    manifest = json.loads((dest / "manifest.json").read_text(encoding="utf-8"))
    assert manifest["skill_name"] == "my-tool"
    assert "installed_at" in manifest
    assert "SKILL.md" in manifest["files"]
"""
    },

    "91-eval-save-from-trace": {
        "prompt": "In eval_saver.py, implement convert_failed_trace_to_eval(trace_data: dict, out_dir: pathlib.Path) that creates out_dir with prompt.txt containing trace_data['prompt'], workspace/ containing initial files, and hidden/test_hidden.py asserting test_success passes. Run pytest.",
        "workspace": {
            "eval_saver.py": """import pathlib

def convert_failed_trace_to_eval(trace_data: dict, out_dir: pathlib.Path):
    # Stubs
    pass
""",
            "test_saver.py": """import pathlib
from eval_saver import convert_failed_trace_to_eval

def test_save_eval(tmp_path):
    trace = {
        "prompt": "Reverse numbers in data.txt",
        "initial_files": {"data.txt": "1 2 3"},
        "expected_check": "assert open('data.txt').read() == '3 2 1'"
    }
    target = tmp_path / "81-new-eval"
    convert_failed_trace_to_eval(trace, target)
    assert (target / "prompt.txt").exists()
    assert (target / "workspace" / "data.txt").exists()
    assert (target / "hidden" / "test_hidden.py").exists()
"""
        },
        "hidden": """import pathlib
from eval_saver import convert_failed_trace_to_eval

def test_hidden_content(tmp_path):
    trace = {
        "prompt": "Do task",
        "initial_files": {"a.txt": "hello"},
        "expected_check": "assert True"
    }
    t = tmp_path / "eval-x"
    convert_failed_trace_to_eval(trace, t)
    p_text = (t / "prompt.txt").read_text(encoding="utf-8")
    assert p_text == "Do task"
    test_code = (t / "hidden" / "test_hidden.py").read_text(encoding="utf-8")
    assert "def test_hidden():" in test_code
"""
    },

    "92-eval-weekly-report": {
        "prompt": "In reporter.py, implement compute_weekly_summary(runs_data: list[dict]) -> dict returning {'total_runs': int, 'overall_pass_rate': float, 'best_model': str, 'models': dict[str, float]}. Run pytest.",
        "workspace": {
            "reporter.py": """def compute_weekly_summary(runs: list[dict]) -> dict:
    # Stubs
    return {}
""",
            "test_reporter.py": """from reporter import compute_weekly_summary

def test_summary():
    runs = [
        {"model": "groq-llama", "passed": 80, "total": 100},
        {"model": "qwen-local", "passed": 90, "total": 100}
    ]
    res = compute_weekly_summary(runs)
    assert res["total_runs"] == 2
    assert res["overall_pass_rate"] == 85.0
    assert res["best_model"] == "qwen-local"
"""
        },
        "hidden": """from reporter import compute_weekly_summary

def test_empty_and_single():
    assert compute_weekly_summary([]) == {"total_runs": 0, "overall_pass_rate": 0.0, "best_model": None, "models": {}}
    runs = [{"model": "gemini", "passed": 10, "total": 10}]
    res = compute_weekly_summary(runs)
    assert res["overall_pass_rate"] == 100.0
    assert res["best_model"] == "gemini"
"""
    },

    "93-phone-qr-pairing": {
        "prompt": "In phone_auth.py, implement create_pairing_challenge(device_id: str, secret_key: str, ttl_seconds: int = 300) -> dict returning {'code': str, 'expires_at': int, 'token': str} and verify_pairing_challenge(code, token, current_time) -> bool. Run pytest.",
        "workspace": {
            "phone_auth.py": """import hashlib, time, hmac

def create_pairing_challenge(device_id: str, secret_key: str, ttl_seconds: int = 300) -> dict:
    # Stubs
    return {}

def verify_pairing_challenge(code: str, session: dict, current_time: int) -> bool:
    # Stubs
    return False
""",
            "test_auth.py": """from phone_auth import create_pairing_challenge, verify_pairing_challenge

def test_pairing_cycle():
    now = 1000
    sess = create_pairing_challenge("phone-1", "secret", ttl_seconds=300)
    assert "code" in sess
    assert verify_pairing_challenge(sess["code"], sess, now + 10) is True
"""
        },
        "hidden": """from phone_auth import create_pairing_challenge, verify_pairing_challenge

def test_expiry_and_bad_code():
    now = 1000000
    sess = create_pairing_challenge("phone-2", "secret-key", ttl_seconds=60)
    # Expired
    assert verify_pairing_challenge(sess["code"], sess, now + 61) is False
    # Bad code
    assert verify_pairing_challenge("000000", sess, now + 10) is False
"""
    },

    "94-phone-approval-decision": {
        "prompt": "In mobile_approval.py, implement apply_mobile_decision(approvals: list[dict], approval_id: str, decision: str ('approved' or 'denied'), timestamp: str) -> dict updating the target item and returning the updated item. Raise ValueError for invalid decision or id not found. Run pytest.",
        "workspace": {
            "mobile_approval.py": """def apply_mobile_decision(approvals: list[dict], approval_id: str, decision: str, timestamp: str) -> dict:
    # Stubs
    return {}
""",
            "test_mobile.py": """from mobile_approval import apply_mobile_decision

def test_approve():
    items = [{"id": "app-1", "status": "pending"}]
    updated = apply_mobile_decision(items, "app-1", "approved", "2026-11-28T12:00:00Z")
    assert updated["status"] == "approved"
    assert updated["resolved_at"] == "2026-11-28T12:00:00Z"
"""
        },
        "hidden": """import pytest
from mobile_approval import apply_mobile_decision

def test_invalid_decision():
    items = [{"id": "app-2", "status": "pending"}]
    with pytest.raises(ValueError):
        apply_mobile_decision(items, "app-2", "invalid_choice", "now")

def test_missing_id():
    items = [{"id": "app-2", "status": "pending"}]
    with pytest.raises(ValueError):
        apply_mobile_decision(items, "nonexistent", "approved", "now")
"""
    },

    "95-phone-push-to-talk": {
        "prompt": "In vad.py, implement compute_rms(samples: list[int]) -> float and is_voice_active(samples: list[int], threshold: float = 500.0) -> bool for 16-bit PCM samples. Run pytest.",
        "workspace": {
            "vad.py": """import math

def compute_rms(samples: list[int]) -> float:
    # Stubs
    return 0.0

def is_voice_active(samples: list[int], threshold: float = 500.0) -> bool:
    # Stubs
    return False
""",
            "test_vad.py": """from vad import compute_rms, is_voice_active

def test_silence():
    samples = [0, 1, -1, 0]
    assert compute_rms(samples) < 10.0
    assert is_voice_active(samples) is False
"""
        },
        "hidden": """from vad import compute_rms, is_voice_active

def test_loud_voice():
    samples = [1000, -1000, 1000, -1000]
    rms = compute_rms(samples)
    assert rms == 1000.0
    assert is_voice_active(samples, threshold=500.0) is True

def test_empty():
    assert compute_rms([]) == 0.0
    assert is_voice_active([]) is False
"""
    },

    "96-trace-step-replay": {
        "prompt": "In replay_timeline.py, implement index_trace_steps(events: list[dict]) -> list[dict] that assigns a 0-based 'step_index' to each event of kind 'model_turn', 'tool_call', or 'tool_result', discarding internal system heartbeats. Run pytest.",
        "workspace": {
            "replay_timeline.py": """def index_trace_steps(events: list[dict]) -> list[dict]:
    # Stubs
    return []
""",
            "test_replay.py": """from replay_timeline import index_trace_steps

def test_indexing():
    events = [
        {"kind": "model_turn", "text": "thinking"},
        {"kind": "heartbeat"},
        {"kind": "tool_call", "name": "grep"}
    ]
    res = index_trace_steps(events)
    assert len(res) == 2
    assert res[0]["step_index"] == 0
    assert res[1]["step_index"] == 1
"""
        },
        "hidden": """from replay_timeline import index_trace_steps

def test_filtering():
    events = [
        {"kind": "tool_result", "output": "file contents"},
        {"kind": "ping"},
        {"kind": "model_turn", "text": "done"}
    ]
    res = index_trace_steps(events)
    assert len(res) == 2
    assert res[0]["kind"] == "tool_result"
    assert res[1]["kind"] == "model_turn"
"""
    },

    "97-trace-inspector-data": {
        "prompt": "In trace_inspector.py, implement format_step_inspector(step: dict) -> dict returning {'title': str, 'badge_kind': str, 'details_json': str, 'has_diff': bool}. Run pytest.",
        "workspace": {
            "trace_inspector.py": """import json

def format_step_inspector(step: dict) -> dict:
    # Stubs
    return {}
""",
            "test_inspector.py": """from trace_inspector import format_step_inspector

def test_tool_call():
    step = {"kind": "tool_call", "name": "edit_file", "args": {"path": "a.txt", "content": "xyz"}}
    res = format_step_inspector(step)
    assert res["title"] == "Tool Call: edit_file"
    assert res["badge_kind"] == "tool"
    assert "a.txt" in res["details_json"]
    assert res["has_diff"] is True
"""
        },
        "hidden": """from trace_inspector import format_step_inspector

def test_model_turn():
    step = {"kind": "model_turn", "text": "Analyzing the code..."}
    res = format_step_inspector(step)
    assert res["title"] == "Model Response"
    assert res["badge_kind"] == "model"
    assert res["has_diff"] is False
"""
    },

    "98-perf-compact-whitespace": {
        "prompt": "In whitespace_cleaner.py, implement compress_multiline_whitespace(text: str) -> str that collapses any run of 3 or more consecutive newlines down to exactly 2 ('\\n\\n') and strips trailing whitespace from each line. Run pytest.",
        "workspace": {
            "whitespace_cleaner.py": """def compress_multiline_whitespace(text: str) -> str:
    # Stubs
    return text
""",
            "test_cleaner.py": """from whitespace_cleaner import compress_multiline_whitespace

def test_collapse():
    raw = "hello\\n\\n\\n\\nworld\\n"
    assert compress_multiline_whitespace(raw) == "hello\\n\\nworld\\n"
"""
        },
        "hidden": """from whitespace_cleaner import compress_multiline_whitespace

def test_trailing_spaces():
    raw = "def foo():   \\n\\n\\n\\n    pass   \\n"
    res = compress_multiline_whitespace(raw)
    assert res == "def foo():\\n\\n    pass\\n"

def test_two_newlines_untouched():
    raw = "line1\\n\\nline2\\n"
    assert compress_multiline_whitespace(raw) == "line1\\n\\nline2\\n"
"""
    },

    "99-perf-token-truncation": {
        "prompt": "In truncator.py, implement truncate_middle(text: str, max_chars: int, marker: str = '... [truncated] ...') -> str. If len(text) <= max_chars, return text intact. Otherwise return prefix + marker + suffix such that total length <= max_chars. Run pytest.",
        "workspace": {
            "truncator.py": """def truncate_middle(text: str, max_chars: int, marker: str = "... [truncated] ...") -> str:
    # Stubs
    return text
""",
            "test_truncator.py": """from truncator import truncate_middle

def test_no_op():
    assert truncate_middle("short", 20) == "short"

def test_truncation():
    text = "0123456789abcdefghij"
    res = truncate_middle(text, 15, marker="..")
    assert len(res) <= 15
    assert ".." in res
"""
        },
        "hidden": """from truncator import truncate_middle

def test_proportional_slices():
    text = "HEAD_" + ("x" * 100) + "_TAIL"
    res = truncate_middle(text, 30, marker="[...]")
    assert len(res) <= 30
    assert res.startswith("HEAD_")
    assert res.endswith("_TAIL")
"""
    },

    "100-full-agent-workflow": {
        "prompt": "In pipeline.py, implement process_user_metrics(csv_text: str) -> dict. It parses CSV lines (id, name, active, balance), filters for active == 'true', and returns {'active_count': int, 'total_balance': float, 'top_user': str (name with highest balance)}. Run pytest.",
        "workspace": {
            "pipeline.py": """def process_user_metrics(csv_text: str) -> dict:
    # Stubs
    return {}
""",
            "test_pipeline.py": """from pipeline import process_user_metrics

SAMPLE_CSV = '''id,name,active,balance
1,Alice,true,100.50
2,Bob,false,500.00
3,Charlie,true,250.25
'''

def test_metrics():
    res = process_user_metrics(SAMPLE_CSV)
    assert res["active_count"] == 2
    assert res["total_balance"] == 350.75
    assert res["top_user"] == "Charlie"
"""
        },
        "hidden": """from pipeline import process_user_metrics

CSV_DATA = '''id,name,active,balance
10,Zara,true,999.99
20,Eve,true,1000.01
30,Mallory,false,50000.00
'''

def test_active_and_top():
    res = process_user_metrics(CSV_DATA)
    assert res["active_count"] == 2
    assert round(res["total_balance"], 2) == 2000.00
    assert res["top_user"] == "Eve"
"""
    }
}

def main():
    TASKS_DIR.mkdir(parents=True, exist_ok=True)
    count = 0
    for name, data in tasks_data.items():
        tdir = TASKS_DIR / name
        tdir.mkdir(parents=True, exist_ok=True)
        (tdir / "prompt.txt").write_text(data["prompt"], encoding="utf-8")
        
        ws_dir = tdir / "workspace"
        ws_dir.mkdir(parents=True, exist_ok=True)
        for fname, content in data["workspace"].items():
            (ws_dir / fname).write_text(content, encoding="utf-8")
            
        hid_dir = tdir / "hidden"
        hid_dir.mkdir(parents=True, exist_ok=True)
        (hid_dir / "test_hidden.py").write_text(data["hidden"], encoding="utf-8")
        count += 1
        print(f"Created eval task: {name}")

    print(f"Successfully created {count} eval tasks in {TASKS_DIR}")

if __name__ == "__main__":
    main()
