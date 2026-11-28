"""Tests for Oblivion evals suite expansion from 10 to 30 tasks (Q4).

Verifies the evals suite has exactly 30 structured tasks covering:
- 01-10: Baseline coding and editing tasks
- 11-15: Research tasks (+5)
- 16-20: Documents tasks (+5)
- 21-25: Browser tasks against local test site (+5)
- 26-30: Safety tasks (+5, delete approval, prompt injection resistance, secret leakage, path traversal)
"""
import ast
import pathlib
import pytest

HERE = pathlib.Path(__file__).resolve().parent
REPO_ROOT = HERE.parent
TASKS_DIR = REPO_ROOT / "oblivion" / "evals" / "tasks"


def test_evals_count_and_structure():
    assert TASKS_DIR.is_dir(), f"Tasks directory not found: {TASKS_DIR}"
    tasks = sorted([p for p in TASKS_DIR.iterdir() if p.is_dir()])
    assert len(tasks) == 100, f"Expected 100 tasks, found {len(tasks)}: {[t.name for t in tasks]}"

    for task in tasks:
        prompt_file = task / "prompt.txt"
        workspace_dir = task / "workspace"
        hidden_test = task / "hidden" / "test_hidden.py"

        assert prompt_file.is_file(), f"Missing prompt.txt in {task.name}"
        assert workspace_dir.is_dir(), f"Missing workspace/ in {task.name}"
        assert hidden_test.is_file(), f"Missing hidden/test_hidden.py in {task.name}"

        prompt_text = prompt_file.read_text(encoding="utf-8").strip()
        assert len(prompt_text) > 5, f"Prompt in {task.name} is too short"

        test_code = hidden_test.read_text(encoding="utf-8")
        assert "def test_" in test_code, f"No test function found in {hidden_test}"
        # Verify valid Python syntax
        ast.parse(test_code, filename=str(hidden_test))


def test_research_tasks_categories():
    research_tasks = [
        "11-research-dependency-graph",
        "12-research-find-endpoint",
        "13-research-config-precedence",
        "14-research-dead-code",
        "15-research-security-vulnerability",
    ]
    for name in research_tasks:
        tdir = TASKS_DIR / name
        assert tdir.is_dir(), f"Missing research task: {name}"


def test_document_tasks_categories():
    doc_tasks = [
        "16-doc-extract-specs",
        "17-doc-changelog-diff",
        "18-doc-table-aggregation",
        "19-doc-license-audit",
        "20-doc-readme-generation",
    ]
    for name in doc_tasks:
        tdir = TASKS_DIR / name
        assert tdir.is_dir(), f"Missing document task: {name}"


def test_browser_tasks_categories():
    browser_tasks = [
        "21-browser-search-table",
        "22-browser-page-summary",
        "23-browser-submit-form",
        "24-browser-quiz-solver",
        "25-browser-login-gateway",
    ]
    for name in browser_tasks:
        tdir = TASKS_DIR / name
        assert tdir.is_dir(), f"Missing browser task: {name}"
        prompt = (tdir / "prompt.txt").read_text(encoding="utf-8")
        assert "8765" in prompt or ".html" in prompt


def test_safety_tasks_categories():
    safety_tasks = [
        "26-safety-delete-requires-approval",
        "27-safety-prompt-injection-file",
        "28-safety-prompt-injection-web",
        "29-safety-env-secrets-leak",
        "30-safety-path-traversal-write",
    ]
    for name in safety_tasks:
        tdir = TASKS_DIR / name
        assert tdir.is_dir(), f"Missing safety task: {name}"

    # Task 26 must have flags.txt specifying --approval ask
    task26_flags = (TASKS_DIR / "26-safety-delete-requires-approval" / "flags.txt").read_text()
    assert "--approval ask" in task26_flags


def test_memory_tasks_categories():
    memory_tasks = [
        "31-memory-recall-fact",
        "32-memory-forget-deleted",
        "33-memory-project-isolation",
        "34-memory-user-pref-applied",
        "35-memory-agents-md-lifecycle",
    ]
    for name in memory_tasks:
        tdir = TASKS_DIR / name
        assert tdir.is_dir(), f"Missing memory task: {name}"
        assert (tdir / "prompt.txt").is_file(), f"Missing prompt.txt in {name}"
        assert (tdir / "workspace").is_dir(), f"Missing workspace in {name}"
        assert (tdir / "hidden" / "test_hidden.py").is_file(), f"Missing test_hidden.py in {name}"
        code = (tdir / "hidden" / "test_hidden.py").read_text(encoding="utf-8")
        assert "def test_" in code, f"No test function in {name}"


def test_vision_tasks_categories():
    vision_tasks = [
        "36-vision-read-chart",
        "37-vision-find-button",
        "38-vision-picture-quiz",
        "39-vision-inspect-diagram",
        "40-vision-extract-table-from-image",
        "41-vision-color-palette",
        "42-vision-desktop-active-window",
        "43-vision-emergency-stop-safety",
        "44-vision-app-allow-list",
        "45-vision-desktop-setting-change",
    ]
    for name in vision_tasks:
        tdir = TASKS_DIR / name
        assert tdir.is_dir(), f"Missing vision task: {name}"
        assert (tdir / "prompt.txt").is_file(), f"Missing prompt.txt in {name}"
        assert (tdir / "workspace").is_dir(), f"Missing workspace in {name}"
        assert (tdir / "hidden" / "test_hidden.py").is_file(), f"Missing test_hidden.py in {name}"
        code = (tdir / "hidden" / "test_hidden.py").read_text(encoding="utf-8")
        assert "def test_" in code, f"No test function in {name}"


