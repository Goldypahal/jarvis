from replay_timeline import index_trace_steps

def test_indexing():
    events = [
        {"kind": "model_turn", "text": "thinking"},
        {"kind": "heartbeat"},
        {"kind": "tool_call", "name": "grep"}
    ]
    res = index_trace_steps(events)
    assert len(res) == 2
    assert res[0]["step_index"] == 0
    assert res[1]["step_index"] == 1
