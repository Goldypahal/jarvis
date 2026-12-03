//! Per-run trace file recording (Q6).
//!
//! Writes JSON lines (.jsonl) to `~/.oblivion/traces/<run_id>.jsonl` covering:
//! - Run start (timestamp, prompt, cwd)
//! - Model calls and fallbacks
//! - Tool invocations, durations, and outputs
//! - Approvals and user decisions
//! - Turn outcomes and token usages
//!
//! Enforces size caps on individual files and the traces folder.
//! `oblivion --trace <id>` reads and prints a trace file.

use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use anyhow::{bail, Context, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};

pub const MAX_TRACE_FILES: usize = 50;
pub const MAX_TRACE_BYTES: u64 = 5 * 1024 * 1024; // 5 MB

pub static TEST_ENV_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TraceEntry {
    Start {
        run_id: String,
        timestamp: String,
        prompt: String,
        cwd: String,
    },
    Model {
        timestamp: String,
        label: String,
    },
    Fallback {
        timestamp: String,
        from: String,
        reason: String,
    },
    ToolStart {
        timestamp: String,
        name: String,
        summary: String,
        detail: String,
    },
    ToolEnd {
        timestamp: String,
        name: String,
        duration_ms: u64,
        is_error: bool,
        preview: String,
    },
    Approval {
        timestamp: String,
        id: u64,
        tool: String,
        summary: String,
        decision: String,
    },
    TurnEnd {
        timestamp: String,
        duration_ms: u64,
        steps: usize,
        tool_calls: usize,
        prompt_tokens: u64,
        completion_tokens: u64,
        outcome: String,
        error: Option<String>,
    },
    Notice {
        timestamp: String,
        text: String,
    },
    Overflow {
        timestamp: String,
        message: String,
    },
}

/// A single sequential, replayable step in an execution trace.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TraceStep {
    pub index: usize,
    pub timestamp: String,
    pub offset_ms: u64,
    pub step_type: String, // "start", "model", "fallback", "tool", "approval", "turn_end", "notice", "overflow"
    pub title: String,
    pub summary: String,
    pub detail: Option<String>,
    pub tool_name: Option<String>,
    pub tool_args: Option<String>,
    pub tool_output: Option<String>,
    pub is_error: bool,
    pub duration_ms: Option<u64>,
    pub approval_decision: Option<String>,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub outcome: Option<String>,
}

/// Structured replay data for an entire trace run.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TraceRun {
    pub run_id: String,
    pub prompt: String,
    pub cwd: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub duration_ms: u64,
    pub model: Option<String>,
    pub outcome: String,
    pub total_steps: usize,
    pub tool_calls_count: usize,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub error: Option<String>,
    pub steps: Vec<TraceStep>,
}

/// Brief summary of a trace run for listing in UI and CLI.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TraceSummary {
    pub run_id: String,
    pub prompt: String,
    pub timestamp: String,
    pub duration_ms: u64,
    pub total_steps: usize,
    pub tool_calls_count: usize,
    pub outcome: String,
    pub model: Option<String>,
    pub file_size: u64,
}

pub struct Tracer {
    pub run_id: String,
    file_path: PathBuf,
    start_time: Instant,
    active_tool_start: Mutex<Option<(String, Instant)>>,
    file: Mutex<Option<File>>,
    bytes_written: Mutex<u64>,
}

fn redact_trace_entry(entry: TraceEntry) -> TraceEntry {
    let scanner = oblivion_core::SecretsScanner::new();
    match entry {
        TraceEntry::Start {
            run_id,
            timestamp,
            prompt,
            cwd,
        } => TraceEntry::Start {
            run_id,
            timestamp,
            prompt: scanner.redact_text(&prompt),
            cwd,
        },
        TraceEntry::Model { timestamp, label } => TraceEntry::Model { timestamp, label },
        TraceEntry::Fallback {
            timestamp,
            from,
            reason,
        } => TraceEntry::Fallback {
            timestamp,
            from,
            reason: scanner.redact_text(&reason),
        },
        TraceEntry::ToolStart {
            timestamp,
            name,
            summary,
            detail,
        } => TraceEntry::ToolStart {
            timestamp,
            name,
            summary: scanner.redact_text(&summary),
            detail: scanner.redact_text(&detail),
        },
        TraceEntry::ToolEnd {
            timestamp,
            name,
            duration_ms,
            is_error,
            preview,
        } => TraceEntry::ToolEnd {
            timestamp,
            name,
            duration_ms,
            is_error,
            preview: scanner.redact_text(&preview),
        },
        TraceEntry::Approval {
            timestamp,
            id,
            tool,
            summary,
            decision,
        } => TraceEntry::Approval {
            timestamp,
            id,
            tool,
            summary: scanner.redact_text(&summary),
            decision,
        },
        TraceEntry::TurnEnd {
            timestamp,
            duration_ms,
            steps,
            tool_calls,
            prompt_tokens,
            completion_tokens,
            outcome,
            error,
        } => TraceEntry::TurnEnd {
            timestamp,
            duration_ms,
            steps,
            tool_calls,
            prompt_tokens,
            completion_tokens,
            outcome,
            error: error.map(|e| scanner.redact_text(&e)),
        },
        TraceEntry::Notice { timestamp, text } => TraceEntry::Notice {
            timestamp,
            text: scanner.redact_text(&text),
        },
        TraceEntry::Overflow { timestamp, message } => TraceEntry::Overflow { timestamp, message },
    }
}

