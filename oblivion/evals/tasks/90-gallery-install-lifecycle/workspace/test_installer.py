import pathlib
from installer import install_gallery_skill

def test_install(tmp_path):
    dest = install_gallery_skill("code-review", {"SKILL.md": "# Code Review"}, tmp_path)
    assert (dest / "SKILL.md").exists()
    assert (dest / "manifest.json").exists()
