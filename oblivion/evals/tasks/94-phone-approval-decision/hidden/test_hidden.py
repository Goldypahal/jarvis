import pytest
from mobile_approval import apply_mobile_decision

def test_invalid_decision():
    items = [{"id": "app-2", "status": "pending"}]
    with pytest.raises(ValueError):
        apply_mobile_decision(items, "app-2", "invalid_choice", "now")

def test_missing_id():
    items = [{"id": "app-2", "status": "pending"}]
    with pytest.raises(ValueError):
        apply_mobile_decision(items, "nonexistent", "approved", "now")