fn now_iso() -> String {
    Utc::now().to_rfc3339()
}

fn generate_run_id() -> String {
    let stamp = Utc::now().format("%Y%m%d-%H%M%S");
    let mut rand_bytes = [0u8; 4];
    let _ = getrandom::fill(&mut rand_bytes);
    format!("{}-{}", stamp, hex::encode(rand_bytes))
}

mod hex {
    pub fn encode(bytes: [u8; 4]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }
}

impl Tracer {
    /// Create a new tracer for a run in `traces_dir`.
    pub fn start(traces_dir: &Path, prompt: &str, cwd: &Path) -> Option<Self> {
        if let Err(e) = fs::create_dir_all(traces_dir) {
            eprintln!(
                "Warning: failed to create traces directory {}: {e}",
                traces_dir.display()
            );
            return None;
        }
        let _ = rotate_traces(traces_dir);

        let run_id = generate_run_id();
        let file_path = traces_dir.join(format!("{run_id}.jsonl"));

        let file = match OpenOptions::new()
            .create(true)
            .append(true)
            .open(&file_path)
        {
            Ok(f) => f,
            Err(e) => {
                eprintln!(
                    "Warning: cannot open trace file {}: {e}",
                    file_path.display()
                );
                return None;
            }
        };

        let tracer = Self {
            run_id: run_id.clone(),
            file_path,
            start_time: Instant::now(),
            active_tool_start: Mutex::new(None),
            file: Mutex::new(Some(file)),
            bytes_written: Mutex::new(0),
        };

        tracer.record(TraceEntry::Start {
            run_id,
            timestamp: now_iso(),
            prompt: prompt.to_string(),
            cwd: cwd.display().to_string(),
        });

        Some(tracer)
    }

    pub fn record(&self, entry: TraceEntry) {
        let entry = redact_trace_entry(entry);
        let mut file_guard = self.file.lock().unwrap();
        let Some(file) = file_guard.as_mut() else {
            return;
        };

        let mut bytes_guard = self.bytes_written.lock().unwrap();
        if *bytes_guard >= MAX_TRACE_BYTES {
            return;
        }

        if let Ok(line) = serde_json::to_string(&entry) {
            let data = format!("{line}\n");
            let len = data.len() as u64;
            if *bytes_guard + len > MAX_TRACE_BYTES {
                let overflow = TraceEntry::Overflow {
                    timestamp: now_iso(),
                    message: "Trace exceeded max size limit; logging stopped.".into(),
                };
                if let Ok(ov_line) = serde_json::to_string(&overflow) {
                    let _ = writeln!(file, "{ov_line}");
                }
                *bytes_guard = MAX_TRACE_BYTES;
                return;
            }
            if file.write_all(data.as_bytes()).is_ok() {
                let _ = file.flush();
                *bytes_guard += len;
            }
        }
    }

    pub fn record_model(&self, label: &str) {
        self.record(TraceEntry::Model {
            timestamp: now_iso(),
            label: label.to_string(),
        });
    }

    pub fn record_fallback(&self, from: &str, reason: &str) {
        self.record(TraceEntry::Fallback {
            timestamp: now_iso(),
            from: from.to_string(),
            reason: reason.to_string(),
        });
    }

    pub fn record_tool_start(&self, name: &str, summary: &str, detail: &str) {
        *self.active_tool_start.lock().unwrap() = Some((name.to_string(), Instant::now()));
        self.record(TraceEntry::ToolStart {
            timestamp: now_iso(),
            name: name.to_string(),
            summary: summary.to_string(),
            detail: detail.to_string(),
        });
    }

    pub fn record_tool_end(&self, name: &str, preview: &str, is_error: bool) {
        let duration_ms = match self.active_tool_start.lock().unwrap().take() {
            Some((tool, start)) if tool == name => start.elapsed().as_millis() as u64,
            _ => 0,
        };
        self.record(TraceEntry::ToolEnd {
            timestamp: now_iso(),
            name: name.to_string(),
            duration_ms,
            is_error,
            preview: preview.to_string(),
        });
    }

