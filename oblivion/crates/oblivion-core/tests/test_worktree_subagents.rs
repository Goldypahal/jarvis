use oblivion_core::worktree::{WorktreeManager, WorktreeStatus};
use std::path::Path;
use std::process::Command;

fn run_git(cwd: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap_or_else(|e| panic!("failed to run git {:?}: {e}", args));
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn setup_test_git_repo(dir: &Path) {
    run_git(dir, &["init"]);
    run_git(dir, &["config", "user.name", "Oblivion Test"]);
    run_git(dir, &["config", "user.email", "test@oblivion.local"]);
    run_git(dir, &["config", "commit.gpgsign", "false"]);

    // Initial files for 3 separate issues
    std::fs::write(
        dir.join("issue_a.py"),
        "def calculate_total():\n    return 100\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("issue_b.py"),
        "def authenticate():\n    return False\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("issue_c.py"),
        "def format_output():\n    return 'raw'\n",
    )
    .unwrap();

    run_git(dir, &["add", "."]);
    run_git(dir, &["commit", "-m", "Initial commit with base issues"]);
}

#[tokio::test]
async fn test_three_agents_parallel_worktrees_and_merge_review() {
    let tmp = tempfile::tempdir().unwrap();
    let repo_dir = tmp.path().join("main_repo");
    std::fs::create_dir_all(&repo_dir).unwrap();
    setup_test_git_repo(&repo_dir);

    let mgr = WorktreeManager::new(&repo_dir).expect("should initialize WorktreeManager");

    // 1. Spawn three write-capable worktrees concurrently for 3 separate issues
    let wt1 = mgr
        .create_worktree("fix-calculation-issue-a")
        .expect("wt1 should be created");
    let wt2 = mgr
        .create_worktree("fix-auth-issue-b")
        .expect("wt2 should be created");
    let wt3 = mgr
        .create_worktree("fix-formatting-issue-c")
        .expect("wt3 should be created");

    assert_eq!(mgr.list_worktrees().len(), 3);

    // 2. Simulate three agents working in parallel in their isolated worktrees
    // Agent 1 fixes issue A in wt1
    std::fs::write(
        wt1.path.join("issue_a.py"),
        "def calculate_total():\n    # Fixed discount calculation\n    return 85\n",
    )
    .unwrap();
    mgr.commit_worktree(
        &wt1.id,
        "Fix issue A: calculate correct total with discount",
    )
    .expect("wt1 commit should succeed");

    // Agent 2 fixes issue B in wt2
    std::fs::write(
        wt2.path.join("issue_b.py"),
        "def authenticate():\n    # Fixed authentication logic\n    return True\n",
    )
    .unwrap();
    mgr.commit_worktree(&wt2.id, "Fix issue B: proper authentication verification")
        .expect("wt2 commit should succeed");

    // Agent 3 fixes issue C in wt3
    std::fs::write(
        wt3.path.join("issue_c.py"),
        "def format_output():\n    # Fixed pretty JSON output\n    return '{\"status\": \"formatted\"}'\n",
    )
    .unwrap();
    mgr.commit_worktree(&wt3.id, "Fix issue C: format JSON output properly")
        .expect("wt3 commit should succeed");

    // 3. Review screen diff inspection
    let diff1 = mgr.get_diff(&wt1.id).expect("diff1 should succeed");
    assert!(diff1.contains("-    return 100"));
    assert!(diff1.contains("+    return 85"));

    let diff2 = mgr.get_diff(&wt2.id).expect("diff2 should succeed");
    assert!(diff2.contains("-    return False"));
    assert!(diff2.contains("+    return True"));

    let diff3 = mgr.get_diff(&wt3.id).expect("diff3 should succeed");
    assert!(diff3.contains("-    return 'raw'"));
    assert!(diff3.contains("+    return '{\"status\": \"formatted\"}'"));

    // 4. Merge all three from the review screen
    mgr.merge_worktree(&wt1.id)
        .expect("merge wt1 should succeed");
    mgr.merge_worktree(&wt2.id)
        .expect("merge wt2 should succeed");
    mgr.merge_worktree(&wt3.id)
        .expect("merge wt3 should succeed");

    // 5. Verify all three fixes are merged into the main repository at the same time
    let file_a = std::fs::read_to_string(repo_dir.join("issue_a.py")).unwrap();
    assert!(
        file_a.contains("return 85"),
        "Fix A must be in main repo: {file_a}"
    );

    let file_b = std::fs::read_to_string(repo_dir.join("issue_b.py")).unwrap();
    assert!(
        file_b.contains("return True"),
        "Fix B must be in main repo: {file_b}"
    );

    let file_c = std::fs::read_to_string(repo_dir.join("issue_c.py")).unwrap();
    assert!(
        file_c.contains("return '{\"status\": \"formatted\"}'"),
        "Fix C must be in main repo: {file_c}"
    );

    // Worktree statuses must all be Merged and worktree directories removed
    let list = mgr.list_worktrees();
    assert_eq!(list.len(), 3);
    for item in list {
        assert_eq!(item.status, WorktreeStatus::Merged);
        assert!(
            !item.path.exists(),
            "Worktree directory should be cleaned up after merge"
        );
    }
}

#[tokio::test]
async fn test_worktree_rejection_discards_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let repo_dir = tmp.path().join("main_repo");
    std::fs::create_dir_all(&repo_dir).unwrap();
    setup_test_git_repo(&repo_dir);

    let mgr = WorktreeManager::new(&repo_dir).unwrap();

    let wt = mgr.create_worktree("bad-unwanted-change").unwrap();

    // Agent writes bad code in the worktree
    std::fs::write(
        wt.path.join("issue_a.py"),
        "def calculate_total():\n    return -999999\n",
    )
    .unwrap();
    mgr.commit_worktree(&wt.id, "Malicious or broken change")
        .unwrap();

    let diff = mgr.get_diff(&wt.id).unwrap();
    assert!(diff.contains("-999999"));

    // Reject from the review screen
    mgr.reject_worktree(&wt.id).expect("reject should succeed");

    // Main repo must be untouched
    let file_a = std::fs::read_to_string(repo_dir.join("issue_a.py")).unwrap();
    assert!(file_a.contains("return 100"));
    assert!(!file_a.contains("-999999"));

    let list = mgr.list_worktrees();
    let rejected = list.iter().find(|w| w.id == wt.id).unwrap();
    assert_eq!(rejected.status, WorktreeStatus::Rejected);
    assert!(
        !wt.path.exists(),
        "Worktree folder must be deleted on reject"
    );
}
