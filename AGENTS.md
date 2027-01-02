# Repository Instructions

This repository contains the Windows desktop application "Saga & Seeker Skill Editor".
Keep user-owned character sheet HTML safe even when an input format is unfamiliar.

## Start Here

Before changing code, read these files in order:

1. `CONTEXT.md` for the canonical domain language.
2. `docs/HANDOFF.md` for the current product and implementation state.
3. Relevant decisions under `docs/adr/`.
4. `README.md` for user-facing behavior and commands.
5. For the Rust migration experiment, read [the restart guide](docs/rust-migration/README.md) before touching the worktree. Follow its links to the approved phase, trial limits and outstanding evidence.
6. Read [the shared knowledge base index](vault/index.md) and the notes relevant to your task, then verify older summaries against primary sources.

Treat the implementation and tests as the final authority when documentation disagrees.
Surface the disagreement before changing behavior.

## Non-Negotiable Safety Rules

- Never edit a user's source character sheet in place. The GUI saves to a separately selected destination.
- Treat input HTML as bytes. Do not normalize the full document, its JSON, whitespace, or newlines.
- Patch only the intended JSON tokens or one intended object and the corresponding direct-child HTML `li`.
- Preserve unedited skill and personality objects, unknown fields, unknown attributes, and unaffected HTML byte-for-byte.
- Escape JSON written inside `script#character-sheet-data` so `<`, `>`, and `&` cannot terminate or alter the script element.
- Escape HTML attribute values and text content for their separate contexts.
- Match JSON arrays to HTML by array position and direct-child display order, not by ID.
- Count only `ul#skills-value > li` and `ul#personality-value > li`. Do not count descendant `li` elements.
- If structure or position correspondence cannot be established safely, use read-only behavior instead of guessing.
- Preserve arbitrary valid skill IDs. Do not convert an existing AI-generated or non-`skN` ID.
- Do not repair pre-existing empty or duplicate IDs unless that skill is edited and the user explicitly consents.
- Generate an unused positive `skN` only for new, repaired, or default-replacement original skills.
- Keep protected default-skill replacement in the advanced flow with two confirmations.
- Save through a same-directory temporary file, `flush`, `fsync`, reload validation, and `os.replace`.
- A save failure must leave the current in-memory edits available for retry.
- Personality keywords are catalog-only. Do not add free-form personality keyword creation.
- Never commit real character sheets, embedded Base64 images, personal settings, private fixtures, generated EXEs, or build directories.

## Architecture

- `src/saga_seeker_skill_editor/core/`: byte parsing, classification, patch rendering, and atomic file writing. It must not depend on Qt.
- `src/saga_seeker_skill_editor/gui/`: PySide6 widgets, state presentation, dialogs, themes, and settings.
- `src/saga_seeker_skill_editor/data/`: packaged personality keyword catalog.
- `src/saga_seeker_skill_editor/resources.py`: the single resource-resolution boundary for source, onedir, and onefile execution.
- `tests/`: synthetic public tests and the ignored private-fixture integration harness.

Do not move HTML editing semantics into GUI widgets. GUI code should collect intent and delegate rendering to `core`.

## Rust experiment workflow

Use the existing `experimental/rust-gpui` worktree and Draft PR #13. Coordinate a single writer before editing. Verify branch, local and remote revisions, pending files, toolchain and current authorization using the restart guide. A recorded decision does not grant permission to execute a later phase. Stop at the approved boundary or an applicable trial stop condition. Keep the Python product, private inputs and distribution workflows separate from the synthetic experiments.

At each major handoff, verify that Git and the guide alone identify completed work, remaining checks, risks, approval boundaries and the next action. Document reproducible commands and evidence without private paths. Keep shared rules here. Tool-specific entry points should link here. If optional skills are unavailable, perform equivalent planning, focused tests, verification and independent review under these same rules.

## Python product development workflow

Install the project environment:

```powershell
uv sync --extra dev --extra build
```