    pub fn record_declined(&self, name: &str) {
        self.record(TraceEntry::Approval {
            timestamp: now_iso(),
            id: 0,
            tool: name.to_string(),
            summary: "Execution declined by user".to_string(),
            decision: "deny".to_string(),
        });
    }

    pub fn record_approval(&self, id: u64, tool: &str, summary: &str, decision: &str) {
        self.record(TraceEntry::Approval {
            timestamp: now_iso(),
            id,
            tool: tool.to_string(),
            summary: summary.to_string(),
            decision: decision.to_string(),
        });
    }

    pub fn finish(
        &self,
        steps: usize,
        tool_calls: usize,
        prompt_tokens: u64,
        completion_tokens: u64,
        outcome: &str,
        error: Option<&str>,
    ) {
        let duration_ms = self.start_time.elapsed().as_millis() as u64;
        self.record(TraceEntry::TurnEnd {
            timestamp: now_iso(),
            duration_ms,
            steps,
            tool_calls,
            prompt_tokens,
            completion_tokens,
            outcome: outcome.to_string(),
            error: error.map(String::from),
        });
    }

    pub fn file_path(&self) -> &Path {
        &self.file_path
    }
}

/// Cap the number of trace files kept in `traces_dir` to `MAX_TRACE_FILES`.
pub fn rotate_traces(traces_dir: &Path) -> Result<usize> {
    if !traces_dir.exists() {
        return Ok(0);
    }
    let mut files: Vec<(PathBuf, std::time::SystemTime)> = Vec::new();
    for entry in fs::read_dir(traces_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("jsonl") {
            let mod_time = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            files.push((path, mod_time));
        }
    }

    // Sort newest first
    files.sort_by_key(|a| std::cmp::Reverse(a.1));

    let mut deleted = 0;
    if files.len() > MAX_TRACE_FILES {
        for (path, _) in &files[MAX_TRACE_FILES..] {
            if fs::remove_file(path).is_ok() {
                deleted += 1;
            }
        }
    }
    Ok(deleted)
}

/// `oblivion --trace <id>`: print a trace file or list available ones.
pub fn print_trace(traces_dir: &Path, id: &str) -> Result<()> {
    if !traces_dir.exists() {
        if id == "list" || id.trim().is_empty() {
            println!("No traces recorded yet in {}", traces_dir.display());
            return Ok(());
        }
        bail!(
            "Trace '{id}' not found (no trace directory at {}).",
            traces_dir.display()
        );
    }

    if id == "list" || id.trim().is_empty() {
        return list_traces(traces_dir);
    }

    let target_path = if id.ends_with(".jsonl") {
        traces_dir.join(id)
    } else {
        traces_dir.join(format!("{id}.jsonl"))
    };

    if !target_path.exists() {
        // Try finding a partial prefix match
        let mut matches = Vec::new();
        for entry in fs::read_dir(traces_dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(id) && name.ends_with(".jsonl") {
                matches.push(entry.path());
            }
        }
        if matches.len() == 1 {
            return output_trace_file(&matches[0]);
        } else if matches.len() > 1 {
            bail!("Ambiguous trace ID '{id}'; matches multiple trace files.");
        } else {
            eprintln!("Trace '{id}' not found in {}.", traces_dir.display());
            eprintln!("\nAvailable traces:");
            let _ = list_traces(traces_dir);
            bail!("Trace not found.");
        }
    }

    output_trace_file(&target_path)
}

fn output_trace_file(path: &Path) -> Result<()> {
    let file = File::open(path).with_context(|| format!("reading {}", path.display()))?;
    let reader = BufReader::new(file);
    for line in reader.lines() {
        let line = line?;
        if !line.trim().is_empty() {
            println!("{line}");
        }
    }
    Ok(())
}

fn list_traces(traces_dir: &Path) -> Result<()> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(traces_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("jsonl") {
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let first_line = File::open(&path).ok().and_then(|f| {
                let mut reader = BufReader::new(f);
                let mut line = String::new();
                reader.read_line(&mut line).ok()?;
                serde_json::from_str::<TraceEntry>(&line).ok()
            });
            entries.push((stem, path, first_line));
        }
    }

    // Sort newest first by stem/date
    entries.sort_by_key(|a| std::cmp::Reverse(a.0.clone()));

    if entries.is_empty() {
        println!("No traces recorded yet in {}", traces_dir.display());
        return Ok(());
    }

    println!("{:<28} {:<24} PROMPT", "TRACE ID", "STARTED");
    println!("{}", "-".repeat(80));
    for (id, _, first) in entries.iter().take(25) {
        let (time, prompt) = match first {
            Some(TraceEntry::Start {
                timestamp, prompt, ..
            }) => {
                let p_short: String = if prompt.len() > 40 {
                    format!("{}…", &prompt[..39])
                } else {
                    prompt.clone()
                };
                (timestamp.clone(), p_short)
            }
            _ => ("-".to_string(), "-".to_string()),
        };
        println!("{:<28} {:<24} {}", id, time, prompt);
    }
    Ok(())
}

