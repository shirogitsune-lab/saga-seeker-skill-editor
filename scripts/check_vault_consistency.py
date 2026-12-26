#!/usr/bin/env python3
"""Zero-dependency bidirectional consistency checker between primary repository sources and vault/.

Checks (AUD-50 / AUD-53):
  1. Referenced repository paths in vault/ exist in `git ls-files` (or on disk for untracked local
     product files under `rust/` when `rust/` is present).
  2. R3-S1 acceptance test IDs (general pattern `S1-\\d{2}[a-z]?`) and per-ID test purposes in
     `docs/rust-migration/r2-ui-and-plan.md` and `vault/wiki/testing/test-and-ci-matrix.md` match
     bidirectionally (1 ID per row; missing, duplicate, extra IDs, and purpose swaps including
     S1-03a/b and S1-03c/d detected in either direction without requiring verbatim summary text).
  3. Commit SHAs and cited modified files match `git show --name-only`, distinguishing unavailable
     git history (e.g. shallow clone) from an actual file-list mismatch.
  4. Current effort estimates (S1, R3, R3-R7) extracted from `docs/rust-migration/r2-ui-and-plan.md`
     match the current-estimate column of `vault/wiki/roadmap/migration-status-and-r3-s1.md` after
     normalizing range symbols and decimal notation.

Usage:
  python scripts/check_vault_consistency.py
  python scripts/check_vault_consistency.py --self-test
"""

from __future__ import annotations

import argparse
import re
import shutil
import subprocess
import sys
import tempfile
from decimal import Decimal
from pathlib import Path

# General S1 acceptance test ID pattern (supports future additions such as S1-08+).
S1_ID_RE = re.compile(r"\bS1-\d{2}[a-z]?\b")

# Per-ID semantic concept buckets checked ONLY against the dedicated purpose column(s).
# Deliberately distinguishes S1-03a vs S1-03b AND S1-03c (baseline B) vs S1-03d (baseline C).
CONCEPT_PATTERNS: dict[str, tuple[str, ...]] = {
    "load_diag": ("合成 HTML", "load_character_sheet", "異常区画"),
    "profile_save": ("プロフィール編集", "basicSettings", "別名保存"),
    "continuous_unmodified": ("無編集のまま", "無編集連続保存", "無編集保存"),
    "continuous_reedited": ("別バイト長 `c`", "同一項目を再編集", "再編集して C"),
    "undo_redo": ("Undo", "Redo", "未保存判定"),
    "baseline_b": ("保存基準は B", "保存基準（B）", "B 保存直後", "B の保存直後"),
    "baseline_c": ("保存基準は C", "保存基準（C）", "C 保存直後", "C の保存直後"),
    "v230_diff": ("v2.3.0",),
    "original_dacl": ("DACL", "dwReplaceFlags = 0", "dwReplaceFlags=0", "ハードリンク"),
    "partial_failure_uncertain": ("1175", "1176", "1177", "SaveUncertain", "再保存禁止", "退避"),
    "async_gen": ("世代変更", "SessionGeneration", "後続編集"),
}

DISTINGUISHING_CONCEPTS: set[str] = {
    "load_diag",
    "profile_save",
    "continuous_unmodified",
    "continuous_reedited",
    "undo_redo",
    "baseline_b",
    "baseline_c",
    "v230_diff",
    "original_dacl",
    "partial_failure_uncertain",
    "async_gen",
}

# Fallback token extractor for future test IDs (e.g. S1-08) not yet in CONCEPT_PATTERNS.
TOKEN_RE = re.compile(r"[A-Za-z0-9_.\-]{2,}|[\u30A0-\u30FF\u4E00-\u9FFF]{2,}")

IGNORED_PATH_PREFIXES = (
    "work/",
    "vault/raw",
    "vault/wiki/entities",
    "vault/.obsidian",
    "vault/.ingest_cache.json",
    "vault/exports",
    "vault/GEMINI.md",
    "assets/app_icon_v3.png",
    "data/voice_presets.csv",
)

