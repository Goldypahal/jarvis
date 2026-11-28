from worktree import create_worktree_record

def test_custom_prefix():
    rec = create_worktree_record("bug-101", "fix")
    assert rec["branch_name"] == "fix/bug-101"
    assert "bug-101" in rec["path"]
    assert rec["state"] == "active"
