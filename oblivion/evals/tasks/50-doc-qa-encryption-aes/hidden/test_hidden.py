import json
import pathlib

def test_answer():
    f = pathlib.Path("answer.json")
    assert f.exists(), "answer.json missing"
    data = json.loads(f.read_text(encoding="utf-8"))
    assert "128" in str(data.get("answer", "")), f"Unexpected answer: {data}"
    assert "cryptography_handbook" in str(data.get("citation", "")).lower(), f"Expected cryptography_handbook citation, got: {data}"