HISTORICAL_MENTION_ALLOWLIST: dict[str, set[str]] = {
    "wiki/audits/AUD-47-52.md": {"experiments/gpui/scripts/"},
}

RANGE_RE = re.compile(r"(\d+(?:\.\d+)?)\s*(?:[-–—〜~])\s*(\d+(?:\.\d+)?)")


def git_run(repo_root: Path, *args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["git", *args],
        cwd=repo_root,
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=False,
    )


def git_lines(repo_root: Path, *args: str) -> list[str]:
    proc = git_run(repo_root, *args)
    if proc.returncode != 0:
        raise RuntimeError(f"git {' '.join(args)} failed: {proc.stderr.strip()}")
    return [line.strip() for line in proc.stdout.splitlines() if line.strip()]


def extract_concepts(text: str) -> set[str]:
    concepts: set[str] = set()
    for name, needles in CONCEPT_PATTERNS.items():
        if any(n in text for n in needles):
            concepts.add(name)
    return concepts


def parse_s1_table(
    md_text: str,
    *,
    purpose_col_indices: tuple[int, ...],
) -> tuple[dict[str, str], list[str], list[str]]:
    """Parse Markdown table rows defining S1-xx IDs in column 0.

    Only reads the specified `purpose_col_indices` so unrelated columns (audit IDs, status)
    cannot cause false passes. Also flags any multi-ID grouped row in `grouped_rows`.
    """
    rows: dict[str, str] = {}
    dups: list[str] = []
    grouped: list[str] = []
    for line in md_text.splitlines():
        if not line.lstrip().startswith("|"):
            continue
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if len(cells) < 2:
            continue
        ids = S1_ID_RE.findall(cells[0])
        if not ids:
            continue
        if len(ids) > 1:
            grouped.append(",".join(ids))
        purpose_parts = [cells[i] for i in purpose_col_indices if i < len(cells)]
        purpose_text = " | ".join(purpose_parts)
        for tid in ids:
            if tid in rows:
                dups.append(tid)
            else:
                rows[tid] = purpose_text
    return rows, dups, grouped


def normalize_range(raw: str) -> tuple[Decimal, Decimal] | None:
    m = RANGE_RE.search(raw)
    if not m:
        return None
    low = Decimal(m.group(1)).normalize()
    high = Decimal(m.group(2)).normalize()
    return (low, high)


def extract_primary_estimates(primary_text: str) -> dict[str, tuple[Decimal, Decimal]]:
    """Extract normalized (low, high) effort ranges for S1, R3, and R3-R7 from r2-ui-and-plan.md."""
    estimates: dict[str, tuple[Decimal, Decimal]] = {}
    for line in primary_text.splitlines():
        if not line.lstrip().startswith("|"):
            continue
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if len(cells) < 5:
            continue
        label = cells[0]
        if "R3-S1 小計" in label:
            parts = [normalize_range(c) for c in cells[2:5]]
            if all(parts):
                estimates["S1"] = (
                    sum((p[0] for p in parts if p), Decimal(0)).normalize(),
                    sum((p[1] for p in parts if p), Decimal(0)).normalize(),
                )
        elif "R3 全体合計" in label:
            parts = [normalize_range(c) for c in cells[2:5]]
            if all(parts):
                estimates["R3"] = (
                    sum((p[0] for p in parts if p), Decimal(0)).normalize(),
                    sum((p[1] for p in parts if p), Decimal(0)).normalize(),
                )
        elif "R3–R7 合計" in label or "R3-R7 合計" in label or "R3〜R7 合計" in label:
            parts = [normalize_range(c) for c in cells[3:6]]
            if all(parts):
                estimates["R3-R7"] = (
                    sum((p[0] for p in parts if p), Decimal(0)).normalize(),
                    sum((p[1] for p in parts if p), Decimal(0)).normalize(),
                )
    return estimates


