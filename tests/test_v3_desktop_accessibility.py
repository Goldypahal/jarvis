import pathlib
import shutil
import subprocess


ROOT = pathlib.Path(__file__).resolve().parents[1]


def test_desktop_wcag_aa_and_evidence_distinction_contracts():
    html = (ROOT / "web" / "templates" / "index.html").read_text(encoding="utf-8")
    css = (ROOT / "web" / "static" / "css" / "oblivion.css").read_text(encoding="utf-8")
    js = (ROOT / "web" / "static" / "js" / "oblivion.js").read_text(encoding="utf-8")

    # WCAG 2.2 AA structural requirements
    assert '<html lang="en">' in html
    assert "<title>" in html
    assert 'aria-live="polite"' in html
    assert ":focus-visible" in css

    # UI distinction between verified tool evidence and model text
    assert ".ob-evidence-badge" in css
    assert ".ob-model-text-badge" in css
    assert "renderSourceBadge" in js
    assert "/api/v1/capabilities" in js

    # JS syntax check if node is installed
    node = shutil.which("node")
    if node:
        res = subprocess.run(
            [node, "--check", str(ROOT / "web" / "static" / "js" / "oblivion.js")],
            capture_output=True,
            text=True,
        )
        assert res.returncode == 0, res.stderr
