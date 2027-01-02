# Development Handoff

This document is the entry point for continuing development in a new Codex task.
Read `AGENTS.md` and `CONTEXT.md` first, then inspect the ADRs linked below.

## Baseline

- Product: Saga & Seeker Skill Editor
- Application version: `2.3.0`
- Release candidate series represented by this source tree: `v2.3.0`
- Repository: `https://github.com/shirogitsune-lab/saga-seeker-skill-editor`
- Default branch: `main`
- License: MIT for the application source code and bundled canary artwork. See [third-party notices and game data rights](THIRD_PARTY_NOTICES.md) for other bundled material.
- Platform: Windows 10/11 desktop
- Runtime: Python 3.11+ and PySide6; packaged users do not need Python

PR #3 merged the `v2.0.2` changes into `main` at
`c1d3582a97b86a8d404b34c1cd3800fb017333a3`. Published-release status, the
latest tag, and the latest GitHub Release are operational state; verify them on
GitHub instead of relying on this handoff document.

## Product Purpose

The application lets Japanese-speaking players create and edit Saga & Seeker
character sheet HTML without manually editing embedded JSON. The ordinary
workflow is:

1. Open an existing HTML character sheet, create a blank one, or create a new
   sheet from supported Markdown fields.
2. Use the basic-information, status, skill, personality-keyword, or memory tab.
3. Edit or arrange supported content and optionally replace the icon.
4. Save under a different file name.

The current draft can also be exported as lossy AI-oriented Markdown without
changing the HTML baseline or unsaved-change state.

The original input file is not an in-place editing target. Safety and preservation of unknown source bytes take priority over accepting every possible sheet format.

## Current User Features

### Skills

- Shows every visible skill slot in a read-only, single-selection master list.
- Edits the name and description of recognized original skills.
- Supports original skills with arbitrary IDs, including game-AI-generated IDs.
- Adds manual original skills to explicit empty skills or trailing vacant slots.
- Allows drafting multiple vacant-slot additions before one save.
- Blocks saving when manual additions leave a gap before a later populated slot.
- Selects from the exact bundled 96-skill game catalog by name/description search and type filter.
- Applies a selected default skill's `id`, `name`, `description`, `type`, and `key` together without inferring or normalizing `key`.
- Keeps a catalog choice pending and editable until save. Matching normalized name/description confirms the exact default identity; changed text saves as an original skill.
- Clears pending state after a successful save and establishes the resulting default or original as the new clean baseline.
- Supports original-to-default, default-to-default, explicit-empty-to-default, and trailing-vacant-to-default changes while keeping UNKNOWN entries read-only.
- Deletes a middle registered skill by replacing it with an explicit empty skill.
- Deletes the tail registered skill by removing its data object and returning the HTML position to a vacant slot.
- Replaces an already saved protected default skill with an original skill through an advanced, two-confirmation operation. Editing an unsaved pending catalog choice does not use this path.
- Offers either blank content or retained name/description when replacing a default skill.
- Requests explicit consent before repairing the ID of an edited original skill.

### Personality Keywords

- Provides the bundled catalog of 150 supported game-defined keywords.
- Selects up to six unique keywords with no gap between selected slots.
- Filters independently by system（力・知恵・富・愛・法）and karma（美徳・中庸・悪徳）.
- Searches by partial keyword-name match across systems and combines search with both filters.
- Adds catalog entries by button, Enter, or drag and drop.
- Reorders assigned keywords by drag and drop or up/down controls.
- Compacts later entries automatically when a middle keyword is deleted in the GUI.
- Rejects duplicates, out-of-catalog records, and non-contiguous saved selections.
- Does not support user-created personality keywords.

### Desktop Experience

- Uses a PySide6/Qt Widgets master-detail layout.
- Exposes four main states: unloaded, normal, modified, and error.
- Shows read-only and protected conditions as secondary badges.
- Recalculates modifications by comparing current values with the load/save baseline.
- Prompts Save As, Discard, or Cancel before leaving with unsaved changes.
- Preserves current edits after recoverable save errors.
- Provides light, dark, and high-contrast themes through `QSettings`.
- Offers a persisted background none/image choice across the editor tabs. The blurred garden canvas and translucent chrome/cards are active only in light/dark; high contrast always uses opaque surfaces.
- Defaults to light when no valid theme has been saved.
- Supports windowed or maximized startup display.
- Keeps technical fields and destructive actions behind progressive disclosure.
- Keeps profile comparison hidden by default and reveals it only through the
  explicit show command. The revealed workspace compares any two profile
  fields side by side while showing the live selected personality keywords.
- Moves the same comparison editors into a non-modal separate window and
  reparents them into the hidden basic-information host when that window
  closes. Show, hide, detach, and close are not edit intent.

### Markdown Interchange

- Writes canonical AI-oriented Markdown format v2. Application version
  `2.3.0` and format version `2` are separate identifiers.
- Exports the current rendered draft in-process; it does not launch or depend
  on the standalone Rust converter executable.
- Preserves the standalone converter's important semantic output, including
  descriptions for valid skills whose internal type is empty.
- Adds all normal memories, including JSON-only positions seven onward, to the
  AI-oriented export. Placeholder memories and internal IDs are omitted.
- Uses fixed H1–H4 structure and opaque text blocks, so headings, bullets, and
  empty-marker-looking text inside free prose cannot alter document structure.
- Lexically distinguishes canonical v2, marked v1, unmarked legacy, invalid
  marker position, unknown version, duplicate, mixed, and malformed blocks.
- Requires explicit `旧形式として解析する` consent before interpreting marked
  v1 or unmarked legacy content.
- Rejects unknown structural legacy H2 headings and validates every legacy H3
  against its owning H2. Profile H3 is limited to the official seven fields;
  skill and memory H3 remain supported, while H3 under name, personality, or
  status is a blocking error instead of becoming field text.
- Imports UTF-8 Markdown up to 8 MiB and never interprets embedded HTML.
- Creates a new sheet with the default icon, `charm == "E"`, no memories, and
  newly generated identity/timestamp metadata.
- Creates imported skills as new original skills with sequential `skN` IDs and
  empty `type`/`key`; protected default identity is never inferred.
- Requires exact catalog personality names and blocks unknown, duplicate,
  sparse, or over-limit input instead of silently repairing it.
- Shows every value, every warning, and every non-restored field in a
  scrollable, selectable preview before replacement. Parse errors, validation
  errors, preview cancellation, and generation failure retain the current
  sheet and draft.
- Reports detected memories separately and never restores them.

## Safety Contract

These rules are intentional architecture, not incidental implementation:

- The HTML file is parsed as bytes and never executed.
- Skill correspondence is `data.skills[index]` to the same-position direct child of `ul#skills-value`.
- Personality correspondence is `data.personalities[index]` to the same-position direct child of `ul#personality-value`.
- IDs are auxiliary validation and identity data, not position keys.
- Trailing plain vacant skill `li` elements may exist without JSON skill objects.
- The personality area must contain exactly six safe direct-child slots.
- Unknown or contradictory structure becomes read-only rather than being repaired speculatively.
- Existing valid IDs and unknown fields are retained.
- Existing empty or duplicate IDs remain untouched when their skills are not edited.
- JSON strings embedded in the script are script-safe.
- HTML attributes and element text use separate escaping rules.
- Only targeted JSON tokens or objects and corresponding HTML elements are replaced.
- The generated bytes are loaded again and checked before committing a save.
- Final writes are same-directory atomic replacements.

See:

- [ADR 0001: Preserve source bytes](adr/0001-preserve-source-bytes.md)
- [ADR 0002: Match by position](adr/0002-match-json-and-html-by-position.md)
- [ADR 0003: Classify conservatively](adr/0003-classify-skills-and-repair-ids-conservatively.md)
- [ADR 0004: Save atomically](adr/0004-validate-and-save-atomically.md)
- [ADR 0005: Catalog-only personalities](adr/0005-use-catalog-only-personality-keywords.md)
- [ADR 0006: Separate public and private fixtures](adr/0006-separate-public-and-private-fixtures.md)
- [ADR 0007: Define the v2 character-sheet contract](adr/0007-define-the-v2-character-sheet-contract.md)
- [ADR 0008: Add lossy Markdown interchange and shared profile comparison](adr/0008-add-lossy-markdown-interchange-and-profile-comparison.md)
- [ADR 0009: Treat profile `<br>` as semantic newlines](adr/0009-treat-profile-br-as-semantic-newlines.md)
- [ADR 0010: Define AI-oriented Markdown format v2](adr/0010-define-ai-markdown-format-v2.md)
- [ADR 0011: Package an offline HTML user guide](adr/0011-package-an-offline-html-user-guide.md)
- [ADR 0012: Accept game memory tag encoding](adr/0012-accept-game-memory-tag-encoding.md)
- [ADR 0013: Generate a standalone distribution guide](adr/0013-generate-standalone-distribution-guide.md)

### Offline User Guide

- Canonical source: `docs/user-guide/index.html`
- Formal images: `docs/user-guide/user-guide-assets/*.png` (21 in the Q4 guide)
- Regeneration procedure: `docs/user-guide/SCREENSHOT_WORKFLOW.md`
- Actual visual anonymity audit: `docs/user-guide/SCREENSHOT_AUDIT.md`
- Distribution output: one self-contained `使い方.html` with the exact PNG
  bytes embedded as data URLs; the split source remains canonical.
- Automated `offscreen` inspection and formal Windows Qt capture are separate.
- Formal images use anonymous synthetic dataset `ANON-GUIDE-001`, a fixed
  1440×900 widget capture, Windows normal Qt, 100% scale, and Fusion style.
- Screenshot generation stages and fully decodes the expected PNG files before
  replacing the old set; a failed publish restores the old set.
- `scripts/package_user_guide.py` rejects canonical-source path overlaps,
  transactionally replaces the destination HTML, removes stale image folders,
  and produces idempotent output. `build.ps1` invokes it after both build modes.

## v2.0.0 Character-Sheet Editing

The accepted next version is `v2.0.0`. It adds new-sheet creation and
byte-preserving editing for the name, seven profile fields, six visible
statuses, icon, and memories while retaining the existing skill and personality
workflows.

