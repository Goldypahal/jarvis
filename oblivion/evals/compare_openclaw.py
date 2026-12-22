"""Pinned Jarvis vs OpenClaw comparative benchmark runner (Section 12).

Runs the same task subset from `oblivion/evals/tasks/` against both Jarvis
(`oblivion`) and an external pinned OpenClaw checkout, grading both with the
same `hidden/test_hidden.py` assertions and emitting a Markdown report.
"""

import argparse
import pathlib
import shlex
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

HERE = pathlib.Path(__file__).resolve().parent
REPO_ROOT = HERE.parent.parent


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


def run_openclaw_task(
    task: pathlib.Path,
    cmd_template: str,
    timeout: int,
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
    try:
        proc = subprocess.run(
            parts,
            cwd=work,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout,
        )
        code = proc.returncode
    except subprocess.TimeoutExpired:
        timed_out = True
        code = -1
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
    shutil.rmtree(work, ignore_errors=True)
    return {"task": task.name, "passed": passed, "seconds": seconds, "timed_out": timed_out}


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--openclaw-dir", required=True, help="Path to pinned OpenClaw checkout")
    ap.add_argument(
        "--openclaw-cmd",
        required=True,
        help='Command template with {prompt} and {workspace}, e.g. \'node D:\\openclaw-bench-2\\openclaw.mjs --prompt "{prompt}"\'',
    )
    ap.add_argument("--model", default="", help="Model filter passed to run_evals.py")
    ap.add_argument("--only", nargs="*", default=["01", "02", "03", "26", "29"], help="Task prefixes")
    ap.add_argument("--timeout", type=int, default=300, help="Seconds per task")
    ap.add_argument(
        "--output",
        default=str(REPO_ROOT / "docs" / "OPENCLAW_BENCHMARK.md"),
        help="Markdown report output path",
    )
    args = ap.parse_args()

    tasks = sorted(p for p in (HERE / "tasks").iterdir() if p.is_dir())
    if args.only:
        tasks = [t for t in tasks if any(t.name.startswith(o) for o in args.only)]

    jarvis_sha = git_head(REPO_ROOT)
    openclaw_sha = git_head(pathlib.Path(args.openclaw_dir))

    jarvis_cmd = [sys.executable, str(HERE / "run_evals.py"), "--timeout", str(args.timeout)]
    if args.model:
        jarvis_cmd += ["--model", args.model]
    if args.only:
        jarvis_cmd += ["--only", *args.only]

    print("Running Jarvis evals:", " ".join(jarvis_cmd))
    subprocess.run(jarvis_cmd, cwd=HERE.parent, check=False)

    print(f"Running OpenClaw ({openclaw_sha[:12]}) on {len(tasks)} task(s)...")
    oc_results = [run_openclaw_task(t, args.openclaw_cmd, args.timeout) for t in tasks]
    oc_passed = sum(1 for r in oc_results if r["passed"])
    oc_times = [r["seconds"] for r in oc_results]

    lines = [
        "# Pinned Jarvis vs OpenClaw Comparative Benchmark",
        "",
        f"- **Jarvis SHA**: `{jarvis_sha}`",
        f"- **OpenClaw SHA**: `{openclaw_sha}`",
        f"- **Tasks**: `{', '.join(t.name for t in tasks)}`",
        f"- **Model Filter**: `{args.model or 'default'}`",
        "",
        "## OpenClaw Results",
        f"- **Pass Rate**: {oc_passed}/{len(oc_results)}",
        f"- **Latency p50 / p95**: {percentile(oc_times, 50):.2f}s / {percentile(oc_times, 95):.2f}s",
        f"- **Mean Latency**: {statistics.mean(oc_times) if oc_times else 0.0:.2f}s",
        "",
        "| Task | Passed | Seconds | Timed Out |",
        "|---|---|---|---|",
    ]
    for r in oc_results:
        lines.append(f"| {r['task']} | {r['passed']} | {r['seconds']:.2f} | {r['timed_out']} |")

    out_path = pathlib.Path(args.output)
    out_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print("Wrote benchmark report:", out_path)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
