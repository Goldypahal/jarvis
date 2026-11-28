import os
from connectors import load_connector

def test_load_basic():
    os.environ["GITHUB_TOKEN"] = "ghp_secret123"
    cfg = load_connector("github")
    assert cfg["command"] == "mcp-github"