Run the application:

```powershell
uv run python -m saga_seeker_skill_editor
```

Run public tests using a repository-local temporary directory:

```powershell
uv run pytest -q --basetemp=work\pytest-agent -o cache_dir=work\.pytest-agent-cache
```

Run private integration tests only against copies or read-only originals:

```powershell
$env:SAGA_SEEKER_PRIVATE_FIXTURES = "C:\path\outside\the\repository"
uv run pytest -q --basetemp=work\pytest-private -o cache_dir=work\.pytest-private-cache
```

Build Windows distributions:

```powershell
powershell -ExecutionPolicy Bypass -File .\build.ps1 -Mode onedir
powershell -ExecutionPolicy Bypass -File .\build.ps1 -Mode onefile
```

`build.ps1` runs the test suite before invoking PyInstaller. Verify both executables and all three themes before a release.

## Test Expectations

- Add or update focused tests for every behavior change.
- Include round-trip tests for special characters whenever JSON or HTML output changes.
- Verify unchanged byte segments for any new patch operation.
- Cover safe read-only fallback for unsupported structures.
- GUI tests must isolate `QSettings` from the real user profile and use offscreen Qt where appropriate.
- Do not weaken a safety assertion merely to accept a new real-world sheet; first establish the format and encode its rule explicitly.

## Git and Release Safety

Before staging or committing, inspect:

```powershell
git status --ignored
git diff --cached --name-only
git check-ignore .venv dist work tests/private_fixtures
```

Stop if real HTML, private fixtures, generated EXEs, `dist`, `build`, `work`, or `.venv` are staged.
Do not invent Git identity settings. Releases use semantic version tags and include onefile, onedir ZIP, and `SHA256SUMS.txt`.

## Shared Knowledge Base (`vault/`) and GitHub-Centered Audit Workflow

This repository maintains a GitHub-shared OKF v0.3 knowledge base under `vault/`. Follow these shared rules alongside the safety and approval rules above:

