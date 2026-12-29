#!/usr/bin/env python3
"""Package, anonymize-check, and enforce Wasm prototype verification artifacts (AUD-100).

Guarantees that even when one browser or the build fails:
  - `browser-audit-report.json` and `firefox-audit-report.json` are always present (synthesizing
    a safe diagnostic fallback JSON if a verifier crashed before writing its report).
  - `wasm-verification-summary.json` records target SHA, environment, exit codes, per-browser
    versions, boot stage timings, PASS/FAIL/BLOCKED/SKIPPED counts, boot failure reasons,
    output sizes/SHA-256, and unexecuted reasons.
  - All packaged JSON/text files pass privacy checks (no absolute paths, usernames, secrets,
    or forbidden patterns) and are hashed into `SHA256SUMS.txt`.
  - `--enforce` fails with exit code 1 whenever `overallPassed` is false or any SHA-256 mismatches,
    leaving all packaged evidence intact.

Usage:
  python scripts/package_wasm_audit.py --pub-dir work/wasm-public-audit --commit-sha <sha> --env-label <env> --build-outcome success --chromium-exit 0 --firefox-exit 1
  python scripts/package_wasm_audit.py --enforce --pub-dir work/wasm-public-audit
  python scripts/package_wasm_audit.py --self-test
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
import tempfile
from pathlib import Path
from typing import Any

# Reuse existing privacy sanitizer rules from sanitize_rust_audit.py.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import sanitize_rust_audit as sra  # noqa: E402

REQUIRED_BROWSERS: tuple[str, ...] = ("chrome", "edge", "firefox")
EXTRA_FORBIDDEN_PATTERNS: tuple[tuple[str, re.Pattern[str]], ...] = (
    ("windows-abs-path", re.compile(r"[A-Za-z]:\\\\[^\s\"']+")),
    ("windows-runner-path", re.compile(r"D:\\a\\", re.IGNORECASE)),
    ("unix-runner-path", re.compile(r"/home/runner/", re.IGNORECASE)),
)


def sha256_upper(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest().upper()


def check_public_privacy(text: str, filename: str) -> list[str]:
    violations = sra.check_no_forbidden_content(text, filename)
    for rule_name, pat in EXTRA_FORBIDDEN_PATTERNS:
        if pat.search(text):
            violations.append(f"[privacy:{rule_name}] forbidden pattern detected in {filename}")
    return violations


def load_json_or_none(path: Path) -> dict[str, Any] | None:
    if not path.is_file():
        return None
    try:
        data = json.loads(path.read_text(encoding="utf-8-sig"))
        return data if isinstance(data, dict) else None
    except (OSError, UnicodeDecodeError, json.JSONDecodeError):
        return None


def synthesize_chromium_fallback(commit_sha: str, env_label: str, build_outcome: str, exit_code: int, reason: str) -> dict[str, Any]:
    status = "BLOCKED" if build_outcome != "success" or exit_code < 0 else "FAIL"
    return {
        "schemaVersion": 2,
        "commitSha": commit_sha,
        "executionEnvironment": env_label,
        "overallStatus": status,
        "checksPassed": False,
        "synthesizedFallback": True,
        "unexecutedReason": reason,
        "exitCode": exit_code,
        "results": [
            {
                "browser": b,
                "browserVersion": None,
                "overallStatus": status,
                "checksPassed": False,
                "checkCounts": {"PASS": 0, "FAIL": 0, "BLOCKED": 1, "SKIPPED": 0},
                "checks": [{"id": "gpui_boot_and_canvas", "status": status, "actual": None, "expected": "ready", "detail": reason}],
                "bootFailure": {"kind": "missing_report", "stage": "packaging", "reason": reason, "exceptionDetails": None},
                "bootDiagnostics": None,
                "unexecutedReason": reason,
            }
            for b in ("chrome", "edge")
        ],
    }


def synthesize_firefox_fallback(commit_sha: str, env_label: str, build_outcome: str, exit_code: int, reason: str) -> dict[str, Any]:
    status = "BLOCKED" if build_outcome != "success" or exit_code < 0 else "FAIL"
    return {
        "schemaVersion": 2,
        "commitSha": commit_sha,
        "executionEnvironment": env_label,
        "browser": "firefox",
        "browserVersion": None,
        "overallStatus": status,
        "checksPassed": False,
        "synthesizedFallback": True,
        "checkCounts": {"PASS": 0, "FAIL": 0, "BLOCKED": 1, "SKIPPED": 0},
        "checks": [{"id": "gpui_boot_and_canvas", "status": status, "actual": None, "expected": "ready", "detail": reason}],
        "bootFailure": {"kind": "missing_report", "stage": "packaging", "reason": reason, "exceptionDetails": None},
        "bootDiagnostics": None,
        "outputComparison": None,
        "unexecutedReason": reason,
        "exitCode": exit_code,
    }


def _summarize_browser_entry(entry: dict[str, Any], exit_code: int) -> dict[str, Any]:
    checks = entry.get("checks") if isinstance(entry.get("checks"), list) else []
    counts = {"PASS": 0, "FAIL": 0, "BLOCKED": 0, "SKIPPED": 0}
    for c in checks:
        if isinstance(c, dict) and c.get("status") in counts:
            counts[c["status"]] += 1

    diag = entry.get("bootDiagnostics") if isinstance(entry.get("bootDiagnostics"), dict) else None
    timings = diag.get("timingsMs") if isinstance(diag, dict) and isinstance(diag.get("timingsMs"), dict) else None
    rust_tel = diag.get("rustTelemetry") if isinstance(diag, dict) and isinstance(diag.get("rustTelemetry"), dict) else None

    out_cmp = entry.get("outputComparison")
    if out_cmp is None and isinstance(entry.get("apiMode"), dict):
        am = entry["apiMode"]
        if am.get("exportedBytes") is not None:
            out_cmp = {
                "windowsBytes": am.get("windowsExpectedBytes"),
                "webBytes": am.get("exportedBytes"),
                "windowsSha256": am.get("windowsExpectedSha256"),
                "webSha256": am.get("exportedSha256"),
                "byteIdentical": am.get("byteIdenticalToWindows"),
            }

    ui_cmp = None
    if isinstance(entry.get("uiInputMode"), dict):
        um = entry["uiInputMode"]
        ui_cmp = {
            "windowsBytes": um.get("windowsExpectedBytes"),
            "webBytes": um.get("exportedBytes"),
            "windowsSha256": um.get("windowsExpectedSha256"),
            "webSha256": um.get("exportedSha256"),
            "byteIdentical": um.get("byteIdenticalToWindows"),
        }

    overall_status = str(entry.get("overallStatus") or ("PASS" if entry.get("checksPassed") else "FAIL"))
    if counts["FAIL"] > 0 and overall_status == "PASS":
        overall_status = "FAIL"
    if (counts["BLOCKED"] > 0 or counts["SKIPPED"] > 0) and overall_status == "PASS":
        overall_status = "BLOCKED"
    if exit_code != 0 and overall_status == "PASS":
        overall_status = "FAIL"

    return {
        "browser": entry.get("browser"),
        "browserVersion": entry.get("browserVersion"),
        "overallStatus": overall_status,
        "checksPassed": overall_status == "PASS" and exit_code == 0,
        "exitCode": exit_code,
        "checkCounts": counts,
        "bootStageTimingsMs": timings,
        "rustBootTelemetry": rust_tel,
        "selectedBackendPref": diag.get("selectedBackendPref") if diag else None,
        "webgl2Probe": diag.get("webgl2Probe") if diag else None,
        "webgpuProbe": diag.get("webgpuProbe") if diag else None,
        "graphicsBackendLog": entry.get("graphicsBackendLog"),
        "bootFailure": entry.get("bootFailure"),
        "outputComparison": out_cmp,
        "uiInputComparison": ui_cmp,
        "unexecutedReason": entry.get("unexecutedReason"),
    }


def package_audit(
    pub_dir: Path,
    commit_sha: str,
    env_label: str,
    build_outcome: str,
    chromium_exit: int,
    firefox_exit: int,
) -> tuple[dict[str, Any], list[str]]:
    pub_dir.mkdir(parents=True, exist_ok=True)

    chrom_path = pub_dir / "browser-audit-report.json"
    ff_path = pub_dir / "firefox-audit-report.json"
    chrom_data = load_json_or_none(chrom_path)
    if chrom_data is None:
        reason = (
            f"Wasm build did not succeed (buildOutcome={build_outcome})"
            if build_outcome != "success"
            else f"Chromium report missing or invalid JSON (exitCode={chromium_exit})"
        )
        chrom_data = synthesize_chromium_fallback(commit_sha, env_label, build_outcome, chromium_exit, reason)
        chrom_path.write_text(json.dumps(chrom_data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    ff_data = load_json_or_none(ff_path)
    if ff_data is None:
        reason = (
            f"Wasm build did not succeed (buildOutcome={build_outcome})"
            if build_outcome != "success"
            else f"Firefox report missing or invalid JSON (exitCode={firefox_exit})"
        )
        ff_data = synthesize_firefox_fallback(commit_sha, env_label, build_outcome, firefox_exit, reason)
        ff_path.write_text(json.dumps(ff_data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    browsers: dict[str, dict[str, Any]] = {}
    for entry in chrom_data.get("results", []):
        if isinstance(entry, dict) and entry.get("browser") in ("chrome", "edge"):
            bname = str(entry["browser"])
            browsers[bname] = _summarize_browser_entry(entry, chromium_exit)

    browsers["firefox"] = _summarize_browser_entry(ff_data, firefox_exit)

    # Ensure every required browser has an explicit record.
    for req in REQUIRED_BROWSERS:
        if req not in browsers:
            browsers[req] = {
                "browser": req,
                "browserVersion": None,
                "overallStatus": "BLOCKED",
                "checksPassed": False,
                "exitCode": chromium_exit if req in ("chrome", "edge") else firefox_exit,
                "checkCounts": {"PASS": 0, "FAIL": 0, "BLOCKED": 1, "SKIPPED": 0},
                "bootStageTimingsMs": None,
                "rustBootTelemetry": None,
                "selectedBackendPref": None,
                "webgl2Probe": None,
                "webgpuProbe": None,
                "graphicsBackendLog": None,
                "bootFailure": {"kind": "missing_browser_entry", "stage": "packaging", "reason": f"Missing entry for required browser: {req}", "exceptionDetails": None},
                "outputComparison": None,
                "uiInputComparison": None,
                "unexecutedReason": f"Required browser missing from report: {req}",
            }

    overall_passed = (
        build_outcome == "success"
        and chromium_exit == 0
        and firefox_exit == 0
        and all(
            browsers[b]["overallStatus"] == "PASS"
            and browsers[b]["checksPassed"] is True
            and browsers[b]["checkCounts"]["FAIL"] == 0
            and browsers[b]["checkCounts"]["BLOCKED"] == 0
            and browsers[b]["checkCounts"]["SKIPPED"] == 0
            for b in REQUIRED_BROWSERS
        )
    )

    summary: dict[str, Any] = {
        "schemaVersion": 2,
        "commitSha": commit_sha,
        "executionEnvironment": env_label,
        "buildOutcome": build_outcome,
        "chromiumExitCode": chromium_exit,
        "firefoxExitCode": firefox_exit,
        "requiredBrowsers": list(REQUIRED_BROWSERS),
        "overallPassed": overall_passed,
        "overallStatus": (
            "PASS"
            if overall_passed
            else (
                "FAIL"
                if any(browsers[b]["overallStatus"] == "FAIL" for b in REQUIRED_BROWSERS)
                or build_outcome != "success"
                or chromium_exit not in (0, -1)
                or firefox_exit not in (0, -1)
                else "BLOCKED"
            )
        ),
        "browsers": browsers,
    }
    summary_path = pub_dir / "wasm-verification-summary.json"
    summary_path.write_text(json.dumps(summary, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    # Privacy check across all public artifact files BEFORE hashing.
    candidate_names = [
        "browser-audit-report.json",
        "firefox-audit-report.json",
        "wasm-verification-summary.json",
    ]
    if (pub_dir / "fixture_manifest.json").is_file():
        candidate_names.append("fixture_manifest.json")

    violations: list[str] = []
    for name in sorted(candidate_names):
        p = pub_dir / name
        violations.extend(check_public_privacy(p.read_text(encoding="utf-8"), name))

    if violations:
        return summary, violations

    hash_lines = [f"{sha256_upper(pub_dir / name)}  {name}" for name in sorted(candidate_names)]
    (pub_dir / "SHA256SUMS.txt").write_text("\n".join(hash_lines) + "\n", encoding="utf-8")
    return summary, []


def enforce_audit(pub_dir: Path) -> tuple[bool, list[str]]:
    errors: list[str] = []
    summary_path = pub_dir / "wasm-verification-summary.json"
    sums_path = pub_dir / "SHA256SUMS.txt"
    if not summary_path.is_file():
        errors.append("missing wasm-verification-summary.json")
    if not sums_path.is_file():
        errors.append("missing SHA256SUMS.txt")
    if errors:
        return False, errors

    for line in sums_path.read_text(encoding="utf-8").splitlines():
        s = line.strip()
        if not s:
            continue
        parts = s.split(None, 1)
        if len(parts) != 2:
            errors.append(f"malformed SHA256SUMS line: {s}")
            continue
        expected_hash, fname = parts[0].upper(), parts[1].strip()
        target = pub_dir / fname
        if not target.is_file():
            errors.append(f"missing hashed artifact: {fname}")
        elif sha256_upper(target) != expected_hash:
            errors.append(f"SHA-256 mismatch for {fname}")

    summary = load_json_or_none(summary_path)
    if summary is None:
        errors.append("wasm-verification-summary.json is invalid JSON")
    elif summary.get("overallPassed") is not True:
        errors.append(
            f"overallPassed is false (overallStatus={summary.get('overallStatus')}, "
            f"chromiumExit={summary.get('chromiumExitCode')}, firefoxExit={summary.get('firefoxExitCode')})"
        )

    return len(errors) == 0, errors


def _mk_passing_browser_entry(name: str) -> dict[str, Any]:
    return {
        "browser": name,
        "browserVersion": f"{name} 1.0",
        "overallStatus": "PASS",
        "checksPassed": True,
        "checkCounts": {"PASS": 2, "FAIL": 0, "BLOCKED": 0, "SKIPPED": 0},
        "checks": [
            {"id": "gpui_boot_and_canvas", "status": "PASS", "actual": True, "expected": True, "detail": None},
            {"id": "nr08_windows_byte_parity", "status": "PASS", "actual": 10, "expected": 10, "detail": None},
        ],
        "bootDiagnostics": {"stage": "ready", "timingsMs": {"totalBootMs": 500}, "selectedBackendPref": "auto"},
    }


def run_self_test() -> int:
    with tempfile.TemporaryDirectory(prefix="package-wasm-audit-selftest-") as tmp:
        td = Path(tmp)

        # 1. All 3 passing -> package OK, enforce OK
        d1 = td / "pass"
        d1.mkdir()
        (d1 / "browser-audit-report.json").write_text(
            json.dumps({"results": [_mk_passing_browser_entry("chrome"), _mk_passing_browser_entry("edge")]}),
            encoding="utf-8",
        )
        (d1 / "firefox-audit-report.json").write_text(
            json.dumps(_mk_passing_browser_entry("firefox")),
            encoding="utf-8",
        )
        s1, v1 = package_audit(d1, "abc123", "selftest", "success", 0, 0)
        ok1, e1 = enforce_audit(d1)
        if v1 or not s1["overallPassed"] or not ok1:
            print(f"SELF_TEST_FAILED(pass): v={v1} s={s1} e={e1}", file=sys.stderr)
            return 1

        # 2. Missing reports synthesize fallbacks & enforce fails while keeping files
        d2 = td / "missing"
        s2, v2 = package_audit(d2, "abc123", "selftest", "success", 1, 1)
        ok2, _ = enforce_audit(d2)
        if v2 or s2["overallPassed"] or ok2 or not (d2 / "SHA256SUMS.txt").is_file():
            print(f"SELF_TEST_FAILED(missing): v={v2} s={s2} ok2={ok2}", file=sys.stderr)
            return 1

        # 3. Partial failure keeps Chrome/Edge PASS and fails enforce
        d3 = td / "partial"
        d3.mkdir()
        (d3 / "browser-audit-report.json").write_text(
            json.dumps({"results": [_mk_passing_browser_entry("chrome"), _mk_passing_browser_entry("edge")]}),
            encoding="utf-8",
        )
        ff_fail = _mk_passing_browser_entry("firefox")
        ff_fail["overallStatus"] = "FAIL"
        ff_fail["checksPassed"] = False
        ff_fail["checks"][0]["status"] = "FAIL"
        (d3 / "firefox-audit-report.json").write_text(json.dumps(ff_fail), encoding="utf-8")
        s3, v3 = package_audit(d3, "abc123", "selftest", "success", 0, 1)
        ok3, _ = enforce_audit(d3)
        if (
            v3
            or s3["overallPassed"]
            or ok3
            or s3["browsers"]["chrome"]["overallStatus"] != "PASS"
            or s3["browsers"]["firefox"]["overallStatus"] != "FAIL"
        ):
            print(f"SELF_TEST_FAILED(partial): v={v3} s={s3} ok3={ok3}", file=sys.stderr)
            return 1

        # 4. Privacy leak rejected
        d4 = td / "leak"
        d4.mkdir()
        bad_entry = _mk_passing_browser_entry("firefox")
        bad_entry["unexecutedReason"] = "C:\\Users\\alice\\secret.html"
        (d4 / "browser-audit-report.json").write_text(
            json.dumps({"results": [_mk_passing_browser_entry("chrome"), _mk_passing_browser_entry("edge")]}),
            encoding="utf-8",
        )
        (d4 / "firefox-audit-report.json").write_text(json.dumps(bad_entry), encoding="utf-8")
        _, v4 = package_audit(d4, "abc123", "selftest", "success", 0, 0)
        if not v4:
            print("SELF_TEST_FAILED(privacy leak not caught)", file=sys.stderr)
            return 1

        # 5. Tampered SHA256SUMS detected by enforce
        (d1 / "firefox-audit-report.json").write_text("{}\n", encoding="utf-8")
        ok5, e5 = enforce_audit(d1)
        if ok5 or not any("SHA-256 mismatch" in x for x in e5):
            print(f"SELF_TEST_FAILED(sha mismatch): ok={ok5} e={e5}", file=sys.stderr)
            return 1

    print("PACKAGE_WASM_AUDIT_SELFTEST_OK (5/5 cases passed)")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Package and enforce Wasm audit artifacts (AUD-100)")
    parser.add_argument("--pub-dir", type=Path, help="Public audit output directory")
    parser.add_argument("--commit-sha", default="LOCAL")
    parser.add_argument("--env-label", default="local-windows-11-x64")
    parser.add_argument("--build-outcome", default="success")
    parser.add_argument("--chromium-exit", type=int, default=0)
    parser.add_argument("--firefox-exit", type=int, default=0)
    parser.add_argument("--enforce", action="store_true", help="Verify hashes and fail if overallPassed is false")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()
    if not args.pub_dir:
        parser.error("--pub-dir is required unless --self-test is set")

    if args.enforce:
        ok, errs = enforce_audit(args.pub_dir)
        if not ok:
            print("WASM_AUDIT_ENFORCE_FAILED:", file=sys.stderr)
            for e in errs:
                print("  -", e, file=sys.stderr)
            return 1
        print("WASM_AUDIT_ENFORCE_OK")
        return 0

    summary, violations = package_audit(
        args.pub_dir,
        args.commit_sha,
        args.env_label,
        args.build_outcome,
        args.chromium_exit,
        args.firefox_exit,
    )
    if violations:
        print("WASM_AUDIT_PRIVACY_FAILED:", file=sys.stderr)
        for v in violations:
            print("  -", v, file=sys.stderr)
        return 1
    print(
        f"WASM_AUDIT_PACKAGED_OK: overallStatus={summary['overallStatus']} "
        f"overallPassed={summary['overallPassed']} chromiumExit={args.chromium_exit} firefoxExit={args.firefox_exit}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
