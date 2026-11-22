//! Write-capable sub-agents in git worktrees with review & merge management (Month 9).
//!
//! Provides:
//! - Isolated git worktree lifecycle (`create_worktree`, `commit_worktree`, `get_diff`)
//! - Non-conflicting parallel execution of write-capable sub-agents
//! - Review screen merge & reject workflow (`merge_worktree`, `reject_worktree`)

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use chrono::Utc;
use serde::{Deserialize, Serialize};

static NEXT_WT_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorktreeStatus {
    Running,
    ReadyForReview,
    Merged,
    Rejected,
    Failed(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorktreeInfo {
    pub id: String,
    pub task_name: String,
    pub branch: String,
    pub base_branch: String,
    pub path: PathBuf,
    pub status: WorktreeStatus,
    pub created_at: String,
    pub diff_stat: Option<String>,
}

#[derive(Debug)]
pub enum WorktreeError {
    NotGitRepo(String),
    CommandFailed(String),
    NotFound(String),
    MergeConflict(String),
    Io(std::io::Error),
}

impl std::fmt::Display for WorktreeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotGitRepo(msg) => write!(f, "not a git repository: {msg}"),
            Self::CommandFailed(msg) => write!(f, "git command failed: {msg}"),
            Self::NotFound(id) => write!(f, "worktree '{id}' not found"),
            Self::MergeConflict(msg) => write!(f, "merge conflict: {msg}"),
            Self::Io(e) => write!(f, "I/O error: {e}"),
        }
    }
}

impl std::error::Error for WorktreeError {}

impl From<std::io::Error> for WorktreeError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

#[derive(Debug)]
struct WorktreeEntry {
    info: WorktreeInfo,
}

#[derive(Clone)]
pub struct WorktreeManager {
    repo_root: PathBuf,
    worktrees_dir: PathBuf,
    base_branch: String,
    entries: Arc<Mutex<Vec<WorktreeEntry>>>,
}

fn strip_verbatim(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else if let Some(stripped) = s.strip_prefix(r"//?/") {
        PathBuf::from(stripped)
    } else {
        path.to_path_buf()
    }
}

