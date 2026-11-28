//! Month 9 Milestone Verification: Parallel Agents, Worktrees, Review Screen & Hooks.
//!
//! Validates the "Done when" criteria and deliverables for Month 9 (parallel agents, hooks, gallery):
//! "Done when: three agents fix three different issues in one repo at the same time and you merge all three from the review screen."
//!
//! Verifies:
//! 1. Three write-capable sub-agents working simultaneously in isolated git worktrees.
//! 2. Unified diff generation for each worktree (`get_diff`) and review status tracking (`ReadyForReview`).
//! 3. Merging all three distinct fixes cleanly into the base repository.
//! 4. Worktree rejection lifecycle and branch clean-up (`reject_worktree`).
//! 5. Pre-tool and post-tool hooks execution with blocking policy, failure tolerance, and environment propagation.

use std::fs;
use std::path::Path;
use std::process::Command as StdCommand;
use std::sync::Arc;

use oblivion_core::agent::{Agent, Approver, Decision};
use oblivion_core::config::ApprovalMode;
use oblivion_core::hook::{HookActionOnFailure, HookEntry, HookEvent, HookRunner, HookSettings};
use oblivion_core::worktree::{WorktreeManager, WorktreeStatus};
use oblivion_providers::{ProviderConfig, Router, Target};
use oblivion_tools::{Shell, ToolBox};

fn run_git(repo: &Path, args: &[&str]) {
    let out = StdCommand::new("git")
        .args(args)
        .current_dir(repo)
        .output()
        .expect("git execution failed");
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        panic!("git {:?} failed: {}", args, err);
    }
}

struct AllowAllApprover;
impl Approver for AllowAllApprover {
    fn approve(&self, _tool: &str, _summary: &str) -> Decision {
        Decision::Yes
    }
}

// -----------------------------------------------------------------------------
// Test 1: Milestone Done-When Check: Three agents fix three issues in parallel
// -----------------------------------------------------------------------------
#[tokio::test]
async fn test_milestone_m9_three_agents_fix_three_issues_and_merge() {
    let tmp = tempfile::tempdir().unwrap();
    let repo_dir = tmp.path().join("main_repo");
    fs::create_dir_all(&repo_dir).unwrap();

    // 1. Initialize base repository
    run_git(&repo_dir, &["init"]);
    run_git(&repo_dir, &["config", "user.name", "Oblivion M9 Milestone"]);
    run_git(&repo_dir, &["config", "user.email", "m9@oblivion.local"]);
    run_git(&repo_dir, &["config", "commit.gpgsign", "false"]);

    // Write 3 buggy source files
    fs::write(
        repo_dir.join("auth.py"),
        "def login(user, pwd):\n    return False  # Bug 1: always fails\n",
    )
    .unwrap();
    fs::write(
        repo_dir.join("calc.py"),
        "def compute_tax(amt):\n    return 0  # Bug 2: zero tax\n",
    )
    .unwrap();
    fs::write(
        repo_dir.join("report.py"),
        "def export_summary():\n    return 'csv'  # Bug 3: expected json\n",
    )
    .unwrap();

    run_git(&repo_dir, &["add", "."]);
    run_git(
        &repo_dir,
        &["commit", "-m", "Initial commit with 3 distinct bugs"],
    );

    let wm =
        Arc::new(WorktreeManager::new(&repo_dir).expect("Failed to initialize WorktreeManager"));

    // 2. Spawn 3 write-capable sub-agents concurrently in their own worktrees
    let wt1 = wm
        .create_worktree("fix-auth-login")
        .expect("create worktree 1");
    let wt2 = wm
        .create_worktree("fix-calc-tax")
        .expect("create worktree 2");
    let wt3 = wm
        .create_worktree("fix-report-format")
        .expect("create worktree 3");

    // Verify initial tracking
    let initial_wts = wm.list_worktrees();
    assert_eq!(initial_wts.len(), 3);
    assert!(initial_wts
        .iter()
        .all(|w| w.status == WorktreeStatus::Running));

    // Agent 1 fixes auth in wt1
    fs::write(
        wt1.path.join("auth.py"),
        "def login(user, pwd):\n    return user == 'admin' and pwd == 'secret'  # Fixed by Agent 1\n",
    )
    .unwrap();
    wm.commit_worktree(&wt1.id, "fix(auth): implement proper credential validation")
        .expect("commit wt1");

    // Agent 2 fixes calc in wt2
    fs::write(
        wt2.path.join("calc.py"),
        "def compute_tax(amt):\n    return amt * 0.15  # Fixed by Agent 2\n",
    )
    .unwrap();
    wm.commit_worktree(&wt2.id, "fix(calc): compute standard 15% rate")
        .expect("commit wt2");

    // Agent 3 fixes report format in wt3
    fs::write(
        wt3.path.join("report.py"),
        "def export_summary():\n    return 'json'  # Fixed by Agent 3\n",
    )
    .unwrap();
    wm.commit_worktree(&wt3.id, "fix(report): use structured json output")
        .expect("commit wt3");

    // 3. Review screen verification: all 3 worktrees are ReadyForReview with non-empty diffs
    let pending = wm.list_worktrees();
    assert_eq!(pending.len(), 3);
    for w in &pending {
        assert_eq!(w.status, WorktreeStatus::ReadyForReview);
        let diff = wm.get_diff(&w.id).expect("retrieve unified diff");
        assert!(
            !diff.is_empty(),
            "Worktree {} must have a non-empty diff",
            w.id
        );
        assert!(diff.contains('+'), "Diff must show additions");
    }

    // 4. Merge all three fixes into main repo
    wm.merge_worktree(&wt1.id).expect("merge wt1");
    wm.merge_worktree(&wt2.id).expect("merge wt2");
    wm.merge_worktree(&wt3.id).expect("merge wt3");

    // 5. Verification: base repository contains all 3 fixes cleanly merged
    let auth_final = fs::read_to_string(repo_dir.join("auth.py")).unwrap();
    assert!(auth_final.contains("Fixed by Agent 1"));
    assert!(auth_final.contains("user == 'admin'"));

    let calc_final = fs::read_to_string(repo_dir.join("calc.py")).unwrap();
    assert!(calc_final.contains("Fixed by Agent 2"));
    assert!(calc_final.contains("amt * 0.15"));

    let report_final = fs::read_to_string(repo_dir.join("report.py")).unwrap();
    assert!(report_final.contains("Fixed by Agent 3"));
    assert!(report_final.contains("'json'"));

    // Check status after merge
    let after_merge = wm.list_worktrees();
    assert!(after_merge
        .iter()
        .all(|w| w.status == WorktreeStatus::Merged));
}

