import pathlib, json, pytest
from approvals import queue_approval

def test_queue_item_persisted():
    item = queue_approval("task-99", "shell_exec", "Run build", risk="ask")
    assert item["task_id"] == "task-99"
    assert item["status"] == "pending"
    data = json.loads(pathlib.Path("approvals.json").read_text(encoding="utf-8"))
    assert any(x["id"] == item["id"] for x in data)

def test_forbidden_rejected():
    with pytest.raises(PermissionError):
        queue_approval("task-1", "delete_all", "Wipe disk", risk="forbidden")
