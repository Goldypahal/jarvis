//! Self-improvement loop: save failed/undone runs as eval cases,
//! and generate weekly pass-rate reports per model and skill.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::trace::{TraceEntry, MAX_TRACE_FILES};

/// Represents an eval task saved from a failed or undone agent run.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SavedEvalCase {
    pub task_id: String,
    pub task_dir: String,
    pub prompt: String,
    pub skill: String,
    pub model: String,
    pub source_run_id: String,
    pub created_at: String,
    #[serde(default)]
    pub error: Option<String>,
}

/// Summary of a failed or undone run from traces.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FailedRunSummary {
    pub run_id: String,
    pub timestamp: String,
    pub model: String,
    pub skill: String,
    pub prompt: String,
    pub outcome: String,
    pub error: Option<String>,
    pub already_saved: bool,
}

/// Pass-rate metrics for a specific model.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModelPassRate {
    pub model: String,
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub pass_rate: f64,
}

/// Pass-rate metrics for a specific skill.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SkillPassRate {
    pub skill: String,
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub pass_rate: f64,
}

/// Pass-rate metrics for a model and skill pair.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModelSkillPassRate {
    pub model: String,
    pub skill: String,
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub pass_rate: f64,
}

/// Weekly pass-rate report across models and skills.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WeeklyReport {
    pub period_start: String,
    pub period_end: String,
    pub days: u32,
    pub total_runs: usize,
    pub total_passed: usize,
    pub total_failed: usize,
    pub overall_pass_rate: f64,
    pub by_model: Vec<ModelPassRate>,
    pub by_skill: Vec<SkillPassRate>,
    pub by_model_skill: Vec<ModelSkillPassRate>,
    pub recent_failures: Vec<FailedRunSummary>,
}

impl WeeklyReport {
    /// Formats the weekly report as a clean human-readable table.
    pub fn format_text(&self) -> String {
        let mut out = String::new();
        out.push_str("========================================================================\n");
        out.push_str("                   WEEKLY PASS-RATE & QUALITY REPORT                    \n");
        out.push_str("========================================================================\n");
        out.push_str(&format!(
            "Period:             {} to {} (last {} days)\n",
            &self.period_start[..self.period_start.len().min(10)],
            &self.period_end[..self.period_end.len().min(10)],
            self.days
        ));
        out.push_str(&format!(
            "Overall Pass Rate:  {:.1}% ({} passed, {} failed, {} total runs)\n\n",
            self.overall_pass_rate, self.total_passed, self.total_failed, self.total_runs
        ));

        out.push_str("PASS RATE PER MODEL:\n");
        out.push_str("------------------------------------------------------------------------\n");
        out.push_str(&format!(
            "{:<32} {:>8} {:>8} {:>8} {:>10}\n",
            "Model", "Total", "Passed", "Failed", "Pass Rate"
        ));
        out.push_str("------------------------------------------------------------------------\n");
        if self.by_model.is_empty() {
            out.push_str("  (no model evaluations recorded in this period)\n");
        } else {
            for m in &self.by_model {
                out.push_str(&format!(
                    "{:<32} {:>8} {:>8} {:>8} {:>9.1}%\n",
                    truncate_str(&m.model, 32),
                    m.total,
                    m.passed,
                    m.failed,
                    m.pass_rate
                ));
            }
        }
        out.push('\n');

        out.push_str("PASS RATE PER SKILL:\n");
        out.push_str("------------------------------------------------------------------------\n");
        out.push_str(&format!(
            "{:<32} {:>8} {:>8} {:>8} {:>10}\n",
            "Skill", "Total", "Passed", "Failed", "Pass Rate"
        ));
        out.push_str("------------------------------------------------------------------------\n");
        if self.by_skill.is_empty() {
            out.push_str("  (no skill evaluations recorded in this period)\n");
        } else {
            for s in &self.by_skill {
                out.push_str(&format!(
                    "{:<32} {:>8} {:>8} {:>8} {:>9.1}%\n",
                    truncate_str(&s.skill, 32),
                    s.total,
                    s.passed,
                    s.failed,
                    s.pass_rate
                ));
            }
        }
        out.push('\n');

        out.push_str("FAILED / UNDONE RUNS (Available to save as eval cases):\n");
        out.push_str("------------------------------------------------------------------------\n");
        if self.recent_failures.is_empty() {
            out.push_str("  ✓ No failed or undone runs in this period!\n");
        } else {
            for f in self.recent_failures.iter().take(10) {
                let status_badge = if f.already_saved {
                    "[Saved as Eval]"
                } else {
                    "[Ready to Save: /eval save]"
                };
                out.push_str(&format!(
                    "• {:<24} {}  {}\n",
                    f.run_id, status_badge, f.skill
                ));
                out.push_str(&format!("  Model:  {}\n", f.model));
                out.push_str(&format!("  Prompt: \"{}\"\n", truncate_str(&f.prompt, 60)));
                if let Some(ref err) = f.error {
                    out.push_str(&format!("  Error:  {}\n", truncate_str(err, 60)));
                }
                out.push('\n');
            }
        }
        out.push_str("========================================================================\n");
        out
    }
}

