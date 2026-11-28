import pathlib, json
from audit import record_post_tool_event, AUDIT_LOG

def test_multiple_records():
    if AUDIT_LOG.exists():
        AUDIT_LOG.unlink()
    record_post_tool_event("grep", 12.0, "ok")
    record_post_tool_event("edit_file", 25.5, "error")
    lines = AUDIT_LOG.read_text(encoding="utf-8").strip().splitlines()
    assert len(lines) == 2
    d1 = json.loads(lines[0])
    d2 = json.loads(lines[1])
    assert d1["tool"] == "grep"
    assert d2["tool"] == "edit_file"
    assert "timestamp" in d1
