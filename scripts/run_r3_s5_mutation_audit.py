#!/usr/bin/env python3
"""Run isolated single-condition safety mutation tests for R3-S5 and emit an anonymized JSON report (AUD-81).

Never mutates the repository working tree:
1. Copies `rust/` (excluding `target/`) AND required relative build inputs
   (`src/saga_seeker_skill_editor/data/default_skills.csv`, `personality_keywords.csv`)
   into an isolated temporary workspace.
2. Runs an unmutated baseline pass for every target test (`-- --exact`) and verifies that each
   builds and runs exactly 1 test with `ok`.
3. Applies each mutation M1..M4 independently (requiring exact single match in source), verifies
   compilation succeeds, exactly 1 target test runs, and the expected test fails (`killed`).
   Compile failures, 0 executed tests, wrong-test failures, or environment errors are recorded as
   `indeterminate` and fail the script (exit non-zero). Passing mutated tests are `survived`
   and fail the script.

Usage:
  python scripts/run_r3_s5_mutation_audit.py --self-test
  python scripts/run_r3_s5_mutation_audit.py --rust-dir rust --out work/r3-s5-fault-and-mutation-report.json
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path

TEST_LINE_RE = re.compile(r"^test\s+([A-Za-z0-9_:]+)\s+\.\.\.\s+(ok|FAILED|ignored)(?:\s|$)")
RESULT_LINE_RE = re.compile(
    r"^test result:\s+(ok|FAILED)\.\s+(\d+)\s+passed;\s+(\d+)\s+failed;\s+(\d+)\s+ignored;"
)
PANIC_LINE_RE = re.compile(r"panicked at .+?:\s*(.+)$")
ABS_PATH_RE = re.compile(r"[A-Za-z]:\\[^\s'\"]+|/(?:Users|home|tmp|var)/[^\s'\"]+")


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

REQUIRED_DATA_FILES: tuple[str, ...] = (
    "src/saga_seeker_skill_editor/data/default_skills.csv",
    "src/saga_seeker_skill_editor/data/personality_keywords.csv",
)


def anonymize_summary(text: str) -> str:
    cleaned = ABS_PATH_RE.sub("<redacted-path>", text)
    return cleaned.strip()[:240]


def classify_cargo_test_run(
    returncode: int,
    stdout: str,
    stderr: str,
    expected_test: str,
) -> dict:
    """Strictly classify a `cargo test` run into `killed`, `survived`, or `indeterminate` (AUD-81)."""
    combined = stdout + "\n" + stderr
    observed: dict[str, str] = {}
    passed = 0
    failed = 0
    ignored = 0
    result_blocks = 0

    for line in combined.splitlines():
        s = line.strip()
        m_test = TEST_LINE_RE.match(s)
        if m_test:
            observed[m_test.group(1)] = m_test.group(2)
            continue
        m_res = RESULT_LINE_RE.match(s)
        if m_res:
            result_blocks += 1
            passed += int(m_res.group(2))
            failed += int(m_res.group(3))
            ignored += int(m_res.group(4))

    executed = passed + failed
    build_ok = result_blocks > 0

    if not build_ok:
        err_lines = [
            ln.strip()
            for ln in combined.splitlines()
            if ln.strip().startswith("error")
        ]
        summary = anonymize_summary(err_lines[0] if err_lines else "build failed before running tests")
        return {
            "build_ok": False,
            "executed_count": 0,
            "status": "indeterminate",
            "failure_summary": f"compile/build error: {summary}",
        }

    if executed == 0:
        return {
            "build_ok": True,
            "executed_count": 0,
            "status": "indeterminate",
            "failure_summary": "0 tests executed (filter mismatch or empty suite)",
        }

    if expected_test not in observed:
        return {
            "build_ok": True,
            "executed_count": executed,
            "status": "indeterminate",
            "failure_summary": f"expected test '{expected_test}' was not executed (observed: {sorted(observed.keys())})",
        }

    target_state = observed[expected_test]
    other_failures = [k for k, v in observed.items() if k != expected_test and v == "FAILED"]
    if other_failures:
        return {
            "build_ok": True,
            "executed_count": executed,
            "status": "indeterminate",
            "failure_summary": f"unexpected other test(s) failed: {other_failures}",
        }

    if target_state == "ok" and returncode == 0 and failed == 0:
        return {
            "build_ok": True,
            "executed_count": executed,
            "status": "survived",
            "failure_summary": "none (target test passed)",
        }

    if target_state == "FAILED" and returncode != 0 and executed == 1:
        panic_reason = "assertion failed"
        panic_loc = ""
        lines_list = combined.splitlines()
        for idx, line in enumerate(lines_list):
            if "panicked at " in line:
                raw_loc = line.split("panicked at ", 1)[1].strip().rstrip(":")
                raw_loc = raw_loc.replace("\\", "/")
                if "crates/" in raw_loc:
                    raw_loc = "crates/" + raw_loc.split("crates/", 1)[1]
                else:
                    raw_loc = anonymize_summary(raw_loc)
                panic_loc = raw_loc
                next_msg = lines_list[idx + 1].strip() if idx + 1 < len(lines_list) else ""
                if next_msg:
                    panic_reason = anonymize_summary(next_msg)
                break
            if "assertion" in line.lower() and "failed" in line.lower():
                panic_reason = anonymize_summary(line)
                break
        summary = f"{panic_loc}: {panic_reason}" if panic_loc else panic_reason
        return {
            "build_ok": True,
            "executed_count": executed,
            "status": "killed",
            "failure_summary": summary,
        }

    return {
        "build_ok": True,
        "executed_count": executed,
        "status": "indeterminate",
        "failure_summary": f"inconsistent state: target={target_state}, returncode={returncode}, executed={executed}",
    }


def copy_isolated_workspace(repo_root: Path, dst_root: Path) -> Path:
    """Copy `rust/` (excluding `target/`) and required `src/.../data/*.csv` preserving relative paths."""
    def ignore(_src: str, names: list[str]) -> set[str]:
        return {"target"} & set(names)

    isolated_rust = dst_root / "rust"
    shutil.copytree(repo_root / "rust", isolated_rust, ignore=ignore)

    for rel in REQUIRED_DATA_FILES:
        src_file = repo_root / rel
        if not src_file.is_file():
            raise FileNotFoundError(f"Required build input missing: {rel}")
        dst_file = dst_root / rel
        dst_file.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src_file, dst_file)
    return isolated_rust


def run_single_cargo_test(isolated_rust: Path, test_bin: str, test_filter: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [
            "cargo",
            "test",
            "-p",
            "sheet-app",
            "--test",
            test_bin,
            test_filter,
            "--locked",
            "--offline",
            "--",
            "--exact",
        ],
        cwd=isolated_rust,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        check=False,
    )


def run_self_test() -> int:
    # 1. Compile error with exit code 101 MUST be `indeterminate` (NEVER `killed`)!
    r_compile = classify_cargo_test_run(
        101,
        "",
        "error: couldn't read `..\\..\\src\\saga_seeker_skill_editor\\data\\default_skills.csv`: No such file\n",
        "s5_01_windows_junction_identity_and_save_fault_matrix",
    )
    if r_compile["status"] != "indeterminate" or r_compile["build_ok"]:
        print(f"SELF_TEST_FAILED(compile error misclassified): {r_compile}", file=sys.stderr)
        return 1

    # 2. 0 tests executed MUST be `indeterminate`
    r_zero = classify_cargo_test_run(
        0,
        "running 0 tests\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out;\n",
        "",
        "s5_01_windows_junction_identity_and_save_fault_matrix",
    )
    if r_zero["status"] != "indeterminate" or r_zero["executed_count"] != 0:
        print(f"SELF_TEST_FAILED(0 tests misclassified): {r_zero}", file=sys.stderr)
        return 1

    # 3. Wrong test failed MUST be `indeterminate`
    r_wrong = classify_cargo_test_run(
        101,
        "running 1 test\ntest some_other_test ... FAILED\ntest result: FAILED. 0 passed; 1 failed; 0 ignored;\n",
        "",
        "s5_01_windows_junction_identity_and_save_fault_matrix",
    )
    if r_wrong["status"] != "indeterminate":
        print(f"SELF_TEST_FAILED(wrong test failure misclassified): {r_wrong}", file=sys.stderr)
        return 1

    # 4. Target test passed MUST be `survived`
    r_surv = classify_cargo_test_run(
        0,
        "running 1 test\ntest s5_01_windows_junction_identity_and_save_fault_matrix ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored;\n",
        "",
        "s5_01_windows_junction_identity_and_save_fault_matrix",
    )
    if r_surv["status"] != "survived" or not r_surv["build_ok"] or r_surv["executed_count"] != 1:
        print(f"SELF_TEST_FAILED(survived misclassified): {r_surv}", file=sys.stderr)
        return 1

    # 5. Target test compiled, ran 1, failed with exact name MUST be `killed`
    r_kill = classify_cargo_test_run(
        101,
        "running 1 test\nthread 's5_01_windows_junction_identity_and_save_fault_matrix' panicked at crates\\sheet-app\\tests\\s5.rs:75:5:\nassertion `left == right` failed\ntest s5_01_windows_junction_identity_and_save_fault_matrix ... FAILED\ntest result: FAILED. 0 passed; 1 failed; 0 ignored;\n",
        "",
        "s5_01_windows_junction_identity_and_save_fault_matrix",
    )
    if (
        r_kill["status"] != "killed"
        or not r_kill["build_ok"]
        or r_kill["executed_count"] != 1
        or "crates/sheet-app/tests/s5.rs:75:5" not in r_kill["failure_summary"]
    ):
        print(f"SELF_TEST_FAILED(killed misclassified): {r_kill}", file=sys.stderr)
        return 1

    # 6. AUD-84: Absolute local path in panic location MUST be stripped to repo-relative `crates/...`
    r_abs = classify_cargo_test_run(
        101,
        "running 1 test\nthread 's5_02_two_generation_recovery_and_t_safe_07b' panicked at C:\\Users\\alice\\repo\\rust\\crates\\sheet-app\\tests\\s5_recovery_settings_and_faults.rs:176:5:\nassertion `left == right` failed\ntest s5_02_two_generation_recovery_and_t_safe_07b ... FAILED\ntest result: FAILED. 0 passed; 1 failed; 0 ignored;\n",
        "",
        "s5_02_two_generation_recovery_and_t_safe_07b",
    )
    if (
        r_abs["status"] != "killed"
        or "alice" in r_abs["failure_summary"]
        or "C:" in r_abs["failure_summary"]
        or not r_abs["failure_summary"].startswith(
            "crates/sheet-app/tests/s5_recovery_settings_and_faults.rs:176:5:"
        )
    ):
        print(f"SELF_TEST_FAILED(AUD-84 path sanitization failed): {r_abs}", file=sys.stderr)
        return 1

    print("MUTATION_AUDIT_SELFTEST_OK (6/6 cases passed)")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Run isolated R3-S5 safety mutation tests and output anonymized report (AUD-81)"
    )
    parser.add_argument("--rust-dir", type=Path, help="Path to rust/ workspace")
    parser.add_argument("--out", type=Path, help="Output JSON report path")
    parser.add_argument("--self-test", action="store_true", help="Run classifier self-tests")
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()
    if not args.rust_dir or not args.out:
        parser.error("--rust-dir and --out are required unless --self-test is set")

    rust_dir = args.rust_dir.resolve()
    repo_root = rust_dir.parent
    tmp_root = Path(tempfile.mkdtemp(prefix="r3-s5-mutation-"))

    baseline_results: list[dict] = []
    mutation_results: list[dict] = []
    survived: list[str] = []
    indeterminate: list[str] = []

    try:
        isolated_rust = copy_isolated_workspace(repo_root, tmp_root)

        # 1. Unmutated baseline pass for every target test (proves isolated copy builds & passes!).
        seen_targets: set[tuple[str, str]] = set()
        for m in MUTATIONS:
            key = (m.test_bin, m.test_filter)
            if key in seen_targets:
                continue
            seen_targets.add(key)
            proc = run_single_cargo_test(isolated_rust, m.test_bin, m.test_filter)
            cls = classify_cargo_test_run(proc.returncode, proc.stdout, proc.stderr, m.test_filter)
            ok = cls["build_ok"] and cls["executed_count"] == 1 and cls["status"] == "survived"
            baseline_results.append(
                {
                    "test_binary": m.test_bin,
                    "test_name": m.test_filter,
                    "build_ok": cls["build_ok"],
                    "executed_count": cls["executed_count"],
                    "exit_code": proc.returncode,
                    "passed": ok,
                    "summary": "ok" if ok else cls["failure_summary"],
                }
            )
            if not ok:
                indeterminate.append(f"baseline:{m.test_filter}")

        # 2. Apply each mutation independently only if baseline passed.
        if not indeterminate:
            for m in MUTATIONS:
                target_path = isolated_rust / m.rel_file
                original = target_path.read_text(encoding="utf-8")
                count = original.count(m.target)
                if count != 1:
                    indeterminate.append(m.id)
                    mutation_results.append(
                        {
                            "id": m.id,
                            "description": m.description,
                            "target_file": f"rust/{m.rel_file}",
                            "test_binary": m.test_bin,
                            "test_name": m.test_filter,
                            "build_ok": False,
                            "executed_count": 0,
                            "exit_code": -1,
                            "status": "indeterminate",
                            "failure_summary": f"expected 1 match for mutation target, found {count}",
                        }
                    )
                    continue

                mutated = original.replace(m.target, m.replacement, 1)
                target_path.write_text(mutated, encoding="utf-8")
                try:
                    proc = run_single_cargo_test(isolated_rust, m.test_bin, m.test_filter)
                finally:
                    target_path.write_text(original, encoding="utf-8")

                cls = classify_cargo_test_run(
                    proc.returncode, proc.stdout, proc.stderr, m.test_filter
                )
                if cls["status"] == "survived":
                    survived.append(m.id)
                elif cls["status"] != "killed":
                    indeterminate.append(m.id)

                mutation_results.append(
                    {
                        "id": m.id,
                        "description": m.description,
                        "target_file": f"rust/{m.rel_file}",
                        "test_binary": m.test_bin,
                        "test_name": m.test_filter,
                        "build_ok": cls["build_ok"],
                        "executed_count": cls["executed_count"],
                        "exit_code": proc.returncode,
                        "status": cls["status"],
                        "failure_summary": cls["failure_summary"],
                    }
                )
    finally:
        shutil.rmtree(tmp_root, ignore_errors=True)

    killed_count = sum(1 for r in mutation_results if r["status"] == "killed")
    report = {
        "schema": "r3-s5-fault-and-mutation-report-v2",
        "reproduce_commands": [
            "python scripts/run_r3_s5_mutation_audit.py --self-test",
            "python scripts/run_r3_s5_mutation_audit.py --rust-dir rust --out work/r3-s5-fault-and-mutation-report.json",
        ],
        "baseline_all_passed": all(b["passed"] for b in baseline_results) and bool(baseline_results),
        "baseline_results": baseline_results,
        "total_mutations": len(MUTATIONS),
        "killed_mutations": killed_count,
        "survived_mutations": survived,
        "indeterminate_mutations": indeterminate,
        "results": mutation_results,
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
        newline="\n",
    )

    if indeterminate or survived or not report["baseline_all_passed"]:
        print(
            f"MUTATION_AUDIT_FAILED: killed={killed_count}/{len(MUTATIONS)}, "
            f"survived={survived}, indeterminate={indeterminate}",
            file=sys.stderr,
        )
        return 1
    print(f"MUTATION_AUDIT_OK: baseline={len(baseline_results)}/{len(baseline_results)} ok, killed={killed_count}/{len(MUTATIONS)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
