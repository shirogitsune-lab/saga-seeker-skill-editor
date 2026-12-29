#!/usr/bin/env python3
"""Package, validate, privacy-check, and enforce Wasm prototype audit artifacts (AUD-100 / AUD-102 / AUD-103).

Guarantees:
  - AUD-100: Even when one browser or the build fails, safe diagnostic JSONs and `SHA256SUMS.txt`
    are packaged into a clean publish directory for `if: always()` upload, while `--enforce`
    fails non-zero and preserves the evidence.
  - AUD-102: Strict per-browser required check ID sets (Chrome 17 / Edge 17 / Firefox 16), exact
    check count/status reconciliation against `checkCounts`/`checksPassed`/`overallStatus`,
    schemaVersion / executionEnvironment / caller-provided expected commitSha verification
    (never adopted from reports), and API vs UI-input parity contradiction checks against
    `fixture_manifest.json` (no hardcoded future byte lengths).
  - AUD-103: Clean dedicated publish directory (`--raw-dir` -> `--pub-dir`), strict allowlist
    matching (normal 5 files; build-failure partial 4 files without `fixture_manifest.json`),
    strict `SHA256SUMS.txt` verification (non-empty, no missing/duplicate/unlisted/self-hash
    entries, no absolute paths / parent refs / subdirs / symlinks, recomputed SHA-256), and
    pre-write privacy checks that leave `--pub-dir` empty on any violation.

Required Check ID Update Procedure (AUD-102):
  When adding, renaming, or removing any check ID in `experiments/wasm-gpui/verify_browsers.mjs`
  or `experiments/wasm-gpui/verify_firefox.mjs`:
    1. Update `REQUIRED_CHECK_IDS` in the corresponding `.mjs` verifier script.
    2. Update `REQUIRED_CHECK_IDS_BY_BROWSER` below to match verbatim (do not validate by count alone).
    3. Update `_mk_passing_browser_entry()` and any affected cases in `run_self_test()`.
    4. Run `python scripts/package_wasm_audit.py --self-test` and
       `python scripts/test_wasm_audit_negative.py` (which enforces exact JS<->Python ID sync).
    5. Update `docs/rust-migration/v3-wasm-plan-and-report.md` and `vault/` tables in the same commit.

Usage:
  python scripts/package_wasm_audit.py --raw-dir work/wasm-raw-audit --pub-dir work/wasm-public-audit --commit-sha <sha> --env-label <env> --build-outcome success --chromium-exit 0 --firefox-exit 0
  python scripts/package_wasm_audit.py --enforce --pub-dir work/wasm-public-audit --commit-sha <sha> --env-label <env>
  python scripts/package_wasm_audit.py --self-test
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import sys
import tempfile
from pathlib import Path
from typing import Any

# Reuse existing privacy sanitizer rules from sanitize_rust_audit.py.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import sanitize_rust_audit as sra  # noqa: E402

REPO_ROOT = Path(__file__).resolve().parent.parent

SUPPORTED_SCHEMA_VERSIONS: tuple[int, ...] = (2,)
VALID_CHECK_STATUSES: tuple[str, ...] = ("PASS", "FAIL", "BLOCKED", "SKIPPED")
VALID_OVERALL_STATUSES: tuple[str, ...] = ("PASS", "FAIL", "BLOCKED")
REQUIRED_BROWSERS: tuple[str, ...] = ("chrome", "edge", "firefox")
CHROMIUM_REQUIRED_BROWSERS: tuple[str, ...] = ("chrome", "edge")

_CHROMIUM_CHECK_IDS: tuple[str, ...] = (
    "gpui_boot_and_canvas",
    "cross_origin_isolated_false",
    "synthetic_html_load",
    "ui_input_name_reading_roundtrip",
    "edit_and_name_reading",
    "compare_toggle",
    "undo_redo",
    "recovery_payload",
    "nr08_windows_byte_parity",
    "malformed_html_rejection",
    "xss_non_execution",
    "exported_html_reload",
    "readonly_protection",
    "svg_rejection",
    "png_decode_512_rgba",
    "canvas_webp_q90",
    "zero_unexpected_network_during_edit",
)
_FIREFOX_CHECK_IDS: tuple[str, ...] = (
    "gpui_boot_and_canvas",
    "cross_origin_isolated_false",
    "synthetic_html_load",
    "edit_and_name_reading",
    "compare_toggle",
    "undo_redo",
    "recovery_payload",
    "nr08_windows_byte_parity",
    "malformed_html_rejection",
    "xss_non_execution",
    "exported_html_reload",
    "readonly_protection",
    "svg_rejection",
    "png_decode_512_rgba",
    "canvas_webp_q90",
    "zero_unexpected_network_during_edit",
)
REQUIRED_CHECK_IDS_BY_BROWSER: dict[str, tuple[str, ...]] = {
    "chrome": _CHROMIUM_CHECK_IDS,
    "edge": _CHROMIUM_CHECK_IDS,
    "firefox": _FIREFOX_CHECK_IDS,
}

SUMS_FILENAME = "SHA256SUMS.txt"
HASHED_PUBLIC_FILES_NORMAL: tuple[str, ...] = (
    "browser-audit-report.json",
    "firefox-audit-report.json",
    "fixture_manifest.json",
    "wasm-verification-summary.json",
)
HASHED_PUBLIC_FILES_BUILD_FAILED: tuple[str, ...] = (
    "browser-audit-report.json",
    "firefox-audit-report.json",
    "wasm-verification-summary.json",
)
RAW_INPUT_FILES: tuple[str, ...] = (
    "browser-audit-report.json",
    "firefox-audit-report.json",
    "fixture_manifest.json",
)
MANIFEST_REQUIRED_KEYS: tuple[str, ...] = (
    "synthetic_in",
    "windows_expected",
    "windows_ui_reading_expected",
    "synthetic_icon_png",
)

SHA256_HEX_RE = re.compile(r"^[0-9A-Fa-f]{64}$")
SUMS_LINE_RE = re.compile(r"^([0-9A-Fa-f]{64})  ([^\r\n]+)$")
WINDOWS_ABS_PREFIX_RE = re.compile(r"^[A-Za-z]:")

EXTRA_FORBIDDEN_PATTERNS: tuple[tuple[str, re.Pattern[str]], ...] = (
    # Negative lookbehind avoids false positives on URL schemes such as http:// or ws://.
    ("windows-drive-path", re.compile(r"(?<![A-Za-z0-9+.-])[A-Za-z]:[/\\][^\s\"']+")),
    ("unix-runner-path", re.compile(r"/home/runner/", re.IGNORECASE)),
)


def _is_exact_int(v: Any) -> bool:
    return isinstance(v, int) and not isinstance(v, bool)


def _is_pos_int(v: Any) -> bool:
    return _is_exact_int(v) and v > 0


def _is_nonempty_str(v: Any) -> bool:
    return isinstance(v, str) and len(v.strip()) > 0


def _is_sha256(v: Any) -> bool:
    return isinstance(v, str) and bool(SHA256_HEX_RE.fullmatch(v))


def sha256_upper(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest().upper()


def sha256_bytes_upper(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest().upper()


def check_public_privacy(text: str, filename: str) -> list[str]:
    violations = sra.check_no_forbidden_content(text, filename)
    for rule_name, pat in EXTRA_FORBIDDEN_PATTERNS:
        if pat.search(text):
            violations.append(f"[privacy:{rule_name}] forbidden pattern detected in {filename}")
    return violations


def _read_regular_file_text(path: Path) -> tuple[str | None, str | None]:
    if path.is_symlink():
        return None, f"symlink rejected: {path.name}"
    if not path.exists():
        return None, None
    if not path.is_file():
        return None, f"non-regular file rejected: {path.name}"
    try:
        return path.read_text(encoding="utf-8-sig"), None
    except (OSError, UnicodeDecodeError) as exc:
        return None, f"failed to read {path.name}: {type(exc).__name__}"


def _parse_json_dict(text: str | None) -> dict[str, Any] | None:
    if text is None:
        return None
    try:
        data = json.loads(text)
        return data if isinstance(data, dict) else None
    except json.JSONDecodeError:
        return None


def _clean_directory_contents(pub_dir: Path) -> list[str]:
    if pub_dir.is_symlink():
        return ["publish directory must not be a symlink"]
    resolved = pub_dir.resolve()
    if resolved == REPO_ROOT.resolve() or resolved == resolved.parent:
        return ["refusing to clean repository root or filesystem root"]
    if pub_dir.exists() and not pub_dir.is_dir():
        return ["publish path exists and is not a directory"]
    pub_dir.mkdir(parents=True, exist_ok=True)
    for entry in list(os.scandir(pub_dir)):
        ep = Path(entry.path)
        if entry.is_symlink() or not entry.is_dir(follow_symlinks=False):
            ep.unlink()
        else:
            shutil.rmtree(ep)
    return []


def synthesize_chromium_fallback(
    commit_sha: str, env_label: str, build_outcome: str, exit_code: int, reason: str
) -> dict[str, Any]:
    status = "BLOCKED" if build_outcome != "success" or exit_code < 0 else "FAIL"
    return {
        "schemaVersion": 2,
        "commitSha": commit_sha,
        "executionEnvironment": env_label,
        "requiredBrowsers": list(CHROMIUM_REQUIRED_BROWSERS),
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
                "checks": [
                    {
                        "id": "gpui_boot_and_canvas",
                        "status": status,
                        "actual": None,
                        "expected": "ready",
                        "detail": reason,
                    }
                ],
                "failures": [] if status == "BLOCKED" else [reason],
                "bootFailure": {
                    "kind": "missing_report",
                    "stage": "packaging",
                    "reason": reason,
                    "exceptionDetails": None,
                },
                "bootDiagnostics": None,
                "unexecutedReason": reason,
            }
            for b in CHROMIUM_REQUIRED_BROWSERS
        ],
    }


def synthesize_firefox_fallback(
    commit_sha: str, env_label: str, build_outcome: str, exit_code: int, reason: str
) -> dict[str, Any]:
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
        "checks": [
            {
                "id": "gpui_boot_and_canvas",
                "status": status,
                "actual": None,
                "expected": "ready",
                "detail": reason,
            }
        ],
        "failures": [] if status == "BLOCKED" else [reason],
        "bootFailure": {
            "kind": "missing_report",
            "stage": "packaging",
            "reason": reason,
            "exceptionDetails": None,
        },
        "bootDiagnostics": None,
        "outputComparison": None,
        "unexecutedReason": reason,
        "exitCode": exit_code,
    }


def _validate_fixture_manifest(data: Any) -> tuple[dict[str, dict[str, Any]] | None, list[str]]:
    if not isinstance(data, dict):
        return None, ["fixture_manifest.json must be a JSON object"]
    errs: list[str] = []
    norm: dict[str, dict[str, Any]] = {}
    for key in MANIFEST_REQUIRED_KEYS:
        item = data.get(key)
        if not isinstance(item, dict):
            errs.append(f"fixture_manifest.json missing or invalid object for '{key}'")
            continue
        b = item.get("bytes")
        s = item.get("sha256")
        if not _is_pos_int(b):
            errs.append(f"fixture_manifest.json '{key}.bytes' must be positive int")
        if not _is_sha256(s):
            errs.append(f"fixture_manifest.json '{key}.sha256' must be 64-hex string")
        if _is_pos_int(b) and _is_sha256(s):
            norm[key] = {"bytes": b, "sha256": s.upper()}
    return (norm if not errs else None), errs


def _validate_parity_path(
    *,
    label: str,
    check_obj: dict[str, Any] | None,
    cmp_obj: Any,
    win_bytes_key: str,
    web_bytes_key: str,
    win_sha_key: str,
    web_sha_key: str,
    identical_key: str,
    manifest_entry: dict[str, Any] | None,
    require_ui_flag_in_check: bool = False,
) -> tuple[dict[str, Any] | None, list[str]]:
    errs: list[str] = []
    check_status = check_obj.get("status") if isinstance(check_obj, dict) else None

    if cmp_obj is not None and not isinstance(cmp_obj, dict):
        errs.append(f"{label}: comparison block must be an object or null")
        return None, errs

    normalized: dict[str, Any] | None = None
    if isinstance(cmp_obj, dict):
        wb = cmp_obj.get(win_bytes_key)
        xb = cmp_obj.get(web_bytes_key)
        ws = cmp_obj.get(win_sha_key)
        xs = cmp_obj.get(web_sha_key)
        ident = cmp_obj.get(identical_key)
        normalized = {
            "windowsBytes": wb,
            "webBytes": xb,
            "windowsSha256": ws.upper() if isinstance(ws, str) else ws,
            "webSha256": xs.upper() if isinstance(xs, str) else xs,
            "byteIdentical": ident,
        }

        any_present = any(v is not None for v in (wb, xb, ws, xs, ident))
        if any_present:
            fields_valid = True
            if not _is_pos_int(wb):
                errs.append(f"{label}: {win_bytes_key} must be positive int")
                fields_valid = False
            if not _is_pos_int(xb):
                errs.append(f"{label}: {web_bytes_key} must be positive int")
                fields_valid = False
            if not _is_sha256(ws):
                errs.append(f"{label}: {win_sha_key} must be 64-hex string")
                fields_valid = False
            if not _is_sha256(xs):
                errs.append(f"{label}: {web_sha_key} must be 64-hex string")
                fields_valid = False
            if not isinstance(ident, bool):
                errs.append(f"{label}: {identical_key} must be boolean")
                fields_valid = False
            if fields_valid:
                computed_identical = (xb == wb) and (xs.upper() == ws.upper())
                if ident != computed_identical:
                    errs.append(
                        f"{label}: {identical_key}={ident} contradicts bytes/SHA comparison (computed={computed_identical})"
                    )
                if manifest_entry is not None:
                    if wb != manifest_entry["bytes"] or ws.upper() != manifest_entry["sha256"]:
                        errs.append(f"{label}: expected Windows bytes/SHA contradict fixture_manifest.json")

    if check_status == "PASS":
        if not isinstance(cmp_obj, dict):
            errs.append(f"{label}: check is PASS but comparison block is missing")
        else:
            wb = cmp_obj.get(win_bytes_key)
            xb = cmp_obj.get(web_bytes_key)
            ws = cmp_obj.get(win_sha_key)
            xs = cmp_obj.get(web_sha_key)
            ident = cmp_obj.get(identical_key)
            if not (
                _is_pos_int(wb)
                and _is_pos_int(xb)
                and _is_sha256(ws)
                and _is_sha256(xs)
                and ident is True
                and xb == wb
                and xs.upper() == ws.upper()
            ):
                errs.append(f"{label}: check is PASS but comparison values are missing, invalid, or mismatched")

        actual = check_obj.get("actual") if isinstance(check_obj, dict) else None
        expected = check_obj.get("expected") if isinstance(check_obj, dict) else None
        if not isinstance(actual, dict) or not isinstance(expected, dict):
            errs.append(f"{label}: PASS check actual/expected must be objects")
        else:
            ab, a_sha = actual.get("bytes"), actual.get("sha256")
            eb, e_sha = expected.get("bytes"), expected.get("sha256")
            if not (_is_pos_int(ab) and _is_sha256(a_sha) and _is_pos_int(eb) and _is_sha256(e_sha)):
                errs.append(f"{label}: PASS check actual/expected bytes or sha256 invalid")
            else:
                if ab != eb or a_sha.upper() != e_sha.upper():
                    errs.append(f"{label}: PASS check actual contradicts expected")
                if isinstance(cmp_obj, dict) and _is_pos_int(cmp_obj.get(web_bytes_key)) and _is_sha256(cmp_obj.get(web_sha_key)):
                    if ab != cmp_obj[web_bytes_key] or a_sha.upper() != cmp_obj[web_sha_key].upper():
                        errs.append(f"{label}: check actual contradicts comparison block web bytes/SHA")
                if isinstance(cmp_obj, dict) and _is_pos_int(cmp_obj.get(win_bytes_key)) and _is_sha256(cmp_obj.get(win_sha_key)):
                    if eb != cmp_obj[win_bytes_key] or e_sha.upper() != cmp_obj[win_sha_key].upper():
                        errs.append(f"{label}: check expected contradicts comparison block Windows bytes/SHA")
                if manifest_entry is not None:
                    if eb != manifest_entry["bytes"] or e_sha.upper() != manifest_entry["sha256"]:
                        errs.append(f"{label}: check expected contradicts fixture_manifest.json")
            if require_ui_flag_in_check and actual.get("byteIdentical") is not True:
                errs.append(f"{label}: UI parity PASS check requires actual.byteIdentical=true")
    elif check_status in ("FAIL", "BLOCKED", "SKIPPED"):
        if isinstance(cmp_obj, dict) and cmp_obj.get(identical_key) is True and check_status == "FAIL":
            errs.append(f"{label}: check is FAIL while {identical_key}=true")

    return normalized, errs


def _validate_browser_entry(
    browser_name: str,
    entry: Any,
    exit_code: int,
    manifest_norm: dict[str, dict[str, Any]] | None,
    *,
    expect_ui_mode: bool,
) -> tuple[dict[str, Any], list[str]]:
    errs: list[str] = []
    if not isinstance(entry, dict):
        return (
            {
                "browser": browser_name,
                "browserVersion": None,
                "overallStatus": "FAIL",
                "checksPassed": False,
                "exitCode": exit_code,
                "checkCounts": {"PASS": 0, "FAIL": 0, "BLOCKED": 0, "SKIPPED": 0},
                "bootStageTimingsMs": None,
                "rustBootTelemetry": None,
                "selectedBackendPref": None,
                "webgl2Probe": None,
                "webgpuProbe": None,
                "graphicsBackendLog": None,
                "bootFailure": {
                    "kind": "invalid_browser_entry",
                    "stage": "validation",
                    "reason": f"{browser_name}: entry must be JSON object",
                    "exceptionDetails": None,
                },
                "outputComparison": None,
                "uiInputComparison": None,
                "unexecutedReason": f"{browser_name}: entry must be JSON object",
                "integrityErrors": [f"{browser_name}: entry must be JSON object"],
            },
            [f"{browser_name}: entry must be JSON object"],
        )

    if entry.get("browser") != browser_name:
        errs.append(f"{browser_name}: browser field mismatch ({entry.get('browser')!r})")

    rep_overall = entry.get("overallStatus")
    if rep_overall not in VALID_OVERALL_STATUSES:
        errs.append(f"{browser_name}: invalid overallStatus ({rep_overall!r})")
    rep_passed = entry.get("checksPassed")
    if not isinstance(rep_passed, bool):
        errs.append(f"{browser_name}: checksPassed must be boolean")

    checks_raw = entry.get("checks")
    counts = {k: 0 for k in VALID_CHECK_STATUSES}
    checks_by_id: dict[str, dict[str, Any]] = {}
    check_list_valid = True
    if not isinstance(checks_raw, list) or len(checks_raw) == 0:
        errs.append(f"{browser_name}: checks must be a non-empty array")
        check_list_valid = False
    else:
        for idx, item in enumerate(checks_raw):
            if not isinstance(item, dict):
                errs.append(f"{browser_name}: checks[{idx}] must be an object")
                check_list_valid = False
                continue
            cid = item.get("id")
            st = item.get("status")
            if not _is_nonempty_str(cid):
                errs.append(f"{browser_name}: checks[{idx}].id must be non-empty string")
                check_list_valid = False
                continue
            if st not in VALID_CHECK_STATUSES:
                errs.append(f"{browser_name}: check '{cid}' has unknown status ({st!r})")
                check_list_valid = False
                continue
            if cid in checks_by_id:
                errs.append(f"{browser_name}: duplicate check id '{cid}'")
                check_list_valid = False
                continue
            checks_by_id[cid] = item
            counts[st] += 1

    required_ids = set(REQUIRED_CHECK_IDS_BY_BROWSER[browser_name])
    actual_ids = set(checks_by_id.keys())
    missing_ids = sorted(required_ids - actual_ids)
    extra_ids = sorted(actual_ids - required_ids)
    if missing_ids:
        errs.append(f"{browser_name}: missing required check id(s): {', '.join(missing_ids)}")
        check_list_valid = False
    if extra_ids:
        errs.append(f"{browser_name}: unexpected check id(s): {', '.join(extra_ids)}")
        check_list_valid = False

    rep_counts = entry.get("checkCounts")
    if not isinstance(rep_counts, dict):
        errs.append(f"{browser_name}: checkCounts must be an object")
    else:
        if set(rep_counts.keys()) != set(VALID_CHECK_STATUSES):
            errs.append(
                f"{browser_name}: checkCounts keys mismatch ({sorted(rep_counts.keys())})"
            )
        else:
            for k in VALID_CHECK_STATUSES:
                v = rep_counts.get(k)
                if not _is_exact_int(v) or v < 0:
                    errs.append(f"{browser_name}: checkCounts.{k} must be non-negative int")
                elif v != counts[k]:
                    errs.append(
                        f"{browser_name}: checkCounts.{k}={v} contradicts recomputed count {counts[k]}"
                    )

    failures = entry.get("failures")
    if failures is not None:
        if not isinstance(failures, list) or any(not isinstance(x, str) for x in failures):
            errs.append(f"{browser_name}: failures must be an array of strings")
        elif rep_overall == "PASS" and len(failures) > 0:
            errs.append(f"{browser_name}: overallStatus=PASS contradicts non-empty failures")

    raw_all_pass = (
        check_list_valid
        and counts["PASS"] == len(required_ids)
        and counts["FAIL"] == 0
        and counts["BLOCKED"] == 0
        and counts["SKIPPED"] == 0
    )
    raw_expected_status = "PASS" if raw_all_pass else ("FAIL" if counts["FAIL"] > 0 else "BLOCKED")
    if isinstance(rep_passed, bool) and rep_passed != raw_all_pass:
        errs.append(
            f"{browser_name}: checksPassed={rep_passed} contradicts recomputed checks (expected {raw_all_pass})"
        )
    if rep_overall in VALID_OVERALL_STATUSES and rep_overall != raw_expected_status:
        errs.append(
            f"{browser_name}: overallStatus={rep_overall} contradicts recomputed checks (expected {raw_expected_status})"
        )

    # Parity validation (distinguishing API path vs UI input path).
    out_cmp: dict[str, Any] | None = None
    ui_cmp: dict[str, Any] | None = None
    api_manifest = manifest_norm.get("windows_expected") if manifest_norm else None
    ui_manifest = manifest_norm.get("windows_ui_reading_expected") if manifest_norm else None

    if browser_name in CHROMIUM_REQUIRED_BROWSERS:
        out_cmp, api_errs = _validate_parity_path(
            label=f"{browser_name}.apiMode",
            check_obj=checks_by_id.get("nr08_windows_byte_parity"),
            cmp_obj=entry.get("apiMode"),
            win_bytes_key="windowsExpectedBytes",
            web_bytes_key="exportedBytes",
            win_sha_key="windowsExpectedSha256",
            web_sha_key="exportedSha256",
            identical_key="byteIdenticalToWindows",
            manifest_entry=api_manifest,
        )
        errs.extend(api_errs)
        if expect_ui_mode:
            ui_cmp, ui_errs = _validate_parity_path(
                label=f"{browser_name}.uiInputMode",
                check_obj=checks_by_id.get("ui_input_name_reading_roundtrip"),
                cmp_obj=entry.get("uiInputMode"),
                win_bytes_key="windowsExpectedBytes",
                web_bytes_key="exportedBytes",
                win_sha_key="windowsExpectedSha256",
                web_sha_key="exportedSha256",
                identical_key="byteIdenticalToWindows",
                manifest_entry=ui_manifest,
                require_ui_flag_in_check=True,
            )
            errs.extend(ui_errs)
    else:
        if entry.get("uiInputMode") is not None:
            errs.append(f"{browser_name}: unexpected uiInputMode present on Firefox report")
        out_cmp, api_errs = _validate_parity_path(
            label=f"{browser_name}.outputComparison",
            check_obj=checks_by_id.get("nr08_windows_byte_parity"),
            cmp_obj=entry.get("outputComparison"),
            win_bytes_key="windowsBytes",
            web_bytes_key="webBytes",
            win_sha_key="windowsSha256",
            web_sha_key="webSha256",
            identical_key="byteIdentical",
            manifest_entry=api_manifest,
        )
        errs.extend(api_errs)

    diag = entry.get("bootDiagnostics") if isinstance(entry.get("bootDiagnostics"), dict) else None
    timings = (
        diag.get("timingsMs")
        if isinstance(diag, dict) and isinstance(diag.get("timingsMs"), dict)
        else None
    )
    rust_tel = (
        diag.get("rustTelemetry")
        if isinstance(diag, dict) and isinstance(diag.get("rustTelemetry"), dict)
        else None
    )

    effective_passed = raw_all_pass and len(errs) == 0 and exit_code == 0
    if effective_passed:
        effective_status = "PASS"
    elif counts["FAIL"] > 0 or len(errs) > 0 or exit_code not in (0, -1):
        effective_status = "FAIL"
    else:
        effective_status = "BLOCKED"

    summary_entry = {
        "browser": browser_name,
        "browserVersion": entry.get("browserVersion"),
        "overallStatus": effective_status,
        "checksPassed": effective_passed,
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
        "integrityErrors": list(errs),
    }
    return summary_entry, errs


def _validate_reports(
    chrom_data: dict[str, Any],
    ff_data: dict[str, Any],
    manifest_data: dict[str, Any] | None,
    expected_commit_sha: str,
    expected_env_label: str,
    build_outcome: str,
    chromium_exit: int,
    firefox_exit: int,
) -> tuple[dict[str, dict[str, Any]], list[str]]:
    errs: list[str] = []
    if not _is_nonempty_str(expected_commit_sha):
        errs.append("expected commitSha must be a non-empty string")
    if not _is_nonempty_str(expected_env_label):
        errs.append("expected executionEnvironment must be a non-empty string")

    manifest_norm: dict[str, dict[str, Any]] | None = None
    if manifest_data is not None:
        manifest_norm, m_errs = _validate_fixture_manifest(manifest_data)
        errs.extend(m_errs)
    elif build_outcome == "success":
        errs.append("fixture_manifest.json is required when buildOutcome=success")

    # Validate Chromium top-level report metadata & results array.
    if chrom_data.get("synthesizedFallback") is True:
        errs.append("chromium report is a synthesized fallback")
    c_sv = chrom_data.get("schemaVersion")
    if not _is_exact_int(c_sv) or c_sv not in SUPPORTED_SCHEMA_VERSIONS:
        errs.append(f"chromium report unsupported schemaVersion ({c_sv!r})")
    if chrom_data.get("commitSha") != expected_commit_sha:
        errs.append(
            f"chromium report commitSha mismatch (got={chrom_data.get('commitSha')!r}, expected={expected_commit_sha!r})"
        )
    if chrom_data.get("executionEnvironment") != expected_env_label:
        errs.append(
            f"chromium report executionEnvironment mismatch (got={chrom_data.get('executionEnvironment')!r}, expected={expected_env_label!r})"
        )
    c_overall = chrom_data.get("overallStatus")
    if c_overall not in VALID_OVERALL_STATUSES:
        errs.append(f"chromium report invalid overallStatus ({c_overall!r})")
    c_passed = chrom_data.get("checksPassed")
    if not isinstance(c_passed, bool):
        errs.append("chromium report checksPassed must be boolean")

    if chrom_data.get("synthesizedFallback") is not True:
        c_req = chrom_data.get("requiredBrowsers")
        if (
            not isinstance(c_req, list)
            or any(not isinstance(x, str) for x in c_req)
            or len(c_req) != len(set(c_req))
            or set(c_req) != set(CHROMIUM_REQUIRED_BROWSERS)
        ):
            errs.append(
                f"chromium report requiredBrowsers mismatch ({c_req!r}; expected {list(CHROMIUM_REQUIRED_BROWSERS)})"
            )
        emb_manifest = chrom_data.get("fixtureManifest")
        if emb_manifest is not None and manifest_norm is not None:
            emb_norm, emb_errs = _validate_fixture_manifest(emb_manifest)
            if emb_errs:
                errs.extend([f"chromium embedded {e}" for e in emb_errs])
            elif emb_norm is not None:
                for key in ("windows_expected", "windows_ui_reading_expected"):
                    if emb_norm[key] != manifest_norm[key]:
                        errs.append(
                            f"chromium embedded fixtureManifest.{key} contradicts fixture_manifest.json"
                        )

    browsers_summary: dict[str, dict[str, Any]] = {}
    chrom_results = chrom_data.get("results")
    chrom_entries_by_name: dict[str, dict[str, Any]] = {}
    if not isinstance(chrom_results, list):
        errs.append("chromium report results must be an array")
    else:
        for idx, item in enumerate(chrom_results):
            if not isinstance(item, dict):
                errs.append(f"chromium report results[{idx}] must be an object")
                continue
            bname = item.get("browser")
            if not isinstance(bname, str) or bname not in CHROMIUM_REQUIRED_BROWSERS:
                errs.append(f"chromium report results[{idx}] has invalid browser ({bname!r})")
                continue
            if bname in chrom_entries_by_name:
                errs.append(f"chromium report has duplicate browser entry: {bname}")
                continue
            chrom_entries_by_name[bname] = item

    for req_b in CHROMIUM_REQUIRED_BROWSERS:
        if req_b not in chrom_entries_by_name:
            errs.append(f"chromium report missing required browser entry: {req_b}")
            browsers_summary[req_b] = {
                "browser": req_b,
                "browserVersion": None,
                "overallStatus": "BLOCKED",
                "checksPassed": False,
                "exitCode": chromium_exit,
                "checkCounts": {"PASS": 0, "FAIL": 0, "BLOCKED": 1, "SKIPPED": 0},
                "bootStageTimingsMs": None,
                "rustBootTelemetry": None,
                "selectedBackendPref": None,
                "webgl2Probe": None,
                "webgpuProbe": None,
                "graphicsBackendLog": None,
                "bootFailure": {
                    "kind": "missing_browser_entry",
                    "stage": "validation",
                    "reason": f"Missing entry for required browser: {req_b}",
                    "exceptionDetails": None,
                },
                "outputComparison": None,
                "uiInputComparison": None,
                "unexecutedReason": f"Required browser missing from report: {req_b}",
                "integrityErrors": [f"chromium report missing required browser entry: {req_b}"],
            }
        else:
            b_sum, b_errs = _validate_browser_entry(
                req_b,
                chrom_entries_by_name[req_b],
                chromium_exit,
                manifest_norm,
                expect_ui_mode=True,
            )
            browsers_summary[req_b] = b_sum
            errs.extend(b_errs)

    chrom_all_pass = len(chrom_entries_by_name) == len(CHROMIUM_REQUIRED_BROWSERS) and all(
        chrom_entries_by_name[b].get("checksPassed") is True
        and chrom_entries_by_name[b].get("overallStatus") == "PASS"
        for b in CHROMIUM_REQUIRED_BROWSERS
    )
    chrom_expected_overall = (
        "PASS"
        if chrom_all_pass
        else (
            "FAIL"
            if any(chrom_entries_by_name[b].get("overallStatus") == "FAIL" for b in chrom_entries_by_name)
            else "BLOCKED"
        )
    )
    if isinstance(c_passed, bool) and c_passed != chrom_all_pass:
        errs.append(
            f"chromium report checksPassed={c_passed} contradicts results (expected {chrom_all_pass})"
        )
    if c_overall in VALID_OVERALL_STATUSES and c_overall != chrom_expected_overall:
        errs.append(
            f"chromium report overallStatus={c_overall} contradicts results (expected {chrom_expected_overall})"
        )

    # Validate Firefox report metadata & checks.
    if ff_data.get("synthesizedFallback") is True:
        errs.append("firefox report is a synthesized fallback")
    f_sv = ff_data.get("schemaVersion")
    if not _is_exact_int(f_sv) or f_sv not in SUPPORTED_SCHEMA_VERSIONS:
        errs.append(f"firefox report unsupported schemaVersion ({f_sv!r})")
    if ff_data.get("commitSha") != expected_commit_sha:
        errs.append(
            f"firefox report commitSha mismatch (got={ff_data.get('commitSha')!r}, expected={expected_commit_sha!r})"
        )
    if ff_data.get("executionEnvironment") != expected_env_label:
        errs.append(
            f"firefox report executionEnvironment mismatch (got={ff_data.get('executionEnvironment')!r}, expected={expected_env_label!r})"
        )
    ff_sum, ff_errs = _validate_browser_entry(
        "firefox",
        ff_data,
        firefox_exit,
        manifest_norm,
        expect_ui_mode=False,
    )
    browsers_summary["firefox"] = ff_sum
    errs.extend(ff_errs)

    # Cross-browser consistency of expected Windows outputs.
    api_refs: list[tuple[str, int, str]] = []
    for b in REQUIRED_BROWSERS:
        oc = browsers_summary[b].get("outputComparison")
        if isinstance(oc, dict) and _is_pos_int(oc.get("windowsBytes")) and _is_sha256(oc.get("windowsSha256")):
            api_refs.append((b, oc["windowsBytes"], oc["windowsSha256"].upper()))
    if len(api_refs) >= 2:
        ref_b, ref_bytes, ref_sha = api_refs[0]
        for b, bb, bs in api_refs[1:]:
            if bb != ref_bytes or bs != ref_sha:
                errs.append(f"API expected Windows output mismatch between {ref_b} and {b}")

    ui_refs: list[tuple[str, int, str]] = []
    for b in CHROMIUM_REQUIRED_BROWSERS:
        uc = browsers_summary[b].get("uiInputComparison")
        if isinstance(uc, dict) and _is_pos_int(uc.get("windowsBytes")) and _is_sha256(uc.get("windowsSha256")):
            ui_refs.append((b, uc["windowsBytes"], uc["windowsSha256"].upper()))
    if len(ui_refs) >= 2:
        ref_b, ref_bytes, ref_sha = ui_refs[0]
        for b, bb, bs in ui_refs[1:]:
            if bb != ref_bytes or bs != ref_sha:
                errs.append(f"UI expected Windows output mismatch between {ref_b} and {b}")

    return browsers_summary, errs


def verify_publish_dir_and_sums(pub_dir: Path, expected_hashed_files: tuple[str, ...]) -> list[str]:
    errs: list[str] = []
    if pub_dir.is_symlink():
        return ["publish directory must not be a symlink"]
    if not pub_dir.exists() or not pub_dir.is_dir():
        return ["publish directory missing or not a directory"]

    expected_hashed_set = set(expected_hashed_files)
    allowed_set = expected_hashed_set | {SUMS_FILENAME}
    actual_regular_files: set[str] = set()

    for entry in os.scandir(pub_dir):
        name = entry.name
        if entry.is_symlink():
            errs.append(f"symlink rejected in publish directory: {name}")
            continue
        if entry.is_dir(follow_symlinks=False):
            errs.append(f"unexpected subdirectory in publish directory: {name}")
            continue
        if not entry.is_file(follow_symlinks=False):
            errs.append(f"non-regular entry in publish directory: {name}")
            continue
        if name not in allowed_set:
            errs.append(f"unlisted file in publish directory: {name}")
            continue
        actual_regular_files.add(name)

    for missing in sorted(allowed_set - actual_regular_files):
        errs.append(f"missing required publish file: {missing}")

    sums_path = pub_dir / SUMS_FILENAME
    if SUMS_FILENAME in actual_regular_files:
        raw_sums, read_err = _read_regular_file_text(sums_path)
        if read_err or raw_sums is None:
            errs.append(read_err or "failed to read SHA256SUMS.txt")
        elif "\x00" in raw_sums or not raw_sums.strip():
            errs.append("SHA256SUMS.txt is empty or invalid")
        else:
            errs.extend(check_public_privacy(raw_sums, SUMS_FILENAME))
            lines = raw_sums.splitlines()
            seen_names: set[str] = set()
            for idx, line in enumerate(lines, start=1):
                if not line:
                    errs.append(f"SHA256SUMS.txt contains blank line at line {idx}")
                    continue
                m = SUMS_LINE_RE.fullmatch(line)
                if not m:
                    errs.append(f"malformed SHA256SUMS.txt line {idx}")
                    continue
                expected_hash, fname = m.group(1).upper(), m.group(2)
                if fname == SUMS_FILENAME:
                    errs.append("SHA256SUMS.txt must not self-hash")
                    continue
                if (
                    Path(fname).is_absolute()
                    or os.path.isabs(fname)
                    or WINDOWS_ABS_PREFIX_RE.match(fname)
                    or "/" in fname
                    or "\\" in fname
                    or fname in (".", "..")
                    or ".." in fname
                    or Path(fname).name != fname
                ):
                    errs.append(f"unsafe filename in SHA256SUMS.txt line {idx}")
                    continue
                if fname in seen_names:
                    errs.append(f"duplicate SHA256SUMS.txt entry: {fname}")
                    continue
                if fname not in expected_hashed_set:
                    errs.append(f"unlisted SHA256SUMS.txt entry: {fname}")
                    continue
                seen_names.add(fname)
                target = pub_dir / fname
                if fname in actual_regular_files and not target.is_symlink() and target.is_file():
                    actual_hash = sha256_upper(target)
                    if actual_hash != expected_hash:
                        errs.append(f"SHA-256 mismatch for {fname}")

            for missing_sum in sorted(expected_hashed_set - seen_names):
                errs.append(f"missing SHA256SUMS.txt entry: {missing_sum}")

    for fname in sorted(expected_hashed_set & actual_regular_files):
        text, read_err = _read_regular_file_text(pub_dir / fname)
        if read_err or text is None:
            errs.append(read_err or f"failed to read {fname}")
        else:
            errs.extend(check_public_privacy(text, fname))

    return errs


def _expected_summary_metadata() -> tuple[list[str], dict[str, int]]:
    return (
        list(REQUIRED_BROWSERS),
        {b: len(REQUIRED_CHECK_IDS_BY_BROWSER[b]) for b in REQUIRED_BROWSERS},
    )


def _validate_exact_check_counts(label: str, actual: Any, expected: dict[str, int]) -> list[str]:
    if not isinstance(actual, dict):
        return [f"{label}: checkCounts must be an object"]
    if set(actual.keys()) != set(VALID_CHECK_STATUSES):
        return [f"{label}: checkCounts keys mismatch ({sorted(actual.keys())})"]
    errs: list[str] = []
    for k in VALID_CHECK_STATUSES:
        v = actual.get(k)
        if not _is_exact_int(v):
            errs.append(f"{label}: checkCounts.{k} must be int (got {type(v).__name__})")
        elif v != expected[k]:
            errs.append(f"{label}: checkCounts.{k}={v} contradicts re-validated count {expected[k]}")
    return errs


def _validate_exact_comparison_block(
    label: str,
    actual: Any,
    expected: dict[str, Any] | None,
    *,
    required: bool,
) -> list[str]:
    if expected is None:
        if required:
            return [f"{label}: missing required comparison block"]
        if actual is not None:
            return [f"{label}: expected null comparison block, got {type(actual).__name__}"]
        return []
    if not isinstance(actual, dict):
        return [f"{label}: missing or non-object comparison block"]
    exp_keys = {"windowsBytes", "webBytes", "windowsSha256", "webSha256", "byteIdentical"}
    if set(actual.keys()) != exp_keys:
        return [f"{label}: comparison block keys mismatch ({sorted(actual.keys())})"]
    errs: list[str] = []
    wb = actual.get("windowsBytes")
    if not _is_pos_int(wb):
        errs.append(f"{label}: windowsBytes must be positive int (got {type(wb).__name__})")
    elif wb != expected["windowsBytes"]:
        errs.append(f"{label}: windowsBytes={wb} contradicts re-validated {expected['windowsBytes']}")
    xb = actual.get("webBytes")
    if not _is_pos_int(xb):
        errs.append(f"{label}: webBytes must be positive int (got {type(xb).__name__})")
    elif xb != expected["webBytes"]:
        errs.append(f"{label}: webBytes={xb} contradicts re-validated {expected['webBytes']}")
    ws = actual.get("windowsSha256")
    if not _is_sha256(ws):
        errs.append(f"{label}: windowsSha256 must be 64-hex string")
    elif ws.upper() != expected["windowsSha256"].upper():
        errs.append(f"{label}: windowsSha256 contradicts re-validated report")
    xs = actual.get("webSha256")
    if not _is_sha256(xs):
        errs.append(f"{label}: webSha256 must be 64-hex string")
    elif xs.upper() != expected["webSha256"].upper():
        errs.append(f"{label}: webSha256 contradicts re-validated report")
    ident = actual.get("byteIdentical")
    if type(ident) is not bool:
        errs.append(f"{label}: byteIdentical must be bool (got {type(ident).__name__})")
    elif ident is not expected["byteIdentical"]:
        errs.append(f"{label}: byteIdentical={ident} contradicts re-validated {expected['byteIdentical']}")
    return errs


def _validate_summary_against_revalidated(
    summary: dict[str, Any],
    reval_browsers: dict[str, dict[str, Any]],
    expected_commit_sha: str,
    expected_env_label: str,
) -> list[str]:
    errors: list[str] = []
    exp_req_browsers, exp_req_counts = _expected_summary_metadata()

    sv = summary.get("schemaVersion")
    if not _is_exact_int(sv) or sv not in SUPPORTED_SCHEMA_VERSIONS:
        errors.append(f"summary unsupported schemaVersion ({sv!r})")
    if not isinstance(summary.get("commitSha"), str) or summary.get("commitSha") != expected_commit_sha:
        errors.append(
            f"summary commitSha mismatch (got={summary.get('commitSha')!r}, expected={expected_commit_sha!r})"
        )
    if (
        not isinstance(summary.get("executionEnvironment"), str)
        or summary.get("executionEnvironment") != expected_env_label
    ):
        errors.append(
            f"summary executionEnvironment mismatch (got={summary.get('executionEnvironment')!r}, expected={expected_env_label!r})"
        )
    if not isinstance(summary.get("buildOutcome"), str) or summary.get("buildOutcome") != "success":
        errors.append(f"summary buildOutcome is not success ({summary.get('buildOutcome')!r})")
    ce = summary.get("chromiumExitCode")
    if not _is_exact_int(ce) or ce != 0:
        errors.append(f"summary chromiumExitCode is not int 0 ({ce!r})")
    fe = summary.get("firefoxExitCode")
    if not _is_exact_int(fe) or fe != 0:
        errors.append(f"summary firefoxExitCode is not int 0 ({fe!r})")
    if not isinstance(summary.get("artifactLayout"), str) or summary.get("artifactLayout") != "normal":
        errors.append(f"summary artifactLayout is not normal ({summary.get('artifactLayout')!r})")
    ehf = summary.get("expectedHashedFiles")
    if (
        not isinstance(ehf, list)
        or any(not isinstance(x, str) for x in ehf)
        or ehf != list(HASHED_PUBLIC_FILES_NORMAL)
    ):
        errors.append("summary expectedHashedFiles does not match normal allowlist")
    op = summary.get("overallPassed")
    if type(op) is not bool or op is not True:
        errors.append(
            f"overallPassed is not bool true (got={op!r}, overallStatus={summary.get('overallStatus')}, "
            f"chromiumExit={ce}, firefoxExit={fe})"
        )
    if not isinstance(summary.get("overallStatus"), str) or summary.get("overallStatus") != "PASS":
        errors.append(f"summary overallStatus is not PASS ({summary.get('overallStatus')!r})")
    ie = summary.get("integrityErrors")
    if not isinstance(ie, list) or any(not isinstance(x, str) for x in ie) or len(ie) != 0:
        errors.append(f"summary integrityErrors invalid or non-empty: {ie!r}")

    # AUD-105: top-level requiredBrowsers and requiredCheckCountsByBrowser.
    if "requiredBrowsers" not in summary:
        errors.append("summary missing requiredBrowsers")
    else:
        rb_list = summary.get("requiredBrowsers")
        if not isinstance(rb_list, list) or any(not isinstance(x, str) for x in rb_list):
            errors.append(f"summary requiredBrowsers must be array of strings ({rb_list!r})")
        elif len(rb_list) != len(set(rb_list)):
            errors.append(f"summary requiredBrowsers contains duplicates ({rb_list!r})")
        elif rb_list != exp_req_browsers:
            errors.append(
                f"summary requiredBrowsers mismatch (got={rb_list!r}, expected={exp_req_browsers!r})"
            )

    if "requiredCheckCountsByBrowser" not in summary:
        errors.append("summary missing requiredCheckCountsByBrowser")
    else:
        rcc = summary.get("requiredCheckCountsByBrowser")
        if not isinstance(rcc, dict):
            errors.append(f"summary requiredCheckCountsByBrowser must be object ({rcc!r})")
        elif set(rcc.keys()) != set(exp_req_counts.keys()):
            errors.append(
                f"summary requiredCheckCountsByBrowser keys mismatch (got={sorted(rcc.keys())}, expected={sorted(exp_req_counts.keys())})"
            )
        else:
            for b, exp_cnt in exp_req_counts.items():
                got_cnt = rcc.get(b)
                if not _is_exact_int(got_cnt):
                    errors.append(
                        f"summary requiredCheckCountsByBrowser.{b} must be int (got {type(got_cnt).__name__})"
                    )
                elif got_cnt != exp_cnt:
                    errors.append(
                        f"summary requiredCheckCountsByBrowser.{b}={got_cnt} contradicts expected {exp_cnt}"
                    )

    # AUD-105: per-browser strict type & value reconciliation.
    sum_browsers = summary.get("browsers")
    if not isinstance(sum_browsers, dict) or set(sum_browsers.keys()) != set(REQUIRED_BROWSERS):
        errors.append("summary.browsers missing or contains unexpected browser keys")
        return errors

    for b in REQUIRED_BROWSERS:
        sb = sum_browsers[b]
        rb = reval_browsers[b]
        if not isinstance(sb, dict):
            errors.append(f"summary.browsers.{b} must be an object")
            continue
        if not isinstance(sb.get("browser"), str) or sb.get("browser") != b:
            errors.append(f"summary.browsers.{b}.browser mismatch (got={sb.get('browser')!r}, expected={b!r})")
        if not isinstance(sb.get("overallStatus"), str) or sb.get("overallStatus") != rb["overallStatus"]:
            errors.append(
                f"summary.browsers.{b}.overallStatus mismatch (got={sb.get('overallStatus')!r}, expected={rb['overallStatus']!r})"
            )
        sb_passed = sb.get("checksPassed")
        if type(sb_passed) is not bool:
            errors.append(
                f"summary.browsers.{b}.checksPassed must be bool (got {type(sb_passed).__name__})"
            )
        elif sb_passed is not rb["checksPassed"]:
            errors.append(
                f"summary.browsers.{b}.checksPassed={sb_passed!r} contradicts re-validated {rb['checksPassed']!r}"
            )
        errors.extend(
            _validate_exact_check_counts(
                f"summary.browsers.{b}.checkCounts", sb.get("checkCounts"), rb["checkCounts"]
            )
        )
        sb_exit = sb.get("exitCode")
        if not _is_exact_int(sb_exit):
            errors.append(
                f"summary.browsers.{b}.exitCode must be int (got {type(sb_exit).__name__})"
            )
        elif sb_exit != rb["exitCode"]:
            errors.append(
                f"summary.browsers.{b}.exitCode={sb_exit} contradicts re-validated {rb['exitCode']}"
            )
        if "integrityErrors" not in sb:
            errors.append(f"summary.browsers.{b} missing integrityErrors")
        else:
            sb_ie = sb.get("integrityErrors")
            if not isinstance(sb_ie, list) or any(not isinstance(x, str) for x in sb_ie):
                errors.append(f"summary.browsers.{b}.integrityErrors must be array of strings")
            elif sb_ie != rb["integrityErrors"]:
                errors.append(
                    f"summary.browsers.{b}.integrityErrors contradicts re-validated report ({sb_ie!r})"
                )
        errors.extend(
            _validate_exact_comparison_block(
                f"summary.browsers.{b}.outputComparison",
                sb.get("outputComparison"),
                rb["outputComparison"],
                required=True,
            )
        )
        if b in CHROMIUM_REQUIRED_BROWSERS:
            errors.extend(
                _validate_exact_comparison_block(
                    f"summary.browsers.{b}.uiInputComparison",
                    sb.get("uiInputComparison"),
                    rb["uiInputComparison"],
                    required=True,
                )
            )
        else:
            errors.extend(
                _validate_exact_comparison_block(
                    f"summary.browsers.{b}.uiInputComparison",
                    sb.get("uiInputComparison"),
                    None,
                    required=False,
                )
            )
        if rb["overallStatus"] != "PASS" or rb["checksPassed"] is not True:
            errors.append(f"required browser '{b}' did not pass re-validation")

    return errors


def package_audit(
    pub_dir: Path,
    commit_sha: str,
    env_label: str,
    build_outcome: str,
    chromium_exit: int,
    firefox_exit: int,
    *,
    raw_dir: Path | None = None,
) -> tuple[dict[str, Any], list[str]]:
    if not _is_nonempty_str(commit_sha):
        return {}, ["commit_sha must be a non-empty string"]
    if not _is_nonempty_str(env_label):
        return {}, ["env_label must be a non-empty string"]
    if pub_dir.is_symlink():
        return {}, ["publish directory must not be a symlink"]
    if raw_dir is not None and raw_dir.is_symlink():
        return {}, ["raw directory must not be a symlink"]

    src_dir = raw_dir if raw_dir is not None else pub_dir
    chrom_text, chrom_err = _read_regular_file_text(src_dir / "browser-audit-report.json")
    ff_text, ff_err = _read_regular_file_text(src_dir / "firefox-audit-report.json")
    manifest_text, manifest_err = _read_regular_file_text(src_dir / "fixture_manifest.json")

    if chrom_err or ff_err or manifest_err:
        violations = [e for e in (chrom_err, ff_err, manifest_err) if e]
        clean_errs = _clean_directory_contents(pub_dir)
        violations.extend(clean_errs)
        return {}, violations

    chrom_data = _parse_json_dict(chrom_text)
    if chrom_data is None:
        reason = (
            f"Wasm build did not succeed (buildOutcome={build_outcome})"
            if build_outcome != "success"
            else f"Chromium report missing or invalid JSON (exitCode={chromium_exit})"
        )
        chrom_data = synthesize_chromium_fallback(
            commit_sha, env_label, build_outcome, chromium_exit, reason
        )
        chrom_out_text = json.dumps(chrom_data, ensure_ascii=False, indent=2) + "\n"
    else:
        chrom_out_text = chrom_text if chrom_text is not None else ""

    ff_data = _parse_json_dict(ff_text)
    if ff_data is None:
        reason = (
            f"Wasm build did not succeed (buildOutcome={build_outcome})"
            if build_outcome != "success"
            else f"Firefox report missing or invalid JSON (exitCode={firefox_exit})"
        )
        ff_data = synthesize_firefox_fallback(
            commit_sha, env_label, build_outcome, firefox_exit, reason
        )
        ff_out_text = json.dumps(ff_data, ensure_ascii=False, indent=2) + "\n"
    else:
        ff_out_text = ff_text if ff_text is not None else ""

    manifest_data = _parse_json_dict(manifest_text) if manifest_text is not None else None
    browsers_summary, integrity_errors = _validate_reports(
        chrom_data,
        ff_data,
        manifest_data,
        commit_sha,
        env_label,
        build_outcome,
        chromium_exit,
        firefox_exit,
    )

    if manifest_text is not None:
        expected_hashed = HASHED_PUBLIC_FILES_NORMAL
        artifact_layout = "normal" if build_outcome == "success" else "build-failure-with-manifest"
    else:
        expected_hashed = HASHED_PUBLIC_FILES_BUILD_FAILED
        artifact_layout = (
            "missing-manifest-error" if build_outcome == "success" else "build-failure-partial"
        )

    overall_passed = (
        build_outcome == "success"
        and artifact_layout == "normal"
        and chromium_exit == 0
        and firefox_exit == 0
        and len(integrity_errors) == 0
        and all(
            browsers_summary[b]["overallStatus"] == "PASS"
            and browsers_summary[b]["checksPassed"] is True
            and browsers_summary[b]["checkCounts"]["PASS"] == len(REQUIRED_CHECK_IDS_BY_BROWSER[b])
            and browsers_summary[b]["checkCounts"]["FAIL"] == 0
            and browsers_summary[b]["checkCounts"]["BLOCKED"] == 0
            and browsers_summary[b]["checkCounts"]["SKIPPED"] == 0
            for b in REQUIRED_BROWSERS
        )
    )

    if overall_passed:
        overall_status = "PASS"
    elif (
        any(browsers_summary[b]["overallStatus"] == "FAIL" for b in REQUIRED_BROWSERS)
        or build_outcome != "success"
        or chromium_exit not in (0, -1)
        or firefox_exit not in (0, -1)
        or len(integrity_errors) > 0
    ):
        overall_status = "FAIL"
    else:
        overall_status = "BLOCKED"

    req_browsers_list, req_check_counts_map = _expected_summary_metadata()
    summary: dict[str, Any] = {
        "schemaVersion": 2,
        "commitSha": commit_sha,
        "executionEnvironment": env_label,
        "buildOutcome": build_outcome,
        "chromiumExitCode": chromium_exit,
        "firefoxExitCode": firefox_exit,
        "requiredBrowsers": req_browsers_list,
        "requiredCheckCountsByBrowser": req_check_counts_map,
        "artifactLayout": artifact_layout,
        "expectedHashedFiles": list(expected_hashed),
        "overallPassed": overall_passed,
        "overallStatus": overall_status,
        "integrityErrors": list(integrity_errors),
        "browsers": browsers_summary,
    }
    summary_text = json.dumps(summary, ensure_ascii=False, indent=2) + "\n"

    publish_texts: dict[str, str] = {
        "browser-audit-report.json": chrom_out_text,
        "firefox-audit-report.json": ff_out_text,
        "wasm-verification-summary.json": summary_text,
    }
    if manifest_text is not None:
        publish_texts["fixture_manifest.json"] = manifest_text

    # Privacy check across ALL publishable files BEFORE writing to clean pub_dir.
    violations: list[str] = []
    for name in sorted(publish_texts.keys()):
        violations.extend(check_public_privacy(publish_texts[name], name))

    if violations:
        _clean_directory_contents(pub_dir)
        return summary, violations

    publish_bytes = {name: txt.encode("utf-8") for name, txt in publish_texts.items()}
    hash_lines = [
        f"{sha256_bytes_upper(publish_bytes[name])}  {name}" for name in sorted(expected_hashed)
    ]
    sums_text = "\n".join(hash_lines) + "\n"
    sums_violations = check_public_privacy(sums_text, SUMS_FILENAME)
    if sums_violations:
        _clean_directory_contents(pub_dir)
        return summary, sums_violations

    clean_errs = _clean_directory_contents(pub_dir)
    if clean_errs:
        return summary, clean_errs

    for name in sorted(expected_hashed):
        (pub_dir / name).write_bytes(publish_bytes[name])
    (pub_dir / SUMS_FILENAME).write_text(sums_text, encoding="utf-8", newline="\n")

    self_verify_errs = verify_publish_dir_and_sums(pub_dir, expected_hashed)
    if self_verify_errs:
        _clean_directory_contents(pub_dir)
        return summary, self_verify_errs

    return summary, []


def enforce_audit(
    pub_dir: Path,
    expected_commit_sha: str,
    expected_env_label: str,
) -> tuple[bool, list[str]]:
    errors: list[str] = []
    if not _is_nonempty_str(expected_commit_sha):
        return False, ["expected commitSha must be a non-empty string"]
    if not _is_nonempty_str(expected_env_label):
        return False, ["expected executionEnvironment must be a non-empty string"]

    # Enforce exact 5-file normal publish layout, strict SHA256SUMS.txt, no symlinks/subdirs/extras, and privacy.
    errors.extend(verify_publish_dir_and_sums(pub_dir, HASHED_PUBLIC_FILES_NORMAL))
    if errors:
        return False, errors

    loaded: dict[str, dict[str, Any]] = {}
    for fname in HASHED_PUBLIC_FILES_NORMAL:
        txt, rerr = _read_regular_file_text(pub_dir / fname)
        if rerr or txt is None:
            errors.append(rerr or f"missing {fname}")
            continue
        parsed = _parse_json_dict(txt)
        if parsed is None:
            errors.append(f"{fname} is invalid JSON object")
            continue
        loaded[fname] = parsed

    if len(loaded) != len(HASHED_PUBLIC_FILES_NORMAL):
        return False, errors

    summary = loaded["wasm-verification-summary.json"]
    chrom_data = loaded["browser-audit-report.json"]
    ff_data = loaded["firefox-audit-report.json"]
    manifest_data = loaded["fixture_manifest.json"]

    # Re-validate raw reports independently against caller-supplied expectations.
    reval_browsers, reval_errs = _validate_reports(
        chrom_data,
        ff_data,
        manifest_data,
        expected_commit_sha,
        expected_env_label,
        "success",
        0,
        0,
    )
    errors.extend(reval_errs)
    errors.extend(
        _validate_summary_against_revalidated(
            summary, reval_browsers, expected_commit_sha, expected_env_label
        )
    )

    return len(errors) == 0, errors


def _mk_manifest(
    api_bytes: int = 1234,
    api_sha: str | None = None,
    ui_bytes: int = 1200,
    ui_sha: str | None = None,
) -> dict[str, Any]:
    return {
        "generator": "synthetic-selftest",
        "synthetic_in": {"bytes": 1000, "sha256": "1" * 64},
        "windows_expected": {"bytes": api_bytes, "sha256": (api_sha or "A" * 64).upper()},
        "windows_ui_reading_expected": {"bytes": ui_bytes, "sha256": (ui_sha or "B" * 64).upper()},
        "synthetic_icon_png": {"bytes": 2000, "sha256": "2" * 64},
    }


def _mk_passing_browser_entry(
    name: str,
    *,
    api_bytes: int = 1234,
    api_sha: str = "A" * 64,
    ui_bytes: int = 1200,
    ui_sha: str = "B" * 64,
) -> dict[str, Any]:
    ids = REQUIRED_CHECK_IDS_BY_BROWSER[name]
    checks: list[dict[str, Any]] = []
    for cid in ids:
        if cid == "nr08_windows_byte_parity":
            checks.append(
                {
                    "id": cid,
                    "status": "PASS",
                    "actual": {"bytes": api_bytes, "sha256": api_sha},
                    "expected": {"bytes": api_bytes, "sha256": api_sha},
                    "detail": None,
                }
            )
        elif cid == "ui_input_name_reading_roundtrip":
            checks.append(
                {
                    "id": cid,
                    "status": "PASS",
                    "actual": {
                        "bytes": ui_bytes,
                        "sha256": ui_sha,
                        "nameReading": "test",
                        "byteIdentical": True,
                    },
                    "expected": {"bytes": ui_bytes, "sha256": ui_sha, "nameReading": "test"},
                    "detail": None,
                }
            )
        else:
            checks.append(
                {"id": cid, "status": "PASS", "actual": True, "expected": True, "detail": None}
            )

    entry: dict[str, Any] = {
        "browser": name,
        "browserVersion": f"{name} 1.0",
        "overallStatus": "PASS",
        "checksPassed": True,
        "checkCounts": {"PASS": len(ids), "FAIL": 0, "BLOCKED": 0, "SKIPPED": 0},
        "checks": checks,
        "failures": [],
        "bootFailure": None,
        "bootDiagnostics": {
            "stage": "ready",
            "timingsMs": {"totalBootMs": 500},
            "selectedBackendPref": "auto",
        },
        "unexecutedReason": None,
    }
    if name in CHROMIUM_REQUIRED_BROWSERS:
        entry["apiMode"] = {
            "windowsExpectedBytes": api_bytes,
            "exportedBytes": api_bytes,
            "windowsExpectedSha256": api_sha,
            "exportedSha256": api_sha,
            "byteIdenticalToWindows": True,
        }
        entry["uiInputMode"] = {
            "windowsExpectedBytes": ui_bytes,
            "exportedBytes": ui_bytes,
            "windowsExpectedSha256": ui_sha,
            "exportedSha256": ui_sha,
            "byteIdenticalToWindows": True,
        }
    else:
        entry["outputComparison"] = {
            "windowsBytes": api_bytes,
            "webBytes": api_bytes,
            "windowsSha256": api_sha,
            "webSha256": api_sha,
            "byteIdentical": True,
        }
    return entry


def _mk_passing_bundle(
    sha: str = "a" * 40,
    env_label: str = "selftest",
) -> tuple[dict[str, Any], dict[str, Any], dict[str, Any]]:
    manifest = _mk_manifest()
    chrom = {
        "schemaVersion": 2,
        "commitSha": sha,
        "executionEnvironment": env_label,
        "requiredBrowsers": ["chrome", "edge"],
        "overallStatus": "PASS",
        "checksPassed": True,
        "failures": [],
        "fixtureManifest": manifest,
        "results": [_mk_passing_browser_entry("chrome"), _mk_passing_browser_entry("edge")],
    }
    ff = _mk_passing_browser_entry("firefox")
    ff["schemaVersion"] = 2
    ff["commitSha"] = sha
    ff["executionEnvironment"] = env_label
    return chrom, ff, manifest


def _write_raw(raw_dir: Path, chrom: dict[str, Any], ff: dict[str, Any], manifest: dict[str, Any] | None) -> None:
    raw_dir.mkdir(parents=True, exist_ok=True)
    (raw_dir / "browser-audit-report.json").write_text(json.dumps(chrom), encoding="utf-8")
    (raw_dir / "firefox-audit-report.json").write_text(json.dumps(ff), encoding="utf-8")
    if manifest is not None:
        (raw_dir / "fixture_manifest.json").write_text(json.dumps(manifest), encoding="utf-8")


def run_self_test() -> int:
    sha = "0123456789abcdef0123456789abcdef01234567"
    env_label = "selftest-env"
    baseline_passed = 0
    aud102_passed = 0
    aud103_passed = 0

    with tempfile.TemporaryDirectory(prefix="package-wasm-audit-selftest-") as tmp:
        td = Path(tmp)

        # ---- Baseline 5 cases (AUD-100 preserved) ----
        # B1. All 3 passing -> package OK, enforce OK, exact 5 files
        r1, d1 = td / "b1_raw", td / "b1_pub"
        _write_raw(r1, *_mk_passing_bundle(sha, env_label))
        s1, v1 = package_audit(d1, sha, env_label, "success", 0, 0, raw_dir=r1)
        ok1, e1 = enforce_audit(d1, sha, env_label)
        assert not v1 and s1["overallPassed"] and ok1 and len(list(d1.iterdir())) == 5, f"b1: {v1} {s1} {e1}"
        baseline_passed += 1

        # B2. Missing reports synthesize fallbacks & enforce fails while keeping files
        d2 = td / "b2_pub"
        s2, v2 = package_audit(d2, sha, env_label, "success", 1, 1)
        ok2, _ = enforce_audit(d2, sha, env_label)
        assert not v2 and not s2["overallPassed"] and not ok2 and (d2 / SUMS_FILENAME).is_file(), "b2 failed"
        baseline_passed += 1

        # B3. Partial failure keeps Chrome/Edge PASS and fails enforce
        r3, d3 = td / "b3_raw", td / "b3_pub"
        c3, f3, m3 = _mk_passing_bundle(sha, env_label)
        f3["overallStatus"] = "FAIL"
        f3["checksPassed"] = False
        f3["checks"][0]["status"] = "FAIL"
        f3["checkCounts"]["PASS"] -= 1
        f3["checkCounts"]["FAIL"] = 1
        f3["failures"] = ["gpui_boot_and_canvas: simulated fail"]
        _write_raw(r3, c3, f3, m3)
        s3, v3 = package_audit(d3, sha, env_label, "success", 0, 1, raw_dir=r3)
        ok3, _ = enforce_audit(d3, sha, env_label)
        assert (
            not v3
            and not s3["overallPassed"]
            and not ok3
            and s3["browsers"]["chrome"]["overallStatus"] == "PASS"
            and s3["browsers"]["firefox"]["overallStatus"] == "FAIL"
        ), "b3 failed"
        baseline_passed += 1

        # B4. Privacy leak rejected (and pub_dir left clean)
        r4, d4 = td / "b4_raw", td / "b4_pub"
        c4, f4, m4 = _mk_passing_bundle(sha, env_label)
        f4["unexecutedReason"] = "C:\\Users\\alice\\secret.html"
        _write_raw(r4, c4, f4, m4)
        _, v4 = package_audit(d4, sha, env_label, "success", 0, 0, raw_dir=r4)
        assert v4 and len(list(d4.iterdir())) == 0, "b4 failed"
        baseline_passed += 1

        # B5. Tampered hashed file detected by enforce
        (d1 / "firefox-audit-report.json").write_text("{}\n", encoding="utf-8")
        ok5, e5 = enforce_audit(d1, sha, env_label)
        assert not ok5 and any("SHA-256 mismatch" in x for x in e5), f"b5 failed: {e5}"
        baseline_passed += 1

        # ---- AUD-102 cases (16 independent cases) ----
        def expect_102_rejected(name: str, mut_fn: Any, *, exp_sha: str = sha, exp_env: str = env_label, build_outcome: str = "success") -> None:
            nonlocal aud102_passed
            rr, dd = td / f"102_{name}_r", td / f"102_{name}_p"
            cb, fb, mb = _mk_passing_bundle(sha, env_label)
            mb_out = mut_fn(cb, fb, mb)
            _write_raw(rr, cb, fb, mb if mb_out is None else mb_out)
            if mb_out is False:
                (rr / "fixture_manifest.json").unlink(missing_ok=True)
            sm, vl = package_audit(dd, exp_sha, exp_env, build_outcome, 0, 0, raw_dir=rr)
            ok, er = enforce_audit(dd, exp_sha, exp_env)
            assert not vl and not sm["overallPassed"] and not ok and er, f"AUD-102 {name} NOT rejected: s={sm['overallPassed']} ok={ok}"
            aud102_passed += 1

        expect_102_rejected("empty_checks", lambda c, f, m: f.__setitem__("checks", []))
        expect_102_rejected("missing_svg_rejection", lambda c, f, m: f.__setitem__("checks", [x for x in f["checks"] if x["id"] != "svg_rejection"]))
        expect_102_rejected("dup_id_same_count", lambda c, f, m: f.__setitem__("checks", [f["checks"][0]] + [x for x in f["checks"] if x["id"] != "svg_rejection"]))
        expect_102_rejected("unknown_status", lambda c, f, m: f["checks"][0].__setitem__("status", "OK"))
        expect_102_rejected("bad_check_count_type", lambda c, f, m: f["checkCounts"].__setitem__("PASS", True))
        expect_102_rejected("check_counts_contradiction", lambda c, f, m: f["checkCounts"].__setitem__("PASS", 15))
        expect_102_rejected("skipped_cannot_pass", lambda c, f, m: f["checks"][0].__setitem__("status", "SKIPPED"))
        expect_102_rejected("missing_browser_entry", lambda c, f, m: c.__setitem__("results", [c["results"][0]]))
        expect_102_rejected("dup_browser_entry", lambda c, f, m: c.__setitem__("results", [c["results"][0], c["results"][0]]))
        expect_102_rejected("unsupported_schema", lambda c, f, m: f.__setitem__("schemaVersion", 1))
        expect_102_rejected("env_mismatch", lambda c, f, m: f.__setitem__("executionEnvironment", "other-env"))
        expect_102_rejected("commit_sha_ff_mismatch", lambda c, f, m: f.__setitem__("commitSha", "f" * 40))
        expect_102_rejected("commit_sha_both_wrong", lambda c, f, m: (c.__setitem__("commitSha", "f" * 40), f.__setitem__("commitSha", "f" * 40)))
        expect_102_rejected("api_parity_contradiction", lambda c, f, m: f["outputComparison"].__setitem__("webBytes", 9999))
        expect_102_rejected("ui_parity_contradiction", lambda c, f, m: c["results"][0]["uiInputMode"].__setitem__("exportedSha256", "C" * 64))
        expect_102_rejected("missing_manifest_on_success", lambda c, f, m: False)

        # ---- AUD-103 cases (13 independent cases) ----
        def make_clean_pub(name: str) -> Path:
            rr, dd = td / f"103_{name}_r", td / f"103_{name}_p"
            _write_raw(rr, *_mk_passing_bundle(sha, env_label))
            sm, vl = package_audit(dd, sha, env_label, "success", 0, 0, raw_dir=rr)
            assert not vl and sm["overallPassed"], f"setup {name} failed: {vl}"
            return dd

        # 1. Empty SHA256SUMS.txt
        p = make_clean_pub("sums_empty")
        (p / SUMS_FILENAME).write_text("", encoding="utf-8")
        assert not enforce_audit(p, sha, env_label)[0]
        aud103_passed += 1

        # 2. Missing 1 line in SHA256SUMS.txt
        p = make_clean_pub("sums_missing_line")
        lines = (p / SUMS_FILENAME).read_text(encoding="utf-8").splitlines()
        (p / SUMS_FILENAME).write_text("\n".join(lines[:-1]) + "\n", encoding="utf-8")
        assert not enforce_audit(p, sha, env_label)[0]
        aud103_passed += 1

        # 3. Duplicate line in SHA256SUMS.txt
        p = make_clean_pub("sums_dup_line")
        lines = (p / SUMS_FILENAME).read_text(encoding="utf-8").splitlines()
        (p / SUMS_FILENAME).write_text("\n".join(lines + [lines[0]]) + "\n", encoding="utf-8")
        assert not enforce_audit(p, sha, env_label)[0]
        aud103_passed += 1

        # 4. Malformed hash in SHA256SUMS.txt
        p = make_clean_pub("sums_bad_hash")
        lines = (p / SUMS_FILENAME).read_text(encoding="utf-8").splitlines()
        (p / SUMS_FILENAME).write_text("\n".join(["ZZZZ" + lines[0][4:]] + lines[1:]) + "\n", encoding="utf-8")
        assert not enforce_audit(p, sha, env_label)[0]
        aud103_passed += 1

        # 5. Self-hash rejected
        p = make_clean_pub("sums_self_hash")
        lines = (p / SUMS_FILENAME).read_text(encoding="utf-8").splitlines()
        (p / SUMS_FILENAME).write_text("\n".join(lines + [f"{'0' * 64}  {SUMS_FILENAME}"]) + "\n", encoding="utf-8")
        assert not enforce_audit(p, sha, env_label)[0]
        aud103_passed += 1

        # 6. Unlisted filename in SHA256SUMS.txt
        p = make_clean_pub("sums_unlisted")
        lines = (p / SUMS_FILENAME).read_text(encoding="utf-8").splitlines()
        (p / SUMS_FILENAME).write_text("\n".join(lines + [f"{'0' * 64}  extra.json"]) + "\n", encoding="utf-8")
        assert not enforce_audit(p, sha, env_label)[0]
        aud103_passed += 1

        # 7. Absolute path & parent traversal in SHA256SUMS.txt
        p = make_clean_pub("sums_traversal")
        lines = (p / SUMS_FILENAME).read_text(encoding="utf-8").splitlines()
        (p / SUMS_FILENAME).write_text(
            "\n".join(lines + [f"{'0' * 64}  ../secret.txt", f"{'0' * 64}  C:/Windows/win.ini"]) + "\n",
            encoding="utf-8",
        )
        assert not enforce_audit(p, sha, env_label)[0]
        aud103_passed += 1

        # 8. Extra unlisted file in pub_dir after packaging
        p = make_clean_pub("extra_in_pub")
        (p / "extra.txt").write_text("unexpected\n", encoding="utf-8")
        assert not enforce_audit(p, sha, env_label)[0]
        aud103_passed += 1

        # 9. Extra unlisted file in raw_dir before packaging is excluded cleanly
        rr9, dd9 = td / "103_raw_extra_r", td / "103_raw_extra_p"
        _write_raw(rr9, *_mk_passing_bundle(sha, env_label))
        (rr9 / "debug.log").write_text("should not be published\n", encoding="utf-8")
        s9, v9 = package_audit(dd9, sha, env_label, "success", 0, 0, raw_dir=rr9)
        assert not v9 and s9["overallPassed"] and enforce_audit(dd9, sha, env_label)[0]
        assert sorted(f.name for f in dd9.iterdir()) == sorted((*HASHED_PUBLIC_FILES_NORMAL, SUMS_FILENAME))
        aud103_passed += 1

        # 10. Unexpected subdirectory in pub_dir
        p = make_clean_pub("subdir_in_pub")
        (p / "nested").mkdir()
        assert not enforce_audit(p, sha, env_label)[0]
        aud103_passed += 1

        # 11. Symlink in pub_dir rejected
        p = make_clean_pub("symlink_in_pub")
        target_file = td / "outside.txt"
        target_file.write_text("outside", encoding="utf-8")
        symlink_mode = "real"
        try:
            os.symlink(target_file, p / "link.txt")
            assert not enforce_audit(p, sha, env_label)[0]
        except OSError as exc:
            symlink_mode = f"mocked ({type(exc).__name__})"
            orig_scandir = os.scandir

            class _FakeDirEntry:
                def __init__(self, name: str) -> None:
                    self.name = name
                    self.path = str(p / name)

                def is_symlink(self) -> bool:
                    return True

                def is_dir(self, follow_symlinks: bool = False) -> bool:
                    return False

                def is_file(self, follow_symlinks: bool = False) -> bool:
                    return False

            class _FakeScan:
                def __enter__(self) -> list[Any]:
                    return list(orig_scandir(p)) + [_FakeDirEntry("link.txt")]

                def __exit__(self, *_: Any) -> None:
                    return None

                def __iter__(self) -> Any:
                    return iter(list(orig_scandir(p)) + [_FakeDirEntry("link.txt")])

            os.scandir = lambda path: _FakeScan() if Path(path) == p else orig_scandir(path)  # type: ignore[assignment]
            try:
                ok_sym, errs_sym = enforce_audit(p, sha, env_label)
                assert not ok_sym and any("symlink" in e for e in errs_sym), f"mock symlink failed: {errs_sym}"
            finally:
                os.scandir = orig_scandir
        aud103_passed += 1

        # 12. Build-failure partial evidence (4 files without fixture_manifest.json)
        rr12, dd12 = td / "103_build_fail_r", td / "103_build_fail_p"
        rr12.mkdir()
        s12, v12 = package_audit(dd12, sha, env_label, "failure", -1, -1, raw_dir=rr12)
        assert not v12 and not s12["overallPassed"] and s12["artifactLayout"] == "build-failure-partial"
        assert sorted(f.name for f in dd12.iterdir()) == sorted((*HASHED_PUBLIC_FILES_BUILD_FAILED, SUMS_FILENAME))
        assert not enforce_audit(dd12, sha, env_label)[0]
        aud103_passed += 1

        # 13. Privacy leak inside fixture_manifest.json leaves pub_dir clean
        rr13, dd13 = td / "103_manifest_leak_r", td / "103_manifest_leak_p"
        c13, f13, m13 = _mk_passing_bundle(sha, env_label)
        m13["generator"] = "D:\\a\\secret\\path\\gen.exe"
        _write_raw(rr13, c13, f13, m13)
        _, v13 = package_audit(dd13, sha, env_label, "success", 0, 0, raw_dir=rr13)
        assert v13 and len(list(dd13.iterdir())) == 0
        aud103_passed += 1

        # ---- AUD-105 cases (14 independent summary-only tamper + regenerated SHA256SUMS.txt) ----
        aud105_passed = 0

        def expect_105_rejected(name: str, mut_fn: Any, expected_substr: str) -> None:
            nonlocal aud105_passed
            rr, dd = td / f"105_{name}_r", td / f"105_{name}_p"
            _write_raw(rr, *_mk_passing_bundle(sha, env_label))
            sm, vl = package_audit(dd, sha, env_label, "success", 0, 0, raw_dir=rr)
            assert not vl and sm["overallPassed"], f"setup AUD-105 {name} failed: {vl}"
            sp = dd / "wasm-verification-summary.json"
            sum_obj = json.loads(sp.read_text(encoding="utf-8"))
            mut_fn(sum_obj)
            sp.write_text(json.dumps(sum_obj, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
            hash_lines = [f"{sha256_upper(dd / fn)}  {fn}" for fn in sorted(HASHED_PUBLIC_FILES_NORMAL)]
            (dd / SUMS_FILENAME).write_text("\n".join(hash_lines) + "\n", encoding="utf-8")
            ok, errs = enforce_audit(dd, sha, env_label)
            assert not ok, f"AUD-105 {name} NOT rejected"
            assert not any("SHA-256 mismatch" in e for e in errs), f"AUD-105 {name} fell back to hash mismatch: {errs}"
            assert any(expected_substr in e for e in errs), f"AUD-105 {name} missing '{expected_substr}' in {errs}"
            aud105_passed += 1

        expect_105_rejected("ff_web_bytes", lambda s: s["browsers"]["firefox"]["outputComparison"].__setitem__("webBytes", 1), "webBytes")
        expect_105_rejected("ff_req_check_count", lambda s: s["requiredCheckCountsByBrowser"].__setitem__("firefox", 0), "requiredCheckCountsByBrowser")
        expect_105_rejected("ff_exit_code", lambda s: s["browsers"]["firefox"].__setitem__("exitCode", 1), "exitCode")
        expect_105_rejected("checks_passed_int_1", lambda s: s["browsers"]["firefox"].__setitem__("checksPassed", 1), "checksPassed")
        expect_105_rejected("check_counts_bool", lambda s: s["browsers"]["firefox"]["checkCounts"].__setitem__("FAIL", False), "checkCounts")
        expect_105_rejected("required_browsers_missing", lambda s: s.__setitem__("requiredBrowsers", ["chrome", "edge"]), "requiredBrowsers")
        expect_105_rejected("required_browsers_duplicate", lambda s: s.__setitem__("requiredBrowsers", ["chrome", "edge", "firefox", "firefox"]), "requiredBrowsers")
        expect_105_rejected("req_check_counts_missing", lambda s: s.pop("requiredCheckCountsByBrowser", None), "requiredCheckCountsByBrowser")
        expect_105_rejected("chrom_api_sha", lambda s: s["browsers"]["chrome"]["outputComparison"].__setitem__("webSha256", "F" * 64), "chrome.outputComparison")
        expect_105_rejected("chrom_ui_sha", lambda s: s["browsers"]["chrome"]["uiInputComparison"].__setitem__("webSha256", "F" * 64), "chrome.uiInputComparison")
        expect_105_rejected("byte_identical_tamper", lambda s: s["browsers"]["firefox"]["outputComparison"].__setitem__("byteIdentical", False), "byteIdentical")
        expect_105_rejected("browser_integrity_errors", lambda s: s["browsers"]["firefox"].__setitem__("integrityErrors", ["injected"]), "integrityErrors")
        expect_105_rejected("missing_comparison_block", lambda s: s["browsers"]["chrome"].__setitem__("uiInputComparison", None), "uiInputComparison")
        expect_105_rejected("browser_id_mismatch", lambda s: s["browsers"]["firefox"].__setitem__("browser", "chrome"), "browser")

    print(
        f"PACKAGE_WASM_AUDIT_SELFTEST_OK "
        f"(baseline={baseline_passed}/5, aud102={aud102_passed}/16, aud103={aud103_passed}/13, aud105={aud105_passed}/14, symlink_test_mode={symlink_mode})"
    )
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Package, validate, privacy-check, and enforce Wasm audit artifacts (AUD-100 / AUD-102 / AUD-103)"
    )
    parser.add_argument("--raw-dir", type=Path, default=None, help="Raw staging directory (read-only allowlist copy)")
    parser.add_argument("--pub-dir", type=Path, help="Clean public audit output directory")
    parser.add_argument("--commit-sha", default=None, help="Expected full commit SHA (required unless --self-test)")
    parser.add_argument("--env-label", default=None, help="Expected executionEnvironment label (required unless --self-test)")
    parser.add_argument("--build-outcome", default="success")
    parser.add_argument("--chromium-exit", type=int, default=0)
    parser.add_argument("--firefox-exit", type=int, default=0)
    parser.add_argument("--enforce", action="store_true", help="Verify layout, hashes, metadata, and checks")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()
    if not args.pub_dir:
        parser.error("--pub-dir is required unless --self-test is set")
    if not _is_nonempty_str(args.commit_sha):
        parser.error("--commit-sha is required and must be non-empty")
    if not _is_nonempty_str(args.env_label):
        parser.error("--env-label is required and must be non-empty")

    if args.enforce:
        ok, errs = enforce_audit(args.pub_dir, args.commit_sha, args.env_label)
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
        raw_dir=args.raw_dir,
    )
    if violations:
        print("WASM_AUDIT_PRIVACY_FAILED:", file=sys.stderr)
        for v in violations:
            print("  -", v, file=sys.stderr)
        return 1
    print(
        f"WASM_AUDIT_PACKAGED_OK: overallStatus={summary['overallStatus']} "
        f"overallPassed={summary['overallPassed']} layout={summary['artifactLayout']} "
        f"chromiumExit={args.chromium_exit} firefoxExit={args.firefox_exit}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
