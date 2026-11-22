import json
import pathlib

def test_answer():
    f = pathlib.Path("answer.json")
    assert f.exists(), "answer.json missing"
    data = json.loads(f.read_text(encoding="utf-8"))
    ans = str(data.get("answer", ""))
    assert "16" in ans and "64" in ans, f"Unexpected answer: {data}"
    assert "database_internals" in str(data.get("citation", "")).lower(), f"Expected database_internals citation, got: {data}"