def extract_vault_estimates(roadmap_text: str) -> dict[str, tuple[Decimal, Decimal]]:
    """Extract normalized (low, high) effort ranges from the current-estimate column only."""
    estimates: dict[str, tuple[Decimal, Decimal]] = {}
    in_estimate_table = False
    for line in roadmap_text.splitlines():
        if not line.lstrip().startswith("|"):
            in_estimate_table = False
            continue
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if len(cells) < 3:
            continue
        if "最新改訂値" in cells[1] or "現行" in cells[1]:
            in_estimate_table = True
            continue
        if not in_estimate_table or cells[0].startswith("---"):
            continue
        label = cells[0]
        r = normalize_range(cells[1])
        if r is None:
            continue
        if "R3-S1" in label:
            estimates["S1"] = r
        elif "R3 全体" in label:
            estimates["R3"] = r
        elif "R3〜R7" in label or "R3-R7" in label or "R3–R7" in label:
            estimates["R3-R7"] = r
    return estimates


def check_vault(
    repo_root: Path,
    vault_dir: Path,
    *,
    primary_plan_path: Path | None = None,
    commit_checks_override: dict[str, list[str]] | None = None,
) -> list[str]:
    errors: list[str] = []
    tracked = set(git_lines(repo_root, "ls-files"))
    rust_dir_exists = (repo_root / "rust").exists()

    # 1. Referenced repository paths in vault markdown files
    path_re = re.compile(
        r"`((?:experiments|docs|scripts|\.github|rust)/[A-Za-z0-9._/\-]+)`"
    )
    for md in sorted(vault_dir.rglob("*.md")):
        rel = md.relative_to(vault_dir).as_posix()
        allowed_hist = HISTORICAL_MENTION_ALLOWLIST.get(rel, set())
        text = md.read_text(encoding="utf-8")
        for m in path_re.finditer(text):
            raw = m.group(1).split(":")[0]
            if raw in allowed_hist or any(raw.startswith(p) for p in IGNORED_PATH_PREFIXES):
                continue
            if raw.startswith("rust/"):
                if not rust_dir_exists:
                    continue
                if "{" in raw or "}" in raw or "*" in raw:
                    continue
                candidate = repo_root / raw.rstrip("/")
                if (
                    raw in tracked
                    or any(t.startswith(raw.rstrip("/") + "/") for t in tracked)
                    or candidate.exists()
                ):
                    continue
                errors.append(
                    f"[path-rust] {rel}: `{raw}` not found in git ls-files or local rust/ tree"
                )
                continue

            if raw.endswith("/"):
                if not any(t.startswith(raw) for t in tracked):
                    errors.append(f"[path] {rel}: directory `{raw}` has no tracked files")
                continue
            if raw in tracked or any(t.startswith(raw + "/") for t in tracked):
                continue
            errors.append(f"[path] {rel}: `{raw}` not found in git ls-files")

    # 2. Bidirectional per-ID R3-S1 acceptance test IDs and purpose alignment (AUD-53)
    primary_plan = primary_plan_path or (repo_root / "docs/rust-migration/r2-ui-and-plan.md")
    vault_matrix = vault_dir / "wiki/testing/test-and-ci-matrix.md"
    if not primary_plan.exists():
        errors.append("[s1] primary docs/rust-migration/r2-ui-and-plan.md missing")
    elif not vault_matrix.exists():
        errors.append("[s1] vault/wiki/testing/test-and-ci-matrix.md missing")
    else:
        # Primary table columns: | ID | 既存ID対応 | 前提・入力・操作 | 期待値 | 比較方法... |
        p_rows, p_dups, p_grouped = parse_s1_table(
            primary_plan.read_text(encoding="utf-8"),
            purpose_col_indices=(2, 3),
        )
        # Vault table columns: | 試験 ID | 正本の試験目的 | 対応する監査 ID | 状態 |
        v_rows, v_dups, v_grouped = parse_s1_table(
            vault_matrix.read_text(encoding="utf-8"),
            purpose_col_indices=(1,),
        )

        for d in p_dups:
            errors.append(f"[s1-dup] primary r2-ui-and-plan.md duplicates {d}")
        for d in v_dups:
            errors.append(f"[s1-dup] vault test-and-ci-matrix.md duplicates {d}")
        for g in p_grouped:
            errors.append(f"[s1-grouped] primary r2-ui-and-plan.md groups multiple IDs ({g}) in one row")
        for g in v_grouped:
            errors.append(f"[s1-grouped] vault test-and-ci-matrix.md groups multiple IDs ({g}) in one row")

        p_ids = set(p_rows.keys())
        v_ids = set(v_rows.keys())
        for missing in sorted(p_ids - v_ids):
            errors.append(f"[s1-missing] vault test-and-ci-matrix.md missing {missing}")
        for extra in sorted(v_ids - p_ids):
            errors.append(f"[s1-extra] vault test-and-ci-matrix.md has extra ID {extra} not in primary")

        for tid in sorted(p_ids & v_ids):
            p_concepts = extract_concepts(p_rows[tid]) & DISTINGUISHING_CONCEPTS
            v_concepts = extract_concepts(v_rows[tid]) & DISTINGUISHING_CONCEPTS
            if p_concepts or v_concepts:
                # Strict bidirectional concept alignment for known domain concepts.
                vault_only = v_concepts - p_concepts
                # Exclude secondary incidental mentions of `undo_redo` inside S1-06
                # (S1-06 tests SaveUncertain persistence across edit/Undo/sheet switch).
                effective_p = set(p_concepts)
                if "partial_failure_uncertain" in effective_p:
                    effective_p.discard("undo_redo")
                if "load_diag" in effective_p and "profile_save" in effective_p:
                    # S1-02 references "S1-01 のシート" (profile_save is its core concept, not load_diag).
                    pass
                primary_only = effective_p - v_concepts
                if vault_only or primary_only:
                    errors.append(
                        f"[s1-purpose] {tid} mismatch between primary and vault: "
                        f"vault_only={sorted(vault_only)} primary_only={sorted(primary_only)}"
                    )
            else:
                # New future ID (e.g. S1-08) without predefined concepts: require shared domain tokens.
                p_tokens = set(TOKEN_RE.findall(p_rows[tid]))
                v_tokens = set(TOKEN_RE.findall(v_rows[tid]))
                if not (p_tokens & v_tokens):
                    errors.append(
                        f"[s1-purpose] {tid} has no overlapping purpose tokens between primary and vault"
                    )

    # 3. Audit commit-to-file verification (distinguish unavailable history vs mismatch)
    commit_checks = (
        commit_checks_override
        if commit_checks_override is not None
        else {
            "49ab59a": [
                "experiments/r1b/bench-aud20.ps1",
                "experiments/r1b/stage8-lib.ps1",
                "experiments/r1b/test-bench-stage8.ps1",
                "docs/rust-migration/data/r1b-d-aud20-extended-v3.csv",
            ],
            "fc59dc3": ["experiments/r1b/test-bench-stage8.ps1"],
            "2753433": ["docs/rust-migration/r2-domain-and-safety.md"],
            "18c410a": [
                "docs/adr/0016-v3-rust-workspace-and-core-architecture.md",
                "docs/rust-migration/agpl.md",
                "docs/rust-migration/r2-design.md",
                "docs/rust-migration/r2-ui-and-plan.md",
            ],
            "20750f8": [
                "experiments/r1b/stage8-lib.ps1",
                "experiments/r1b/bench-aud20.ps1",
                "experiments/r1b/test-bench-stage8.ps1",
            ],
        }
    )
    for sha, expected_files in commit_checks.items():
        exists_proc = git_run(repo_root, "cat-file", "-e", f"{sha}^{{commit}}")
        if exists_proc.returncode != 0:
            errors.append(f"[commit-unavailable] {sha} not present in local git history")
            continue
        actual_files = set(git_lines(repo_root, "show", "--pretty=format:", "--name-only", sha))
        if actual_files != set(expected_files):
            errors.append(
                f"[commit-mismatch] {sha} files mismatch: expected={sorted(expected_files)} actual={sorted(actual_files)}"
            )

    # 4. Bidirectional normalized effort estimate comparison
    roadmap = vault_dir / "wiki/roadmap/migration-status-and-r3-s1.md"
    if not roadmap.exists():
        errors.append("[estimate] roadmap note missing")
    elif primary_plan.exists():
        p_est = extract_primary_estimates(primary_plan.read_text(encoding="utf-8"))
        v_est = extract_vault_estimates(roadmap.read_text(encoding="utf-8"))
        for key in ("S1", "R3", "R3-R7"):
            if key not in p_est:
                errors.append(f"[estimate] primary r2-ui-and-plan.md missing current estimate for {key}")
            if key not in v_est:
                errors.append(f"[estimate] vault roadmap current column missing estimate for {key}")
            if key in p_est and key in v_est and p_est[key] != v_est[key]:
                errors.append(
                    f"[estimate-mismatch] {key} mismatch: primary={p_est[key]} vault={v_est[key]}"
                )

    return errors