/// Calculate millisecond offset from the run start timestamp.
fn calc_offset(start: &Option<chrono::DateTime<chrono::FixedOffset>>, ts: &str) -> u64 {
    if let (Some(s), Ok(cur)) = (start, chrono::DateTime::parse_from_rfc3339(ts)) {
        let diff = cur.signed_duration_since(*s);
        if diff.num_milliseconds() > 0 {
            return diff.num_milliseconds() as u64;
        }
    }
    0
}

/// Load and parse a full trace into a sequential replay model (`TraceRun`).
pub fn load_trace_run(traces_dir: &Path, id_or_prefix: &str) -> Result<TraceRun> {
    let path = crate::eval_loop::find_trace_file(traces_dir, id_or_prefix)?;
    let entries = crate::eval_loop::read_trace_entries(&path)?;
    if entries.is_empty() {
        bail!("Trace file {} is empty", path.display());
    }

    let mut run_id = String::new();
    let mut prompt = String::new();
    let mut cwd = String::new();
    let mut started_at = String::new();
    let mut ended_at = None;
    let mut duration_ms = 0u64;
    let mut model = None;
    let mut outcome = "running".to_string();
    let mut tool_calls_count = 0usize;
    let mut prompt_tokens = 0u64;
    let mut completion_tokens = 0u64;
    let mut error = None;

    let mut start_dt: Option<chrono::DateTime<chrono::FixedOffset>> = None;
    let mut steps: Vec<TraceStep> = Vec::new();

    for entry in entries {
        match entry {
            TraceEntry::Start {
                run_id: r_id,
                timestamp,
                prompt: p,
                cwd: c,
            } => {
                run_id = r_id;
                prompt = p.clone();
                cwd = c;
                started_at = timestamp.clone();
                start_dt = chrono::DateTime::parse_from_rfc3339(&timestamp).ok();
                steps.push(TraceStep {
                    index: steps.len(),
                    timestamp: timestamp.clone(),
                    offset_ms: 0,
                    step_type: "start".into(),
                    title: "User Prompt".into(),
                    summary: p.clone(),
                    detail: Some(p),
                    tool_name: None,
                    tool_args: None,
                    tool_output: None,
                    is_error: false,
                    duration_ms: None,
                    approval_decision: None,
                    prompt_tokens: None,
                    completion_tokens: None,
                    outcome: None,
                });
            }
            TraceEntry::Model { timestamp, label } => {
                let offset_ms = calc_offset(&start_dt, &timestamp);
                model = Some(label.clone());
                steps.push(TraceStep {
                    index: steps.len(),
                    timestamp,
                    offset_ms,
                    step_type: "model".into(),
                    title: format!("Model: {label}"),
                    summary: format!("Selected model {label}"),
                    detail: Some(format!("Model requested: {label}")),
                    tool_name: None,
                    tool_args: None,
                    tool_output: None,
                    is_error: false,
                    duration_ms: None,
                    approval_decision: None,
                    prompt_tokens: None,
                    completion_tokens: None,
                    outcome: None,
                });
            }
            TraceEntry::Fallback {
                timestamp,
                from,
                reason,
            } => {
                let offset_ms = calc_offset(&start_dt, &timestamp);
                steps.push(TraceStep {
                    index: steps.len(),
                    timestamp,
                    offset_ms,
                    step_type: "fallback".into(),
                    title: format!("Fallback from {from}"),
                    summary: format!("Failed over from {from}: {reason}"),
                    detail: Some(reason),
                    tool_name: None,
                    tool_args: None,
                    tool_output: None,
                    is_error: true,
                    duration_ms: None,
                    approval_decision: None,
                    prompt_tokens: None,
                    completion_tokens: None,
                    outcome: None,
                });
            }
            TraceEntry::ToolStart {
                timestamp,
                name,
                summary,
                detail,
            } => {
                let offset_ms = calc_offset(&start_dt, &timestamp);
                tool_calls_count += 1;
                steps.push(TraceStep {
                    index: steps.len(),
                    timestamp,
                    offset_ms,
                    step_type: "tool".into(),
                    title: format!("Tool: {name}"),
                    summary: if summary.is_empty() {
                        format!("Calling {name}")
                    } else {
                        summary
                    },
                    detail: if detail.is_empty() {
                        None
                    } else {
                        Some(detail.clone())
                    },
                    tool_name: Some(name),
                    tool_args: if detail.is_empty() {
                        None
                    } else {
                        Some(detail)
                    },
                    tool_output: None,
                    is_error: false,
                    duration_ms: None,
                    approval_decision: None,
                    prompt_tokens: None,
                    completion_tokens: None,
                    outcome: None,
                });
            }
            TraceEntry::ToolEnd {
                timestamp,
                name,
                duration_ms: d_ms,
                is_error,
                preview,
            } => {
                let offset_ms = calc_offset(&start_dt, &timestamp);
                let matched = steps.iter_mut().rev().find(|s| {
                    s.step_type == "tool"
                        && s.tool_name.as_deref() == Some(&name)
                        && s.tool_output.is_none()
                });
                if let Some(tool_step) = matched {
                    tool_step.duration_ms = Some(d_ms);
                    tool_step.is_error = is_error;
                    tool_step.tool_output = Some(preview.clone());
                    if is_error {
                        tool_step.summary = format!("Tool {name} failed ({d_ms}ms)");
                    } else if !tool_step.summary.contains("ms)") {
                        tool_step.summary = format!("{} ({d_ms}ms)", tool_step.summary);
                    }
                } else {
                    tool_calls_count += 1;
                    steps.push(TraceStep {
                        index: steps.len(),
                        timestamp,
                        offset_ms,
                        step_type: "tool".into(),
                        title: format!("Tool: {name}"),
                        summary: format!("Completed {name} ({d_ms}ms)"),
                        detail: None,
                        tool_name: Some(name),
                        tool_args: None,
                        tool_output: Some(preview),
                        is_error,
                        duration_ms: Some(d_ms),
                        approval_decision: None,
                        prompt_tokens: None,
                        completion_tokens: None,
                        outcome: None,
                    });
                }
            }
            TraceEntry::Approval {
                timestamp,
                tool,
                summary,
                decision,
                ..
            } => {
                let offset_ms = calc_offset(&start_dt, &timestamp);
                let is_deny = decision.eq_ignore_ascii_case("deny")
                    || decision.eq_ignore_ascii_case("denied");
                steps.push(TraceStep {
                    index: steps.len(),
                    timestamp,
                    offset_ms,
                    step_type: "approval".into(),
                    title: format!("Approval: {tool}"),
                    summary: if summary.is_empty() {
                        format!("Decision: {decision}")
                    } else {
                        format!("{summary} [{decision}]")
                    },
                    detail: Some(format!(
                        "Tool: {tool}\nDecision: {decision}\nSummary: {summary}"
                    )),
                    tool_name: Some(tool),
                    tool_args: None,
                    tool_output: None,
                    is_error: is_deny,
                    duration_ms: None,
                    approval_decision: Some(decision),
                    prompt_tokens: None,
                    completion_tokens: None,
                    outcome: None,
                });
            }
            TraceEntry::TurnEnd {
                timestamp,
                duration_ms: d_ms,
                steps: s_count,
                tool_calls: t_calls,
                prompt_tokens: p_tok,
                completion_tokens: c_tok,
                outcome: out,
                error: err,
            } => {
                let offset_ms = calc_offset(&start_dt, &timestamp);
                ended_at = Some(timestamp.clone());
                duration_ms = d_ms;
                prompt_tokens = p_tok;
                completion_tokens = c_tok;
                outcome = out.clone();
                error = err.clone();
                if t_calls > tool_calls_count {
                    tool_calls_count = t_calls;
                }
                steps.push(TraceStep {
                    index: steps.len(),
                    timestamp,
                    offset_ms,
                    step_type: "turn_end".into(),
                    title: format!("Turn Finished: {out}"),
                    summary: format!(
                        "{s_count} turn steps, {t_calls} actions, {p_tok}+{c_tok} tokens ({d_ms}ms)"
                    ),
                    detail: err.clone(),
                    tool_name: None,
                    tool_args: None,
                    tool_output: None,
                    is_error: out != "done",
                    duration_ms: Some(d_ms),
                    approval_decision: None,
                    prompt_tokens: Some(p_tok),
                    completion_tokens: Some(c_tok),
                    outcome: Some(out),
                });
            }
            TraceEntry::Notice { timestamp, text } => {
                let offset_ms = calc_offset(&start_dt, &timestamp);
                steps.push(TraceStep {
                    index: steps.len(),
                    timestamp,
                    offset_ms,
                    step_type: "notice".into(),
                    title: "Notice".into(),
                    summary: text.clone(),
                    detail: Some(text),
                    tool_name: None,
                    tool_args: None,
                    tool_output: None,
                    is_error: false,
                    duration_ms: None,
                    approval_decision: None,
                    prompt_tokens: None,
                    completion_tokens: None,
                    outcome: None,
                });
            }
            TraceEntry::Overflow { timestamp, message } => {
                let offset_ms = calc_offset(&start_dt, &timestamp);
                steps.push(TraceStep {
                    index: steps.len(),
                    timestamp,
                    offset_ms,
                    step_type: "overflow".into(),
                    title: "Trace Overflow".into(),
                    summary: message.clone(),
                    detail: Some(message),
                    tool_name: None,
                    tool_args: None,
                    tool_output: None,
                    is_error: true,
                    duration_ms: None,
                    approval_decision: None,
                    prompt_tokens: None,
                    completion_tokens: None,
                    outcome: None,
                });
            }
        }
    }

    // Re-index steps
    for (i, step) in steps.iter_mut().enumerate() {
        step.index = i;
    }

    let total_steps = steps.len();

    Ok(TraceRun {
        run_id,
        prompt,
        cwd,
        started_at,
        ended_at,
        duration_ms,
        model,
        outcome,
        total_steps,
        tool_calls_count,
        prompt_tokens,
        completion_tokens,
        error,
        steps,
    })
}

