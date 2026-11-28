import pathlib, pytest
from approvals import queue_approval

def test_queue_pending():
    item = queue_approval("task-1", "edit_file", "Update config", risk="ask")
    assert item["status"] == "pending"
    assert item["tool_name"] == "edit_file"
