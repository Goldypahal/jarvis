import pathlib
from eval_saver import convert_failed_trace_to_eval

def test_save_eval(tmp_path):
    trace = {
        "prompt": "Reverse numbers in data.txt",
        "initial_files": {"data.txt": "1 2 3"},
        "expected_check": "assert open('data.txt').read() == '3 2 1'"
    }
    target = tmp_path / "81-new-eval"
    convert_failed_trace_to_eval(trace, target)
    assert (target / "prompt.txt").exists()
    assert (target / "workspace" / "data.txt").exists()
    assert (target / "hidden" / "test_hidden.py").exists()