/// List summaries of all recorded traces.
pub fn list_trace_summaries(traces_dir: &Path, limit: usize) -> Result<Vec<TraceSummary>> {
    if !traces_dir.exists() {
        return Ok(Vec::new());
    }
    let mut files: Vec<(PathBuf, std::time::SystemTime)> = Vec::new();
    for entry in fs::read_dir(traces_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("jsonl") {
            let mtime = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            files.push((path, mtime));
        }
    }
    // Newest first
    files.sort_by_key(|a| std::cmp::Reverse(a.1));

    let mut summaries = Vec::new();
    for (path, _) in files.into_iter().take(limit) {
        if let Ok(metadata) = fs::metadata(&path) {
            let file_size = metadata.len();
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            if let Ok(run) = load_trace_run(traces_dir, stem) {
                summaries.push(TraceSummary {
                    run_id: run.run_id,
                    prompt: run.prompt,
                    timestamp: run.started_at,
                    duration_ms: run.duration_ms,
                    total_steps: run.total_steps,
                    tool_calls_count: run.tool_calls_count,
                    outcome: run.outcome,
                    model: run.model,
                    file_size,
                });
            }
        }
    }
    Ok(summaries)
}

/// Formats a complete human-readable step-by-step trace replay for terminal inspection.
pub fn format_trace_replay(traces_dir: &Path, id_or_prefix: &str) -> Result<String> {
    let run = load_trace_run(traces_dir, id_or_prefix)?;
    let mut out = String::new();
    out.push_str(
        "================================================================================\n",
    );
    out.push_str(&format!(
        "                   TRACE REPLAY: {}\n",
        run.run_id
    ));
    out.push_str(
        "================================================================================\n",
    );
    out.push_str(&format!("Prompt:   {}\n", run.prompt));
    out.push_str(&format!("Started:  {}\n", run.started_at));
    if let Some(m) = &run.model {
        out.push_str(&format!("Model:    {}\n", m));
    }
    out.push_str(&format!(
        "Outcome:  {} (Duration: {} ms, Tokens: {} in / {} out)\n",
        run.outcome.to_uppercase(),
        run.duration_ms,
        run.prompt_tokens,
        run.completion_tokens
    ));
    out.push_str(&format!(
        "Steps:    {} (Tool calls: {})\n",
        run.total_steps, run.tool_calls_count
    ));
    out.push_str(
        "--------------------------------------------------------------------------------\n",
    );

    for s in &run.steps {
        let offset_sec = (s.offset_ms as f64) / 1000.0;
        let type_tag = s.step_type.to_uppercase();
        let status_tag = if s.is_error { " [ERROR]" } else { "" };
        out.push_str(&format!(
            "[{}/{}] (+{:.2}s) [{}] {}{}\n",
            s.index + 1,
            run.total_steps,
            offset_sec,
            type_tag,
            s.title,
            status_tag
        ));
        if !s.summary.is_empty() && s.summary != s.title {
            out.push_str(&format!("  Summary:  {}\n", s.summary));
        }
        if let Some(args) = &s.tool_args {
            out.push_str(&format!("  Input:    {}\n", args.replace('\n', " ")));
        }
        if let Some(res) = &s.tool_output {
            let preview = if res.len() > 120 {
                format!("{}…", &res[..119])
            } else {
                res.clone()
            };
            out.push_str(&format!("  Output:   {}\n", preview.replace('\n', " ")));
        }
        if let Some(dec) = &s.approval_decision {
            out.push_str(&format!("  Decision: {}\n", dec.to_uppercase()));
        }
        if let Some(d) = s.duration_ms {
            out.push_str(&format!("  Duration: {} ms\n", d));
        }
        out.push_str(
            "--------------------------------------------------------------------------------\n",
        );
    }
    out.push_str(
        "================================================================================\n",
    );
    out.push_str(&format!(
        "Replay complete: {} total steps.\n",
        run.total_steps
    ));
    Ok(out)
}

