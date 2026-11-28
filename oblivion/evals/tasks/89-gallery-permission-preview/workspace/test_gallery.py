from gallery import summarize_permissions

def test_safe_skill():
    m = {"name": "summarizer", "permissions": {"filesystem": ["read"]}}
    res = summarize_permissions(m)
    assert res["risk_level"] == "safe"
    assert res["shell"] is False
