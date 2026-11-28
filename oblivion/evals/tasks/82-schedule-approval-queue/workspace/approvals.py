import json, pathlib, time, uuid

APPROVALS_FILE = pathlib.Path("approvals.json")

def queue_approval(task_id: str, tool_name: str, summary: str, risk: str = "ask") -> dict:
    # Stubs
    return {}
