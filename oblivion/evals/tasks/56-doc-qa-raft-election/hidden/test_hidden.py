import json
import pathlib

def test_answer():
    f = pathlib.Path("answer.json")
    assert f.exists(), "answer.json missing"
    data = json.loads(f.read_text(encoding="utf-8"))
    assert "150" in str(data.get("answer", "")) and "300" in str(data.get("answer", "")), f"Unexpected answer: {data}"
    assert "distributed_consensus" in str(data.get("citation", "")).lower(), f"Expected distributed_consensus citation, got: {data}"
