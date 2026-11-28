from mobile_approval import apply_mobile_decision

def test_approve():
    items = [{"id": "app-1", "status": "pending"}]
    updated = apply_mobile_decision(items, "app-1", "approved", "2026-11-28T12:00:00Z")
    assert updated["status"] == "approved"
    assert updated["resolved_at"] == "2026-11-28T12:00:00Z"
