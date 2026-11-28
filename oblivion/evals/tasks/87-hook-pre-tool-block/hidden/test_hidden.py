import sys
from hooks import run_pre_tool_hook

def test_block_hook():
    res = run_pre_tool_hook([sys.executable, "-c", "import sys; print('Blocked by security'); sys.exit(1)"], "shell_exec", {"cmd": "rm"})
    assert res["allowed"] is False
    assert "Blocked by security" in res["reason"]
