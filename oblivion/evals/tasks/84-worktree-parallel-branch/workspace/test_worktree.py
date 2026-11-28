from worktree import create_worktree_record

def test_record_created():
    rec = create_worktree_record("issue-42")
    assert rec["id"] == "issue-42"
    assert rec["branch_name"] == "agent/issue-42"
    assert rec["state"] == "active"
