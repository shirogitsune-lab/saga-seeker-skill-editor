#!/usr/bin/env python3
"""Run isolated single-condition safety mutation tests for R3-S5 and emit an anonymized JSON report.

Never mutates the repository working tree: copies `rust/` (excluding `target/`) into a temporary
directory, applies one mutation at a time, runs the targeted Rust safety test with `--locked`,
verifies that the test FAILS (mutant killed), restores the file, and deletes the temporary copy.

Usage:
  python scripts/run_r3_s5_mutation_audit.py --rust-dir rust --out work/r3-s5-fault-and-mutation-report.json
"""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True)
class MutationCase:
    id: str
    description: str
    rel_file: str
    target: str
    replacement: str
    test_bin: str
    test_filter: str


MUTATIONS: tuple[MutationCase, ...] = (
    MutationCase(
        id="M1-original-identity-pin",
        description="Disable FileIdentity::same_physical_file check",
        rel_file="crates/sheet-app/src/identity.rs",
        target="self.volume_serial == other.volume_serial",
        replacement="false && self.volume_serial == other.volume_serial",
        test_bin="s5_recovery_settings_and_faults",
        test_filter="s5_01_windows_junction_identity_and_save_fault_matrix",
    ),
    MutationCase(
        id="M2-post-publish-generation-check",
        description="Bypass post-publish saved_generation mismatch check in Session::apply_save_result",
        rel_file="crates/sheet-app/src/session.rs",
        target="let post_publish_edit_pending = self.generation != result.saved_generation;",
        replacement="let post_publish_edit_pending = false;",
        test_bin="s1_fault_injection",
        test_filter="aud_63_stale_save_undo_redo_dirty_and_recovery_transitions",
    ),
    MutationCase(
        id="M3-recovery-generation-selection",
        description="Invert recovery slot generation comparison (prefer older instead of latest valid)",
        rel_file="crates/sheet-app/src/recovery.rs",
        target="if best.as_ref().is_none_or(|b| cp.generation > b.generation) {",
        replacement="if best.as_ref().is_none_or(|b| cp.generation < b.generation) {",
        test_bin="s5_recovery_settings_and_faults",
        test_filter="s5_02_two_generation_recovery_and_t_safe_07b",
    ),
    MutationCase(
        id="M4-settings-v3-precedence",
        description="Ignore existing v3 theme setting so v2.3.0 HKCU overrides v3",
        rel_file="crates/sheet-app/src/settings.rs",
        target="let theme = v3_theme",
        replacement="let theme = None::<ThemeMode>",
        test_bin="s5_recovery_settings_and_faults",
        test_filter="s5_03_settings_migration_hkcu_readonly_and_fallbacks",
    ),
)


def copy_rust_workspace(rust_dir: Path, dst_dir: Path) -> None:
    def ignore(_src: str, names: list[str]) -> set[str]:
        return {"target"} & set(names)

    shutil.copytree(rust_dir, dst_dir, ignore=ignore)


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Run isolated R3-S5 safety mutation tests and output anonymized report"
    )
    parser.add_argument("--rust-dir", type=Path, required=True, help="Path to rust/ workspace")
    parser.add_argument("--out", type=Path, required=True, help="Output JSON report path")
    args = parser.parse_args()

    rust_dir = args.rust_dir.resolve()
    tmp_root = Path(tempfile.mkdtemp(prefix="r3-s5-mutation-"))
    isolated_rust = tmp_root / "rust"
    results: list[dict] = []
    survived: list[str] = []

    try:
        copy_rust_workspace(rust_dir, isolated_rust)
        for m in MUTATIONS:
            target_path = isolated_rust / m.rel_file
            original = target_path.read_text(encoding="utf-8")
            if m.target not in original:
                print(
                    f"MUTATION_AUDIT_FAILED: target snippet not found for {m.id} in {m.rel_file}",
                    file=sys.stderr,
                )
                return 1
            mutated = original.replace(m.target, m.replacement, 1)
            target_path.write_text(mutated, encoding="utf-8")
            try:
                proc = subprocess.run(
                    [
                        "cargo",
                        "test",
                        "-p",
                        "sheet-app",
                        "--test",
                        m.test_bin,
                        m.test_filter,
                        "--locked",
                        "--offline",
                    ],
                    cwd=isolated_rust,
                    capture_output=True,
                    text=True,
                    encoding="utf-8",
                    errors="replace",
                    check=False,
                )
            finally:
                target_path.write_text(original, encoding="utf-8")

            killed = proc.returncode != 0
            if not killed:
                survived.append(m.id)
            results.append(
                {
                    "id": m.id,
                    "description": m.description,
                    "target_file": f"rust/{m.rel_file}",
                    "test_binary": m.test_bin,
                    "test_filter": m.test_filter,
                    "exit_code": proc.returncode,
                    "killed": killed,
                }
            )
    finally:
        shutil.rmtree(tmp_root, ignore_errors=True)

    report = {
        "schema": "r3-s5-fault-and-mutation-report-v1",
        "reproduce_command": "python scripts/run_r3_s5_mutation_audit.py --rust-dir rust --out work/r3-s5-fault-and-mutation-report.json",
        "total_mutations": len(results),
        "killed_mutations": sum(1 for r in results if r["killed"]),
        "survived_mutations": survived,
        "results": results,
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
        newline="\n",
    )

    if survived:
        print(f"MUTATION_AUDIT_FAILED: survived mutants: {survived}", file=sys.stderr)
        return 1
    print(f"MUTATION_AUDIT_OK: {report['killed_mutations']}/{report['total_mutations']} mutants killed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
