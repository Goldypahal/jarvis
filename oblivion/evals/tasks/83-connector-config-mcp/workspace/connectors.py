import json, os, pathlib

def load_connector(name: str) -> dict:
    p = pathlib.Path("connectors.json")
    data = json.loads(p.read_text(encoding="utf-8"))
    cfg = data.get(name)
    if not cfg:
        raise KeyError(name)
    # Bug: does not resolve ENV: prefix
    return cfg