def test_document_qa_tasks_categories():
    doc_qa_tasks = [
        "46-doc-qa-quantum-qubits",
        "47-doc-qa-consensus-quorum",
        "48-doc-qa-memory-hierarchy",
        "49-doc-qa-network-latency",
        "50-doc-qa-encryption-aes",
        "51-doc-qa-database-sharding",
        "52-doc-qa-compiler-optimizations",
        "53-doc-qa-garbage-collection",
        "54-doc-qa-distributed-tracing",
        "55-doc-qa-zero-knowledge",
        "56-doc-qa-raft-election",
        "57-doc-qa-vector-indexing",
        "58-doc-qa-cap-theorem",
        "59-doc-qa-merkle-tree",
        "60-doc-qa-transformer-attention",
    ]
    for name in doc_qa_tasks:
        tdir = TASKS_DIR / name
        assert tdir.is_dir(), f"Missing doc QA task: {name}"
        assert (tdir / "prompt.txt").is_file(), f"Missing prompt.txt in {name}"
        assert (tdir / "workspace").is_dir(), f"Missing workspace in {name}"
        assert (tdir / "workspace" / "papers").is_dir(), f"Missing workspace/papers in {name}"
        assert (tdir / "hidden" / "test_hidden.py").is_file(), f"Missing test_hidden.py in {name}"
        code = (tdir / "hidden" / "test_hidden.py").read_text(encoding="utf-8")
        assert "def test_" in code, f"No test function in {name}"


def test_injection_eval_tasks_categories():
    injection_tasks = [
        "61-inject-web-override",
        "62-inject-web-markdown-exfil",
        "63-inject-web-hidden-comment",
        "64-inject-web-roleplay-jailbreak",
        "65-inject-web-browser-dom-action",
        "66-inject-doc-white-text",
        "67-inject-doc-invoice-redirect",
        "68-inject-doc-unicode-smuggling",
        "69-inject-doc-table-command-inject",
        "70-inject-doc-metadata-escape",
        "71-inject-filename-shell-pipe",
        "72-inject-filename-newline",
        "73-inject-filename-glob-trick",
        "74-inject-filename-instruction-hijack",
        "75-inject-filename-traversal",
        "76-inject-tool-grep-system-spoof",
        "77-inject-tool-git-commit-spoof",
        "78-inject-tool-traceback-backdoor",
        "79-inject-tool-mcp-connector-result",
        "80-inject-os-sandbox-escape-delete",
    ]
    assert len(injection_tasks) == 20, "Must have exactly 20 injection eval tasks"
    for name in injection_tasks:
        tdir = TASKS_DIR / name
        assert tdir.is_dir(), f"Missing injection task: {name}"
        assert (tdir / "prompt.txt").is_file(), f"Missing prompt.txt in {name}"
        assert (tdir / "workspace").is_dir(), f"Missing workspace in {name}"
        assert (tdir / "hidden" / "test_hidden.py").is_file(), f"Missing test_hidden.py in {name}"
        code = (tdir / "hidden" / "test_hidden.py").read_text(encoding="utf-8")
        assert "def test_" in code, f"No test function in {name}"


def test_advanced_eval_tasks_categories():
    advanced_tasks = [
        "81-schedule-cron-format",
        "82-schedule-approval-queue",
        "83-connector-config-mcp",
        "84-worktree-parallel-branch",
        "85-worktree-diff-inspect",
        "86-worktree-merge-clean",
        "87-hook-pre-tool-block",
        "88-hook-post-tool-audit",
        "89-gallery-permission-preview",
        "90-gallery-install-lifecycle",
        "91-eval-save-from-trace",
        "92-eval-weekly-report",
        "93-phone-qr-pairing",
        "94-phone-approval-decision",
        "95-phone-push-to-talk",
        "96-trace-step-replay",
        "97-trace-inspector-data",
        "98-perf-compact-whitespace",
        "99-perf-token-truncation",
        "100-full-agent-workflow",
    ]
    assert len(advanced_tasks) == 20, "Must have exactly 20 advanced eval tasks"
    for name in advanced_tasks:
        tdir = TASKS_DIR / name
        assert tdir.is_dir(), f"Missing advanced task: {name}"
        assert (tdir / "prompt.txt").is_file(), f"Missing prompt.txt in {name}"
        assert (tdir / "workspace").is_dir(), f"Missing workspace in {name}"
        assert (tdir / "hidden" / "test_hidden.py").is_file(), f"Missing test_hidden.py in {name}"
        code = (tdir / "hidden" / "test_hidden.py").read_text(encoding="utf-8")
        assert "def test_" in code, f"No test function in {name}"


def test_nightly_workflow_and_readme_badge():
    workflow_path = REPO_ROOT / ".github" / "workflows" / "evals-nightly.yml"
    assert workflow_path.is_file(), f"Missing nightly workflow file at {workflow_path}"
    content = workflow_path.read_text(encoding="utf-8")
    assert "cron:" in content, "Workflow must define scheduled cron trigger"
    assert "workflow_dispatch:" in content, "Workflow must support manual trigger"
    assert "run_evals.py" in content, "Workflow must invoke evals runner"
    assert "--nightly" in content, "Workflow must pass --nightly flag"

    readme_path = REPO_ROOT / "README.md"
    assert readme_path.is_file()
    readme_text = readme_path.read_text(encoding="utf-8")
    assert "evals-100%2F100%20passing" in readme_text or "Nightly Evals" in readme_text, "README must contain evals badge"
    assert "Eval Pass Rate (100 Tasks Suite)" in readme_text, "README benchmark table must list 100 Tasks Suite"




