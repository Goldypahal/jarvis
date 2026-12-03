# Test Baseline (`TEST_BASELINE.md`)

- **Date**: 2026-12-03
- **Commit SHA**: `8744d38ae66e9080a0206114acdddb68cb801619` (`main`)

## Commands Executed & Observed Results
1. **Rust Formatting**:
   - Command: `cd d:\Jarvis\oblivion; cargo fmt --all`
   - Result: Exit code 0 (clean).
2. **Rust Linting**:
   - Command: `cd d:\Jarvis\oblivion; $env:CARGO_INCREMENTAL="0"; cargo clippy --workspace --all-targets -- -D warnings`
   - Result: Exit code 0, **0 warnings**.
3. **Rust Full Workspace Test Suite**:
   - Command: `cd d:\Jarvis\oblivion; $env:CARGO_INCREMENTAL="0"; cargo test -j 1 --workspace -- --test-threads=1`
   - Result: Exit code 0, **370 passed, 0 failed, 0 ignored** across all 8 workspace crates (including `oblivion-policy`, `oblivion-core`, `oblivion-store`, `oblivion-tools`, `oblivion-providers`, `oblivion-mcp`, `oblivion-skills`, `oblivion-cli`).
4. **Python Test Suite**:
   - Command: `cd d:\Jarvis; python -m pytest -q tests`
   - Result: Exit code 0, **115 passed** in 16.17s.
5. **Evaluation Suite Integrity Check**:
   - Command: `cd d:\Jarvis; python oblivion/evals/run_evals.py --check-only`
   - Result: Exit code 0, `Check-only passed: 100/100 tasks valid (oblivion 0.1.0).`
6. **CLI JSON Contract Smoke Check**:
   - Command: `cd d:\Jarvis\oblivion; cargo run -p oblivion-cli -- --hardware --json`
   - Result: Exit code 0, valid JSON hardware & model recommendation payload.
