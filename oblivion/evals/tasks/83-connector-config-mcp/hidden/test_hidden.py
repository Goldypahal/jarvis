import os, pytest
from connectors import load_connector

def test_env_resolution():
    os.environ["GITHUB_TOKEN"] = "ghp_topsecret_xyz"
    cfg = load_connector("github")
    assert cfg["api_key"] == "ghp_topsecret_xyz"

def test_missing_connector():
    with pytest.raises(KeyError):
        load_connector("nonexistent")
