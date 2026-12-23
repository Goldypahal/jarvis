"""Pinned Jarvis vs OpenClaw comparative benchmark runner (Section 12).

Runs the same task subset (or all 100 tasks with --all) from
`oblivion/evals/tasks/` against both Jarvis (`oblivion`) and an external
pinned OpenClaw checkout across one or more independent rounds, grading both
with the same `hidden/test_hidden.py` assertions and emitting a Markdown report
with raw and infrastructure-adjusted pass rates.
"""

import argparse
import datetime as dt
import json
import pathlib
import re
import shlex
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

HERE = pathlib.Path(__file__).resolve().parent
REPO_ROOT = HERE.parent.parent

INFRA_ERROR_RE = re.compile(
    r"(?:server error \(50[0234]\)|rate.?limit|429|503|UNAVAILABLE|"
    r"high demand|every model failed|ConnectionResetError|timed out connecting)",
    re.IGNORECASE,
)


def git_head(path: pathlib.Path) -> str:
    res = subprocess.run(
        ["git", "-C", str(path), "rev-parse", "HEAD"],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    return res.stdout.strip() if res.returncode == 0 else "unknown"


def percentile(values: list[float], pct: float) -> float:
    if not values:
        return 0.0
    ordered = sorted(values)
    idx = min(len(ordered) - 1, max(0, int(round((pct / 100.0) * (len(ordered) - 1)))))
    return ordered[idx]


def is_infra_failure(log_text: str, passed: bool, timed_out: bool) -> bool:
    if passed or timed_out:
        return False
    return bool(INFRA_ERROR_RE.search(log_text))


def parse_openclaw_usage(stdout_text: str) -> dict:
    """Extract token/cost telemetry from OpenClaw `--json` output if present."""
    idx = stdout_text.find("{")
    if idx < 0:
        return {}
    try:
        payload = json.loads(stdout_text[idx:])
    except Exception:
        return {}
    meta = payload.get("meta", {}).get("agentMeta", {})
    usage = meta.get("usage", {})
    cost = meta.get("lastCallUsage", {}).get("cost", {})
    return {
        "input_tokens": usage.get("input", 0) or 0,
        "output_tokens": usage.get("output", 0) or 0,
        "total_tokens": usage.get("total", 0) or 0,
        "cost_total": cost.get("total"),
    }


def latest_jarvis_results(before_dirs: set[str]) -> dict | None:
    results_root = HERE / "results"
    if not results_root.is_dir():
        return None
    candidates = sorted(
        (d for d in results_root.iterdir() if d.is_dir() and d.name not in before_dirs),
        key=lambda d: d.name,
        reverse=True,
    )
    for d in candidates:
        rf = d / "results.json"
        if rf.is_file():
            data = json.loads(rf.read_text(encoding="utf-8"))
            data["_results_dir"] = str(d)
            for t in data.get("tasks", []):
                log_file = d / f"{t['task']}.log"
                log_text = log_file.read_text(encoding="utf-8", errors="replace") if log_file.is_file() else ""
                t["infra_failure"] = is_infra_failure(log_text, bool(t.get("passed")), bool(t.get("timed_out")))
            return data
    return None


def run_openclaw_task(
    task: pathlib.Path,
    cmd_template: str,
    timeout: int,
    log_dir: pathlib.Path,
) -> dict:
    work = pathlib.Path(tempfile.mkdtemp(prefix=f"openclaw-{task.name}-"))
    ws_src = task / "workspace"
    if ws_src.is_dir():
        shutil.copytree(ws_src, work, dirs_exist_ok=True)
    prompt = (task / "prompt.txt").read_text(encoding="utf-8").strip()
    prompt_file = work / ".openclaw_prompt.txt"
    prompt_file.write_text(prompt, encoding="utf-8")

    formatted = (
        cmd_template.replace("{prompt_file}", str(prompt_file))
        .replace("{prompt}", prompt)
        .replace("{workspace}", str(work))
    )
    parts = shlex.split(formatted, posix=False)

    t0 = time.monotonic()
    timed_out = False
    stdout_text, stderr_text = "", ""
    try:
        proc = subprocess.run(
            parts,
            cwd=work,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout,
        )
        code = proc.returncode
        stdout_text, stderr_text = proc.stdout, proc.stderr
    except subprocess.TimeoutExpired as e:
        timed_out = True
        code = -1
        stdout_text = (e.stdout or "") if isinstance(e.stdout, str) else ""
        stderr_text = (e.stderr or "") if isinstance(e.stderr, str) else ""
    seconds = round(time.monotonic() - t0, 2)

    shutil.copytree(task / "hidden", work, dirs_exist_ok=True)
    check = subprocess.run(
        [sys.executable, "-m", "pytest", "-q", "-p", "no:cacheprovider", "test_hidden.py"],
        cwd=work,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    passed = check.returncode == 0 and not timed_out and code == 0
    combined_log = stdout_text + "\n" + stderr_text
    infra_failure = is_infra_failure(combined_log, passed, timed_out)
    usage = parse_openclaw_usage(stdout_text)

    log_dir.mkdir(parents=True, exist_ok=True)
    (log_dir / f"{task.name}.log").write_text(
        f"$ {' '.join(parts)}\n\n--- stdout ---\n{stdout_text}\n--- stderr ---\n{stderr_text}\n"
        f"--- hidden tests (exit {check.returncode}) ---\n{check.stdout}\n{check.stderr}\n",
        encoding="utf-8",
    )
    shutil.rmtree(work, ignore_errors=True)
    return {
        "task": task.name,
        "passed": passed,
        "seconds": seconds,
        "timed_out": timed_out,
        "infra_failure": infra_failure,
        "total_tokens": usage.get("total_tokens", 0),
        "cost_total": usage.get("cost_total"),
    }


def summarize_side(rows: list[dict]) -> dict:
    total = len(rows)
    passed = sum(1 for r in rows if r.get("passed"))
    infra = sum(1 for r in rows if r.get("infra_failure"))
    adj_total = max(0, total - infra)
    times = [float(r.get("seconds", 0.0)) for r in rows]
    tokens = sum(int(r.get("total_tokens", 0) or 0) for r in rows)
    return {
        "passed": passed,
        "total": total,
        "raw_pct": (passed / total * 100.0) if total else 0.0,
        "infra_failures": infra,
        "adj_total": adj_total,
        "adj_pct": (passed / adj_total * 100.0) if adj_total else 0.0,
        "p50": percentile(times, 50),
        "p95": percentile(times, 95),
        "mean": statistics.mean(times) if times else 0.0,
        "tokens": tokens,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--openclaw-dir", required=True, help="Path to pinned OpenClaw checkout")
    ap.add_argument(
        "--openclaw-cmd",
        required=True,
        help='Command template with {prompt_file}, {prompt}, {workspace}',
    )
    ap.add_argument("--model", default="", help="Model filter passed to run_evals.py")
    ap.add_argument("--only", nargs="*", default=["01", "02", "03", "26", "29"], help="Task prefixes")
    ap.add_argument("--all", action="store_true", help="Run all tasks in oblivion/evals/tasks/")
    ap.add_argument("--rounds", type=int, default=1, help="Number of independent benchmark rounds")
    ap.add_argument("--timeout", type=int, default=300, help="Seconds per task")
    ap.add_argument(
        "--output",
        default=str(REPO_ROOT / "docs" / "OPENCLAW_BENCHMARK.md"),
        help="Markdown report output path",
    )
    args = ap.parse_args()

    tasks = sorted(p for p in (HERE / "tasks").iterdir() if p.is_dir())
    if not args.all and args.only:
        tasks = [t for t in tasks if any(t.name.startswith(o) for o in args.only)]

    jarvis_sha = git_head(REPO_ROOT)
    openclaw_sha = git_head(pathlib.Path(args.openclaw_dir))

    jarvis_all: list[dict] = []
    oc_all: list[dict] = []
    round_summaries: list[dict] = []

    for r_idx in range(1, max(1, args.rounds) + 1):
        print(f"\n=== Benchmark Round {r_idx}/{args.rounds} ===")
        results_root = HERE / "results"
        before_dirs = {d.name for d in results_root.iterdir() if d.is_dir()} if results_root.is_dir() else set()

        jarvis_cmd = [sys.executable, str(HERE / "run_evals.py"), "--timeout", str(args.timeout)]
        if args.model:
            jarvis_cmd += ["--model", args.model]
        if not args.all and args.only:
            jarvis_cmd += ["--only", *args.only]

        print("Running Jarvis evals:", " ".join(jarvis_cmd))
        subprocess.run(jarvis_cmd, cwd=HERE.parent, check=False)
        j_data = latest_jarvis_results(before_dirs)
        j_rows = j_data.get("tasks", []) if j_data else []
        jarvis_all.extend(j_rows)

        stamp = dt.datetime.now().strftime("%Y%m%d-%H%M%S")
        oc_log_dir = results_root / f"openclaw-{stamp}-r{r_idx}"
        print(f"Running OpenClaw ({openclaw_sha[:12]}) on {len(tasks)} task(s)...")
        oc_rows = [run_openclaw_task(t, args.openclaw_cmd, args.timeout, oc_log_dir) for t in tasks]
        oc_all.extend(oc_rows)

        round_summaries.append({
            "round": r_idx,
            "jarvis": summarize_side(j_rows),
            "openclaw": summarize_side(oc_rows),
            "j_rows": j_rows,
            "oc_rows": oc_rows,
        })

    j_agg = summarize_side(jarvis_all)
    oc_agg = summarize_side(oc_all)

    lines = [
        "# Pinned Jarvis vs OpenClaw Comparative Benchmark (Provisional)",
        "",
        f"- **Jarvis SHA**: `{jarvis_sha}`",
        f"- **OpenClaw SHA**: `{openclaw_sha}`",
        f"- **Rounds**: `{args.rounds}`",
        f"- **Tasks per round**: `{len(tasks)}` ({'all' if args.all else ', '.join(t.name for t in tasks)})",
        f"- **Model Filter**: `{args.model or 'default'}`",
        "",
        "## Aggregate Summary",
        "",
        "| Metric | Jarvis | OpenClaw |",
        "|---|---|---|",
        f"| Raw Pass Rate | {j_agg['passed']}/{j_agg['total']} ({j_agg['raw_pct']:.1f}%) | {oc_agg['passed']}/{oc_agg['total']} ({oc_agg['raw_pct']:.1f}%) |",
        f"| Infra-Adjusted Pass Rate | {j_agg['passed']}/{j_agg['adj_total']} ({j_agg['adj_pct']:.1f}%) | {oc_agg['passed']}/{oc_agg['adj_total']} ({oc_agg['adj_pct']:.1f}%) |",
        f"| Infra / API Failures | {j_agg['infra_failures']} | {oc_agg['infra_failures']} |",
        f"| Latency p50 / p95 | {j_agg['p50']:.2f}s / {j_agg['p95']:.2f}s | {oc_agg['p50']:.2f}s / {oc_agg['p95']:.2f}s |",
        f"| Mean Latency | {j_agg['mean']:.2f}s | {oc_agg['mean']:.2f}s |",
        f"| Total Tokens (reported) | N/A | {oc_agg['tokens']:,} |",
        "",
    ]

    for rs in round_summaries:
        lines.append(f"## Round {rs['round']}")
        lines.append("")
        lines.append("| Task | Jarvis Passed | Jarvis (s) | Jarvis Infra Fail | OpenClaw Passed | OpenClaw (s) | OpenClaw Infra Fail |")
        lines.append("|---|---|---|---|---|---|---|")
        j_by_task = {r["task"]: r for r in rs["j_rows"]}
        for oc in rs["oc_rows"]:
            jr = j_by_task.get(oc["task"], {})
            lines.append(
                f"| {oc['task']} | {jr.get('passed', False)} | {jr.get('seconds', 0.0):.2f} | {jr.get('infra_failure', False)} "
                f"| {oc['passed']} | {oc['seconds']:.2f} | {oc['infra_failure']} |"
            )
        lines.append("")

    out_path = pathlib.Path(args.output)
    out_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print("Wrote benchmark report:", out_path)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
