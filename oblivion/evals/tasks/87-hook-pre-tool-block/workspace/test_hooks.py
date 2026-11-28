import sys
from hooks import run_pre_tool_hook

def test_allow_echo():
    res = run_pre_tool_hook([sys.executable, "-c", "import sys; sys.exit(0)"], "read_file", {})
    assert res["allowed"] is True