### Phase 0 status

Phase 0 passed its manual game gate on 2026-07-24.

- The private anonymous survey examined 151 HTML files.
- One file had no character-sheet JSON script and none of the 150 discovered
  scripts failed JSON parsing.
- All 150 parsed documents had string `formatVersion` value `1.0.0`.
- `formatVersion`, `exportedAt`, and `data` were present in all parsed roots.
- `name`, `profile`, `status`, `skills`, `personalities`, `memories`, and
  `icon` were present in all parsed `data` objects.
- `characterId` was present in 37 of 150 parsed `data` objects, so its absence
  is an established existing form rather than an automatic corruption.
- Every known profile, status (including compatibility-only `charm`), and icon
  subkey was present in all 150 parsed sheets.

Both application-authored Phase 0 sheets imported and re-exported without a
user-visible game error. The all-section probe retained all structured values,
types, key order, skill and personality order, all eight memories, and
placeholder positions. The game regenerated identity/timestamp metadata,
rebuilt its presentation HTML, and re-encoded the same-size WebP. An empty name
was normalized from the export file name; a non-empty name was exact.

The candidates, re-exports, anonymous reports, and embedded icon remain private
and must not be committed. Public source contains only the deterministic
generator, privacy-safe analyzer/comparator, synthetic tests, and ADR 0007.
Phase 1 is now unblocked.

### v2.0.0 implementation state

The byte-preserving model, GUI, and save workflow are implemented:

- `load_character_sheet(raw)` records the parsed `formatVersion` and an
  immutable `DiagnosticBaseline` for name, profile, status, icon, skills,
  personalities, and memories.
- A present format version other than string `1.0.0` makes the whole sheet
  read-only. Version-less legacy synthetic inputs remain on the v1.2
  compatibility path; the private survey found no version-less real sheet.
- `CharacterSheetDraft` records only explicit edits relative to the loaded
  bytes. Displaying values creates no edit, and restoring the original name
  removes the edit.
- `render_character_sheet(sheet, draft)` returns the original bytes object when
  unchanged and supports targeted, script-safe name and profile JSON tokens plus
  their corresponding HTML text replacements.
- `create_character_sheet(...)` exposes the Phase 0 validated golden builder as
  the central new-sheet API.
- All seven profile tabs are matched by JSON key and `data-tab-key`.
- The six visible statuses are matched by order, `data-i18n-key`, rank, and six
  gauge segments. `charm` remains JSON-only. Status edits patch only the chosen
  JSON rank, displayed rank, and gauge segments.
- Memory loading validates the complete placeholder structure, normal-memory
  attributes, exact ordered tags, six HTML slots, and JSON-only positions seven
  onward.
- Normal-memory text and tag edits patch only selected JSON value tokens and
  corresponding HTML attributes/text. Unknown object keys, unknown HTML
  attributes, tag order, duplicates, whitespace, empty tags, and Unicode forms
  remain unchanged.
- Memory reorder moves original JSON object bytes, moves existing first-six HTML
  fragments as bytes, and generates HTML only when a JSON-only item crosses into
  the first six positions. Editing and reordering may be combined in one draft.
- Normal/placeholder conversion keeps the count stable. Normal conversion uses
  injected UUID/time/time-zone sources for the specified memory ID format.
- Removal decreases the array count; normal addition and placeholder fill stop
  at 15 total items. Existing over-limit sheets are retained and still permit
  count-neutral conversion and ordinary editing.
- Existing icon loading compares the JSON URI with `img#icon-value` without
  decoding the embedded image. Invalid image bytes therefore do not make other
  sections unreadable at load time.
- Icon replacement preflights encoded size, width, height, pixel count, and
  estimated peak buffers before decode. The crop dialog writes 512×512 WebP at
  quality 90 and keeps the prior draft on every failure.
- The start screen offers existing-sheet load and new-sheet creation. The
  six editing tabs are basic information, status, skills, personality keywords,
  memories, and voice and additional icons.
- The basic-information tab exposes profile comparison on demand rather than
  showing it permanently. Normal editing shows all seven profile field names
  as independent accordion headers; `basicSettings` starts open, and users may
  expand multiple fields. Opening and closing fields preserves content and
  cursor position without creating draft intent. Once comparison is requested,
  it compares two selectable profile fields and shows live personality keywords.
  Splitter handles resize the normal profile/image panes and all three
  comparison panes. The comparison panel can move into a separate non-modal
  window without creating a second draft, and closing it returns to the hidden
  state.
- The start screen also offers Markdown partial import. Loaded sheets can
  import another Markdown file as a new sheet or export the current draft as
  AI-oriented Markdown without changing the HTML baseline or dirty state.
  Both operations have separate, explicitly labeled buttons in the loaded
  summary area as well as File-menu actions and keyboard shortcuts.
- GUI population blocks signals and does not write display-only newline
  conversion into the draft. Character counters use Python `len(str)` and
  preserve untouched source values.
- Unchanged Save As is enabled and writes the exact input bytes. Successful
  saves reload the destination as the new baseline; failed saves leave the
  baseline, path, and draft untouched.
- Save validation compares every load-time read-only section's JSON bytes,
  HTML bytes, diagnostic codes, severity, counts, correspondence, and reason.
  Editable sections must remain valid after rendering.
- The package metadata is `2.3.0`; the GUI title is
  `Saga & Seeker キャラクターシートエディター`. Executable, repository, and
  Python-package names remain unchanged.
- PyInstaller onedir and onefile definitions include the default WebP. The
  hidden `--image-smoke` path verifies PNG/JPEG decode, crop, WebP encode, and
  WebP reload inside the packaged executable.

## Code Map

| Area | Main files | Responsibility |
| --- | --- | --- |
| Application entry | `src/saga_seeker_skill_editor/main.py`, `gui/app.py` | QApplication setup and launch |
| Sheet loading | `core/character_sheet.py`, `core/html_locator.py`, `core/json_span.py` | Locate embedded data and direct HTML slots |
| Skill semantics | `core/skill_classifier.py` | Fixed-order skill classification and ID generation |
| Skill rendering | `core/sheet_editor.py`, `core/json_token_patcher.py`, `core/html_li_patcher.py` | Targeted byte-preserving edits |
| Default skill catalog | `core/default_skill_catalog.py`, `data/default_skills.csv` | Load and validate all five catalog fields for the exact 96 records |
| Personality catalog | `core/personality_catalog.py`, `data/personality_keywords.csv` | Load and validate all four catalog fields |
| Personality rendering | `core/personality_editor.py` | Targeted selection, order, append, and removal edits |
| Markdown interchange | `core/markdown_interchange.py` | Lossy semantic export, conservative fixed-heading import, new-sheet projection |
| Save boundary | `core/file_writer.py` | Same-directory atomic writing and temporary-file validation |
| Preservation helper | `core/invariant_segments.py` | Reusable unchanged-segment comparison helper; see the maintenance note below |
| Main GUI | `gui/main_window.py` | Load/save workflow, baselines, state, and dialogs |
| Character GUI | `gui/character_details_widget.py`, `gui/status_editor_widget.py`, `gui/memory_editor_widget.py` | v2 fields, counters, and memory intent |
| Image GUI | `gui/image_pipeline.py`, `gui/image_crop_dialog.py`, `gui/image_smoke.py` | bounded decode, crop, preview, packaged codec smoke |
| Skill GUI | `gui/skill_list_widget.py`, `gui/skill_editor_widget.py`, `gui/vacant_slot_editor_widget.py` | Skill selection and edit intent |
| Personality GUI | `gui/personality_editor_widget.py` | Filtering, validation, assignment, and drag/drop |
| Themes | `gui/theme_manager.py`, `gui/styles/*.qss` | Semantic tokens, QSS validation, persistence |
| Resources | `resources.py` | Source, onedir, and onefile resource resolution |
| Packaging | `SagaSeekerSkillEditor.spec`, `build.ps1` | PyInstaller builds and bundled resources |

`gui/theme.py` is a temporary compatibility re-export. Application code should import `theme_manager.py`; remove the compatibility module only in a separately verified cleanup.

## Validation

Install:

```powershell
uv sync --extra dev --extra build
```

Public suite:

```powershell
uv run pytest -q --basetemp=work\pytest-handoff -o cache_dir=work\.pytest-handoff-cache
```

The most recent local re-review verification recorded:

- Public CI excludes the five `private_integration` tests and verifies JUnit
  publication privacy before uploading test evidence. Reports containing a
  character-sheet filename or absolute local path are not uploaded.
- The matching local public runs on Python 3.11.14 and Python 3.13.13 each
  reported `302 passed, 5 deselected`; both generated JUnit reports passed the
  publication privacy verifier.
- Focused Markdown interchange and GUI workflow run: `66 passed`.
- Focused user-guide and build-Python resolution run: `19 passed`.
- The private real-sheet integration uses structural anonymous discovery from
  an ignored or external directory. It records no fixture path or filename in
  test IDs or skip reasons and most recently passed all five scenarios against
  the 187-sheet local corpus.
- The aggregate 187-sheet memory audit recognized all 187 sheets, made the
  memory section editable in all 187, left zero read-only, preserved unchanged
  rendering byte-for-byte in all 187, changed zero placeholder semantics, and
  lost zero memories at position seven or later. No individual filename,
  character name, text, image, or per-file hash was recorded.
- Read-only parsing of the 175 standalone-converter Markdown outputs currently
  present classified all 175 as `LEGACY_UNMARKED` and refused all 175 before
  explicit legacy permission. After permission, 172 were valid new-sheet
  candidates and 3 were intentionally blocked by ambiguity or validation
  errors. The preview detected 70 memory entries across 15 files, while import
  still restored no memories. Source hashes were unchanged and no parse
  exception occurred.
- onefile and onedir builds completed after each build's internal public test
  run also reported `256 passed, 5 skipped`.
- Both executable forms passed PNG/JPEG decode, square crop, WebP encode, WebP
  reload, and packaged default-WebP resolution.
- Both executable forms launched successfully with light, dark, and
  high-contrast themes.
