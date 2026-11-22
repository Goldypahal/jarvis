import json
import pathlib

def test_answer():
    f = pathlib.Path("answer.json")
    assert f.exists(), "answer.json missing"
    data = json.loads(f.read_text(encoding="utf-8"))
    ans = str(data.get("answer", "")).lower()
    assert "ssa" in ans or "static single assignment" in ans, f"Unexpected answer: {data}"
    assert "compiler_design" in str(data.get("citation", "")).lower(), f"Expected compiler_design citation, got: {data}"
