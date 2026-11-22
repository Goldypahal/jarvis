import json
import pathlib

def test_answer():
    f = pathlib.Path("answer.json")
    assert f.exists(), "answer.json missing"
    data = json.loads(f.read_text(encoding="utf-8"))
    ans = str(data.get("answer", "")).lower()
    assert "sqrt" in ans or "d_k" in ans or "square root" in ans, f"Unexpected answer: {data}"
    assert "ml_architectures" in str(data.get("citation", "")).lower(), f"Expected ml_architectures citation, got: {data}"
