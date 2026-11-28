"""Test documentation completeness and link integrity for Month 10 release."""

import pathlib
import pytest

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent
DOCS_DIR = REPO_ROOT / "docs"

REQUIRED_DOCS = [
    "INSTALL.md",
    "FIRST_HOUR.md",
    "SAFETY_MODEL.md",
    "WRITING_A_SKILL.md",
    "ADDING_A_CONNECTOR.md",
]


def test_required_docs_exist_and_non_empty():
    for doc_name in REQUIRED_DOCS:
        doc_path = DOCS_DIR / doc_name
        assert doc_path.is_file(), f"Missing required documentation: {doc_path}"
        content = doc_path.read_text(encoding="utf-8").strip()
        lines = content.splitlines()
        assert len(lines) >= 40, f"{doc_name} is too brief ({len(lines)} lines; expected >= 40)"
        assert content.startswith("# "), f"{doc_name} must start with top-level H1 header"


def test_readme_links_all_guides():
    readme_path = REPO_ROOT / "README.md"
    assert readme_path.is_file()
    readme_text = readme_path.read_text(encoding="utf-8")
    for doc_name in REQUIRED_DOCS:
        assert doc_name in readme_text, f"README.md must link to docs/{doc_name}"


def test_first_hour_walkthrough_covers_five_tasks():
    first_hour_path = DOCS_DIR / "FIRST_HOUR.md"
    assert first_hour_path.is_file()
    text = first_hour_path.read_text(encoding="utf-8").lower()
    # Must cover 5 distinct task types per roadmap done-when criteria
    assert "task 1" in text or "coding" in text
    assert "task 2" in text or "document" in text or "collection" in text
    assert "task 3" in text or "voice" in text or "phone" in text
    assert "task 4" in text or "schedule" in text or "automation" in text
    assert "task 5" in text or "screen" in text or "computer" in text


def test_safety_model_covers_core_mechanisms():
    safety_path = DOCS_DIR / "SAFETY_MODEL.md"
    assert safety_path.is_file()
    text = safety_path.read_text(encoding="utf-8").lower()
    assert "untrusted" in text
    assert "sandbox" in text
    assert "secrets" in text
    assert "network" in text
    assert "approvals" in text


def test_writing_a_skill_covers_schema_and_permissions():
    skill_doc = DOCS_DIR / "WRITING_A_SKILL.md"
    assert skill_doc.is_file()
    text = skill_doc.read_text(encoding="utf-8")
    assert "SKILL.md" in text
    assert "permissions" in text.lower()
    assert "hooks" in text.lower()


def test_adding_connector_covers_mcp_and_keyring():
    connector_doc = DOCS_DIR / "ADDING_A_CONNECTOR.md"
    assert connector_doc.is_file()
    text = connector_doc.read_text(encoding="utf-8")
    assert "MCP" in text
    assert "Credential Manager" in text or "keyring" in text.lower()
