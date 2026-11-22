import json
import pathlib

def test_answer():
    f = pathlib.Path("answer.json")
    assert f.exists(), "answer.json missing"
    data = json.loads(f.read_text(encoding="utf-8"))
    assert "15 mk" in str(data.get("answer", "")).lower() or "15 millikelvin" in str(data.get("answer", "")).lower(), f"Unexpected answer: {data}"
    assert "quantum_computing" in str(data.get("citation", "")).lower(), f"Expected quantum_computing citation, got: {data}"
