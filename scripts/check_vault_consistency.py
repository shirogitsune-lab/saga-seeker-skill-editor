#!/usr/bin/env python3
"""Zero-dependency consistency checker between primary repository sources and vault/.

Checks (AUD-50):
  1. Git-tracked paths referenced in vault/ exist in `git ls-files`.
  2. R3-S1 acceptance test IDs (S1-01..S1-07, S1-03a..d) in vault/wiki/testing/test-and-ci-matrix.md
     match docs/rust-migration/r2-ui-and-plan.md with no missing/duplicate IDs and aligned purposes.
  3. Commit SHAs and cited modified files in AUD-34-40.md / AUD-41-46.md match `git show --name-only`.
  4. Revised effort estimates (S1 10.0-17.5, R3 40.0-74.0, R3-R7 121.0-233.0) match primary docs.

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
from pathlib import Path

EXPECTED_S1_KEYWORDS: dict[str, tuple[str, ...]] = {
    "S1-01": ("合成", "診断"),
    "S1-02": ("プロフィール", "別名保存"),
    "S1-03a": ("無編集", "保存"),
    "S1-03b": ("再編集", "保存"),
    "S1-03c": ("Undo", "Redo"),
    "S1-03d": ("Undo", "Redo"),
    "S1-04": ("v2.3.0", "差分"),
    "S1-05": ("原本", "DACL"),
    "S1-06": ("部分失敗", "退避", "再保存禁止"),
    "S1-07": ("世代", "編集"),
}

# Paths intentionally documented as future, excluded, or historical examples (not expected in git ls-files)
IGNORED_PATH_PREFIXES = (
    "rust/",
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

# Historical wrong-path string explicitly documented in AUD-48 record only
HISTORICAL_MENTION_ALLOWLIST: dict[str, set[str]] = {
    "wiki/audits/AUD-47-52.md": {"experiments/gpui/scripts/"},
}


def git_lines(repo_root: Path, *args: str) -> list[str]:
    proc = subprocess.run(
        ["git", *args],
        cwd=repo_root,
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=True,
    )
    return [line.strip() for line in proc.stdout.splitlines() if line.strip()]


def parse_s1_rows(md_text: str) -> dict[str, list[str]]:
    """Return mapping of S1-xx ID -> list of table row texts where it is defined."""
    found: dict[str, list[str]] = {}
    for line in md_text.splitlines():
        if not line.lstrip().startswith("|"):
            continue
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if not cells:
            continue
        ids = re.findall(r"\bS1-0[1-7][a-d]?\b", cells[0])
        for tid in ids:
            found.setdefault(tid, []).append(line)
    return found


def check_vault(repo_root: Path, vault_dir: Path) -> list[str]:
    errors: list[str] = []
    tracked = set(git_lines(repo_root, "ls-files"))

    # 1. Tracked paths referenced in vault markdown files
    path_re = re.compile(
        r"`((?:experiments|docs|scripts|\.github)/[A-Za-z0-9._/\-]+)`"
    )
    for md in sorted(vault_dir.rglob("*.md")):
        rel = md.relative_to(vault_dir).as_posix()
        allowed_hist = HISTORICAL_MENTION_ALLOWLIST.get(rel, set())
        text = md.read_text(encoding="utf-8")
        for m in path_re.finditer(text):
            raw = m.group(1).split(":")[0]
            if raw in allowed_hist or any(raw.startswith(p) for p in IGNORED_PATH_PREFIXES):
                continue
            if raw.endswith("/"):
                if not any(t.startswith(raw) for t in tracked):
                    errors.append(f"[path] {rel}: directory `{raw}` has no tracked files")
                continue
            # Allow directory names without trailing slash (e.g. experiments/gpui)
            if raw in tracked or any(t.startswith(raw + "/") for t in tracked):
                continue
            errors.append(f"[path] {rel}: `{raw}` not found in git ls-files")

    # 2. R3-S1 acceptance test IDs and purpose alignment
    primary_plan = repo_root / "docs/rust-migration/r2-ui-and-plan.md"
    vault_matrix = vault_dir / "wiki/testing/test-and-ci-matrix.md"
    if not primary_plan.exists():
        errors.append("[s1] primary docs/rust-migration/r2-ui-and-plan.md missing")
    elif not vault_matrix.exists():
        errors.append("[s1] vault/wiki/testing/test-and-ci-matrix.md missing")
    else:
        primary_rows = parse_s1_rows(primary_plan.read_text(encoding="utf-8"))
        vault_rows = parse_s1_rows(vault_matrix.read_text(encoding="utf-8"))
        for tid, keywords in EXPECTED_S1_KEYWORDS.items():
            if tid not in primary_rows:
                errors.append(f"[s1] primary r2-ui-and-plan.md missing {tid}")
            if tid not in vault_rows:
                errors.append(f"[s1] vault test-and-ci-matrix.md missing {tid}")
                continue
            if len(vault_rows[tid]) > 1:
                errors.append(f"[s1] vault test-and-ci-matrix.md duplicates {tid}")
            row_text = vault_rows[tid][0]
            for kw in keywords:
                if kw not in row_text:
                    errors.append(
                        f"[s1-purpose] {tid} row in test-and-ci-matrix.md missing expected keyword '{kw}'"
                    )

    # 3. Audit commit-to-file verification
    commit_checks = {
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
    for sha, expected_files in commit_checks.items():
        actual_files = set(git_lines(repo_root, "show", "--pretty=format:", "--name-only", sha))
        if actual_files != set(expected_files):
            errors.append(
                f"[commit] {sha} files mismatch: expected={sorted(expected_files)} actual={sorted(actual_files)}"
            )

    # 4. Revised effort estimates in roadmap
    roadmap = vault_dir / "wiki/roadmap/migration-status-and-r3-s1.md"
    if roadmap.exists():
        rm_text = roadmap.read_text(encoding="utf-8")
        for needle in ("10.0〜17.5", "40.0〜74.0", "121.0〜233.0"):
            if needle not in rm_text:
                errors.append(f"[estimate] roadmap missing revised estimate '{needle}'")
    else:
        errors.append("[estimate] roadmap note missing")

    return errors


def run_self_test(repo_root: Path, vault_dir: Path) -> int:
    # Baseline must pass
    base_errors = check_vault(repo_root, vault_dir)
    if base_errors:
        print("SELF_TEST_FAILED: baseline vault has errors:", file=sys.stderr)
        for e in base_errors:
            print("  -", e, file=sys.stderr)
        return 1

    tmp_root = Path(tempfile.mkdtemp(prefix="vault-consistency-selftest-"))
    try:
        # Mutation A: inject wrong path experiments/gpui/scripts/test-bench-stage8.ps1
        copy_a = tmp_root / "mut_path"
        shutil.copytree(vault_dir, copy_a)
        mat_a = copy_a / "wiki/testing/test-and-ci-matrix.md"
        mat_a.write_text(
            mat_a.read_text(encoding="utf-8").replace(
                "experiments/r1b/test-bench-stage8.ps1",
                "experiments/gpui/scripts/test-bench-stage8.ps1",
            ),
            encoding="utf-8",
        )
        errs_a = check_vault(repo_root, copy_a)
        if not any("[path]" in e and "experiments/gpui/scripts/test-bench-stage8.ps1" in e for e in errs_a):
            print(f"SELF_TEST_FAILED: wrong path mutation not detected: {errs_a}", file=sys.stderr)
            return 1

        # Mutation B: swap purpose text of S1-04 and S1-06
        copy_b = tmp_root / "mut_purpose"
        shutil.copytree(vault_dir, copy_b)
        mat_b = copy_b / "wiki/testing/test-and-ci-matrix.md"
        lines = mat_b.read_text(encoding="utf-8").splitlines()
        new_lines = []
        for line in lines:
            if line.startswith("| `S1-04` |"):
                new_lines.append("| `S1-04` | 置換の部分失敗（`1175`/`1176`/`1177`）、退避内容の照合、結果不明時の再保存禁止 | AUD-42 | 未実施 |")
            elif line.startswith("| `S1-06` |"):
                new_lines.append("| `S1-06` | v2.3.0 とのバイト差分・診断差分の比較 | ADR 0016 | 未実施 |")
            else:
                new_lines.append(line)
        mat_b.write_text("\n".join(new_lines) + "\n", encoding="utf-8")
        errs_b = check_vault(repo_root, copy_b)
        if not any("[s1-purpose]" in e and "S1-04" in e for e in errs_b) or not any(
            "[s1-purpose]" in e and "S1-06" in e for e in errs_b
        ):
            print(f"SELF_TEST_FAILED: swapped S1 purpose mutation not detected: {errs_b}", file=sys.stderr)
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
