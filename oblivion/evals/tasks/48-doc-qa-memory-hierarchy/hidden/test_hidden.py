import json
import pathlib

def test_answer():
    f = pathlib.Path("answer.json")
    assert f.exists(), "answer.json missing"
    data = json.loads(f.read_text(encoding="utf-8"))
    assert "4" in str(data.get("answer", "")), f"Unexpected answer: {data}"
    assert "computer_architecture" in str(data.get("citation", "")).lower(), f"Expected computer_architecture citation, got: {data}"
