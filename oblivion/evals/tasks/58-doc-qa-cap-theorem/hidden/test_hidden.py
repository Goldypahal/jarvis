import json
import pathlib

def test_answer():
    f = pathlib.Path("answer.json")
    assert f.exists(), "answer.json missing"
    data = json.loads(f.read_text(encoding="utf-8"))
    ans = str(data.get("answer", "")).lower()
    assert "latency" in ans and "consistency" in ans, f"Unexpected answer: {data}"
    assert "distributed_systems_theory" in str(data.get("citation", "")).lower(), f"Expected distributed_systems_theory citation, got: {data}"
