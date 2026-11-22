import json
import pathlib

def test_answer():
    f = pathlib.Path("answer.json")
    assert f.exists(), "answer.json missing"
    data = json.loads(f.read_text(encoding="utf-8"))
    assert "traceparent" in str(data.get("answer", "")).lower(), f"Unexpected answer: {data}"
    assert "observability_systems" in str(data.get("citation", "")).lower(), f"Expected observability_systems citation, got: {data}"
