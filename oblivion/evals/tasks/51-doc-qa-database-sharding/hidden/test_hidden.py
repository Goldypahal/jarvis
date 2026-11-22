import json
import pathlib

def test_answer():
    f = pathlib.Path("answer.json")
    assert f.exists(), "answer.json missing"
    data = json.loads(f.read_text(encoding="utf-8"))
    assert "murmurhash3" in str(data.get("answer", "")).lower(), f"Unexpected answer: {data}"
    assert "database_internals" in str(data.get("citation", "")).lower(), f"Expected database_internals citation, got: {data}"
