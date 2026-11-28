from replay_timeline import index_trace_steps

def test_filtering():
    events = [
        {"kind": "tool_result", "output": "file contents"},
        {"kind": "ping"},
        {"kind": "model_turn", "text": "done"}
    ]
    res = index_trace_steps(events)
    assert len(res) == 2
    assert res[0]["kind"] == "tool_result"
    assert res[1]["kind"] == "model_turn"
