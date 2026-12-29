#!/usr/bin/env python3
"""Validate `cargo audit --json` output and exit code safely (AUD-96).

Distinguishes:
  - 0: clean audit (0 vulnerabilities, cargo audit exit code 0)
  - 1: vulnerability detected in Cargo.lock (prints only safe ID, crate, version, count)
  - 2: audit tool or JSON error (missing/malformed JSON, schema error, or non-zero exit without vulns)

Never prints raw file contents, local user paths, or secrets.

Usage:
  python scripts/check_cargo_audit.py --audit-json work/audit.json --exit-code 0
  python scripts/check_cargo_audit.py --self-test
"""

from __future__ import annotations

import argparse
import json
import sys
import tempfile
from pathlib import Path
from typing import Any


def _count_warnings(data: dict[str, Any]) -> int:
    warnings = data.get("warnings")
    if isinstance(warnings, dict):
        return sum(len(v) for v in warnings.values() if isinstance(v, list))
    if isinstance(warnings, list):
        return len(warnings)
    return 0


def evaluate_audit_json(path: Path, exit_code: int) -> tuple[int, list[str]]:
    lines: list[str] = []
    if not path.is_file():
        lines.append(
            f"[audit-tool-error] audit JSON file is missing (cargo audit exit_code={exit_code})"
        )
        return 2, lines

    try:
        raw = path.read_text(encoding="utf-8-sig")
        data = json.loads(raw)
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as exc:
        lines.append(
            f"[audit-tool-error] failed to parse audit JSON ({type(exc).__name__}; cargo audit exit_code={exit_code})"
        )
        return 2, lines

    if not isinstance(data, dict) or not isinstance(data.get("vulnerabilities"), dict):
        lines.append(
            f"[audit-tool-error] audit JSON missing required 'vulnerabilities' object (cargo audit exit_code={exit_code})"
        )
        return 2, lines

    vulns = data["vulnerabilities"]
    vuln_list = vulns.get("list")
    vuln_count = vulns.get("count")
    if not isinstance(vuln_list, list) or not isinstance(vuln_count, int) or vuln_count < 0:
        lines.append(
            f"[audit-tool-error] audit JSON has invalid vulnerabilities count/list (cargo audit exit_code={exit_code})"
        )
        return 2, lines

    if vuln_count != len(vuln_list):
        lines.append(
            f"[audit-tool-error] audit JSON vulnerabilities.count={vuln_count} != len(list)={len(vuln_list)}"
        )
        return 2, lines

    warn_count = _count_warnings(data)

    if vuln_count > 0:
        lines.append(
            f"[audit-vulnerability-detected] vulnerabilities={vuln_count} warnings={warn_count} cargo_audit_exit={exit_code}"
        )
        for item in vuln_list:
            adv = item.get("advisory") if isinstance(item, dict) else {}
            pkg = item.get("package") if isinstance(item, dict) else {}
            adv_id = str(adv.get("id", "UNKNOWN")) if isinstance(adv, dict) else "UNKNOWN"
            pkg_name = str(pkg.get("name", "UNKNOWN")) if isinstance(pkg, dict) else "UNKNOWN"
            pkg_ver = str(pkg.get("version", "UNKNOWN")) if isinstance(pkg, dict) else "UNKNOWN"
            lines.append(f"  - id={adv_id} crate={pkg_name} version={pkg_ver}")
        return 1, lines

    if exit_code != 0:
        lines.append(
            f"[audit-tool-error] cargo audit exited with code {exit_code} but reported 0 vulnerabilities (warnings={warn_count})"
        )
        return 2, lines

    lines.append(
        f"CARGO_AUDIT_CHECK_OK: vulnerabilities=0 warnings={warn_count} cargo_audit_exit=0"
    )
    return 0, lines


def run_self_test() -> int:
    with tempfile.TemporaryDirectory(prefix="check-cargo-audit-selftest-") as tmp:
        td = Path(tmp)

        # 1. Clean audit (exit 0, 0 vulnerabilities)
        clean_p = td / "clean.json"
        clean_p.write_text(
            json.dumps(
                {
                    "vulnerabilities": {"found": False, "count": 0, "list": []},
                    "warnings": {"unmaintained": [{"kind": "unmaintained"}]},
                }
            ),
            encoding="utf-8",
        )
        rc, out = evaluate_audit_json(clean_p, 0)
        if rc != 0 or not any("CARGO_AUDIT_CHECK_OK" in ln for ln in out):
            print(f"SELF_TEST_FAILED(clean): rc={rc} out={out}", file=sys.stderr)
            return 1

        # 2. Vulnerability detected (exit 1, 1 vulnerability -> rc=1, prints ID/crate/version/count)
        vuln_p = td / "vuln.json"
        vuln_p.write_text(
            json.dumps(
                {
                    "vulnerabilities": {
                        "found": True,
                        "count": 1,
                        "list": [
                            {
                                "advisory": {"id": "RUSTSEC-2026-0724"},
                                "package": {"name": "zbus", "version": "5.19.0"},
                            }
                        ],
                    },
                    "warnings": {},
                }
            ),
            encoding="utf-8",
        )
        rc, out = evaluate_audit_json(vuln_p, 1)
        joined = "\n".join(out)
        if (
            rc != 1
            or "[audit-vulnerability-detected]" not in joined
            or "RUSTSEC-2026-0724" not in joined
            or "zbus" not in joined
            or "5.19.0" not in joined
            or "vulnerabilities=1" not in joined
        ):
            print(f"SELF_TEST_FAILED(vuln): rc={rc} out={out}", file=sys.stderr)
            return 1

        # 3. Malformed JSON -> rc=2 ([audit-tool-error])
        bad_p = td / "malformed.json"
        bad_p.write_text("{not valid json", encoding="utf-8")
        rc, out = evaluate_audit_json(bad_p, 0)
        if rc != 2 or not any("[audit-tool-error]" in ln for ln in out):
            print(f"SELF_TEST_FAILED(malformed): rc={rc} out={out}", file=sys.stderr)
            return 1

        # 4. Missing JSON -> rc=2 ([audit-tool-error])
        rc, out = evaluate_audit_json(td / "missing.json", 1)
        if rc != 2 or not any("[audit-tool-error]" in ln for ln in out):
            print(f"SELF_TEST_FAILED(missing): rc={rc} out={out}", file=sys.stderr)
            return 1

        # 5. Non-zero exit code with 0 vulnerabilities -> rc=2 ([audit-tool-error])
        rc, out = evaluate_audit_json(clean_p, 101)
        if rc != 2 or not any("[audit-tool-error]" in ln for ln in out):
            print(f"SELF_TEST_FAILED(tool-exit): rc={rc} out={out}", file=sys.stderr)
            return 1

    print("CHECK_CARGO_AUDIT_SELFTEST_OK (5/5 cases passed)")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Validate cargo audit JSON output (AUD-96)")
    parser.add_argument("--audit-json", type=Path, help="Path to cargo audit --json output")
    parser.add_argument("--exit-code", type=int, default=0, help="Captured cargo audit exit code")
    parser.add_argument("--self-test", action="store_true", help="Run self-tests")
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()

    if not args.audit_json:
        parser.error("--audit-json is required unless --self-test is set")

    rc, lines = evaluate_audit_json(args.audit_json, args.exit_code)
    stream = sys.stdout if rc == 0 else sys.stderr
    for ln in lines:
        print(ln, file=stream)
    return rc


if __name__ == "__main__":
    raise SystemExit(main())