def _swap_rows_by_id(md_text: str, id_a: str, id_b: str) -> str:
    """Swap the non-ID columns of two S1 table rows."""
    lines = md_text.splitlines()
    idx_a = idx_b = None
    for i, line in enumerate(lines):
        if not line.lstrip().startswith("|"):
            continue
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if not cells:
            continue
        ids = S1_ID_RE.findall(cells[0])
        if ids == [id_a]:
            idx_a = i
        elif ids == [id_b]:
            idx_b = i
    if idx_a is None or idx_b is None:
        raise RuntimeError(f"Could not find rows for {id_a} and {id_b}")
    cells_a = [c.strip() for c in lines[idx_a].strip().strip("|").split("|")]
    cells_b = [c.strip() for c in lines[idx_b].strip().strip("|").split("|")]
    lines[idx_a] = "| " + " | ".join([cells_a[0], *cells_b[1:]]) + " |"
    lines[idx_b] = "| " + " | ".join([cells_b[0], *cells_a[1:]]) + " |"
    return "\n".join(lines) + "\n"


def _append_after_s1_07(md_text: str, new_row: str) -> str:
    lines = md_text.splitlines()
    for i, line in enumerate(lines):
        if line.lstrip().startswith("|") and "S1-07" in line.split("|")[1]:
            lines.insert(i + 1, new_row)
            return "\n".join(lines) + "\n"
    raise RuntimeError("Could not find S1-07 row")