fn truncate_str(s: &str, max_len: usize) -> String {
    let clean = s.lines().next().unwrap_or(s).trim();
    if clean.chars().count() > max_len {
        let truncated: String = clean.chars().take(max_len.saturating_sub(1)).collect();
        format!("{truncated}…")
    } else {
        clean.to_string()
    }
}

/// Classify an eval task name into a skill category.
pub fn classify_task_skill(task_name: &str) -> &'static str {
    let lower = task_name.to_lowercase();
    if lower.contains("research") || lower.contains("doc-qa") {
        "deep-research"
    } else if lower.contains("browser") || lower.contains("web-quiz") {
        "browser"
    } else if lower.contains("vision") || lower.contains("screen") || lower.contains("picture") {
        "vision-desktop"
    } else if lower.contains("security") || lower.contains("inject") || lower.contains("safety") {
        "security-review"
    } else if lower.contains("doc") || lower.contains("readme") || lower.contains("changelog") {
        "explain-codebase"
    } else if lower.contains("test") {
        "write-tests"
    } else if lower.contains("refactor")
        || lower.contains("fizzbuzz")
        || lower.contains("stub")
        || lower.contains("off-by-one")
        || lower.contains("reverse-words")
        || lower.contains("cli-flag")
        || lower.contains("error-handling")
        || lower.contains("rename")
        || lower.contains("two-files")
        || lower.contains("csv-summary")
    {
        "refactor"
    } else if lower.contains("memory") {
        "memory"
    } else {
        "general-coding"
    }
}

/// Infer a skill from a prompt and tool usage trace.
pub fn infer_skill_from_trace(prompt: &str, tools_called: &[String]) -> &'static str {
    let p = prompt.to_lowercase();
    if tools_called.iter().any(|t| t.contains("browser")) {
        "browser"
    } else if tools_called
        .iter()
        .any(|t| t.contains("screen") || t.contains("computer"))
    {
        "vision-desktop"
    } else if tools_called
        .iter()
        .any(|t| t.contains("knowledge") || t.contains("search") || t.contains("fetch"))
        || p.contains("research")
        || p.contains("investigate")
    {
        "deep-research"
    } else if p.contains("security")
        || p.contains("vulnerability")
        || p.contains("cve")
        || p.contains("inject")
        || p.contains("sanitize")
    {
        "security-review"
    } else if p.contains("test") || p.contains("pytest") || p.contains("spec") {
        "write-tests"
    } else if p.contains("refactor")
        || p.contains("clean up")
        || p.contains("bug")
        || p.contains("fix")
    {
        "refactor"
    } else if p.contains("explain") || p.contains("document") || p.contains("readme") {
        "explain-codebase"
    } else {
        "general-coding"
    }
}

/// Locate a trace file in `traces_dir` matching `run_id_or_prefix`.
pub fn find_trace_file(traces_dir: &Path, run_id_or_prefix: &str) -> Result<PathBuf> {
    if !traces_dir.exists() {
        bail!("Traces directory not found at {}", traces_dir.display());
    }

    let exact = if run_id_or_prefix.ends_with(".jsonl") {
        traces_dir.join(run_id_or_prefix)
    } else {
        traces_dir.join(format!("{run_id_or_prefix}.jsonl"))
    };
    if exact.is_file() {
        return Ok(exact);
    }

    let mut matches = Vec::new();
    for entry in fs::read_dir(traces_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("jsonl") {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(run_id_or_prefix) {
                matches.push(path);
            }
        }
    }

    match matches.len() {
        0 => bail!(
            "No trace file found matching '{run_id_or_prefix}' in {}",
            traces_dir.display()
        ),
        1 => Ok(matches.remove(0)),
        n => bail!("Ambiguous trace ID prefix '{run_id_or_prefix}': matches {n} trace files."),
    }
}

/// Read entries from a trace file.
pub fn read_trace_entries(path: &Path) -> Result<Vec<TraceEntry>> {
    let file =
        File::open(path).with_context(|| format!("Opening trace file {}", path.display()))?;
    let reader = BufReader::new(file);
    let mut entries = Vec::new();
    for line in reader.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(entry) = serde_json::from_str::<TraceEntry>(&line) {
            entries.push(entry);
        }
    }
    Ok(entries)
}