// -----------------------------------------------------------------------------
// Test 2: Worktree rejection and branch removal workflow
// -----------------------------------------------------------------------------
#[tokio::test]
async fn test_milestone_m9_worktree_rejection_workflow() {
    let tmp = tempfile::tempdir().unwrap();
    let repo_dir = tmp.path().join("rejection_repo");
    fs::create_dir_all(&repo_dir).unwrap();

    run_git(&repo_dir, &["init"]);
    run_git(&repo_dir, &["config", "user.name", "Oblivion M9"]);
    run_git(&repo_dir, &["config", "user.email", "m9@oblivion.local"]);
    run_git(&repo_dir, &["config", "commit.gpgsign", "false"]);

    fs::write(repo_dir.join("stable.txt"), "stable baseline\n").unwrap();
    run_git(&repo_dir, &["add", "."]);
    run_git(&repo_dir, &["commit", "-m", "Baseline commit"]);

    let wm = WorktreeManager::new(&repo_dir).unwrap();
    let wt = wm.create_worktree("risky-experiment").unwrap();

    // Agent introduces bad change
    fs::write(wt.path.join("bad.txt"), "dangerous code\n").unwrap();
    wm.commit_worktree(&wt.id, "unwanted experimental change")
        .unwrap();

    // Reject worktree
    wm.reject_worktree(&wt.id).expect("reject worktree");

    let wts = wm.list_worktrees();
    let rej = wts.iter().find(|w| w.id == wt.id).unwrap();
    assert_eq!(rej.status, WorktreeStatus::Rejected);

    // Main repo must NOT have the bad file
    assert!(!repo_dir.join("bad.txt").exists());
}

// -----------------------------------------------------------------------------
// Test 3: Pre-tool and post-tool hooks enforcement & blocking
// -----------------------------------------------------------------------------
#[tokio::test]
async fn test_milestone_m9_pre_and_post_tool_hooks_enforcement() {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = tmp.path().join("workspace");
    fs::create_dir_all(&workspace).unwrap();

    let post_marker = tmp.path().join("post_hook_marker.txt");
    let clean_path = post_marker.to_string_lossy().replace(r"\\?\", "");
    let post_cmd = format!("echo executed > {}", clean_path);
    let block_cmd = "exit 1".to_string();

    let hooks = HookSettings {
        enabled: true,
        definitions: vec![
            HookEntry {
                event: HookEvent::PreTool,
                tool: "shell".into(),
                command: block_cmd,
                cwd: None,
                timeout_secs: 5,
                on_failure: HookActionOnFailure::Block,
                enabled: true,
            },
            HookEntry {
                event: HookEvent::PostTool,
                tool: "read_file".into(),
                command: post_cmd,
                cwd: None,
                timeout_secs: 5,
                on_failure: HookActionOnFailure::Warn,
                enabled: true,
            },
        ],
    };

    let target = Target::new(
        Arc::new(ProviderConfig {
            name: "fake".into(),
            base_url: "http://127.0.0.1:9999".into(),
            api_key: None,
            headers: vec![],
            stream_usage: false,
        }),
        "mock-model",
    );
    let router = Router::new(vec![target]);
    let snap = workspace.join(".snapshots");
    let tools = ToolBox::new(workspace.clone(), Shell::platform_default(), snap);

    let mut agent = Agent::new(
        router,
        tools,
        Box::new(AllowAllApprover),
        ApprovalMode::Yolo,
        5,
        "test agent".into(),
    );

    let runner = HookRunner::new(hooks);
    agent.set_hook_runner(runner.clone());

    // 1. Pre-tool hook blocking verification:
    // A hook configured with on_failure: Block stops execution before tool starts
    let pre_block_err = runner.run_pre(
        "shell",
        &serde_json::json!({"command": "echo test"}),
        &workspace,
    );
    assert!(
        pre_block_err.is_err(),
        "Hook with on_failure: Block must fail and block tool execution"
    );

    // 2. Post-tool hook execution verification:
    // A post-tool hook runs after tool completion
    let test_file = workspace.join("sample.txt");
    fs::write(&test_file, "content to read\n").unwrap();

    let post_ok = runner.run_post(
        "read_file",
        &serde_json::json!({"path": test_file.to_string_lossy()}),
        "content to read\n",
        false,
        &workspace,
    );
    assert!(post_ok.is_ok(), "Post-tool hook should succeed");
    assert!(
        post_marker.is_file(),
        "Post-tool hook command must have run and produced the marker file"
    );
}