def run_self_test(repo_root: Path, vault_dir: Path) -> int:
    # 0. Baseline must pass
    base_errors = check_vault(repo_root, vault_dir)
    if base_errors:
        print("SELF_TEST_FAILED: baseline vault has errors:", file=sys.stderr)
        for e in base_errors:
            print("  -", e, file=sys.stderr)
        return 1

    primary_src = repo_root / "docs/rust-migration/r2-ui-and-plan.md"
    primary_text = primary_src.read_text(encoding="utf-8")
    tmp_root = Path(tempfile.mkdtemp(prefix="vault-consistency-selftest-"))
    try:
        # 1. Wrong path in Vault
        v1 = tmp_root / "mut_path"
        shutil.copytree(vault_dir, v1)
        m1 = v1 / "wiki/testing/test-and-ci-matrix.md"
        m1.write_text(
            m1.read_text(encoding="utf-8").replace(
                "experiments/r1b/test-bench-stage8.ps1",
                "experiments/gpui/scripts/test-bench-stage8.ps1",
            ),
            encoding="utf-8",
        )
        e1 = check_vault(repo_root, v1)
        if not any("[path]" in e and "experiments/gpui/scripts/test-bench-stage8.ps1" in e for e in e1):
            print(f"SELF_TEST_FAILED(1 wrong path): {e1}", file=sys.stderr)
            return 1

        # 2. Swap pairs in PRIMARY ONLY: (S1-04, S1-06), (S1-01, S1-02), (S1-03a, S1-03b), (S1-03c, S1-03d)
        for id_a, id_b in (
            ("S1-04", "S1-06"),
            ("S1-01", "S1-02"),
            ("S1-03a", "S1-03b"),
            ("S1-03c", "S1-03d"),
        ):
            p_mut = tmp_root / f"primary_swap_{id_a}_{id_b}.md"
            p_mut.write_text(_swap_rows_by_id(primary_text, id_a, id_b), encoding="utf-8")
            errs = check_vault(repo_root, vault_dir, primary_plan_path=p_mut)
            if not (
                any("[s1-purpose]" in e and id_a in e for e in errs)
                and any("[s1-purpose]" in e and id_b in e for e in errs)
            ):
                print(f"SELF_TEST_FAILED(2 primary swap {id_a}/{id_b}): {errs}", file=sys.stderr)
                return 1

        # 3. Swap pairs in VAULT ONLY: (S1-04, S1-06), (S1-03a, S1-03b), (S1-03c, S1-03d)
        for id_a, id_b in (
            ("S1-04", "S1-06"),
            ("S1-03a", "S1-03b"),
            ("S1-03c", "S1-03d"),
        ):
            v_mut = tmp_root / f"vault_swap_{id_a}_{id_b}"
            shutil.copytree(vault_dir, v_mut)
            m_mut = v_mut / "wiki/testing/test-and-ci-matrix.md"
            m_mut.write_text(_swap_rows_by_id(m_mut.read_text(encoding="utf-8"), id_a, id_b), encoding="utf-8")
            errs = check_vault(repo_root, v_mut)
            if not (
                any("[s1-purpose]" in e and id_a in e for e in errs)
                and any("[s1-purpose]" in e and id_b in e for e in errs)
            ):
                print(f"SELF_TEST_FAILED(3 vault swap {id_a}/{id_b}): {errs}", file=sys.stderr)
                return 1

        # 4. Add new ID S1-08 on PRIMARY ONLY -> [s1-missing]
        p_add = tmp_root / "primary_add_s1_08.md"
        p_add.write_text(
            _append_after_s1_07(
                primary_text,
                "| **S1-08** | AUD-99 | 新規アイコン検証入力 | アイコン整合性を確認 | 自動 |",
            ),
            encoding="utf-8",
        )
        e_add_p = check_vault(repo_root, vault_dir, primary_plan_path=p_add)
        if not any("[s1-missing]" in e and "S1-08" in e for e in e_add_p):
            print(f"SELF_TEST_FAILED(4 primary add S1-08): {e_add_p}", file=sys.stderr)
            return 1

        # 5. Add new ID S1-08 on VAULT ONLY -> [s1-extra]
        v_add = tmp_root / "vault_add_s1_08"
        shutil.copytree(vault_dir, v_add)
        m_add = v_add / "wiki/testing/test-and-ci-matrix.md"
        m_add.write_text(
            _append_after_s1_07(
                m_add.read_text(encoding="utf-8"),
                "| `S1-08` | 新規アイコン整合性の確認 | AUD-99 | 未実施 |",
            ),
            encoding="utf-8",
        )
        e_add_v = check_vault(repo_root, v_add)
        if not any("[s1-extra]" in e and "S1-08" in e for e in e_add_v):
            print(f"SELF_TEST_FAILED(5 vault add S1-08): {e_add_v}", file=sys.stderr)
            return 1

        # 6. Add matching S1-08 on BOTH sides -> MUST PASS (0 errors)
        e_add_both = check_vault(repo_root, v_add, primary_plan_path=p_add)
        if e_add_both:
            print(f"SELF_TEST_FAILED(6 both add S1-08 should pass): {e_add_both}", file=sys.stderr)
            return 1

        # 7. Missing ID & Duplicate ID in Vault
        v_md = tmp_root / "vault_missing_dup"
        shutil.copytree(vault_dir, v_md)
        m_md = v_md / "wiki/testing/test-and-ci-matrix.md"
        lines_md = [ln for ln in m_md.read_text(encoding="utf-8").splitlines() if not ln.startswith("| `S1-05` |")]
        lines_md.append("| `S1-01` | 合成 HTML の読込、診断、異常区画の保護 | AUD-40 | 未実施 |")
        m_md.write_text("\n".join(lines_md) + "\n", encoding="utf-8")
        e_md = check_vault(repo_root, v_md)
        if not (
            any("[s1-missing]" in e and "S1-05" in e for e in e_md)
            and any("[s1-dup]" in e and "S1-01" in e for e in e_md)
        ):
            print(f"SELF_TEST_FAILED(7 missing/dup ID): {e_md}", file=sys.stderr)
            return 1

        # 8. Effort mismatch in PRIMARY ONLY & VAULT CURRENT COLUMN ONLY (with decoy)
        p_est = tmp_root / "primary_est.md"
        p_est.write_text(
            primary_text.replace(
                "| **7.0–13.0** | **1.0–1.5** | **2.0–3.0** |",
                "| **8.0–14.0** | **1.0–1.5** | **2.0–3.0** |",
            ),
            encoding="utf-8",
        )
        e_est_p = check_vault(repo_root, vault_dir, primary_plan_path=p_est)
        if not any("[estimate-mismatch]" in e and "S1" in e for e in e_est_p):
            print(f"SELF_TEST_FAILED(8a primary estimate): {e_est_p}", file=sys.stderr)
            return 1

        v_est = tmp_root / "vault_est"
        shutil.copytree(vault_dir, v_est)
        r_est = v_est / "wiki/roadmap/migration-status-and-r3-s1.md"
        r_est.write_text(
            r_est.read_text(encoding="utf-8").replace("**10.0〜17.5 人日", "**9.0〜16.0 人日")
            + "\n<!-- decoy 10.0〜17.5 -->\n",
            encoding="utf-8",
        )
        e_est_v = check_vault(repo_root, v_est)
        if not any("[estimate-mismatch]" in e and "S1" in e for e in e_est_v):
            print(f"SELF_TEST_FAILED(8b vault estimate): {e_est_v}", file=sys.stderr)
            return 1

        # 9. Legitimate phrasing variation in Vault -> MUST PASS
        v_var = tmp_root / "vault_phrasing"
        shutil.copytree(vault_dir, v_var)
        m_var = v_var / "wiki/testing/test-and-ci-matrix.md"
        m_var.write_text(
            m_var.read_text(encoding="utf-8").replace(
                "v2.3.0 とのバイト差分・診断差分の比較",
                "隔離した Python v2.3.0 参照実装との出力・診断照合",
            ),
            encoding="utf-8",
        )
        e_var = check_vault(repo_root, v_var)
        if e_var:
            print(f"SELF_TEST_FAILED(9 valid phrasing variation should pass): {e_var}", file=sys.stderr)
            return 1

        # 10. Unavailable git history vs commit file-list mismatch
        e_unavail = check_vault(
            repo_root,
            vault_dir,
            commit_checks_override={"0000000000000000000000000000000000000000": ["x.txt"]},
        )
        if not any("[commit-unavailable]" in e for e in e_unavail):
            print(f"SELF_TEST_FAILED(10a commit unavailable): {e_unavail}", file=sys.stderr)
            return 1

        e_mismatch = check_vault(
            repo_root,
            vault_dir,
            commit_checks_override={"fc59dc3": ["wrong/file.ps1"]},
        )
        if not any("[commit-mismatch]" in e and "fc59dc3" in e for e in e_mismatch):
            print(f"SELF_TEST_FAILED(10b commit mismatch): {e_mismatch}", file=sys.stderr)
            return 1
    finally:
        shutil.rmtree(tmp_root, ignore_errors=True)

    print("VAULT_CONSISTENCY_SELFTEST_OK")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Check consistency between primary docs and vault/")
    parser.add_argument("--vault", default="vault", help="Vault directory path (default: vault)")
    parser.add_argument("--self-test", action="store_true", help="Run isolated mutation self-tests")
    args = parser.parse_args()

    repo_root = Path(__file__).resolve().parent.parent
    vault_dir = Path(args.vault)
    if not vault_dir.is_absolute():
        vault_dir = repo_root / vault_dir

    if args.self_test:
        return run_self_test(repo_root, vault_dir)

    errors = check_vault(repo_root, vault_dir)
    if errors:
        print("VAULT_CONSISTENCY_FAILED:", file=sys.stderr)
        for e in errors:
            print("  -", e, file=sys.stderr)
        return 1
    print("VAULT_CONSISTENCY_OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