- The 20 formal guide screenshots were not regenerated because this remediation
  did not change their UI states or pixels; the existing screenshot audit and
  guide validation remain applicable.

Pytest's default Windows temp or cache directory may be inaccessible on some machines. Keep `--basetemp` and `cache_dir` under ignored `work/`, or use `build.ps1`, which already does this.

Private integration:

```powershell
$env:SAGA_SEEKER_PRIVATE_FIXTURES = "C:\path\outside\the\repository"
uv run pytest -q --basetemp=work\pytest-private -o cache_dir=work\.pytest-private-cache
```

Never modify a private fixture original. Tests must read originals or copy them to a temporary destination first.

## Build and Release

```powershell
powershell -ExecutionPolicy Bypass -File .\build.ps1 -Mode onedir
powershell -ExecutionPolicy Bypass -File .\build.ps1 -Mode onefile
```

`build.ps1` resolves Python 3.11+ in this order: explicit `-PythonPath`, local
`.venv`, the Windows Python Launcher's default Python 3 (`py -3`), then PATH
`python`. Every candidate is version-checked, there is no fixed upper version,
and there is no machine-specific installation path fallback.

- onedir output: `dist/SagaSeekerSkillEditor/`
- onefile output: `dist/SagaSeekerSkillEditor.exe`
- onedir includes self-contained `使い方.html`; the onefile build emits the
  same guide beside the EXE for separate Release attachment. Neither depends
  on a distributed `user-guide-assets/` directory.
- `Pillow` is used only to convert the icon before packaging and is excluded from the onefile bundle.
- Themes, icons, and the personality and default skill catalogs resolve in all three modes. Approved local bundles also include the voice catalog when present; CI checks that it is absent.
- Release assets include a versioned onefile EXE, a versioned onedir ZIP, the
  standalone guide, and `SHA256SUMS.txt`; CI verifies this exact set.
- The binaries are unsigned, so Windows SmartScreen may warn.
- onefile is convenient as one executable; onedir is equally supported and may start faster or attract fewer antivirus false positives.

## Public Repository Boundaries

Allowed:

- Source code
- MIT-licensed project artwork
- The compatibility personality mapping needed by the editor
- Minimal synthetic HTML fixtures

Not allowed:

- Real character sheet HTML
- Embedded Base64 character images
- Personal settings or absolute personal paths
- Private fixtures
- Generated EXEs and build output

The game-derived names and definition data in `data/personality_keywords.csv` and `data/default_skills.csv` are explicitly excluded from the repository's MIT grant as described in `README.md`.

## Current Maintenance State

- v2.3.0 S5 removes the `data.voiceId` member for a voice clear and
  removes the `data.subIcons` member for the last icon deletion. Edits
  remove the necessary comma and keep adjacent whitespace. A saved voice
  clear can be undone before save. A final icon deletion can be undone before
  saving or registering another icon.
- New or changed additional-icon purposes have a 20 UTF-16 code-unit
  limit. The count and validation share that rule. Earlier unedited values
  are preserved. Duplicate purposes display a warning and remain savable.
- S4 registers up to eight additional icons independently of the main icon.
  Save validation for a changed icon member checks the planned patch and the
  other rendered bytes at save time. A voice-only clear also checks the
  planned rendered bytes. This comparison does not establish the correctness
  of other section renderers or of the HTML exported by the game.
- [G1 observations and M08 results](v2.3.0-g1-game-checks.md) record
  the developer's browser-edition PASS for all 19 M08 checks on S5
  `9bb90d74a3340ebd505c3c53582fcd19b8d9e6c3` and the independent HTML comparisons.
  They cover both omitted members, the retained voice and images, and
  the ordered purposes and UTF-16 boundary values in an eight-icon sheet.
  U05 still gates redistribution. The S6 release assessment covers the known
  Qt crash in both normal Windows and offscreen environments. A current-tree
  single-process public-suite run, long-running use, and packaged-app checks
  are still pending.

- **Known Windows Qt test crash.** Two S2 public-suite runs with
  QT offscreen (PySide6/Qt 6.11.1) stopped with Windows heap error
  0xC0000374 while refreshing the top-level widgets in the first personality
  GUI test. The failing boundary passed in isolated S1/S2 runs, and a later
  full S2 run finished. The cause remains open. If it recurs, retain the exit
  code, traceback, test order, and Qt environment. Isolate object lifetime
  and event processing around the failing test before changing production code.

- v2.3.0 S2 reads the local voice catalog at startup and can save a selection
  with a targeted JSON edit. [G1 / U01 / M01 evidence and the local catalog
  policy](v2.3.0-voice-verification.md) records the confirmed removal format,
  the S5 game re-import check, and the pending U05 redistribution decision.

- v2.3.0 S1 introduced the sixth tab. Voice and additional-icon members retain
  their original bytes during edits to other sections unless the draft changes
  them.
- The approved v2.3.0 [implementation and quality plan addendum](v2.3.0-quality-plan.md)
  adds Q1–Q4 after S5 and extends S6 release acceptance. The [Q1 audit](audits/v2.3.0-q1.md)
  records the simulated display and desktop test boundaries. The
  [Q2–Q4 plan](audits/v2.3.0-q1-plan.md) covers the six approved findings.
  [Q2 results and Windows checks](audits/v2.3.0-q2.md) record compact layout,
  additional-icon purpose recovery and save-state feedback. Saving still
  uses the synchronous path. [Q4](audits/v2.3.0-q4.md) covers the three approved
  guide and wording findings.
- **Q2 Qt follow-up.** The changed startup geometry query reproduced heap
  error 0xC0000374 in an ordered four-test prefix. The application-owned
  screen query passed that prefix with both Qt plugins and the full
  partitioned regression. The historic Qt issue and one-process run
  remain open for release assessment.
- [S6-A.2 results](audits/v2.3.0-s6-a.2.md) record the original-order
  reruns, seeded Qt operation sequences and the separate Full PageHeap and
  Application Verifier trials. The isolated debugging settings were reverted.
  The historic S6-A failure remains open. The local candidates and updated
  notices are pending exact Qt correspondence, redistribution terms, U05 and
  developer Windows/game checks. This stage did not change application code.
- [S6-A.1 results](audits/v2.3.0-s6-a.1.md) record the removal of the
  unused Qt Virtual Keyboard and Qt PDF plugin chains from both frozen modes.
  The documented local candidates include the ignored voice CSV and upstream
  license texts. Qt source correspondence, relinking, vendor notices, U05,
  and manual Windows/game verification remain release gates. The failed
  S6-A Qt heap run remains recorded. The S6-A.1 isolated run and the earlier
  order under CDB passed without reproducing the corruption.
- [S6-A results](audits/v2.3.0-s6-a.md) cover the v2.3.0 PE metadata,
  both local packages, the whole-suite heap failure and the split results,
  repeated use and C14 timing. The [developer manual plan](MANUAL_TEST_PLAN.md)
  remains NOT RUN. CI rejects the untracked voice catalog before packaging;
  approved local builds include it via the existing resource path.
  U05, third-party licensing (including Qt Virtual Keyboard), and the
  developer's Windows/game results are gates for S6-B.
- [Q3 audit and measurements](audits/v2.3.0-q3.md) record the native byte
  search and main-image dialog lifetime changes. Median C14 save time
  went from 7.32 s to 0.273 s with identical saved bytes across measured
  runs. Q2 feedback remains in use on the synchronous save path.
- `v2.2.0` updates the visual layout of all five editing tabs and adds the persisted background none/image choice. Light and dark use the blurred garden canvas; high contrast keeps opaque surfaces without the image.
- `v2.1.0` adds bundled default-skill selection, pending edit-before-save behavior, exact DEFAULT/ORIGINAL save branching, and multiline LF normalization while retaining the existing protected-default replacement flow.
- The `v2.0.2` changes were merged into `main` by PR #3. The main branch accepts
  the game's pipe-encoded memory tags while preserving genuine mismatch
  read-only behavior, original tag encoding, placeholders, JSON-only memories,
  unknown fields, and unchanged bytes.
- Distribution packaging on `main` generates one self-contained HTML guide
  while retaining the split canonical source. The exact release asset set is
  onefile EXE, onedir ZIP, standalone guide, and `SHA256SUMS.txt`; CI verifies
  that exact set. Formal tag creation and GitHub Release publication are
  separate operations targeting a CI-verified `main` commit. A pull-request
  Artifact is built from GitHub's merge ref and must not be reused for a
  formal Release; rebuild from `main` or the formal tag instead.
- ADR 0012 records memory-tag compatibility. ADR 0013 supersedes only ADR
  0011's split distribution-copy decision; screenshot and canonical-source
  decisions remain in force.
- Use GitHub Issues for the next feature request or defect before substantial implementation.
- `core/invariant_segments.py` exists, but the production save path does not currently call it. Byte preservation is provided by targeted replacements and focused tests. Before claiming universal runtime invariant-segment validation, either integrate the helper into the render/save path with tests or narrow the README statement.
- The release announcement presented v1.2.0 as the first advertised update after v1.0.0; v1.1.0 existed publicly but was not separately advertised.
- The README currently describes onefile as the usual download. Both onefile and onedir are valid; future wording may present them as convenience versus startup/operational trade-offs.
- Phase 0 through Phase 6 implementation is present. Do not import private
  round-trip files, reports, or embedded images into the repository.
