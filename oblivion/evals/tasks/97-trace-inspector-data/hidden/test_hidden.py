from trace_inspector import format_step_inspector

def test_model_turn():
    step = {"kind": "model_turn", "text": "Analyzing the code..."}
    res = format_step_inspector(step)
    assert res["title"] == "Model Response"
    assert res["badge_kind"] == "model"
    assert res["has_diff"] is False
