# Gemini Agent Instructions

Always open and read [AGENTS.md](AGENTS.md) first at the start of every session. Do not rely on automatic rule loading. All shared repository rules, safety invariants, approval gates, and role boundaries are maintained in `AGENTS.md`.

## Shared Knowledge Base Location

- **Repository-shared vault**: `./vault` (entry point: [vault/index.md](vault/index.md))
- When running Knowledge Compiler commands or scripts, scope `KC_VAULT_PATH` to `./vault` for the current process only. Never connect to a personal vault or shared pattern repository, and never modify user-wide or system-wide environment variables.

## Gemini Session Workflow

### 1. Start of Work

1. Read [AGENTS.md](AGENTS.md), then check branch, `HEAD`, remote tracking state, working tree status, and the current approved scope.
2. Read [vault/index.md](vault/index.md) and the domain notes relevant to the task.
3. Query key terms and audit IDs (e.g., `AUD-41`, `SaveUncertain`, `R3-S1`, `AGPL-3.0-only`) using `vault-query` (or the bundled script fallback below) and cross-check every claim against primary sources (code, tests, ADRs, migration docs, GitHub Actions logs).

### 2. Mid-Task Distill & Corrections

- When recording new decisions or findings (including via `distill-session` when available), select only publishable architectural decisions, root causes, and verified test/CI facts.
- Never auto-transcribe raw conversation logs, private instructions, personal paths, real character sheets, or unverified bulk edits into `vault/`.
- For fact corrections, review the exact diff before applying and keep historical records intact with links to superseding decisions.

### 3. End of Work & Pre-Push Verification

1. Confirm that `vault/index.md`, `vault/wiki/index.md`, domain `index.md` files, relative links, and `vault/log.md` are consistent with the updated primary documents.
2. Verify no private files, personal paths/usernames, or excluded vault directories (`vault/raw/`, `vault/wiki/entities/`, `vault/.obsidian/`, `vault/.ingest_cache.json`, exports, caches) are staged.
3. Run consistency checks and strict OKF v0.3 lint and confirm zero errors before committing and pushing (normal commits and pushes to `experimental/rust-gpui` within approved phases are continuously approved per `AGENTS.md`). After pushing, **confirm only that GitHub Actions workflows launched for the pushed SHA** and stop to report completion. Do **not** wait for CI completion, poll CI, analyze CI logs, verify CI Artifacts, re-run CI, or auto-fix CI failures; those steps belong to GPT's independent audit:

```powershell
$env:KC_VAULT_PATH = (Resolve-Path ./vault).Path
python scripts/check_vault_consistency.py
python scripts/check_vault_consistency.py --self-test
vault-lint ./vault --strict --json
```

## Knowledge Compiler Setup & Script Fallback

### Official Installation (when `agy` CLI is available)

```powershell
agy plugin install https://github.com/GoogleCloudPlatform/knowledge-compiler
```

If `agy` is not on `PATH`, install or enable the plugin via Antigravity's `/plugin` interface without adding Knowledge Compiler packages to this repository's product Python environment, Rust dependencies, or lockfiles.

### Bundled Official Script Fallback (when `vault-lint` / `vault-query` are not on `PATH`)

Invoke the official pure-stdlib Python scripts bundled in the installed `knowledge-compiler` plugin directory (`<plugin_dir>/scripts/`):

```powershell
$py = "<python-executable>"
$scripts = "<knowledge-compiler-plugin-dir>/scripts"

& $py "$scripts/vault_lint.py" ./vault --strict --json
& $py "$scripts/vault_query.py" "AUD-41" --vault ./vault
& $py "$scripts/vault_query.py" "SaveUncertain" --vault ./vault
& $py "$scripts/vault_query.py" "R3-S1" --vault ./vault
& $py "$scripts/vault_query.py" "AGPL-3.0-only" --vault ./vault
```