- For the separate v3 Rust migration track on `experimental/rust-gpui` ([Draft PR #13](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/pull/13)), follow [docs/rust-migration/README.md](rust-migration/README.md) and `AGENTS.md`. Under the 2026-12-26 GitHub-centered audit workflow, Gemini stops after pushing and confirming GitHub Actions launch, while GPT waits for CI completion, inspects logs/Artifacts, and conducts the independent audit. As of 2026-12-30 (latest independent re-audit baseline `139885df5860d11916cb86b7704709aac0503a2c`; PR merge SHA `87ba4069fee9fc8c5a34f9caab32168abbc1d6b3`; prior baseline `da900cb92aea460e94b8983f58eac98bf6028d70`), **R3 (`23c3c8b`), R4-G1 (`24692b7`), R4-G2 (`022bb07`), GPUI Kit Wasm prototype, `AUD-96`–`AUD-105`, `AUD-94`/`95` (code/CI-automated scope), `AUD-106`–`AUD-114`, and `R4-G3a` (`139885d`) are formally passed (`正式合格`)**, and **`PERF-CI-01` is completed (`目標達成・完了`)**. On `139885d` (Rust Product push #55 [`52543102863`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52543102863) / PR #56 [`52543119159`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52543119159) / Python CI #118 [`52543119104`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52543119104)), CI succeeded (Rust 112/112 = required 109 + `compile_fail` doctest 3, R4-G3a required 16, `verify_rust_test_results.py` self-test 58/58, mutation 4/4 killed, `cargo audit` 0 vulns / 5 unmaintained warnings, `cargo deny` & Vault pass; Python 3.11/3.13 498×2; Chrome 17 / Edge 17 / Firefox 16 succeeded; Artifacts ZIP SHA-256 6/6, internal 34/34 match; GPT independent missing-test check detected 4/4 for `AUD-113`/`114` across push & PR). For **`PERF-CI-01`**, both `registry` and `deps-target` caches hit (restored `899,560,057 B` push / `899,986,686 B` PR), cutting Wasm Job duration from pre-cache push #51 `15m21s` / PR #52 `16m53s` (cold-miss push #53 `10m17s` / PR #54 `11m57s`) to push #55 **`7m02s`** / PR #56 **`5m38s`** (~54.2% / ~66.6% vs pre-cache, ~31.6% / ~52.9% vs cold-miss; not a permanent speed guarantee due to runner variance). **`R4-G3b` (Tab 4 personality keywords) is partially passed (`部分合格`) under GPT independent audit of `fae1e40704756da74833d574277bcffd260884a3` (PR verification SHA `abedf37a07d28d55b8f59af7528f77fbc1263ee5`).** CI succeeded: Rust Product push #57 ([`52666695147`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52666695147), Wasm `~16m03s`), PR #58 ([`52666700357`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52666700357), Wasm `~10m41s`), and Python CI #119 ([`52666700393`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52666700393)); Rust 117/117 (required 114 + `compile_fail` doctest 3), `verify_rust_test_results.py --self-test` 63/63, mutation 4/4 killed, Python 3.11/3.13 498×2, Chrome 17 / Edge 17 / Firefox 16, `cargo-audit` 0 vulns / 5 unmaintained warnings, `cargo-deny` pass, Artifacts ZIP SHA-256 6/6 & internal 34/34 match, and GPT independent missing-test check detected 10/10 for G3b 5 required tests across push & PR. **`R4-G3a` formally passed maintained, `DOC-01` formally passed, `PERF-CI-01` completed maintained (expected cache miss due to `493aabb` `Cargo.lock` change; fresh cache saved), and `493aabb` (`RUSTSEC-2026-0740` / `0741`, `zbus 5.19.2 / 6.10.0`, `zvariant 5.15.2`) passed.** Open findings registered under `fae1e40` (`AUD-115`–`117`) were remediated in `8214b67`/`b3ee8be` and re-audited by GPT at **`466f4f2f4a618502bc33d8ec3bbae7de497248ad` (PR verification SHA `d38b1d58f223fcc2fcc56ea5de45c7d8d714fa8c`)**: Rust Product push #59 ([`52671900097`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52671900097), Wasm `~4m56s`), PR #60 ([`52671906935`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52671906935), Wasm `~6m33s`), and Python CI #120 ([`52671906939`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52671906939)) all succeeded (Rust 121/121 = required 118 + `compile_fail` doctest 3, `R4-G3B` 9/9, `verify_rust_test_results.py --self-test` 67/67, mutation 4/4 killed, Python 3.11/3.13 498×2, Chrome 17 / Edge 17 / Firefox 16, `cargo-audit` 0 vulns / 5 unmaintained warnings, `cargo-deny` pass, Artifacts ZIP SHA-256 6/6 & internal 34/34 match, GPT independent missing-test check detected 8/8 for the 4 new tests across push & PR). **Re-audit verdicts (`466f4f2`): `R4-G3a` formally passed maintained, `PERF-CI-01` completed maintained (both compiled-dependency caches hit after `493aabb` refresh: push `~4m56s` / PR `~6m33s`), `AUD-117` formally passed, `AUD-115` passed except scroll follow, `AUD-116` mostly passed with remaining IME-commit-Enter test with a pre-selected candidate, new `AUD-118` registered (verify/fix `ScrollHandle` direct-child hierarchy and actual viewport bounds on 150-item catalog), and `R4-G3b` remains partially passed (`部分合格` / formal pass held).** **Locally fixed and verified (`7421865` + `c40e758` + clippy cleanup; pending post-push CI and GPT independent re-audit, NOT formally passed):** `AUD-118` reproduced (`ScrollHandle::children_count() == 1` due to `catalog_items_inner` wrapper under `gpui 0.3.0`) and fixed by flattening `.flex_shrink_0()` rows as direct children of `catalog_list`, with `aud_118_` verifying real viewport bounds across 150 rows (`row 15`, `row 149`, `row 40`, `row 0`, filtered 30-row `row 29`, 0-match recovery `row 25`, `gen`/`dirty` invariance, and scroll-follow-disabled negative control). `AUD-116` pre-selected-candidate IME test (`aud_116_real_window_ime_commit_enter_with_selected_candidate`) reproduced a real event-order defect (`gpui 0.3.0` simulated `"\r"` normalization firing `Change val=""` and wiping `ime_commit_enter_guard` on subsequent duplicate `Change`), fixed minimally in `lib.rs` (only calling `set_query` when `val != query`) and `g3b_personalities.rs` (clearing guard on add), and passed active-composition `Enter`, IME-commit `Enter` suppression, intentional `Enter` + Undo, and normal/mouse/cancel non-suppression. Local verification passed: `fmt`, `check`, `clippy -D warnings`, `cargo test` (**123/123** = required **120/120** + `compile_fail` doctest **3/3**, `R4-G3B` **11/11**), `verify_rust_test_results.py --self-test` (**69/69**), `cargo nextest` (**120/120**), `cargo test --doc` (**3/3**), real-window (`aud_118_`, `aud_116_`, `g3b_05_`, `aud_94_95_`), `cargo build`, `wasm32` (workspace `--no-default-features` + `experiments/wasm-gpui`), `cargo audit` (0 vulns / 5 warnings), `cargo deny --locked check`, mutation (**6/6** self-test, **4/4** killed), `package_wasm_audit.py --self-test`, `test_wasm_audit_negative.py`, and empty lockfile/manifest/license diff vs `466f4f2`. - **R4-G3b formally passed (`正式合格`) & R4-G3c started (`52126450e30dedf9d1081e5a6ff202de423abb7c`, 2026-12-31):** GPT independent re-audit of `52126450e30dedf9d1081e5a6ff202de423abb7c` (PR verification SHA `4ed63d93a37428f7e3e1bac9f342c16ac231157e`) completed with all CI runs succeeding: Rust Product push #61 ([`52878659727`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52878659727), Wasm `~5m27s`), Rust Product PR #62 ([`52878665517`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52878665517), Wasm `~6m07s`), and Python CI #121 ([`52878665527`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52878665527)). Totals: Rust **123/123** (required **120** + `compile_fail` doctest **3**), `R4-G3B` **11** tests, `verify_rust_test_results.py --self-test` **69/69**, mutation **4/4 killed**, Python 3.11/3.13 **498×2**, Chrome **17** / Edge **17** / Firefox **16**, `cargo-audit` **0** vulns / **5** unmaintained warnings, `cargo-deny` pass, Artifacts ZIP SHA-256 **6/6** & internal **34/34** match, and GPT independent missing-test check detected **4/4** for the 2 new tests across push & PR. Verdicts: `R4-G3a` formally passed maintained; **`AUD-115`, `AUD-116`, `AUD-117`, `AUD-118` formally passed**; **`R4-G3b` formally passed (`正式合格`)**; `PERF-CI-01` completed maintained (both caches hit: push `~5m27s` / PR `~6m07s`); **`R4-G3c` (Tab 3 skills GUI) is partially passed (`部分合格`) under GPT independent audit of `f0d04e39a58992d11f64693b779ab2cb14930c6b` (PR verification SHA `3a346bbe2982d65e92ab46b8a393e7f8b044b20a`, 2026-12-31).** CI succeeded: Rust Product push #63 ([`52884601445`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52884601445), Wasm `~5m52s`), PR #64 ([`52884606767`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52884606767), Wasm `~4m19s`), and Python CI #122 ([`52884606803`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52884606803)). Totals: Rust **131/131** (required **128** + `compile_fail` doctest **3**), `R4-G3C` **8** tests, `verify_rust_test_results.py --self-test` **77/77**, mutation **4/4 killed**, Python 3.11/3.13 **498×2**, Chrome **17** / Edge **17** / Firefox **16**, `cargo-audit` **0** vulns / **5** unmaintained warnings, `cargo-deny` pass, Artifacts ZIP SHA-256 **6/6** & internal **34/34** match, and GPT independent missing-test check detected **16/16** for the 8 new tests across push & PR. **`R4-G3c` partial pass maintained (`b66f160f240b0ad37b294bab6afc26ab477debe5`, 2026-12-31):** Rust Product push #65 ([`52888409849`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52888409849)), PR #66 ([`52888416273`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52888416273)), and Python CI #123 ([`52888416269`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52888416269)) all succeeded (Rust **137/137**, `verify_rust_test_results.py --self-test` **83/83**, mutation **4/4 killed**, `cargo-audit` **0** vulns / **5** unmaintained warnings, `cargo-deny` pass, Wasm Chrome **17** / Edge **17** / Firefox **16**, Artifacts ZIP **6/6** & internal **34/34** SHA-256 match, `AUD-119`–`124` missing-test negative checks **12/12** detected; Windows real-window 9 tests recorded as local pass report distinct from CI). Verdicts: **`AUD-119` normal edit UID tracking passed (protected replace residuals moved to `AUD-125`/`126`); `AUD-120`, `AUD-121`, `AUD-122`, `AUD-124` passed; `AUD-123` implementation/test structure passed (physical IME remains `未判定`); `AUD-125`–`127` newly registered.** **`AUD-125`–`127` local remediation (`a6d84a9`, pending post-push CI & GPT independent re-audit — NOT formally passed):** added `ProtectedReplaceTarget` (`slot_uid` + exact 5-field identity) with Step 1/Step 2 re-validation, non-destructive invalidation preserving `draft_name`/`draft_description`, `hold_if_protected_replace_step2` holding competing ops and main/`CompareWindow` Undo/Redo with Japanese notices, moved the active protected-replace panel above the read-only detail boxes so Step 2 confirm/cancel stay visible in the default `1180×800` window (fixing `y=944px` clipping caught by real-window testing), synced `AUD-127` Vault audit indexes to `AUD-01`–`127`, and registered `aud_125_`, `aud_126_`, `aud_125_126_` (`R4-G3C` **17** tests, Rust **140/140** = required **137/137** + `compile_fail` doctest **3/3**, `--self-test` **86/86**, `nextest` **137/137**, `doc` **3/3**, `build`, real-window **10/10**, `wasm32` both targets, `cargo-audit` **0/5**, `cargo-deny` pass, mutation **6/6** / **4/4 killed**, `package_wasm_audit --self-test`, `test_wasm_audit_negative`, `git diff --check`, empty lock/license diff vs `b66f160`). **`R4-G3c` partial pass maintained (`758220ba584bf425ec3ac66e10afb45826688d7a`, 2026-12-31):** GPT independent re-audit completed with Rust Product push #67 ([`52892496554`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52892496554)), PR #68 ([`52892503712`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52892503712)), and Python CI #124 ([`52892503747`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52892503747)) all succeeding (Rust **140/140** = required **137** + `compile_fail` doctest **3**, `R4-G3C` **17** tests, `verify_rust_test_results.py --self-test` **86/86**, mutation **4/4 killed**, Python **498×2**, `cargo-audit` **0** vulns / **5** unmaintained warnings, `cargo-deny` pass, Wasm Chrome **17/17** / Edge **17/17** / Firefox **16/16** with both caches hit, Artifacts ZIP SHA-256 **6/6** & internal **34/34** match, independent missing-test negative checks **6/6** detected; Windows real-window 10 tests recorded as local pass distinct from CI and GPT independent reproduction). Verdicts: **`AUD-125`, `AUD-126`, `AUD-127` passed (`合格`); `R4-G3c` partial pass maintained; `R4-G3d` unstarted/unapproved maintained.** **`AUD-128`–`129` passed & `R4-G3c` formally passed (`正式合格`, `991891b38baf10509c448920de91988967f57bca`, 2027-01-01):** GPT independent re-audit of `991891b38baf10509c448920de91988967f57bca` (fix commit `2c0d960`, PR merge SHA `885e85c60534207a58202cfcda63670148bcb065`) succeeded on Rust Product push #69 ([`52895840221`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52895840221)), PR #70 ([`52895845778`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52895845778)), and Python CI #125 ([`52895845595`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52895845595)) — Rust **141/141** (required **138** + `compile_fail` doctest **3**), `R4-G3C` **18** tests, `--self-test` **87/87**, mutation **4/4 killed**, Python **498×2**, `cargo-audit` **0** vulns / **5** unmaintained warnings, `cargo-deny` pass, Wasm Chrome **17**/Edge **17**/Firefox **16** (both caches hit), Artifacts ZIP **6/6** & internal **34/34** SHA-256 match, GPT independent missing-test negative checks **20/20** detected, and Vault consistency confirmed. All `AUD-119`–`129` are resolved and **`R4-G3c` is formally passed** (Windows real-window 10 tests recorded as local pass distinct from CI and GPT independent reproduction). **`R4-G3d` (integration, regression, and Windows/Web compatibility) is developer-approved and locally verified (`b72d2d7` + `782b47a`, pending post-push CI, GPT independent audit, and developer formal approval — NOT formally passed):** added `g3d_01` (multi-section legacy/modern edit, save, reload, `SSSE-DRAFT-2` recovery, read-only isolation, `AUD-72`/`119`–`128`, save-failure retention), `g3d_02` (Windows vs Web all Tab 1–4 byte & SHA-256 parity + bidirectional round-trips), and `g3d_03` (real-window `nameReading` below `name` geometry, focus survival after mouse `tab_bar` clicks & unmounting Tab 3 dialogs, `CompareWindow` sync, `AUD-94`/`95` guards), fixed the TDD-reproduced focus-orphaning bug (`lib.rs`, `g3c_skills_view.rs`), registered `R4-G3D` in `verify_rust_test_results.py` (**144/144**, required **141/141**, `--self-test` **90/90**, `nextest` **141/141**, doc **3/3**, real-window **13/13** [G3 **11/11** + G2 **2/2**], Wasm Chrome **17/17** `723 ms` / Edge **17/17** `638 ms` / Firefox **16/16** `1,477 ms`, packager/negative suite & mutation **6/6** / **4/4 killed**), updated `.github/workflows/rust-product.yml` Job Summary R4 group list, and applied minimal transitive `Cargo.lock`-only patch `782b47a` (`RUSTSEC-2026-0751` `zgvariant 2.0.0 -> 2.1.0`, `RUSTSEC-2026-0752` `zbus 5.19.2 -> 5.19.3` & `6.10.0 -> 6.12.0`; both lockfiles **0 vulns / 5 warnings**, `cargo-deny` pass). Local `.venv` lacks `pytest`/PySide6, so Python regression runs in GitHub Actions `CI`. Integrated executable Windows manual test checklist `M-G3-01`–`08` into `r4-g3-plan-and-matrix.md` §7.2. **`R4-G3d` automated integration verification PASSED & `R4-G3` overall CONDITIONALLY PASSED (`4e0db0eb996a24aec9a906aabf68d0a565a8b660`, 2027-01-01):** GPT independent audit of `4e0db0e` (`b72d2d7` + `782b47a`, PR verification SHA `5f13f8082e4e724aa6320eaf6241b3381acbe76b`) succeeded on Rust Product push #71 ([`53103522081`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53103522081), Wasm `~16m03s`), PR #72 ([`53103525832`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53103525832), Wasm `~12m27s`), and Python CI #126 ([`53103525833`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53103525833)) — Rust **144/144** (required **141** + `compile_fail` doctest **3**, `R4-G3D` **3**), `--self-test` **90/90**, mutation **4/4 killed**, Python **498×2**, `cargo-audit` **0** vulns / **5** unmaintained warnings (`RUSTSEC-2026-0751`/`0752` verified), `cargo-deny` pass, Wasm Chrome **17**/Edge **17**/Firefox **16** (legitimate dual cache miss & fresh save after `Cargo.lock` update), Artifacts ZIP **6/6** & internal **34/34** SHA-256 match, GPT independent missing-test negative checks **6/6** detected, and focus-loss fix passed. Windows real-window 13 tests remain recorded as local pass distinct from CI, GPT independent audit, and developer real-machine QA. **Limited remediation `AUD-130`–`132` locally verified (`7ac582e`, pending post-push CI & GPT independent re-audit; NOT final formal pass):** `AUD-130` (explicit 5-layer Windows/Web parity separation), `AUD-131` (independent `ExpectedCrossTabState` checks at 5 checkpoints + 5 isolated single-field negative tamper checks in `g3d_01`/`g3d_02`), and `AUD-132` (`r4-g3-plan-and-matrix.md` line 50 old header fix + `g3d_03` `CompareWindow` comment alignment). Local verification passed (`fmt`, `check`, `clippy -D warnings`, Rust **144/144**, `--self-test` **90/90**, `nextest` **141/141**, doc **3/3**, `build`, real-window **13/13**, `wasm32` both targets, `package_wasm_audit --self-test`, `test_wasm_audit_negative`, `cargo-audit` both lockfiles **0/5**, `cargo-deny` pass, mutation **6/6** / **4/4 killed**). Prepared developer Windows real-machine QA environment under gitignored `work/r4-g3-manual-qa/` (release EXE + 4 validated synthetic HTML fixtures + `README-manual-qa.md` + `manual-qa-results.md`). **`AUD-130`–`132` PASSED independent re-audit (`3b935787185ee220eb1dcf5b44648a86e60af5d1`, 2027-01-01):** `7ac582e`→`3b93578` was docs-only; PR verification SHA `b55750663aa32088046d26077a8e6da927f55e14`; Rust Product push #73 ([`53107889565`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53107889565)), PR #74 ([`53107893743`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53107893743)), and Python CI #127 ([`53107893712`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53107893712)) all succeeded (Rust **144/144** = required **141** + `compile_fail` doctest **3**, `--self-test` **90/90**, mutation **4/4 killed**, Python **498×2**, `cargo-audit` **0/5**, `cargo-deny` & Vault pass, Wasm Chrome **17**/Edge **17**/Firefox **16** with both caches hit, ZIP **6/6** & internal **34/34** SHA-256 match, independent missing-test negative **6/6**; Windows real-window **13** tests remain local record; full-tab real-browser verification unimplemented). **Developer 2027-01-01 Windows 11 Home QA summary (local record only):** `M-G3-01`–`04` functional pass by developer bulk report (no per-step log); `M-G3-05`–`08` remain **`未判定`** (light-maximized ≠ Windows 200% scaling; `M-G3-08` has observation notes awaiting OS contrast vs app theme confirmation). Existing guard `"スキル未反映入力のため別シートを開けない"` kept intact. **Tab 2 status editor UX redesign (`fffa6f3`) & R4-G4 detailed plan ([r4-g4-plan-and-matrix.md](rust-migration/r4-g4-plan-and-matrix.md), planning only — implementation unapproved) locally verified (pending post-push CI, GPT audit, and developer real-machine recheck):** `g2_status.rs` / `g2_status_view.rs` implement a centered `<=720px` card, 6 vertical rows, adjacent current-rank badge + 6 horizontal bars (`E`=1..`S`=6 lit, single quiet header ONCE at top with NO per-bar `E`..`S` labels), `44px` click targets, `StatusRow`-scoped `Left`/`Right`/`Home`/`End` (33 total keybindings), distinct focus ring vs selection frame, `None` → `"未設定"` / 0 lit bars, read-only rejection, and `<600px` stacking; pre-existing narrow `540px` shell `top_bar`/`bottom_bar` text clipping noted as out-of-scope follow-up. Local verification on `fffa6f3`: `fmt`/`check`/`clippy -D warnings`, Rust **146/146** (required **143/143** + doctest **3/3**), `--self-test` **92/92**, `nextest` **143/143** (`3.119s`), doc **3/3** (`0.09s`), `build`, Windows real-window **14/14** (zero skips), `wasm32` both targets, `cargo-audit` both lockfiles **0/5**, `cargo-deny` pass, mutation **6/6** / **4/4 killed**, `package_wasm_audit --self-test`, `test_wasm_audit_negative`, empty lock/manifest/license diff vs `3b93578`. Local Tab 2 review package prepared under gitignored `work/r4-g3-tab2-review/` (without overwriting `work/r4-g3-manual-qa/`). **Overall `R4-G3` FORMALLY PASSED (`正式合格`, 2027-01-01, audit baseline `ba44a58ee406379b312445bed4c9599c249cf103`, QA target `e92a792896ef65b809f881e7fea5e430c924c4d2`):** GPT independent re-audit succeeded on Rust Product push #77 ([`53147817028`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53147817028)), PR #78 ([`53147822250`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53147822250)), and Python CI #129 ([`53147822103`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53147822103)) — Rust required **145/145**, doctest **3/3**, verifier self-test **94/94**, PE self-test **4/4**, mutation **4/4 killed**, Python **498×2**, browsers **50**, ZIP **6** / internal **34** SHA-256 match, `cargo-audit` **0/5**, `cargo-deny` pass, independent missing-test **6/6** detected; developer Windows 11 Home / standard Japanese IME **5/5 QA pass** on `e92a792` EXE (`27,832,320` B, PE Subsystem `2`, `SHA-256: ef81c0f571d9c5bf4bd638dc9f565cddc7104705fcb0a3ac41ff579a71c14c39`, no anomalies or unverified items). `AUD-133`, `134`, `136` are resolved; `AUD-135` design remediation is complete with acceptance carried into `R4-G4a`. **Subsequent local commits awaiting push/CI/GPT independent audit (NOT self-closed):** `AUD-137` (`c377072`: `workflow_dispatch` default `verify_release_pe: true` Release PE=`2` `--require-release` verification & `collect_rust_binary_report.py --self-test` **7/7**), `UI-STATUS-03` (`e302ef4` + `a76e998` + `b03b124`: Plan C legacy Python/Qt-style vertical 6 rows with full-width `E`–`S` `Select` dropdowns, hugging outer card inside `status-tab-scroll`, non-interactive `"▾"` overlay, **29** keybindings, `AUD-134` preserved; review EXE `work/r4-g3-ui-status03-review/app/SagaSeekerCharacterSheetEditor.exe`, `28,586,496` B, PE=`2`, `SHA-256: 52e6420bd371263f91edf63857007425bff406d2429bb2f5eb9ee0f45d49669a`, `CHILD_COUNT=0`), `R4-G4a` + `AUD-135` (`7de1fa7` + `b03b124`: `D-G4-1`–`4` approved; `sheet-core` `add_placeholder_memory`/`fill_placeholder_memories`/`add_sub_icon`, `sheet-app` `session_g4a.rs` + `session.rs` memory/voice/subIcons commands, ephemeral `memory_uid`/`sub_icon_uid`, 4-stage `SSSE-DRAFT-2` & `rebuild_draft`, `VoiceState::Empty`, strict empty placeholder validation, `set_sub_icons(vec![])` key removal, `R4-G4A` **5** required tests), and `AUD-138` (synced stale `未実施`/`未判定` status in `r4-g3-plan-and-matrix.md` and Vault with `fffa6f3`/`e92a792` records without guessing unrecorded OS details). Local verification on `b03b124`: `fmt` (both) / `check` / `clippy -D warnings`, Rust **153/153** (required **150/150** + doctest **3/3**), `--self-test` **99/99**, `nextest` **150/150** (`10.007s`), `doc` **3/3** (`0.07s`), `build` / `release`, Windows real-window **16/16** (zero skips), PE `--self-test` **7/7** & `--require-release` (`release_pe_verified: true`, 0 third-party DLLs), `wasm32` both targets, `cargo-audit` both lockfiles **0/5**, `cargo-deny` pass, mutation **6/6** / **4/4 killed**, `sanitize_rust_audit` **11/11**, `package_wasm_audit --self-test`, `test_wasm_audit_negative` pass. **Audit baseline `f7bb7b4c72d875095d056888ffdf8d879cbbdd0f` (2027-01-02):** Rust Product push #81 ([`53230310228`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53230310228)), PR #82 ([`53230314772`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53230314772)), and Python CI #131 ([`53230314719`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53230314719)) all succeeded (Rust required **154/154**, doctest **3/3**, verifier `--self-test` **103/103**, PE `--self-test` **7/7**, mutation **4/4**, Python **498×2**, browsers **50**, Artifacts **6** / internal **34** SHA-256 match, G4a missing-test **18/18**, 0 vulns / 5 warnings, `cargo-deny` pass; **normal CI Windows Release PE check NOT executed**). **`AUD-139`–`142` initial scope passed (`是正合格`).** `R4-G3` formally passed maintained, `UI-STATUS-03` remains pending developer real-machine QA (`未判定`), and `R4-G4a` remains held pending **`AUD-143`–`145`** independent re-audit. **Locally fixed and verified on `90edc02` (pending post-push CI & GPT independent re-audit — NOT self-closed):** all 3 findings reproduced on unmodified `f7bb7b4` first, then fixed (`AUD-143` memory `raw_object_json` + `MemoryHtmlPreservation` with `Arc` sharing, script-safe re-encoding, strict bounds/attr validation, safe HTML-attr escaping, `build_preserved_memory_li`, removed unused `build_new_memory_li`; `AUD-144` `sanitize_json_object_for_script` + load-vs-new label validation keeping blank/11-emoji existing labels intact while keeping new/edited 20 UTF-16 & non-blank strict; `AUD-145` `SubIconsEdit::{RemoveKey, EmptyArray, Items}` + `restore_empty_sub_icons_array` distinguishing `subIcons: []` from key omission while keeping explicit delete-all removal; registered `R4-G4A` **12** required tests). Local verification on `90edc02`: `fmt` (both) / `check` / `clippy -D warnings`, Rust **160/160** (required **157/157** + doctest **3/3**), `--self-test` **106/106**, missing-test negative (`aud_143_`/`144_`/`145_` each `rc=1`), `nextest` **157/157** (`3.203s`), `doc` **3/3** (`0.08s`), `build` (`11.42s`) / `release` (`17.33s`), PE `--self-test` **7/7** & `--require-release` (`release_pe_verified: true`, Release PE=`2` `28,653,056` B, Debug PE=`3` `70,516,736` B, encoder `3` `11,755,520` B, 0 third-party DLLs), real-window **16/16** (zero skips), `wasm32` both targets, `cargo-audit` both lockfiles **0/5**, `cargo-deny` pass, mutation **6/6** / **4/4 killed**, `sanitize_rust_audit` **11/11**, `package_wasm_audit --self-test`, `test_wasm_audit_negative`, empty lock/manifest/license diff vs `f7bb7b4`. Prior `f7bb7b4` CI (#81/#82/#131) retained as history. **Audit baseline `20338591ccb1dd6cea8ec9e85e964e7d6cfceef3` (2027-01-02):** Rust Product push #83 ([`53233873933`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53233873933)), PR #84 ([`53233877976`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53233877976)), and Python CI #132 ([`53233878003`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53233878003)) all succeeded (Rust required **157/157**, doctest **3/3**, verifier `--self-test` **106/106**, PE `--self-test` **7/7**, mutation **4/4**, Python **498×2**, browsers **50**, Artifacts **6** / internal **34** SHA-256 match, G4a missing-test **24/24**, 0 vulns / 5 warnings, `cargo-deny` pass; **normal CI Windows Release PE check NOT executed**). **`AUD-143`–`145` initial scope passed (`是正合格`) and `R4-G4a` is conditionally passed (`条件付き合格`).** `R4-G3` formally passed maintained, `UI-STATUS-03` remains pending developer real-machine QA (`未判定`). **Locally fixed and verified on `bb11883` (pending post-push CI & GPT independent re-audit — NOT self-declared formal pass):** both `AUD-146` and `AUD-147` reproduced on unmodified `2033859` first (`aud_146`: `additional icon label must not be blank`; `aud_147`: `33-attrs` returned silently truncated preservation), then fixed (`AUD-146`: `validate_loadable_sub_icon_label`, `CharacterSheetDraft::restore_sub_icon_label`, ephemeral `restorable_legacy_label`, `sub_icon.{idx}.legacy_label_restore=true` while keeping new-input 20 UTF-16 & non-blank strict and rejecting tampered flags; `AUD-147`: `MemoryPreservationIssue`, `MemoryPreservationReport`, `inspect_memory_html_attrs`, `memory_html_preservation_issues`, `memory_preservation_report`, zero silent truncation in `memory_html_preservation`, pre-mutation destructive/6↔7-move/indirect-push guards, `Session::memory_preservation_report`, and duplicate reserved mismatched attr confirmed already read-only at load; registered `R4-G4A` **14** required tests). **`R4-G4b` detailed design & test design only** added to `docs/rust-migration/r4-g4-plan-and-matrix.md` §2.4–§2.6 (**NO G4b Rust product code**). Local verification on `bb11883`: `fmt` / `check` / `clippy -D warnings`, Rust **162/162** (required **159/159** + doctest **3/3**), `--self-test` **108/108**, missing-test negative (`aud_146_`/`147_` both `detected=True`), `nextest` **159/159** (`3.762s`), `doc` **3/3** (`0.10s`), `build` (`11.77s`) / `release` (`16.70s`), PE `--self-test` **7/7** & `--require-release` (`release_pe_verified: true`, Release PE=`2` `28,667,904` B, Debug PE=`3` `70,538,240` B, encoder `3` `11,755,520` B, 0 third-party DLLs), real-window **16/16** (initial batch `15/16`: single transient `aud_118` `SessionGeneration(2)`/`50px` shift → clean single rerun `1/1 PASS`, `sheet-desktop` untouched), `wasm32` (`--no-default-features` + `experiments/wasm-gpui`), `cargo-audit` both lockfiles **0/5**, `cargo-deny` (`rust/` pass), mutation **6/6** / **4/4 killed**, `sanitize_rust_audit` **11/11**, `package_wasm_audit --self-test`, `test_wasm_audit_negative`, empty lock/manifest/license diff vs `2033859`. Prior `56d22ea` CI (#79/#80/#130) retained as history. **Audit baseline `ad81c1584c46104bde906bb4727e04d499ad5ef9` (2027-01-02):** Rust Product push #85 ([`53240102073`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53240102073)), PR #86 ([`53240106322`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53240106322)), and Python CI #133 ([`53240106329`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53240106329)) all succeeded (Rust required **159/159**, doctest **3/3**, total **162/162**, `R4-G4A` **14/14**, verifier `--self-test` **108/108**, PE `--self-test` **7/7**, mutation **4/4**, Python **498×2**, Chrome **17/17**, Edge **17/17**, Firefox **16/16**, Artifacts **6/6** & internal **34/34** SHA-256 match, GPT independent missing-test **28/28**, `cargo-audit` **0/5**, `cargo-deny` pass, Vault consistency pass; **normal CI Windows Release PE check NOT executed**). **`AUD-146` passed & closed (`是正合格・クローズ`), `AUD-147` partially remediated & continued (`一部是正・継続`), `R4-G4a` conditionally passed maintained (`条件付き合格維持`), `R4-G3` formally passed maintained, `UI-STATUS-03` pending developer real-machine QA (`未判定`), and `R4-G4b` detailed design finalized & adopted (product code held until GPT independent re-audit of `c92b567` completes).** **Locally fixed and verified on `c92b567` (pending post-push CI & GPT independent re-audit — NOT self-declared formal pass):** reproduced `AUD-147` residual on unmodified `ad81c15` (`move_memory(0, 6)` on `262,145 B` JSON returned `Ok(())`, losing `data-extra="OK"` and `data-memory-tags="t1|t2"` after save → Undo → re-save), then unified checks via `CharacterSheetDraft::{memory_preservation_report, check_remove_memory, check_replace_memory_with_placeholder, check_move_memory}` (removing divergent `CharacterSheet::memory_html_preservation_issues`), delegated `Session::{memory_preservation_report, can_remove_memory, can_replace_memory_with_placeholder, can_move_memory}` to live draft checks, filtered `raw_object_json` > `256 KiB` in `rebuild_memories_draft`/`apply_recovery_payload`, added `aud_147_oversize_json_boundary_move_and_shared_eligibility`, updated `262145-json` row to `is_html_unpreservable = true`, and extended `R4-G4A` to **15** required tests. Local verification on `c92b567`: `fmt` / `check` / `clippy -D warnings`, Rust **163/163** (required **160/160** + doctest **3/3**), `--self-test` **109/109**, missing-test negative (`MISSING_TEST_NEG_EXIT=1`), `nextest` **160/160** (`3.302s`), `doc` **3/3** (`0.08s`), `build` (`10.26s`) / `release` (`20.23s`), PE `--self-test` **7/7** & `--require-release` (Release PE=`2` `28,673,024` B, Debug PE=`3` `70,539,776` B, encoder `3` `11,755,520` B, 0 third-party DLLs), real-window **16/16** (first run, 0 failed), `wasm32` (`sheet-core`/`sheet-app` `--no-default-features` + `experiments/wasm-gpui`), `cargo-audit` both lockfiles **0/5**, `cargo-deny` (`rust/` pass), `sanitize_rust_audit` **11/11**, `package_wasm_audit --self-test`, `test_wasm_audit_negative`, mutation **6/6** / **4/4 killed**, empty lock/manifest/license diff vs `ad81c15`. `R4-G4b` product code, `R4-G4c+`, `R4-G5+`, Web production rollout, repo rename, and GitHub Pages remain unapproved/held.** **Audit baseline `aea1764dd46d226c6176a019e835a539f6852073` (code commit `c92b567`, 2027-01-02):** Rust Product push #87 ([`53247954819`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53247954819)), PR #88 ([`53247958619`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53247958619)), and Python CI #134 ([`53247958602`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53247958602)) all succeeded (Rust required **160/160**, doctest **3/3**, total **163/163**, `R4-G4A` **15/15**, verifier `--self-test` **109/109**, PE `--self-test` **7/7**, mutation **4/4**, Python **498×2**, Chrome **17/17**, Edge **17/17**, Firefox **16/16**, Artifacts **6/6** & internal **34/34** SHA-256 match, GPT independent missing-test negative checks **30/30** detected, GPT independent Python boundary-move model check **1240/1240** match [independent Python algorithm verification, distinct from Rust product execution tests], `cargo-audit` **0 vulns / 5 unmaintained warnings**, `cargo-deny` pass, Vault consistency pass; **normal CI Windows Release PE check NOT executed**). **`R4-G3` formally passed maintained (`ba44a58` / QA target `e92a792`), `R4-G4a` formally passed (`aea1764`), `AUD-147` formally closed (verified pre-fix loss repro, unified preservation check, direct/indirect move guards, live-edit JSON overflow detection, Undo restoration, recovery rejection, regression test), `AUD-135` (G4a 4-stage recovery contract) complete with related findings resolved & formally passed, `R4-G4b` full implementation developer-approved, `UI-STATUS-03` remains pending developer real-machine QA (`未判定`), and `R4-G4c+` / `R4-G5+` / Web production rollout / publication / release / repo rename / GitHub Pages remain unapproved/held.** **`R4-G4b` (Tab 5 Memories GUI) locally implemented & verified at `689586c` (`689586c8ce4d0c92652dddfb9de99a395efd09a0`, 12 files, `+6576/-43`; awaiting push/CI/GPT independent audit — NOT formally passed):** `sheet-app` (`MemoryHistorySlotSummary`, `memory_slot_summary`/`summaries`, `peek_undo`/`redo_memory_slot_summaries`, atomic single-Undo `commit_memory_edits`, pure-stdlib RFC-4122 v4 `generate_unique_memory_id`, `g4b_api_atomic_commit_slot_summaries_and_memory_id`), `sheet-desktop` (`shell.rs` connecting `TabId::Memories` while keeping `TabId::VoiceAndSubIcons` strictly unconnected; `g2_editor.rs` `ImeEditTarget::Memory*` & `ImeCompositionSource::MainMemory*`; `g4b_memories.rs` `(memory_uid, origin_uid, committed_record_snapshot)` bound drafts, `orphaned_conflict_drafts`/`discard_uncommitted_by_uid`, single-source `AUD-147` & indirect-push notice, `1000`-char guideline, tag ops, `g4b_01`–`g4b_05`; `g4b_memories_view.rs` responsive 2-pane / provisional `<720px` stacked, flat `.flex_shrink_0()` `ScrollHandle` rows per `AUD-118`, always-mounted IME inputs per `AUD-123`, semantic tokens only / zero raw hex, Esc focus return, `g4b_06_keybindings_layout_and_focus_contexts`, real-window `g4b_06`/`g4b_07`; `lib.rs` close/open/Undo/Redo/`CompareWindow` guards, tab-switch draft retention, `.flex_wrap()` `bottom_bar`), `verify_rust_test_results.py` (`R4-G4B` **9** tests, `--self-test` **118/118**), and `rust-product.yml` Job Summary `R4-G4B`. Local verification on `689586c`: `fmt --check`, `check`, `clippy -D warnings` (0 warnings), Rust **172/172** (`required=169/169`, `doctest=3/3`, `S1=28`, `S2=16`, `S3=11`, `S4=6`, `S5=5`, `R4=103` [`R4-G4A=15/15`, `R4-G4B=9/9`]), missing-test negative **9/9** detected on `R4-G4B`, `nextest` **169/169** (`3.195s`), `doc` **3/3**, `build`/`release`, PE `--self-test` **7/7** & `--require-release` (Release PE=`2` `29,403,648` B, Debug PE=`3` `71,230,976` B, encoder `3` `11,755,520` B, **0** third-party DLLs), **17/17 real GPUI window tests** (`SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1`, 15 existing + `g4b_06`/`g4b_07`, 0 failed, 0 skipped; plus unconditional `aud_90` blur/theme check), `wasm32` (`sheet-core`/`sheet-app` `--no-default-features` + `experiments/wasm-gpui`), `cargo-audit` both lockfiles **0/5**, `cargo-deny` (`bans ok, licenses ok, sources ok`), `sanitize_rust_audit` **11/11**, `package_wasm_audit --self-test` (`5/5`, `16/16`, `13/13`, `14/14`), `test_wasm_audit_negative`, mutation `--self-test` **6/6** & `baseline=4/4 ok, killed=4/4`, zero lock/manifest/license diff vs `aea1764`, zero `unsafe` added. Developer QA package staged under gitignored `work/r4-g4b-memories-review/`; physical Japanese IME, OS native dialogs, real DPI 100/150/200%, 3-theme visual checks, and `<720px` real-machine checks remain **`未判定`**. **`R4-G4b` conditionally passed (`条件付き合格`) at `e9888bae3c5bf05fba3fd8b026840c6ea3d2d376` (CI #89 [`53265446819`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53265446819) / PR #90 [`53265452303`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53265452303) / Python #135 [`53265452252`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53265452252) succeeded; Rust 169+3=172, `R4-G4B` 9/9 with CI real-window skipped, verifier 118/118, PE 7/7, mutation 4/4, Python 498×2, Chrome 17/Edge 17/Firefox 16, Artifacts 6/6 & internal 34/34 SHA-256, GPT missing-test negative 18/18, 0 vulns/5 warnings, `cargo-deny`/Vault pass, normal CI Windows Release PE NOT run; `AUD-148`–`150` newly registered).** 2027-01-02 developer QA report recorded faithfully in `r4-g4-plan-and-matrix.md` §2.7 (screenshot facts only). **Follow-up code commit `13e0c9b` (`13e0c9b3ee74eea6c3df5197a60409192c5586fa`)** locally remediates `AUD-148`, `AUD-149`, `AUD-150`, §8 UI polish, and §9 CI real-window reporting (`REAL_WINDOW_GATED_TESTS` 18 + `--real-window-mode`), plus **`R4-G4c` detailed design (§3.4–§3.6, design ONLY — NO product code)**. Local verification on `13e0c9b`: `fmt`/`check`/`clippy -D warnings`, Rust **175/175** (**172/172** + doc **3/3**, `R4-G4B=12/12`), verifier **123/123**, 3 missing-test negatives detected, `nextest` **172/172**, `doc` **3/3**, `build`/`release`, PE **7/7** & `--require-release` (Release PE=`2` **`29,447,680` B**, `SHA-256: B51AB4C295F2D7C4D8177E175F231F88C8BD135AAD5EF29029C19E60E7457ED1`, 0 DLLs), **18/18 real GPUI window tests + `aud_90`**, `wasm32` both targets, `cargo-audit` both **0/5**, `cargo-deny` pass, sanitizer **11/11**, `package_wasm_audit --self-test`, `test_wasm_audit_negative`, mutation **6/6** / **4/4 killed**, zero lock/license diff, zero `unsafe` added. Differential QA package staged under gitignored `work/r4-g4b-aud148-150-review/`. Awaiting push/CI/GPT independent re-audit (`AUD-148`–`150`, `R4-G4b`, `UI-STATUS-03` NOT self-closed). **Independent re-audit baseline `ed3fbcf5c5e3f449c1f957ac67409d86dba50884` (fix `13e0c9b`, 2027-01-02):** Rust Product push #91 ([`53272607838`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53272607838)), PR #92 ([`53272611824`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53272611824)), and Python CI #136 ([`53272611848`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53272611848)) succeeded (Rust required **172/172** + doc **3/3** = **175/175**, `R4-G4A` **15/15**, `R4-G4B` **12/12** normal exit, verifier **123/123**, PE **7/7**, mutation **4/4**, Python **498×2**, Chrome **17/17** / Edge **17/17** / Firefox **16/16**, Artifacts **6/6** & internal **34/34** SHA-256 match, GPT missing-test negative **24/24**, 0 vulns / 5 warnings, `cargo-deny` & Vault pass, zero dep/license diff; both Rust Artifacts' `test-summary.json` confirmed `real_window_mode=skipped_in_ci`, `real_window_gated_total=18`, `real_window_ui_executed=false`; normal CI Windows Release PE NOT run). Verdicts: **`AUD-150` formally closed (`是正合格・正式クローズ`), `AUD-149` implementation passed (`実装是正合格`, awaiting dev diff QA), `AUD-148` partially remediated & continued (no new AUD ID), `R4-G4b` conditionally passed maintained, `R4-G4c` detailed design adopted & reinforced (product code HELD).** **Follow-up code commit `b56bb30` (`b56bb3099d1f637bda57daa9acb8a24cb5144dc2`)** locally reproduced (TDD Red) and fixed the `AUD-148` residual (blocking `remove_selected_tag()` while `has_dirty_tag_input()` is `true` for both button and `Delete` key), reinforced `AUD-149` with a continuous zero-mouse/zero-`window.focus()` E2E real-window sequence, and registered both new `AUD-148` tests (`R4-G4B=14/14`, total **177/177** = **174/174** required + **3/3** doc, verifier **125/125**, `REAL_WINDOW_GATED_TESTS=19`, missing-test negatives **2/2**, `nextest`, `doc`, `build`/`release`, PE **7/7** & `--require-release` Release PE=`2` **`29,449,728` B** `SHA-256: 1E1E67E8478ECC74A076F12467AFB3699CDBD600FC89D849792630E34F9A413D` 0 DLLs, **19/19 real GPUI window tests + `aud_90`**, `wasm32` both, `cargo-audit` both **0/5**, `cargo-deny` pass, sanitizer **11/11**, `package_wasm_audit --self-test`, `test_wasm_audit_negative`, mutation **6/6** / **4/4 killed**, zero lock/license/`unsafe` diff). Finalized `R4-G4c` detailed design (§3.4–§3.6, design ONLY — NO product code) and staged new differential QA package under gitignored `work/r4-g4b-aud148-final-review/` (7 checks `未判定`). Awaiting push/CI/GPT independent re-audit. **Formal pass update (`415199887aaf91b3314cc5989ae352d2c2330904`, fix `b56bb30`, 2027-01-02):** GPT re-audit succeeded on Rust Product push #93 ([`53293286291`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53293286291)), PR #94 ([`53293290450`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53293290450)), and Python CI #137 ([`53293290363`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53293290363)) (Rust 174+3=177, `R4-G4A=15/15`, `R4-G4B=14/14`, verifier 125/125, PE 7/7, mutation 4/4, Python 498×2, Chrome 17/Edge 17/Firefox 16, Artifacts 6/6 & internal 34/34 SHA-256, GPT missing-test negative 28/28, 0 vulns/5 warnings, `cargo-deny`/Vault pass, zero dep/license diff, both Rust Artifacts `real_window_mode=skipped_in_ci`/`19`/`false`, normal CI Windows Release PE NOT run), and developer differential Windows QA passed with no issues (`「実機試験を一通り実施した。全項目期待通りで、特に問題はなかった。」`). **`R4-G4b` is formally passed (`正式合格`) and `AUD-148`/`149`/`150` are formally closed (`正式クローズ`).** **Follow-up code commit `5e1adf7` (`5e1adf742a97c7e1cfbd4729c2a46d43472e841b`)** locally implemented and verified **`R4-G4c` (Tab 6 Voice & Additional Icons GUI, bounded LRU cache `<=8`/`<=16 MiB`, in-tab modal-style search overlay 12 reqs, all 6 tabs connected, 45 keybindings)**: `fmt`/`check`/`clippy -D warnings`, Rust **185/185** (**182** required + **3** doc, `R4-G4C=8/8`), verifier **133/133**, `REAL_WINDOW_GATED_TESTS=21`, missing-test negatives **8/8**, `nextest` **182/182**, PE **7/7** & `--require-release` (Release PE=`2` **`30,141,440` B**, `SHA-256: 2BEED06F6A36AE0569B6D577800C089F6FF628285EC63DDB0C434BEBC7512F4B`, 0 DLLs), **22/22 real GPUI window tests** (21 gated + `aud_90`), `wasm32` both targets, `cargo-audit` both **0/5**, `cargo-deny` pass, sanitizer **11/11**, `package_wasm_audit --self-test`, `test_wasm_audit_negative`, mutation **6/6**/**4/4 killed**, zero lock/license/`unsafe` diff. New QA package staged at gitignored `work/r4-g4c-voice-icons-review/` (`Q-G4C-01`–`10` all `未判定`). Web productization matrix (4 maturity levels, `MainWindow::new_for_web` reachability, Option C recommended plan) & `wasm32` runtime-hazard audit (`session.rs:2325`, `:3668-3685`, `recovery.rs:218`) updated in [web-productization-matrix.md](rust-migration/web-productization-matrix.md) (NO new Web product GUI code). **`R4-G4c` audit baseline `18dbda3` (`5e1adf7`; Rust #95/#96 & Python #138 succeeded; CI skipped 21 real-window harnesses vs local 22/22) is conditionally passed (`条件付き合格`, formal pass held); `AUD-151`–`155` & `PERF-G4C-01` are locally remediated/measured at `699cfd5` (Rust 189/189 = 186 + 3 doc, `R4-G4C=12/12`, verifier 137/137, `REAL_WINDOW_GATED_TESTS=23`, missing-test negatives 4/4, Release PE `2` `30,146,560` B `SHA-256: 4D2E882A9E08575D6DE9747D3B56E043586BCBD920F9E42E9EAEF74A4104647F`, local Windows real-window 24/24, `wasm32` both targets, `cargo-audit` both 0/5, `cargo-deny`, mutation 4/4 killed, zero lock/license/`unsafe` diff) awaiting push/CI/GPT independent re-audit (NOT formally passed; Windows save core passed vs GUI save dialog wiring in `R4-G5`); `UI-STATUS-03` remains `未判定`; `R4-G4d+`/`R4-G5+`/Web rollout/Pages/rename remain unapproved/held.** See [r4-g3-plan-and-matrix.md](rust-migration/r4-g3-plan-and-matrix.md), [r4-g4-plan-and-matrix.md](rust-migration/r4-g4-plan-and-matrix.md), [web-productization-matrix.md](rust-migration/web-productization-matrix.md), [v3-wasm-plan-and-report.md](rust-migration/v3-wasm-plan-and-report.md), and [r4-g2-plan-and-matrix.md](rust-migration/r4-g2-plan-and-matrix.md).

## New Task Startup Checklist

In a fresh Codex task:

1. Read `AGENTS.md`, `CONTEXT.md`, this file, and relevant ADRs.
2. Run `git status --short --branch` and confirm the intended baseline.
3. Inspect the issue or user request and identify affected core and GUI boundaries.
4. Run the focused baseline tests before editing.
5. Preserve unrelated user changes in a dirty worktree.
6. Implement with focused tests, then run the full public suite.
7. For a release, verify ignored/staged files, both PyInstaller forms, and all three themes.

Suggested opening instruction:

> Continue development of `saga-seeker-skill-editor`. First read `AGENTS.md`, `CONTEXT.md`, `docs/HANDOFF.md`, and relevant files under `docs/adr/`. Confirm Git status and baseline tests before changing code. Do not relax the byte-preservation, read-only fallback, ID-preservation, private-fixture, or atomic-save rules without explicit approval.