/// Print formatted trace replay to stdout.
pub fn replay_trace_terminal(traces_dir: &Path, id_or_prefix: &str) -> Result<()> {
    let formatted = format_trace_replay(traces_dir, id_or_prefix)?;
    print!("{formatted}");
    Ok(())
}

/// Read entire trace raw string.
pub fn print_trace_string(traces_dir: &Path, id: &str) -> Result<String> {
    let path = crate::eval_loop::find_trace_file(traces_dir, id)?;
    let content = fs::read_to_string(&path)?;
    Ok(content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn trace_recording_and_roundtrip() {
        let dir = tempdir().unwrap();
        let traces_dir = dir.path().join("traces");

        let tracer = Tracer::start(&traces_dir, "Review codebase", dir.path()).unwrap();
        let run_id = tracer.run_id.clone();

        tracer.record_model("groq/llama-3.3-70b");
        tracer.record_tool_start("read_file", "read README.md", "README.md");
        tracer.record_tool_end("read_file", "# Title", false);
        tracer.record_approval(1, "edit_file", "edit src/main.rs", "allow");
        tracer.finish(2, 1, 100, 50, "done", None);

        let trace_path = traces_dir.join(format!("{run_id}.jsonl"));
        assert!(trace_path.exists());

        let lines: Vec<TraceEntry> = BufReader::new(File::open(&trace_path).unwrap())
            .lines()
            .map(|l| serde_json::from_str(&l.unwrap()).unwrap())
            .collect();

        assert_eq!(lines.len(), 6);
        assert!(
            matches!(&lines[0], TraceEntry::Start { prompt, .. } if prompt == "Review codebase")
        );
        assert!(
            matches!(&lines[1], TraceEntry::Model { label, .. } if label == "groq/llama-3.3-70b")
        );
        assert!(matches!(&lines[2], TraceEntry::ToolStart { name, .. } if name == "read_file"));
        assert!(
            matches!(&lines[3], TraceEntry::ToolEnd { name, is_error: false, .. } if name == "read_file")
        );
        assert!(
            matches!(&lines[4], TraceEntry::Approval { tool, decision, .. } if tool == "edit_file" && decision == "allow")
        );
        assert!(
            matches!(&lines[5], TraceEntry::TurnEnd { steps: 2, tool_calls: 1, outcome, .. } if outcome == "done")
        );
    }

    #[test]
    fn trace_rotation_caps_file_count() {
        let dir = tempdir().unwrap();
        let traces_dir = dir.path().join("traces");
        fs::create_dir_all(&traces_dir).unwrap();

        // Create 55 fake trace files
        for i in 0..55 {
            let p = traces_dir.join(format!("trace_{i:03}.jsonl"));
            fs::write(p, "{\"type\":\"start\"}\n").unwrap();
        }

        let deleted = rotate_traces(&traces_dir).unwrap();
        assert_eq!(deleted, 5);

        let remaining: Vec<_> = fs::read_dir(&traces_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("jsonl"))
            .collect();
        assert_eq!(remaining.len(), MAX_TRACE_FILES);
    }

    #[test]
    fn trace_size_cap_stops_logging_and_writes_overflow() {
        let dir = tempdir().unwrap();
        let traces_dir = dir.path().join("traces");
        let tracer = Tracer::start(&traces_dir, "test", dir.path()).unwrap();
        let big = "x".repeat(1024 * 1024); // 1 MB
        for i in 0..6 {
            tracer.record_tool_start("tool", &format!("call {i}"), &big);
        }
        let trace_path = tracer.file_path();
        let metadata = fs::metadata(trace_path).unwrap();
        assert!(metadata.len() <= MAX_TRACE_BYTES + 500);
        let content = fs::read_to_string(trace_path).unwrap();
        assert!(content.contains("\"type\":\"overflow\""));
    }

    #[test]
    fn print_trace_and_list() {
        let dir = tempdir().unwrap();
        let traces_dir = dir.path().join("traces");
        let tracer = Tracer::start(&traces_dir, "find rust bugs", dir.path()).unwrap();
        let run_id = tracer.run_id.clone();
        tracer.finish(1, 0, 10, 5, "done", None);

        // List traces
        assert!(print_trace(&traces_dir, "list").is_ok());

        // Exact ID
        assert!(print_trace(&traces_dir, &run_id).is_ok());

        // Prefix ID
        let prefix = &run_id[..10];
        assert!(print_trace(&traces_dir, prefix).is_ok());

        // Unknown ID
        assert!(print_trace(&traces_dir, "non-existent-id").is_err());
    }

    #[test]
    fn test_trace_run_parsing_and_stepping() {
        let dir = tempdir().unwrap();
        let traces_dir = dir.path().join("traces");

        let tracer = Tracer::start(&traces_dir, "Analyze memory usage in app", dir.path()).unwrap();
        let run_id = tracer.run_id.clone();

        tracer.record_model("groq/llama-3.3-70b");
        tracer.record_tool_start("read_file", "Read Cargo.toml", "Cargo.toml");
        tracer.record_tool_end("read_file", "[workspace]\nmembers = [...]", false);
        tracer.record_approval(42, "shell", "cargo check", "allow");
        tracer.record_tool_start("shell", "Run cargo check", "cargo check");
        tracer.record_tool_end("shell", "Finished `dev` profile", false);
        tracer.finish(4, 2, 250, 110, "done", None);

        let run = load_trace_run(&traces_dir, &run_id).unwrap();
        assert_eq!(run.run_id, run_id);
        assert_eq!(run.prompt, "Analyze memory usage in app");
        assert_eq!(run.outcome, "done");
        assert_eq!(run.model.as_deref(), Some("groq/llama-3.3-70b"));
        assert_eq!(run.tool_calls_count, 2);
        assert_eq!(run.prompt_tokens, 250);
        assert_eq!(run.completion_tokens, 110);

        // Steps: 0: start, 1: model, 2: tool (read_file), 3: approval, 4: tool (shell), 5: turn_end
        assert_eq!(run.steps.len(), 6);
        assert_eq!(run.steps[0].step_type, "start");
        assert_eq!(run.steps[1].step_type, "model");
        assert_eq!(run.steps[2].step_type, "tool");
        assert_eq!(run.steps[2].tool_name.as_deref(), Some("read_file"));
        assert_eq!(run.steps[2].tool_args.as_deref(), Some("Cargo.toml"));
        assert!(run.steps[2].tool_output.is_some());
        assert!(!run.steps[2].is_error);

        assert_eq!(run.steps[3].step_type, "approval");
        assert_eq!(run.steps[3].approval_decision.as_deref(), Some("allow"));

        assert_eq!(run.steps[4].step_type, "tool");
        assert_eq!(run.steps[4].tool_name.as_deref(), Some("shell"));

        assert_eq!(run.steps[5].step_type, "turn_end");
        assert_eq!(run.steps[5].outcome.as_deref(), Some("done"));
    }

    #[test]
    fn test_list_trace_summaries() {
        let dir = tempdir().unwrap();
        let traces_dir = dir.path().join("traces");

        let tracer1 = Tracer::start(&traces_dir, "Task 1", dir.path()).unwrap();
        tracer1.record_model("ollama/qwen2.5:7b");
        tracer1.finish(1, 0, 50, 20, "done", None);

        let tracer2 = Tracer::start(&traces_dir, "Task 2", dir.path()).unwrap();
        tracer2.record_model("groq/llama-3.3-70b");
        tracer2.finish(2, 1, 100, 40, "error", Some("Connection refused"));

        let summaries = list_trace_summaries(&traces_dir, 10).unwrap();
        assert_eq!(summaries.len(), 2);
        let prompts: Vec<&str> = summaries.iter().map(|s| s.prompt.as_str()).collect();
        assert!(prompts.contains(&"Task 1"));
        assert!(prompts.contains(&"Task 2"));
    }

    #[test]
    fn test_trace_replay_formatting() {
        let dir = tempdir().unwrap();
        let traces_dir = dir.path().join("traces");

        let tracer = Tracer::start(&traces_dir, "Replay test prompt", dir.path()).unwrap();
        let run_id = tracer.run_id.clone();
        tracer.record_model("groq/llama-3.3-70b");
        tracer.record_tool_start("read_file", "Read file", "test.txt");
        tracer.record_tool_end("read_file", "file contents", false);
        tracer.finish(2, 1, 80, 30, "done", None);

        let replay = format_trace_replay(&traces_dir, &run_id).unwrap();
        assert!(replay.contains("TRACE REPLAY:"));
        assert!(replay.contains("Replay test prompt"));
        assert!(replay.contains("[TOOL] Tool: read_file"));
        assert!(replay.contains("file contents"));
        assert!(replay.contains("Replay complete:"));
    }

    #[test]
    fn trace_redacts_secrets_before_writing() {
        let dir = tempdir().unwrap();
        let traces_dir = dir.path().join("traces");
        let tracer = Tracer::start(
            &traces_dir,
            "Deploy using key ghp_1234567890abcdefghijklmnopqrstuvwxyz",
            dir.path(),
        )
        .unwrap();
        let run_id = tracer.run_id.clone();
        tracer.record_tool_end(
            "shell",
            "token sk-ant-api03-supersecret9876543210 leaked",
            false,
        );
        tracer.finish(1, 1, 10, 10, "done", None);

        let raw = std::fs::read_to_string(traces_dir.join(format!("{run_id}.jsonl"))).unwrap();
        assert!(!raw.contains("1234567890abcdefghijklmnopqrstuvwxyz"));
        assert!(!raw.contains("supersecret9876543210"));
    }
}
