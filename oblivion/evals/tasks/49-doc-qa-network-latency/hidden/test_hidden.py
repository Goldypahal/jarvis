import json
import pathlib

def test_answer():
    f = pathlib.Path("answer.json")
    assert f.exists(), "answer.json missing"
    data = json.loads(f.read_text(encoding="utf-8"))
    ans = str(data.get("answer", "")).lower()
    assert "0" in ans or "zero" in ans, f"Unexpected answer: {data}"
    assert "network_protocols" in str(data.get("citation", "")).lower(), f"Expected network_protocols citation, got: {data}"