fn run_git_cmd(cwd: &Path, args: &[&str]) -> Result<String, WorktreeError> {
    let clean_cwd = strip_verbatim(cwd);
    let output = Command::new("git")
        .args(args)
        .current_dir(&clean_cwd)
        .output()
        .map_err(|e| WorktreeError::CommandFailed(format!("failed to spawn git: {e}")))?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(WorktreeError::CommandFailed(if err.is_empty() {
            String::from_utf8_lossy(&output.stdout).trim().to_string()
        } else {
            err
        }));
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn slugify(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_lowercase()
}

impl WorktreeManager {
    /// Initialize a WorktreeManager for a given repository root.
    pub fn new(repo_root: &Path) -> Result<Self, WorktreeError> {
        let canonical = repo_root
            .canonicalize()
            .unwrap_or_else(|_| repo_root.to_path_buf());
        let repo_root = strip_verbatim(&canonical);

        // Verify inside git repository
        let is_inside = run_git_cmd(&repo_root, &["rev-parse", "--is-inside-work-tree"])?;
        if is_inside != "true" {
            return Err(WorktreeError::NotGitRepo(repo_root.display().to_string()));
        }

        // Detect current base branch or fallback to HEAD / main
        let base_branch = run_git_cmd(&repo_root, &["rev-parse", "--abbrev-ref", "HEAD"])
            .unwrap_or_else(|_| "main".to_string());

        let worktrees_dir = repo_root.join(".oblivion").join("worktrees");
        std::fs::create_dir_all(&worktrees_dir)?;

        Ok(Self {
            repo_root,
            worktrees_dir,
            base_branch,
            entries: Arc::new(Mutex::new(Vec::new())),
        })
    }

    pub fn repo_root(&self) -> &Path {
        &self.repo_root
    }

    pub fn base_branch(&self) -> &str {
        &self.base_branch
    }

    /// Create a new isolated git worktree for a write-capable subagent task.
    pub fn create_worktree(&self, task_name: &str) -> Result<WorktreeInfo, WorktreeError> {
        let seq = NEXT_WT_ID.fetch_add(1, Ordering::Relaxed);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis()
            % 0xFFFF;
        let id = format!("wt-{stamp:04x}-{seq:02x}");
        let slug = slugify(task_name);
        let branch = format!("subagent/{id}-{slug}");
        let wt_path = strip_verbatim(&self.worktrees_dir.join(&id));

        if wt_path.exists() {
            let _ = run_git_cmd(
                &self.repo_root,
                &["worktree", "remove", "--force", &wt_path.to_string_lossy()],
            );
            let _ = std::fs::remove_dir_all(&wt_path);
        }

        // git worktree add -b <branch> <path> HEAD
        run_git_cmd(
            &self.repo_root,
            &[
                "worktree",
                "add",
                "-b",
                &branch,
                &wt_path.to_string_lossy(),
                "HEAD",
            ],
        )?;

        let info = WorktreeInfo {
            id: id.clone(),
            task_name: task_name.to_string(),
            branch,
            base_branch: self.base_branch.clone(),
            path: wt_path,
            status: WorktreeStatus::Running,
            created_at: Utc::now().to_rfc3339(),
            diff_stat: None,
        };

        let mut lock = self.entries.lock().unwrap();
        lock.push(WorktreeEntry { info: info.clone() });

        Ok(info)
    }

    /// Commit all modified files in the worktree.
    pub fn commit_worktree(&self, id: &str, message: &str) -> Result<(), WorktreeError> {
        let (path, _branch) = {
            let lock = self.entries.lock().unwrap();
            let entry = lock
                .iter()
                .find(|e| e.info.id == id)
                .ok_or_else(|| WorktreeError::NotFound(id.to_string()))?;
            (entry.info.path.clone(), entry.info.branch.clone())
        };

        // Add all changed files
        run_git_cmd(&path, &["add", "-A"])?;

        // Check if anything to commit
        let status = run_git_cmd(&path, &["status", "--porcelain"])?;
        if !status.trim().is_empty() {
            run_git_cmd(&path, &["commit", "-m", message])?;
        }

        // Update status to ReadyForReview and update diff_stat
        let stat = run_git_cmd(
            &path,
            &["diff", "--stat", &format!("{}...", self.base_branch)],
        )
        .ok()
        .filter(|s| !s.trim().is_empty());

        let mut lock = self.entries.lock().unwrap();
        if let Some(entry) = lock.iter_mut().find(|e| e.info.id == id) {
            entry.info.status = WorktreeStatus::ReadyForReview;
            entry.info.diff_stat = stat;
        }

        Ok(())
    }

    /// Get the unified git diff of changes in the worktree compared to base.
    pub fn get_diff(&self, id: &str) -> Result<String, WorktreeError> {
        let (path, branch) = {
            let lock = self.entries.lock().unwrap();
            let entry = lock
                .iter()
                .find(|e| e.info.id == id)
                .ok_or_else(|| WorktreeError::NotFound(id.to_string()))?;
            (entry.info.path.clone(), entry.info.branch.clone())
        };

        // If the worktree still exists, inspect diff directly
        if path.exists() {
            // Check uncommitted changes first
            let uncommitted = run_git_cmd(&path, &["diff"])?;
            let committed = run_git_cmd(&path, &["diff", &format!("{}...HEAD", self.base_branch)])
                .unwrap_or_default();

            if uncommitted.is_empty() {
                Ok(committed)
            } else if committed.is_empty() {
                Ok(uncommitted)
            } else {
                Ok(format!("{committed}\n{uncommitted}"))
            }
        } else {
            // Compare branch against base branch from main repo
            run_git_cmd(
                &self.repo_root,
                &["diff", &format!("{}...{}", self.base_branch, branch)],
            )
        }
    }

    /// Merge the subagent worktree branch into the base repository branch.
    pub fn merge_worktree(&self, id: &str) -> Result<(), WorktreeError> {
        let (path, branch, task_name) = {
            let lock = self.entries.lock().unwrap();
            let entry = lock
                .iter()
                .find(|e| e.info.id == id)
                .ok_or_else(|| WorktreeError::NotFound(id.to_string()))?;
            (
                entry.info.path.clone(),
                entry.info.branch.clone(),
                entry.info.task_name.clone(),
            )
        };

        // Ensure any pending changes inside worktree are committed first
        if path.exists() {
            let _ = run_git_cmd(&path, &["add", "-A"]);
            let status = run_git_cmd(&path, &["status", "--porcelain"]).unwrap_or_default();
            if !status.trim().is_empty() {
                let _ = run_git_cmd(&path, &["commit", "-m", &format!("WIP: {task_name}")]);
            }
        }

        // Merge branch in the main repo root
        let msg = format!("Merge subagent worktree {id}: {task_name}");
        let merge_res = run_git_cmd(&self.repo_root, &["merge", "--no-ff", &branch, "-m", &msg]);
        if let Err(e) = merge_res {
            // If merge failed, abort merge attempt in main repo
            let _ = run_git_cmd(&self.repo_root, &["merge", "--abort"]);
            return Err(WorktreeError::MergeConflict(e.to_string()));
        }

        // Clean up worktree directory
        if path.exists() {
            let _ = run_git_cmd(
                &self.repo_root,
                &["worktree", "remove", "--force", &path.to_string_lossy()],
            );
            let _ = std::fs::remove_dir_all(&path);
        }

        // Delete the merged feature branch
        let _ = run_git_cmd(&self.repo_root, &["branch", "-d", &branch]);

        // Update status to Merged
        let mut lock = self.entries.lock().unwrap();
        if let Some(entry) = lock.iter_mut().find(|e| e.info.id == id) {
            entry.info.status = WorktreeStatus::Merged;
        }

        Ok(())
    }

    /// Reject and discard a worktree and its changes.
    pub fn reject_worktree(&self, id: &str) -> Result<(), WorktreeError> {
        let (path, branch) = {
            let lock = self.entries.lock().unwrap();
            let entry = lock
                .iter()
                .find(|e| e.info.id == id)
                .ok_or_else(|| WorktreeError::NotFound(id.to_string()))?;
            (entry.info.path.clone(), entry.info.branch.clone())
        };

        // Remove worktree
        if path.exists() {
            let _ = run_git_cmd(
                &self.repo_root,
                &["worktree", "remove", "--force", &path.to_string_lossy()],
            );
            let _ = std::fs::remove_dir_all(&path);
        }

        // Force delete the rejected branch
        let _ = run_git_cmd(&self.repo_root, &["branch", "-D", &branch]);

        // Update status to Rejected
        let mut lock = self.entries.lock().unwrap();
        if let Some(entry) = lock.iter_mut().find(|e| e.info.id == id) {
            entry.info.status = WorktreeStatus::Rejected;
        }

        Ok(())
    }

    /// List all tracked worktrees.
    pub fn list_worktrees(&self) -> Vec<WorktreeInfo> {
        let lock = self.entries.lock().unwrap();
        lock.iter().map(|e| e.info.clone()).collect()
    }
}
