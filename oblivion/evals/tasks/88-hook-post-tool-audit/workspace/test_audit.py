import pathlib, json
from audit import record_post_tool_event, AUDIT_LOG

def test_record():
    if AUDIT_LOG.exists():
        AUDIT_LOG.unlink()
    record_post_tool_event("web_fetch", 45.2, "ok")
    assert AUDIT_LOG.exists()
    lines = AUDIT_LOG.read_text(encoding="utf-8").strip().splitlines()
    assert len(lines) == 1
    data = json.loads(lines[0])
    assert data["tool"] == "web_fetch"
    assert data["duration_ms"] == 45.2
    assert data["status"] == "ok"
