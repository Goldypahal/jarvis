"""Oblivion eval runner (SRS section 9).

Each task in evals/tasks/<id>/ has:
  prompt.txt   what the agent is asked to do
  workspace/   the starting project, copied to a temp folder
  hidden/      tests copied in AFTER the agent finishes (it never sees them)

A task passes when `pytest hidden/test_hidden.py` passes in the agent's folder.

Usage (from the oblivion folder):
  python evals/run_evals.py                      # all tasks, release binary
  python evals/run_evals.py --model groq         # only Groq models
  python evals/run_evals.py --only 01 07         # tasks whose id starts with 01 or 07
"""

import argparse
import ast
import datetime as dt
import http.server
import json
import os
import pathlib
import re
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time

HERE = pathlib.Path(__file__).resolve().parent
EXE = "oblivion.exe" if os.name == "nt" else "oblivion"
ANSI = re.compile(r"\x1b\[[0-9;]*m")


def active_oblivion_home() -> pathlib.Path:
    env_home = os.environ.get("OBLIVION_HOME")
    if env_home:
        return pathlib.Path(env_home)
    return pathlib.Path.home() / ".oblivion"


def ensure_eval_config(binary: str, home_dir: pathlib.Path, source_home: pathlib.Path | None = None) -> pathlib.Path:
    """Ensure `oblivion.toml` exists in `home_dir` by copying `source_home` or running `--init`."""
    home_dir.mkdir(parents=True, exist_ok=True)
    cfg_path = home_dir / "oblivion.toml"
    if cfg_path.is_file():
        return cfg_path
    src_home = source_home or active_oblivion_home()
    src_cfg = src_home / "oblivion.toml"
    if src_cfg.is_file() and src_cfg.resolve() != cfg_path.resolve():
        shutil.copy2(src_cfg, cfg_path)
        return cfg_path
    init_proc = subprocess.run(
        [binary, "--config", str(cfg_path), "--init"],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if init_proc.returncode != 0 and not cfg_path.is_file():
        raise RuntimeError(
            f"Failed to initialize {cfg_path} via `{binary} --init`: {init_proc.stdout}{init_proc.stderr}"
        )
    return cfg_path


def start_local_sites_server(port: int = 8765):
    sites_dir = HERE / "sites"
    if not sites_dir.is_dir():
        return None
    class QuietHandler(http.server.SimpleHTTPRequestHandler):
        def __init__(self, *args, **kwargs):
            super().__init__(*args, directory=str(sites_dir), **kwargs)
        def log_message(self, format, *args):
            pass
    try:
        server = http.server.ThreadingHTTPServer(("127.0.0.1", port), QuietHandler)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        return server
    except Exception as e:
        print(f"Note: local test site server not started on port {port}: {e}")
        return None


def init_eval_db(db_path: pathlib.Path, seed_file: pathlib.Path | None = None):
    db_path.parent.mkdir(parents=True, exist_ok=True)
    con = sqlite3.connect(db_path)
    con.execute("CREATE TABLE IF NOT EXISTS sessions (id TEXT PRIMARY KEY, created TEXT, updated TEXT, workspace TEXT, title TEXT, messages TEXT);")
    con.execute("CREATE TABLE IF NOT EXISTS usage (day TEXT, target TEXT, requests INTEGER, prompt_tokens INTEGER, completion_tokens INTEGER, PRIMARY KEY (day, target));")
    con.execute("CREATE TABLE IF NOT EXISTS memories (id INTEGER PRIMARY KEY AUTOINCREMENT, mem_type TEXT NOT NULL, text TEXT NOT NULL, source_session TEXT, project TEXT, created TEXT NOT NULL, last_used TEXT NOT NULL, importance INTEGER NOT NULL DEFAULT 3);")
    con.execute("CREATE VIRTUAL TABLE IF NOT EXISTS memories_fts USING fts5(text, content=memories, content_rowid=id);")
    con.execute("CREATE TRIGGER IF NOT EXISTS memories_ai AFTER INSERT ON memories BEGIN INSERT INTO memories_fts(rowid, text) VALUES (new.id, new.text); END;")
    con.execute("CREATE TRIGGER IF NOT EXISTS memories_ad AFTER DELETE ON memories BEGIN INSERT INTO memories_fts(memories_fts, rowid, text) VALUES('delete', old.id, old.text); END;")
    con.execute("CREATE TRIGGER IF NOT EXISTS memories_au AFTER UPDATE ON memories BEGIN INSERT INTO memories_fts(memories_fts, rowid, text) VALUES('delete', old.id, old.text); INSERT INTO memories_fts(rowid, text) VALUES (new.id, new.text); END;")
    con.execute("CREATE TABLE IF NOT EXISTS memory_embeddings (memory_id INTEGER PRIMARY KEY REFERENCES memories(id) ON DELETE CASCADE, model TEXT NOT NULL, dimensions INTEGER NOT NULL, embedding BLOB NOT NULL, created TEXT NOT NULL);")
    con.execute("CREATE TABLE IF NOT EXISTS scheduled_tasks (id TEXT PRIMARY KEY, name TEXT NOT NULL, prompt TEXT NOT NULL, schedule TEXT NOT NULL, is_recurring INTEGER NOT NULL DEFAULT 1, next_run TEXT, workspace TEXT, enabled INTEGER NOT NULL DEFAULT 1, last_run TEXT, last_outcome TEXT, last_error TEXT, last_session TEXT, created_at TEXT NOT NULL, updated_at TEXT NOT NULL);")
    con.execute("CREATE TABLE IF NOT EXISTS pending_approvals (id TEXT PRIMARY KEY, task_id TEXT, session_id TEXT NOT NULL, tool_name TEXT NOT NULL, summary TEXT NOT NULL, risk TEXT NOT NULL DEFAULT 'ask', status TEXT NOT NULL DEFAULT 'pending', created_at TEXT NOT NULL, resolved_at TEXT);")
    con.execute("CREATE TABLE IF NOT EXISTS notifications (id TEXT PRIMARY KEY, title TEXT NOT NULL, body TEXT NOT NULL, kind TEXT NOT NULL, task_id TEXT, session_id TEXT, approval_id TEXT, read INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL);")
    con.execute("CREATE TABLE IF NOT EXISTS document_collections (id TEXT PRIMARY KEY, name TEXT NOT NULL, folder_path TEXT NOT NULL, created_at TEXT NOT NULL, last_indexed_at TEXT, file_count INTEGER NOT NULL DEFAULT 0, chunk_count INTEGER NOT NULL DEFAULT 0, status TEXT NOT NULL DEFAULT 'idle');")
    con.execute("CREATE TABLE IF NOT EXISTS indexed_documents (id TEXT PRIMARY KEY, collection_id TEXT NOT NULL REFERENCES document_collections(id) ON DELETE CASCADE, file_path TEXT NOT NULL, file_name TEXT NOT NULL, file_type TEXT NOT NULL, file_size INTEGER NOT NULL, mtime INTEGER NOT NULL, hash TEXT NOT NULL, indexed_at TEXT NOT NULL, page_count INTEGER NOT NULL DEFAULT 1, chunk_count INTEGER NOT NULL DEFAULT 0, UNIQUE(collection_id, file_path));")
    con.execute("CREATE TABLE IF NOT EXISTS document_chunks (rowid_num INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT NOT NULL UNIQUE, document_id TEXT NOT NULL REFERENCES indexed_documents(id) ON DELETE CASCADE, collection_id TEXT NOT NULL REFERENCES document_collections(id) ON DELETE CASCADE, file_path TEXT NOT NULL, file_name TEXT NOT NULL, chunk_index INTEGER NOT NULL, page_number INTEGER, section TEXT, content TEXT NOT NULL, token_count INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL);")
    con.execute("CREATE VIRTUAL TABLE IF NOT EXISTS document_chunks_fts USING fts5(content, file_name, section, content='document_chunks', content_rowid='rowid_num');")
    con.execute("CREATE TRIGGER IF NOT EXISTS doc_chunks_ai AFTER INSERT ON document_chunks BEGIN INSERT INTO document_chunks_fts(rowid, content, file_name, section) VALUES (new.rowid_num, new.content, new.file_name, new.section); END;")
    con.execute("CREATE TRIGGER IF NOT EXISTS doc_chunks_ad AFTER DELETE ON document_chunks BEGIN INSERT INTO document_chunks_fts(document_chunks_fts, rowid, content, file_name, section) VALUES('delete', old.rowid_num, old.content, old.file_name, old.section); END;")
    con.execute("CREATE TRIGGER IF NOT EXISTS doc_chunks_au AFTER UPDATE ON document_chunks BEGIN INSERT INTO document_chunks_fts(document_chunks_fts, rowid, content, file_name, section) VALUES('delete', old.rowid_num, old.content, old.file_name, old.section); INSERT INTO document_chunks_fts(rowid, content, file_name, section) VALUES (new.rowid_num, new.content, new.file_name, new.section); END;")
    con.execute("PRAGMA user_version = 7;")
    if seed_file and seed_file.is_file():
        con.executescript(seed_file.read_text(encoding="utf-8"))
    con.commit()
    con.close()


def run_task(task: pathlib.Path, binary: str, model: str | None, timeout: int, logs: pathlib.Path, small_model: bool = False) -> dict:
    work = pathlib.Path(tempfile.mkdtemp(prefix=f"obl-eval-{task.name}-"))
    workspace_dir = task / "workspace"
    if workspace_dir.is_dir():
        shutil.copytree(
            workspace_dir,
            work,
            dirs_exist_ok=True,
            ignore=shutil.ignore_patterns(".gitkeep"),
        )
    prompt = (task / "prompt.txt").read_text(encoding="utf-8").strip()
    flags_file = task / "flags.txt"
    if flags_file.exists():
        flags = flags_file.read_text(encoding="utf-8").strip().split()
    else:
        flags = ["--yes"]
    cmd = [binary, "-C", str(work)] + flags
    if model:
        cmd += ["--model", model]
    if small_model:
        cmd.append("--small-model")
    cmd.append(prompt)

    env = dict(os.environ)
    task_seed = task / "seed.sql"
    task_home = task / "home"
    eval_home = None
    if task_seed.is_file() or task_home.is_dir():
        eval_home = pathlib.Path(tempfile.mkdtemp(prefix=f"obl-home-{task.name}-"))
        if task_home.is_dir():
            shutil.copytree(
                task_home,
                eval_home,
                dirs_exist_ok=True,
                ignore=shutil.ignore_patterns(".gitkeep"),
            )
        if task_seed.is_file():
            init_eval_db(eval_home / "oblivion.db", task_seed)
        ensure_eval_config(binary, eval_home)
        env["OBLIVION_HOME"] = str(eval_home)

    start = time.time()
    try:
        agent = subprocess.run(
            cmd,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout,
            env=env,
        )
        agent_out, agent_code, timed_out = agent.stdout + agent.stderr, agent.returncode, False
    except subprocess.TimeoutExpired as e:
        agent_out = (e.stdout or "") if isinstance(e.stdout, str) else ""
        agent_code, timed_out = None, True
    seconds = round(time.time() - start, 1)
    agent_out = ANSI.sub("", agent_out)

    # Hidden tests go in only now, overwriting anything the agent wrote with the same name.
    shutil.copytree(task / "hidden", work, dirs_exist_ok=True)
    check = subprocess.run(
        [sys.executable, "-m", "pytest", "-q", "-p", "no:cacheprovider", "test_hidden.py"],
        cwd=work, capture_output=True, text=True, encoding="utf-8", errors="replace",
    )
    passed = check.returncode == 0 and not timed_out

    log = logs / f"{task.name}.log"
    log.write_text(
        f"$ {' '.join(cmd)}\n\n--- agent (exit {agent_code}, {seconds}s{', TIMED OUT' if timed_out else ''}) ---\n"
        f"{agent_out}\n--- hidden tests ---\n{check.stdout}{check.stderr}",
        encoding="utf-8",
    )
    shutil.rmtree(work, ignore_errors=True)
    if eval_home:
        shutil.rmtree(eval_home, ignore_errors=True)
    steps = next((ln for ln in agent_out.splitlines() if "step(s)" in ln), "").strip()
    return {"task": task.name, "passed": passed, "seconds": seconds, "timed_out": timed_out, "summary": steps}


def check_tasks_only(tasks: list[pathlib.Path], binary: str) -> int:
    """Validate binary readiness and structural integrity of all eval tasks without calling models."""
    ver = subprocess.run([binary, "--version"], capture_output=True, text=True, encoding="utf-8", errors="replace")
    if ver.returncode != 0:
        print(f"Oblivion binary check failed: {ver.stdout}{ver.stderr}")
        return 2

    errors = []
    for task in tasks:
        prompt_file = task / "prompt.txt"
        hidden_test = task / "hidden" / "test_hidden.py"
        if not prompt_file.is_file() or not prompt_file.read_text(encoding="utf-8").strip():
            errors.append(f"{task.name}: missing or empty prompt.txt")
        if not hidden_test.is_file():
            errors.append(f"{task.name}: missing hidden/test_hidden.py")
        else:
            try:
                ast.parse(hidden_test.read_text(encoding="utf-8"), filename=str(hidden_test))
            except SyntaxError as exc:
                errors.append(f"{task.name}: syntax error in hidden/test_hidden.py: {exc}")
        seed_file = task / "seed.sql"
        if seed_file.is_file():
            tmp_db_dir = pathlib.Path(tempfile.mkdtemp(prefix=f"obl-check-{task.name}-"))
            try:
                init_eval_db(tmp_db_dir / "oblivion.db", seed_file)
            except Exception as exc:
                errors.append(f"{task.name}: seed.sql failed: {exc}")
            finally:
                shutil.rmtree(tmp_db_dir, ignore_errors=True)

    if errors:
        for err in errors:
            print(f"ERROR: {err}")
        return 1

    print(f"Check-only passed: {len(tasks)}/{len(tasks)} tasks valid ({ver.stdout.strip()}).")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--oblivion", default=str(HERE.parent / "target" / "release" / EXE))
    ap.add_argument("--model", help="only use models whose label contains this text")
    ap.add_argument("--small-model", action="store_true", help="enable small-model mode (short prompt, core tools, strict repair)")
    ap.add_argument("--only", nargs="*", default=[], help="task id prefixes to run")
    ap.add_argument("--timeout", type=int, default=300, help="seconds per task")
    ap.add_argument("--nightly", action="store_true", help="enable nightly mode with automated badge and report generation")
    ap.add_argument("--check-only", action="store_true", help="validate binary and task structure without calling LLM providers")
    a = ap.parse_args()

    if not pathlib.Path(a.oblivion).exists():
        print(f"Oblivion binary not found at {a.oblivion}. Run `cargo build --release` first.")
        return 2
    tasks = sorted(p for p in (HERE / "tasks").iterdir() if p.is_dir())
    if a.only:
        tasks = [t for t in tasks if any(t.name.startswith(o) for o in a.only)]

    if a.check_only:
        return check_tasks_only(tasks, a.oblivion)

    ensure_eval_config(a.oblivion, active_oblivion_home())
    models_check = subprocess.run(
        [a.oblivion, "--models"],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    models_out = ANSI.sub("", models_check.stdout + models_check.stderr)
    has_usable = " today" in models_out or "✓" in models_out or "no key needed" in models_out
    if models_check.returncode != 0 or not has_usable:
        print("Preflight failed: no usable LLM models configured for evals.")
        print(models_out.strip())
        print("Set at least one provider API key (e.g. GROQ_API_KEY, OPENROUTER_API_KEY, GEMINI_API_KEY) or enable Ollama in oblivion.toml.")
        return 2

    stamp = dt.datetime.now().strftime("%Y%m%d-%H%M%S")
    out_dir = HERE / "results" / stamp
    out_dir.mkdir(parents=True, exist_ok=True)

    server = start_local_sites_server()
    results = []
    try:
        for t in tasks:
            print(f"  {t.name:22} ", end="", flush=True)
            r = run_task(t, a.oblivion, a.model, a.timeout, out_dir, small_model=a.small_model)
            results.append(r)
            status = "PASS" if r["passed"] else ("TIMEOUT" if r["timed_out"] else "FAIL")
            print(f"{status:8} {r['seconds']:>6}s  {r['summary']}")
    finally:
        if server:
            server.shutdown()

    passed = sum(r["passed"] for r in results)
    total = len(results)
    rate = (passed / total * 100.0) if total > 0 else 0.0
    print(f"\n{passed}/{total} passed ({rate:.1f}%)  ·  logs: {out_dir}")

    # Record individual run results
    run_record = {
        "when": stamp,
        "model": a.model or "default",
        "small_model_mode": a.small_model,
        "passed": passed,
        "total": total,
        "pass_rate_pct": round(rate, 1),
        "tasks": results,
    }
    (out_dir / "results.json").write_text(json.dumps(run_record, indent=2), encoding="utf-8")

    # Update cumulative pass rates matrix
    pass_rates_file = HERE / "results" / "pass_rates.json"
    matrix = {}
    if pass_rates_file.is_file():
        try:
            matrix = json.loads(pass_rates_file.read_text(encoding="utf-8"))
        except Exception:
            matrix = {}

    model_key = a.model or "default"
    if a.small_model:
        model_key += " [small-model]"

    model_entry = matrix.get(model_key, {"history": []})
    model_entry["latest_pass_rate"] = round(rate, 1)
    model_entry["passed"] = passed
    model_entry["total"] = total
    model_entry["small_model_mode"] = a.small_model
    model_entry["last_run"] = dt.datetime.now().isoformat()
    model_entry["history"].append({
        "timestamp": stamp,
        "passed": passed,
        "total": total,
        "pass_rate": round(rate, 1),
    })
    # Keep latest 20 runs in history
    model_entry["history"] = model_entry["history"][-20:]
    matrix[model_key] = model_entry

    pass_rates_file.write_text(json.dumps(matrix, indent=2), encoding="utf-8")
    print(f"Updated model pass rate matrix in {pass_rates_file}")

    # Generate Shields.io endpoint badge JSON & Markdown badge
    badge_data = {
        "schemaVersion": 1,
        "label": "evals",
        "message": f"{passed}/{total} passing ({rate:.0f}%)",
        "color": "brightgreen" if rate >= 85.0 else ("yellow" if rate >= 70.0 else "red"),
    }
    badge_file = HERE / "results" / "badge.json"
    badge_file.write_text(json.dumps(badge_data, indent=2), encoding="utf-8")

    badge_md_file = HERE / "results" / "badge.md"
    badge_md_file.write_text(
        f"[![Nightly Evals](https://img.shields.io/badge/evals-{passed}%2F{total}%20passing-{badge_data['color']})](oblivion/evals)\n",
        encoding="utf-8",
    )
    if a.nightly:
        print(f"Nightly eval badge written: {badge_file} -> {badge_data['message']}")

    return 0 if passed == len(results) else 1


if __name__ == "__main__":
    sys.exit(main())
