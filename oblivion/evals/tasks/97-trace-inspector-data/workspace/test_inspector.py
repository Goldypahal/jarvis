from trace_inspector import format_step_inspector

def test_tool_call():
    step = {"kind": "tool_call", "name": "edit_file", "args": {"path": "a.txt", "content": "xyz"}}
    res = format_step_inspector(step)
    assert res["title"] == "Tool Call: edit_file"
    assert res["badge_kind"] == "tool"
    assert "a.txt" in res["details_json"]
    assert res["has_diff"] is True
