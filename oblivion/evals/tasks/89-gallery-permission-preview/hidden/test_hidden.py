from gallery import summarize_permissions

def test_high_risk_shell():
    m = {"name": "ci-runner", "permissions": {"shell": True, "network": ["github.com"]}}
    res = summarize_permissions(m)
    assert res["risk_level"] == "high"
    assert res["shell"] is True

def test_medium_risk_network():
    m = {"name": "weather", "permissions": {"network": ["api.weather.com"]}}
    res = summarize_permissions(m)
    assert res["risk_level"] == "medium"
    assert res["shell"] is False