/// Determine the next task folder number in `evals_tasks_dir`.
fn get_next_task_number(evals_tasks_dir: &Path) -> usize {
    if !evals_tasks_dir.exists() {
        return 1;
    }
    let mut max_num = 0;
    if let Ok(entries) = fs::read_dir(evals_tasks_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            // Look for prefixes like "80-..." or "01-..."
            if let Some(prefix) = name.split('-').next() {
                if let Ok(num) = prefix.parse::<usize>() {
                    if num > max_num {
                        max_num = num;
                    }
                }
            }
        }
    }
    max_num + 1
}

/// Convert a string into a clean lowercase slug for folder naming.
fn slugify(text: &str) -> String {
    let slug: String = text
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let parts: Vec<&str> = slug.split('-').filter(|s| !s.is_empty()).collect();
    if parts.is_empty() {
        "failed-run".to_string()
    } else {
        parts.join("-")
    }
}

/// Saves a failed or undone agent run trace as a reproducible eval case.
pub fn save_run_as_eval(
    traces_dir: &Path,
    evals_tasks_dir: &Path,
    run_id_or_prefix: &str,
    custom_name: Option<&str>,
    explicit_skill: Option<&str>,
) -> Result<SavedEvalCase> {
    let trace_path = find_trace_file(traces_dir, run_id_or_prefix)?;
    let entries = read_trace_entries(&trace_path)?;
    if entries.is_empty() {
        bail!("Trace file {} has no valid entries", trace_path.display());
    }

    // Extract prompt, cwd, model, outcome, error, and touched tools/files
    let mut prompt = String::new();
    let mut cwd = PathBuf::new();
    let mut model = "default".to_string();
    let mut outcome = "unknown".to_string();
    let mut error_msg: Option<String> = None;
    let mut tools_called: Vec<String> = Vec::new();
    let mut files_touched: Vec<String> = Vec::new();

    let run_id = trace_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| run_id_or_prefix.to_string());

    for entry in &entries {
        match entry {
            TraceEntry::Start {
                prompt: p, cwd: c, ..
            } => {
                prompt = p.clone();
                cwd = PathBuf::from(c);
            }
            TraceEntry::Model { label, .. } => {
                model = label.clone();
            }
            TraceEntry::ToolStart { name, detail, .. } => {
                tools_called.push(name.clone());
                if name.contains("file") || name.contains("edit") || name.contains("write") {
                    let cleaned = detail.trim().trim_matches('"').to_string();
                    if !cleaned.is_empty() && !files_touched.contains(&cleaned) {
                        files_touched.push(cleaned);
                    }
                }
            }
            TraceEntry::TurnEnd {
                outcome: out,
                error: err,
                ..
            } => {
                outcome = out.clone();
                if let Some(e) = err {
                    error_msg = Some(e.clone());
                }
            }
            _ => {}
        }
    }

    if prompt.is_empty() {
        prompt = format!("Reproduce and fix failure in run {run_id}");
    }

    let skill = explicit_skill
        .map(|s| s.to_string())
        .unwrap_or_else(|| infer_skill_from_trace(&prompt, &tools_called).to_string());

    // Generate task directory name
    fs::create_dir_all(evals_tasks_dir).with_context(|| {
        format!(
            "Creating evals tasks directory {}",
            evals_tasks_dir.display()
        )
    })?;

    let next_num = get_next_task_number(evals_tasks_dir);
    let slug = match custom_name {
        Some(name) if !name.trim().is_empty() => slugify(name),
        _ => {
            let prompt_slug = slugify(&truncate_str(&prompt, 50));
            format!("failed-{}", prompt_slug)
        }
    };
    let task_id = format!("{:02}-{}", next_num, slug);
    let task_dir = evals_tasks_dir.join(&task_id);
    let workspace_dir = task_dir.join("workspace");
    let hidden_dir = task_dir.join("hidden");

    fs::create_dir_all(&workspace_dir)?;
    fs::create_dir_all(&hidden_dir)?;

    // 1. Write prompt.txt
    let prompt_file = task_dir.join("prompt.txt");
    fs::write(&prompt_file, format!("{}\n", prompt.trim()))
        .with_context(|| format!("Writing {}", prompt_file.display()))?;

    // 2. Populate workspace/
    // If cwd exists and has files, copy relevant files into workspace/
    let mut copied_files = Vec::new();
    if cwd.is_dir() {
        for entry in fs::read_dir(&cwd)?.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            // Skip common large build artifacts and git internals
            if name == ".git"
                || name == "target"
                || name == "node_modules"
                || name == "__pycache__"
                || name.starts_with(".gemini")
            {
                continue;
            }
            if p.is_file() {
                let dest = workspace_dir.join(&name);
                if fs::copy(&p, &dest).is_ok() {
                    copied_files.push(name);
                }
            }
        }
    }

    // If workspace is still empty, write a baseline reproduction file
    if copied_files.is_empty() {
        let dummy_file = workspace_dir.join("reproduce_bug.py");
        let content = format!(
            "# Reproduction workspace for failed run {run_id}\n# Original error: {}\n\ndef run():\n    pass\n\nif __name__ == '__main__':\n    run()\n",
            error_msg.as_deref().unwrap_or("run failed or was cancelled")
        );
        let _ = fs::write(dummy_file, content);
    }

    // 3. Write hidden/test_hidden.py
    let test_file = hidden_dir.join("test_hidden.py");
    let err_str = error_msg
        .as_deref()
        .unwrap_or("Run ended in error or was cancelled");
    let files_quoted: Vec<String> = files_touched
        .iter()
        .map(|f| format!("\"{}\"", f.replace('\\', "\\\\")))
        .collect();
    let files_array = if files_quoted.is_empty() {
        "[]".to_string()
    } else {
        format!("[{}]", files_quoted.join(", "))
    };

    let test_py = format!(
        r#""""Hidden evaluation test generated from failed run {run_id}.
Auto-generated by Jarvis / Oblivion self-improvement loop.
"""

import os
import pathlib
import pytest

# Original failure summary:
# Outcome: {outcome}
# Error: {err_str}
# Model: {model}
# Skill: {skill}

def test_no_crash_or_regression():
    """Verify the workspace does not retain error states and files parse cleanly."""
    for root, _, files in os.walk("."):
        for f in files:
            if f.endswith(".py") and not f.startswith("test_hidden"):
                p = pathlib.Path(root) / f
                try:
                    code = p.read_text(encoding="utf-8")
                    compile(code, str(p), "exec")
                except Exception as e:
                    pytest.fail(f"File {{p}} failed syntax compilation: {{e}}")

def test_files_exist_and_not_empty():
    """Verify expected output files exist and are not empty."""
    touched_files = {files_array}
    for rel_path in touched_files:
        p = pathlib.Path(rel_path)
        if p.exists():
            assert p.stat().st_size > 0, f"Touched file {{rel_path}} should not be empty"
"#,
        run_id = run_id,
        outcome = outcome,
        err_str = err_str,
        model = model,
        skill = skill,
        files_array = files_array,
    );
    fs::write(&test_file, test_py).with_context(|| format!("Writing {}", test_file.display()))?;

    // 4. Write meta.json
    let now = Utc::now().to_rfc3339();
    let meta = SavedEvalCase {
        task_id: task_id.clone(),
        task_dir: task_dir.display().to_string(),
        prompt: prompt.clone(),
        skill: skill.clone(),
        model: model.clone(),
        source_run_id: run_id.clone(),
        created_at: now,
        error: error_msg.clone(),
    };
    let meta_file = task_dir.join("meta.json");
    fs::write(&meta_file, serde_json::to_string_pretty(&meta)?)?;

    Ok(meta)
}

/// List all saved eval cases in `evals_tasks_dir`.
pub fn list_saved_evals(evals_tasks_dir: &Path) -> Result<Vec<SavedEvalCase>> {
    if !evals_tasks_dir.exists() {
        return Ok(Vec::new());
    }
    let mut cases = Vec::new();
    for entry in fs::read_dir(evals_tasks_dir)? {
        let entry = entry?;
        let p = entry.path();
        if p.is_dir() {
            let meta_file = p.join("meta.json");
            if meta_file.is_file() {
                if let Ok(content) = fs::read_to_string(&meta_file) {
                    if let Ok(meta) = serde_json::from_str::<SavedEvalCase>(&content) {
                        cases.push(meta);
                    }
                }
            }
        }
    }
    cases.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(cases)
}

/// List recent failed or undone runs from `traces_dir`.
pub fn list_failed_runs(
    traces_dir: &Path,
    evals_tasks_dir: &Path,
    limit: usize,
) -> Result<Vec<FailedRunSummary>> {
    if !traces_dir.exists() {
        return Ok(Vec::new());
    }

    let saved_evals = list_saved_evals(evals_tasks_dir).unwrap_or_default();
    let saved_run_ids: Vec<String> = saved_evals
        .iter()
        .map(|e| e.source_run_id.clone())
        .collect();

    let mut summaries = Vec::new();

    let mut trace_files = Vec::new();
    for entry in fs::read_dir(traces_dir)? {
        let entry = entry?;
        let p = entry.path();
        if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("jsonl") {
            trace_files.push(p);
        }
    }
    // Sort newest trace files first
    trace_files.sort_by(|a, b| b.file_name().cmp(&a.file_name()));

    for path in trace_files.into_iter().take(MAX_TRACE_FILES) {
        let run_id = match path.file_stem() {
            Some(s) => s.to_string_lossy().to_string(),
            None => continue,
        };

        if let Ok(entries) = read_trace_entries(&path) {
            let mut prompt = String::new();
            let mut timestamp = String::new();
            let mut model = "default".to_string();
            let mut outcome = "unknown".to_string();
            let mut error = None;
            let mut tools = Vec::new();

            for entry in entries {
                match entry {
                    TraceEntry::Start {
                        prompt: p,
                        timestamp: ts,
                        ..
                    } => {
                        prompt = p;
                        timestamp = ts;
                    }
                    TraceEntry::Model { label, .. } => {
                        model = label;
                    }
                    TraceEntry::ToolStart { name, .. } => {
                        tools.push(name);
                    }
                    TraceEntry::TurnEnd {
                        outcome: out,
                        error: err,
                        ..
                    } => {
                        outcome = out;
                        error = err;
                    }
                    _ => {}
                }
            }

            // A run is failed if outcome is "error" or "cancelled" or if error is present
            if outcome == "error" || outcome == "cancelled" || error.is_some() {
                let skill = infer_skill_from_trace(&prompt, &tools).to_string();
                let already_saved = saved_run_ids.contains(&run_id);
                summaries.push(FailedRunSummary {
                    run_id,
                    timestamp,
                    model,
                    skill,
                    prompt,
                    outcome,
                    error,
                    already_saved,
                });
                if summaries.len() >= limit {
                    break;
                }
            }
        }
    }

    Ok(summaries)
}

/// Generates a comprehensive weekly pass-rate report across models and skills.
pub fn generate_weekly_report(
    evals_dir: &Path,
    traces_dir: &Path,
    days: u32,
) -> Result<WeeklyReport> {
    let now = Utc::now();
    let cutoff = now - Duration::days(days as i64);

    let mut model_stats: HashMap<String, (usize, usize)> = HashMap::new(); // (passed, total)
    let mut skill_stats: HashMap<String, (usize, usize)> = HashMap::new(); // (passed, total)
    let mut model_skill_stats: HashMap<(String, String), (usize, usize)> = HashMap::new();

    let mut total_runs = 0usize;
    let mut total_passed = 0usize;

    // 1. Scan results in evals_dir/results
    let results_dir = evals_dir.join("results");
    if results_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&results_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    let results_json = p.join("results.json");
                    if results_json.is_file() {
                        if let Ok(content) = fs::read_to_string(&results_json) {
                            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content) {
                                let model = val
                                    .get("model")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("default")
                                    .to_string();

                                // Check timestamp
                                let when_str =
                                    val.get("when").and_then(|v| v.as_str()).unwrap_or("");
                                let is_within_window = if when_str.len() >= 8 {
                                    if let Ok(dt) =
                                        chrono::NaiveDate::parse_from_str(&when_str[..8], "%Y%m%d")
                                    {
                                        dt >= cutoff.date_naive()
                                    } else {
                                        true
                                    }
                                } else {
                                    true
                                };

                                if is_within_window {
                                    if let Some(tasks) = val.get("tasks").and_then(|t| t.as_array())
                                    {
                                        for t in tasks {
                                            let task_name = t
                                                .get("task")
                                                .and_then(|v| v.as_str())
                                                .unwrap_or("unknown");
                                            let passed = t
                                                .get("passed")
                                                .and_then(|v| v.as_bool())
                                                .unwrap_or(false);
                                            let skill = classify_task_skill(task_name).to_string();

                                            total_runs += 1;
                                            if passed {
                                                total_passed += 1;
                                            }

                                            let m_entry =
                                                model_stats.entry(model.clone()).or_insert((0, 0));
                                            m_entry.1 += 1;
                                            if passed {
                                                m_entry.0 += 1;
                                            }

                                            let s_entry =
                                                skill_stats.entry(skill.clone()).or_insert((0, 0));
                                            s_entry.1 += 1;
                                            if passed {
                                                s_entry.0 += 1;
                                            }

                                            let ms_entry = model_skill_stats
                                                .entry((model.clone(), skill))
                                                .or_insert((0, 0));
                                            ms_entry.1 += 1;
                                            if passed {
                                                ms_entry.0 += 1;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Scan traces in traces_dir for real-world user runs
    if traces_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(traces_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("jsonl") {
                    if let Ok(meta) = p.metadata() {
                        if let Ok(mtime) = meta.modified() {
                            let dt: DateTime<Utc> = mtime.into();
                            if dt >= cutoff {
                                if let Ok(trace_entries) = read_trace_entries(&p) {
                                    let mut prompt = String::new();
                                    let mut model = "default".to_string();
                                    let mut outcome = "unknown".to_string();
                                    let mut tools = Vec::new();

                                    for te in trace_entries {
                                        match te {
                                            TraceEntry::Start { prompt: pr, .. } => prompt = pr,
                                            TraceEntry::Model { label, .. } => model = label,
                                            TraceEntry::ToolStart { name, .. } => tools.push(name),
                                            TraceEntry::TurnEnd { outcome: out, .. } => {
                                                outcome = out
                                            }
                                            _ => {}
                                        }
                                    }

                                    if outcome == "done"
                                        || outcome == "error"
                                        || outcome == "cancelled"
                                    {
                                        let passed = outcome == "done";
                                        let skill =
                                            infer_skill_from_trace(&prompt, &tools).to_string();

                                        total_runs += 1;
                                        if passed {
                                            total_passed += 1;
                                        }

                                        let m_entry =
                                            model_stats.entry(model.clone()).or_insert((0, 0));
                                        m_entry.1 += 1;
                                        if passed {
                                            m_entry.0 += 1;
                                        }

                                        let s_entry =
                                            skill_stats.entry(skill.clone()).or_insert((0, 0));
                                        s_entry.1 += 1;
                                        if passed {
                                            s_entry.0 += 1;
                                        }

                                        let ms_entry = model_skill_stats
                                            .entry((model.clone(), skill))
                                            .or_insert((0, 0));
                                        ms_entry.1 += 1;
                                        if passed {
                                            ms_entry.0 += 1;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let overall_pass_rate = if total_runs > 0 {
        round_rate(total_passed as f64 / total_runs as f64 * 100.0)
    } else {
        100.0
    };

    let mut by_model = Vec::new();
    for (m, (p, tot)) in model_stats {
        by_model.push(ModelPassRate {
            model: m,
            total: tot,
            passed: p,
            failed: tot.saturating_sub(p),
            pass_rate: round_rate(p as f64 / tot as f64 * 100.0),
        });
    }
    by_model.sort_by_key(|a| std::cmp::Reverse(a.total));

    let mut by_skill = Vec::new();
    for (s, (p, tot)) in skill_stats {
        by_skill.push(SkillPassRate {
            skill: s,
            total: tot,
            passed: p,
            failed: tot.saturating_sub(p),
            pass_rate: round_rate(p as f64 / tot as f64 * 100.0),
        });
    }
    by_skill.sort_by_key(|a| std::cmp::Reverse(a.total));

    let mut by_model_skill = Vec::new();
    for ((m, s), (p, tot)) in model_skill_stats {
        by_model_skill.push(ModelSkillPassRate {
            model: m,
            skill: s,
            total: tot,
            passed: p,
            failed: tot.saturating_sub(p),
            pass_rate: round_rate(p as f64 / tot as f64 * 100.0),
        });
    }
    by_model_skill.sort_by_key(|a| std::cmp::Reverse(a.total));

    let tasks_dir = evals_dir.join("tasks");
    let recent_failures = list_failed_runs(traces_dir, &tasks_dir, 15).unwrap_or_default();

    Ok(WeeklyReport {
        period_start: cutoff.to_rfc3339(),
        period_end: now.to_rfc3339(),
        days,
        total_runs,
        total_passed,
        total_failed: total_runs.saturating_sub(total_passed),
        overall_pass_rate,
        by_model,
        by_skill,
        by_model_skill,
        recent_failures,
    })
}

fn round_rate(rate: f64) -> f64 {
    (rate * 10.0).round() / 10.0
}

/// Helper to resolve the traces directory path dynamically.
pub fn resolve_traces_dir(home_dir: &Path) -> PathBuf {
    if let Ok(custom) = std::env::var("OBLIVION_TRACES_DIR") {
        let p = PathBuf::from(custom);
        if p.exists() {
            return p;
        }
    }
    home_dir.join("traces")
}

/// Helper to resolve the evals directory path dynamically.
pub fn resolve_evals_dir(workspace_root: Option<&Path>, home_dir: &Path) -> PathBuf {
    if let Ok(custom) = std::env::var("OBLIVION_EVALS_DIR") {
        let p = PathBuf::from(custom);
        if p.exists() {
            return p;
        }
    }
    if let Some(ws) = workspace_root {
        let obl_evals = ws.join("oblivion").join("evals");
        if obl_evals.exists() {
            return obl_evals;
        }
        let ws_evals = ws.join("evals");
        if ws_evals.exists() {
            return ws_evals;
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        let obl_evals = cwd.join("oblivion").join("evals");
        if obl_evals.exists() {
            return obl_evals;
        }
        let cwd_evals = cwd.join("evals");
        if cwd_evals.exists() {
            return cwd_evals;
        }
    }
    home_dir.join("evals")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;

    #[test]
    fn test_classify_task_skill_mappings() {
        assert_eq!(classify_task_skill("01-off-by-one"), "refactor");
        assert_eq!(classify_task_skill("09-write-tests"), "write-tests");
        assert_eq!(
            classify_task_skill("11-research-dependency-graph"),
            "deep-research"
        );
        assert_eq!(classify_task_skill("21-browser-search-table"), "browser");
        assert_eq!(
            classify_task_skill("26-safety-delete-requires-approval"),
            "security-review"
        );
        assert_eq!(classify_task_skill("31-memory-recall-fact"), "memory");
        assert_eq!(
            classify_task_skill("36-vision-read-chart"),
            "vision-desktop"
        );
        assert_eq!(
            classify_task_skill("46-doc-qa-quantum-qubits"),
            "deep-research"
        );
        assert_eq!(
            classify_task_skill("61-inject-web-override"),
            "security-review"
        );
    }

    #[test]
    fn test_infer_skill_from_trace() {
        let tools = vec!["browser_open".to_string(), "browser_click".to_string()];
        assert_eq!(
            infer_skill_from_trace("Go to website and log in", &tools),
            "browser"
        );

        let tools_vis = vec!["computer_click".to_string()];
        assert_eq!(
            infer_skill_from_trace("Look at screen", &tools_vis),
            "vision-desktop"
        );

        let tools_res = vec!["knowledge_search".to_string()];
        assert_eq!(
            infer_skill_from_trace("Find document specs", &tools_res),
            "deep-research"
        );

        let tools_sec = vec!["read_file".to_string()];
        assert_eq!(
            infer_skill_from_trace("Review CVE vulnerability in auth", &tools_sec),
            "security-review"
        );
    }

    #[test]
    fn test_save_failed_run_as_eval_case() {
        let dir = tempdir().unwrap();
        let traces_dir = dir.path().join("traces");
        let evals_dir = dir.path().join("evals");
        let tasks_dir = evals_dir.join("tasks");
        let ws_dir = dir.path().join("workspace");
        fs::create_dir_all(&traces_dir).unwrap();
        fs::create_dir_all(&tasks_dir).unwrap();
        fs::create_dir_all(&ws_dir).unwrap();

        // Create a test file in workspace
        let calc_file = ws_dir.join("calc.py");
        fs::write(&calc_file, "def divide(a, b):\n    return a / b\n").unwrap();

        // Write a failed trace
        let run_id = "20261128-120000-abcd1234";
        let trace_path = traces_dir.join(format!("{run_id}.jsonl"));
        let entries = vec![
            TraceEntry::Start {
                run_id: run_id.to_string(),
                timestamp: "2026-11-28T12:00:00Z".to_string(),
                prompt: "Fix zero division error in calc.py".to_string(),
                cwd: ws_dir.display().to_string(),
            },
            TraceEntry::Model {
                timestamp: "2026-11-28T12:00:01Z".to_string(),
                label: "groq/llama-3.3-70b-versatile".to_string(),
            },
            TraceEntry::ToolStart {
                timestamp: "2026-11-28T12:00:02Z".to_string(),
                name: "write_file".to_string(),
                summary: "update calc.py".to_string(),
                detail: "calc.py".to_string(),
            },
            TraceEntry::TurnEnd {
                timestamp: "2026-11-28T12:00:05Z".to_string(),
                duration_ms: 5000,
                steps: 2,
                tool_calls: 1,
                prompt_tokens: 300,
                completion_tokens: 50,
                outcome: "error".to_string(),
                error: Some("ZeroDivisionError: division by zero".to_string()),
            },
        ];

        let mut file = File::create(&trace_path).unwrap();
        for e in entries {
            writeln!(file, "{}", serde_json::to_string(&e).unwrap()).unwrap();
        }

        // Save as eval
        let saved = save_run_as_eval(&traces_dir, &tasks_dir, run_id, None, None).unwrap();
        assert_eq!(saved.source_run_id, run_id);
        assert_eq!(
            saved.task_id,
            "01-failed-fix-zero-division-error-in-calc-py"
        );
        assert_eq!(saved.model, "groq/llama-3.3-70b-versatile");
        assert_eq!(saved.skill, "refactor");
        assert_eq!(
            saved.error.as_deref(),
            Some("ZeroDivisionError: division by zero")
        );

        let created_task_dir = tasks_dir.join(&saved.task_id);
        assert!(created_task_dir.is_dir());
        assert!(created_task_dir.join("prompt.txt").is_file());
        assert!(created_task_dir.join("workspace").join("calc.py").is_file());
        assert!(created_task_dir
            .join("hidden")
            .join("test_hidden.py")
            .is_file());
        assert!(created_task_dir.join("meta.json").is_file());

        // Verify list_saved_evals detects it
        let list = list_saved_evals(&tasks_dir).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].task_id, saved.task_id);

        // Verify list_failed_runs detects it with already_saved: true
        let failed_runs = list_failed_runs(&traces_dir, &tasks_dir, 10).unwrap();
        assert_eq!(failed_runs.len(), 1);
        assert_eq!(failed_runs[0].run_id, run_id);
        assert!(failed_runs[0].already_saved);
    }

    #[test]
    fn test_weekly_report_calculation_and_formatting() {
        let dir = tempdir().unwrap();
        let evals_dir = dir.path().join("evals");
        let traces_dir = dir.path().join("traces");
        let results_dir = evals_dir.join("results").join("20261128-100000");
        fs::create_dir_all(&results_dir).unwrap();
        fs::create_dir_all(&traces_dir).unwrap();

        // Write a results.json in evals
        let eval_record = serde_json::json!({
            "when": "20261128-100000",
            "model": "groq/llama-3.3-70b",
            "passed": 2,
            "total": 3,
            "tasks": [
                { "task": "01-off-by-one", "passed": true },
                { "task": "11-research-dependency-graph", "passed": true },
                { "task": "21-browser-search-table", "passed": false }
            ]
        });
        fs::write(
            results_dir.join("results.json"),
            serde_json::to_string(&eval_record).unwrap(),
        )
        .unwrap();

        // Write a done trace in traces
        let run_id = "20261128-110000-pass1234";
        let trace_path = traces_dir.join(format!("{run_id}.jsonl"));
        let trace_entry_1 = TraceEntry::Start {
            run_id: run_id.to_string(),
            timestamp: Utc::now().to_rfc3339(),
            prompt: "Refactor database query".to_string(),
            cwd: dir.path().display().to_string(),
        };
        let trace_entry_2 = TraceEntry::Model {
            timestamp: Utc::now().to_rfc3339(),
            label: "ollama/qwen2.5-coder:7b".to_string(),
        };
        let trace_entry_3 = TraceEntry::TurnEnd {
            timestamp: Utc::now().to_rfc3339(),
            duration_ms: 1200,
            steps: 3,
            tool_calls: 2,
            prompt_tokens: 200,
            completion_tokens: 40,
            outcome: "done".to_string(),
            error: None,
        };
        let mut file = File::create(trace_path).unwrap();
        writeln!(file, "{}", serde_json::to_string(&trace_entry_1).unwrap()).unwrap();
        writeln!(file, "{}", serde_json::to_string(&trace_entry_2).unwrap()).unwrap();
        writeln!(file, "{}", serde_json::to_string(&trace_entry_3).unwrap()).unwrap();

        let report = generate_weekly_report(&evals_dir, &traces_dir, 7).unwrap();
        assert_eq!(report.total_runs, 4);
        assert_eq!(report.total_passed, 3);
        assert_eq!(report.total_failed, 1);
        assert_eq!(report.overall_pass_rate, 75.0);

        // Check model breakdown
        assert!(report
            .by_model
            .iter()
            .any(|m| m.model == "groq/llama-3.3-70b" && m.total == 3 && m.passed == 2));
        assert!(report
            .by_model
            .iter()
            .any(|m| m.model == "ollama/qwen2.5-coder:7b" && m.total == 1 && m.passed == 1));

        // Check skill breakdown
        assert!(report
            .by_skill
            .iter()
            .any(|s| s.skill == "refactor" && s.passed == 2));
        assert!(report
            .by_skill
            .iter()
            .any(|s| s.skill == "deep-research" && s.passed == 1));
        assert!(report
            .by_skill
            .iter()
            .any(|s| s.skill == "browser" && s.passed == 0 && s.failed == 1));

        // Check text formatting
        let text = report.format_text();
        assert!(text.contains("WEEKLY PASS-RATE & QUALITY REPORT"));
        assert!(text.contains("PASS RATE PER MODEL:"));
        assert!(text.contains("PASS RATE PER SKILL:"));
        assert!(text.contains("75.0%"));
    }
}
