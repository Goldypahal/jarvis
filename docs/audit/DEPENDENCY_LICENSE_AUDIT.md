# Dependency & License Audit (`DEPENDENCY_LICENSE_AUDIT.md`)

- **Audit Date**: 2026-12-03
- **Rust Lockfile**: `oblivion/Cargo.lock` — **503** total locked packages across 8 workspace crates (`oblivion-cli`, `oblivion-core`, `oblivion-mcp`, `oblivion-policy`, `oblivion-providers`, `oblivion-skills`, `oblivion-store`, `oblivion-tools`).
- **Python Dependencies (`requirements.txt`)**:
  - `Flask>=3.0.0,<4.0.0` (BSD-3-Clause)
  - `pydantic>=2.0.0` (MIT)
  - `aiohttp>=3.8.0` (Apache-2.0)
  - `requests>=2.28.0` (Apache-2.0)
  - `pytest>=7.0.0` (MIT)

## Upstream Reference License Review
- **NousResearch/hermes-agent**: MIT License (per Master SRS Section 13).
- **openclaw/openclaw**: MIT License (per Master SRS Section 13).
- **Policy**: Jarvis implements equivalent tested behavior independently; no upstream source code, branding, logos, or prompts are copied without explicit attribution/license review.

## Action Items for Next Phase
1. Run `cargo deny check licenses advisories` (or `cargo license` + `cargo audit`) once network/tooling is approved to produce a machine-readable SBOM (`CycloneDX`).
2. Pin Python dependency exact versions in a lockfile (`requirements.lock`) before shipping the 5 independent product distributions.