1. **Roles**: Gemini handles implementation, local verification, primary/vault updates, regular commits/pushes to `experimental/rust-gpui` within approved phases, and **confirming GitHub Actions launch** for the pushed SHA, then stops and reports completion. Gemini does **not** wait for CI completion, poll CI, parse CI logs, verify CI Artifacts, re-run CI, or auto-fix CI failures. GPT handles waiting for CI completion, checking final CI results, parsing job logs, downloading/verifying Artifacts, independently auditing the exact GitHub commit SHA (diff, implementation, tests, CI, docs, vault, supply chain), issuing fix instructions, and recommending phase transitions. The developer makes phase-transition, design-change, license-policy, publication, and release decisions.
2. **Continuous approval vs individual gates**: Within an approved phase (for live phase status and audit baselines, see [docs/rust-migration/README.md](docs/rust-migration/README.md), [docs/rust-migration/r4-g3-plan-and-matrix.md](docs/rust-migration/r4-g3-plan-and-matrix.md), [docs/rust-migration/r4-g4-plan-and-matrix.md](docs/rust-migration/r4-g4-plan-and-matrix.md), and [docs/rust-migration/web-productization-matrix.md](docs/rust-migration/web-productization-matrix.md); currently `R4-G3` formally passed at `ba44a58` / QA target `e92a792` with `AUD-133`/`134`/`136` resolved; `R4-G4a` formally passed at `aea1764` (code `c92b567`; CI #87/#88/#134 succeeded, normal CI Windows Release PE check NOT run) with `AUD-147` closed and `AUD-135` complete; **`R4-G4b` formally passed at `4151998` (fix `b56bb30`; CI #93/#94/#137 succeeded, `real_window_mode=skipped_in_ci` / `real_window_gated_total=19` / `real_window_ui_executed=false`, normal CI Windows Release PE NOT run; 2027-01-02 developer differential Windows QA passed) and `AUD-148`–`150` remain formally closed**; **`R4-G4c` (Tab 6 Voice & Additional Icons GUI) is conditionally passed (`条件付き合格`, formal pass held) at `18dbda3` (code `5e1adf7`; Rust #95/#96 & Python #138 succeeded, CI skipped 21 real-window harnesses vs local 22/22) and `AUD-151`–`155` + `PERF-G4C-01` are locally remediated/measured at `699cfd5` (Rust 189/189 = required 186 + doc 3, `R4-G4C=12/12`, verifier 137/137, `REAL_WINDOW_GATED_TESTS=23`, local Windows real-window 24/24, Release PE `2` `30,146,560` B, missing-test negatives 4/4, awaiting push/CI/GPT independent re-audit — NOT formally passed; QA package `work/r4-g4c-voice-icons-review/` `Q-G4C-01`–`10` all `未判定`)**; Web productization matrix (4 maturity levels, `MainWindow::new_for_web` reachability, Option C recommended plan) & `wasm32` runtime-hazard audit are documented in `web-productization-matrix.md` (NO new Web product GUI code; Windows save core passed while GUI save dialog wiring belongs to `R4-G5`); `UI-STATUS-03` Plan C awaits developer real-machine QA (`未判定`); and `R4-G4d+` / `R4-G5+` / Web production rollout / publication / release / repo rename / GitHub Pages remain unapproved/held), regular implementation, audit fixes, tests, CI maintenance, doc/vault sync, and normal commits/pushes to `experimental/rust-gpui` are continuously approved. Individual developer approval is still required for starting R4-G4d+ (or any later unapproved phase), Web production rollout, GitHub repository rename, GitHub Pages activation/publish, changing approved designs/specs/safety contracts, adding major dependencies, license changes beyond the approved scope, publishing private assets, `main` operations, force push/history rewrite, deleting remote branches, un-drafting or editing PR #13 title/body, tags, GitHub Releases, or modifying legacy releases.
3. **Start of work**: Verify the branch, `HEAD`, remote tracking state, approved scope, and unresolved audit items. Follow links from relevant vault notes to primary sources and verify older summaries against primary sources. When resuming after GPT's independent audit, apply only the findings and instructions issued from that audit.
4. **Synchronization**: Whenever implementation, design decisions, compatibility contracts, failure causes, test conditions, audit status, estimates, or licensing conditions change, update primary documents, affected vault notes, indexes, and `vault/log.md` in the same unit of work. Do not create empty log entries when no knowledge changed.
5. **Strict status separation**: Strictly distinguish historical audit baselines, locally implemented, locally verified, pushed to GitHub, GitHub Actions passed, independently audited by GPT, and developer-formally-approved states. Never mark an item as GPT-audited until GPT's re-audit is complete.
6. **Public/private boundaries**: Keep `vault/` fully navigable via standard GitHub Markdown and relative links, and keep all audit evidence obtainable from GitHub (tracked docs + sanitized CI Artifacts + Job Summary). Preserve a single writer, explicit `git add <paths>`, and never commit or upload `vault/raw/`, `vault/wiki/entities/`, `.obsidian/`, `.ingest_cache.json`, raw logs, personal paths/usernames, private sheets, private voice CSV, or unapproved image assets.

## Documentation Maintenance

- Update `CONTEXT.md` only when canonical domain terminology changes.
- Add or supersede an ADR when reversing a recorded architectural decision.
- Update `docs/HANDOFF.md` when release state, supported workflows, known risks, or verification commands materially change.
- Keep public documentation free of personal absolute paths and game-derived character sheet contents.

## Agent skills

### Issue tracker

Issues and PRDs are tracked in this repository's GitHub Issues. See `docs/agents/issue-tracker.md`.

### Triage labels

Use the five standard triage roles and label strings. See `docs/agents/triage-labels.md`.

### Domain docs

This is a single-context repository with one root glossary and root ADR directory. See `docs/agents/domain.md`.
