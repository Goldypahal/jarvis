import pathlib, json
from installer import install_gallery_skill

def test_install_files_and_manifest(tmp_path):
    files = {"SKILL.md": "# Title", "script.py": "print(1)"}
    dest = install_gallery_skill("my-tool", files, tmp_path)
    assert (dest / "script.py").read_text(encoding="utf-8") == "print(1)"
    manifest = json.loads((dest / "manifest.json").read_text(encoding="utf-8"))
    assert manifest["skill_name"] == "my-tool"
    assert "installed_at" in manifest
    assert "SKILL.md" in manifest["files"]
