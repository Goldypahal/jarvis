import pathlib
from eval_saver import convert_failed_trace_to_eval

def test_hidden_content(tmp_path):
    trace = {
        "prompt": "Do task",
        "initial_files": {"a.txt": "hello"},
        "expected_check": "assert True"
    }
    t = tmp_path / "eval-x"
    convert_failed_trace_to_eval(trace, t)
    p_text = (t / "prompt.txt").read_text(encoding="utf-8")
    assert p_text == "Do task"
    test_code = (t / "hidden" / "test_hidden.py").read_text(encoding="utf-8")
    assert "def test_hidden():" in test_code
