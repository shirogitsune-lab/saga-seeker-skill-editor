#!/usr/bin/env python3
"""Automated negative test suite + required-ID sync + workflow checker for AUD-99/100/101/102/103/104/105.

Clearly separates each negative test assertion's PASS from the inspected target's non-zero exit code,
and reports baseline 8-case counts separately from AUD-102/103/104/105 regression counts.

Baseline cases (AUD-99/100, preserved):
  1. expected_html_1byte_tamper (Firefox & Chrome -> exit 1, nr08_windows_byte_parity=FAIL)
  2. expected_html_missing (Firefox & Chrome -> exit 1, BLOCKED, never 0 B / false XSS)
  3. gpui_boot_failure (real headless Firefox with failing site -> exit 1, boot=FAIL, 3..16=BLOCKED)
  4. bidi_exception (mock WebSocket BiDi returning exceptionDetails -> exit 1, saved, no {})
  5. missing_eval_result (mock WebSocket BiDi returning undefined -> exit 1, crossOriginIsolated=BLOCKED)
  6. missing_browser_executable (missing Firefox & missing Chrome w/ default edge -> exit 1, BLOCKED)
  7. partial_browser_failure_preserves_evidence (self-contained synthetic bundle: Chrome/Edge PASS + FF FAIL)
  8. ci_failure_maintained_after_evidence_packaged (package_wasm_audit --enforce exits 1, keeps 5 files)

AUD-102/103 CLI regression cases (8 + 8 + 1 control)
AUD-104 regression cases (3 cases):
  - same-origin real Chromium + aligned Firefox failure integration test
  - mixed synthetic Chromium + real fixture_manifest.json rejected by AUD-102
  - unaligned Firefox commitSha/executionEnvironment rejected by AUD-102
AUD-105 CLI negative cases (14 cases):
  - mutate ONLY wasm-verification-summary.json + regenerate SHA256SUMS.txt (NO package_audit rerun)

Additional checks:
  - Required check ID sync check between JS verifiers and package_wasm_audit.py
  - Workflow trigger & structure check (rust-r0.yml manual-only; rust-product.yml uses --raw-dir/--pub-dir/--commit-sha/--env-label)

Usage:
  python scripts/test_wasm_audit_negative.py [--verify-dir <dir>] [--real-raw-dir <dir>]
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import json
import re
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import threading
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parent.parent
VERIFY_DIR = REPO_ROOT / "work" / "wasm-verify"
FF_SCRIPT = REPO_ROOT / "experiments" / "wasm-gpui" / "verify_firefox.mjs"
CHROM_SCRIPT = REPO_ROOT / "experiments" / "wasm-gpui" / "verify_browsers.mjs"
PACKAGER = REPO_ROOT / "scripts" / "package_wasm_audit.py"

sys.path.insert(0, str(REPO_ROOT / "scripts"))
import package_wasm_audit as pwa  # noqa: E402


class MockBidiServer:
    """Minimal pure-stdlib WebSocket BiDi mock server for exception / missing-result tests."""

    def __init__(self, mode: str) -> None:
        self.mode = mode  # "exception" or "undefined"
        self.sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        self.sock.bind(("127.0.0.1", 0))
        self.port = self.sock.getsockname()[1]
        self.sock.listen(1)
        self.thread = threading.Thread(target=self._serve, daemon=True)
        self._stop = False

    def start(self) -> str:
        self.thread.start()
        return f"ws://127.0.0.1:{self.port}/session"

    def close(self) -> None:
        self._stop = True
        try:
            self.sock.close()
        except OSError:
            pass

    def _recv_frame(self, conn: socket.socket) -> str | None:
        hdr = conn.recv(2)
        if len(hdr) < 2:
            return None
        opcode = hdr[0] & 0x0F
        if opcode == 0x8:
            return None
        masked = (hdr[1] & 0x80) != 0
        length = hdr[1] & 0x7F
        if length == 126:
            length = struct.unpack("!H", conn.recv(2))[0]
        elif length == 127:
            length = struct.unpack("!Q", conn.recv(8))[0]
        mask = conn.recv(4) if masked else b""
        data = b""
        while len(data) < length:
            chunk = conn.recv(length - len(data))
            if not chunk:
                return None
            data += chunk
        if masked:
            data = bytes(b ^ mask[i % 4] for i, b in enumerate(data))
        return data.decode("utf-8", errors="replace")

    def _send_text(self, conn: socket.socket, text: str) -> None:
        payload = text.encode("utf-8")
        n = len(payload)
        if n < 126:
            hdr = bytes([0x81, n])
        elif n < 65536:
            hdr = bytes([0x81, 126]) + struct.pack("!H", n)
        else:
            hdr = bytes([0x81, 127]) + struct.pack("!Q", n)
        conn.sendall(hdr + payload)

    def _serve(self) -> None:
        try:
            conn, _ = self.sock.accept()
        except OSError:
            return
        try:
            req = conn.recv(4096).decode("utf-8", errors="replace")
            key = ""
            for ln in req.splitlines():
                if ln.lower().startswith("sec-websocket-key:"):
                    key = ln.split(":", 1)[1].strip()
                    break
            accept = base64.b64encode(
                hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()
            ).decode()
            conn.sendall(
                (
                    "HTTP/1.1 101 Switching Protocols\r\n"
                    "Upgrade: websocket\r\n"
                    "Connection: Upgrade\r\n"
                    f"Sec-WebSocket-Accept: {accept}\r\n\r\n"
                ).encode()
            )
            while not self._stop:
                raw = self._recv_frame(conn)
                if raw is None:
                    break
                msg = json.loads(raw)
                cid = msg.get("id")
                method = msg.get("method", "")
                if method == "session.new":
                    self._send_text(conn, json.dumps({"id": cid, "type": "success", "result": {"sessionId": "mock-1"}}))
                elif method == "session.subscribe":
                    self._send_text(conn, json.dumps({"id": cid, "type": "success", "result": {}}))
                elif method == "browsingContext.getTree":
                    self._send_text(conn, json.dumps({"id": cid, "type": "success", "result": {"contexts": [{"context": "ctx-1"}]}}))
                elif method == "browsingContext.navigate":
                    self._send_text(conn, json.dumps({"id": cid, "type": "success", "result": {"navigation": "nav-1"}}))
                elif method == "script.callFunction":
                    if self.mode == "exception":
                        reply = {
                            "id": cid,
                            "type": "success",
                            "result": {
                                "type": "exception",
                                "exceptionDetails": {
                                    "text": "Simulated ReferenceError: window.__ssseWeb is not defined",
                                    "lineNumber": 12,
                                    "columnNumber": 4,
                                },
                            },
                        }
                    else:
                        reply = {
                            "id": cid,
                            "type": "success",
                            "result": {
                                "type": "success",
                                "result": {"type": "undefined"},
                            },
                        }
                    self._send_text(conn, json.dumps(reply))
        except Exception:
            pass
        finally:
            try:
                conn.close()
            except OSError:
                pass


def run_cmd(cmd: list[str], cwd: Path = REPO_ROOT) -> subprocess.CompletedProcess[str]:
    return subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, encoding="utf-8", errors="replace", check=False)


def check_map(report: dict[str, Any]) -> dict[str, dict[str, Any]]:
    return {c["id"]: c for c in report.get("checks", [])}


def _extract_js_required_ids(js_path: Path) -> tuple[str, ...]:
    text = js_path.read_text(encoding="utf-8")
    m = re.search(r"const\s+REQUIRED_CHECK_IDS\s*=\s*\[(.*?)\];", text, re.DOTALL)
    if not m:
        raise ValueError(f"REQUIRED_CHECK_IDS not found in {js_path.name}")
    return tuple(re.findall(r'"([a-z0-9_]+)"', m.group(1)))


def verify_required_id_sync() -> list[str]:
    errs: list[str] = []
    chrom_ids = _extract_js_required_ids(CHROM_SCRIPT)
    ff_ids = _extract_js_required_ids(FF_SCRIPT)
    for b in ("chrome", "edge"):
        if pwa.REQUIRED_CHECK_IDS_BY_BROWSER.get(b) != chrom_ids:
            errs.append(f"REQUIRED_CHECK_IDS_BY_BROWSER[{b}] out of sync with verify_browsers.mjs")
    if pwa.REQUIRED_CHECK_IDS_BY_BROWSER.get("firefox") != ff_ids:
        errs.append("REQUIRED_CHECK_IDS_BY_BROWSER[firefox] out of sync with verify_firefox.mjs")
    return errs


def verify_workflows() -> list[str]:
    errs: list[str] = []
    r0_text = (REPO_ROOT / ".github" / "workflows" / "rust-r0.yml").read_text(encoding="utf-8")
    if "workflow_dispatch:" not in r0_text:
        errs.append("rust-r0.yml missing workflow_dispatch")
    if re_search := re.search(r"^\s*(push|pull_request)\s*:", r0_text, re.MULTILINE):
        errs.append(f"rust-r0.yml still has automatic trigger: {re_search.group(1)}")

    prod_text = (REPO_ROOT / ".github" / "workflows" / "rust-product.yml").read_text(encoding="utf-8")
    for needle in (
        "push:",
        "pull_request:",
        "package_wasm_audit.py",
        "test_wasm_audit_negative.py",
        "wasm-prototype-audit-",
        "--raw-dir work/wasm-raw-audit",
        "--pub-dir work/wasm-public-audit",
        "--enforce --pub-dir work/wasm-public-audit --commit-sha",
        "--env-label",
        "if: always()",
        "check_cargo_audit.py",
    ):
        if needle not in prod_text:
            errs.append(f"rust-product.yml missing required directive: {needle}")
    if "--allow-missing-browser" in prod_text:
        errs.append("rust-product.yml must not pass --allow-missing-browser")
    if "continue-on-error: true" in prod_text:
        errs.append("rust-product.yml must not mask failures with continue-on-error: true")
    return errs


def run_aud102_103_cli_suite(td: Path, failures: list[str]) -> tuple[int, int, int]:
    """Run synthetic CLI end-to-end tests for AUD-102 and AUD-103."""
    exp_sha = "1234567890abcdef1234567890abcdef12345678"
    exp_env = "synthetic-cli-env"
    aud102_ok = 0
    aud102_total = 0
    aud103_ok = 0
    aud103_total = 0

    def mk_raw(subdir: str, mut_fn: Any = None) -> Path:
        raw_dir = td / f"cli_{subdir}_raw"
        chrom, ff, manifest = pwa._mk_passing_bundle(exp_sha, exp_env)
        if mut_fn:
            mut_fn(chrom, ff, manifest)
        pwa._write_raw(raw_dir, chrom, ff, manifest)
        return raw_dir

    def pkg_cmd(raw_dir: Path, pub_dir: Path, *, build_outcome: str = "success", c_exit: int = 0, f_exit: int = 0) -> subprocess.CompletedProcess[str]:
        return run_cmd(
            [
                sys.executable,
                str(PACKAGER),
                "--raw-dir", str(raw_dir),
                "--pub-dir", str(pub_dir),
                "--commit-sha", exp_sha,
                "--env-label", exp_env,
                "--build-outcome", build_outcome,
                "--chromium-exit", str(c_exit),
                "--firefox-exit", str(f_exit),
            ]
        )

    def enf_cmd(pub_dir: Path) -> subprocess.CompletedProcess[str]:
        return run_cmd(
            [
                sys.executable,
                str(PACKAGER),
                "--enforce",
                "--pub-dir", str(pub_dir),
                "--commit-sha", exp_sha,
                "--env-label", exp_env,
            ]
        )

    # Normal control
    r_ctrl, p_ctrl = mk_raw("ctrl"), td / "cli_ctrl_pub"
    pc = pkg_cmd(r_ctrl, p_ctrl)
    ec = enf_cmd(p_ctrl)
    ctrl_files = sorted(f.name for f in p_ctrl.iterdir()) if p_ctrl.is_dir() else []
    ok_ctrl = pc.returncode == 0 and ec.returncode == 0 and ctrl_files == sorted((*pwa.HASHED_PUBLIC_FILES_NORMAL, pwa.SUMS_FILENAME))
    print(f"[AUD-102/103 control] normal_synthetic_bundle: pkg_exit={pc.returncode} enf_exit={ec.returncode} assertion={'PASS' if ok_ctrl else 'FAIL'}")
    if not ok_ctrl:
        failures.append("AUD-102/103 normal control")

    # AUD-102 CLI negative cases (8 cases)
    aud102_cases = [
        ("ff_checks_empty", lambda c, f, m: f.__setitem__("checks", [])),
        ("ff_drop_svg_rejection", lambda c, f, m: f.__setitem__("checks", [x for x in f["checks"] if x["id"] != "svg_rejection"])),
        ("ff_wrong_commit_sha", lambda c, f, m: f.__setitem__("commitSha", "deadbeef" * 5)),
        ("both_wrong_commit_sha", lambda c, f, m: (c.__setitem__("commitSha", "deadbeef" * 5), f.__setitem__("commitSha", "deadbeef" * 5))),
        ("env_mismatch", lambda c, f, m: f.__setitem__("executionEnvironment", "wrong-env")),
        ("schema_version_unsupported", lambda c, f, m: f.__setitem__("schemaVersion", 1)),
        ("api_parity_contradiction", lambda c, f, m: f["outputComparison"].__setitem__("byteIdentical", False)),
        ("ui_parity_contradiction", lambda c, f, m: c["results"][0]["uiInputMode"].__setitem__("exportedBytes", 9999)),
    ]
    for name, fn in aud102_cases:
        aud102_total += 1
        rr, pp = mk_raw(f"102_{name}", fn), td / f"cli_102_{name}_pub"
        pr = pkg_cmd(rr, pp)
        er = enf_cmd(pp)
        ok = pr.returncode == 0 and er.returncode != 0
        print(f"[AUD-102] {name}: pkg_exit={pr.returncode} enf_exit={er.returncode} assertion={'PASS' if ok else 'FAIL'}")
        if ok:
            aud102_ok += 1
        else:
            failures.append(f"AUD-102 {name}")

    # AUD-103 CLI regression cases (8 cases)
    def mk_pub(name: str) -> Path:
        rr, pp = mk_raw(f"103_{name}"), td / f"cli_103_{name}_pub"
        pr = pkg_cmd(rr, pp)
        assert pr.returncode == 0, f"setup {name} failed: {pr.stderr}"
        return pp

    # 1. SHA256SUMS.txt emptied
    aud103_total += 1
    p = mk_pub("sums_empty")
    (p / pwa.SUMS_FILENAME).write_text("", encoding="utf-8")
    er = enf_cmd(p)
    ok = er.returncode != 0
    print(f"[AUD-103] sums_empty: enf_exit={er.returncode} assertion={'PASS' if ok else 'FAIL'}")
    aud103_ok += int(ok)
    if not ok:
        failures.append("AUD-103 sums_empty")

    # 2. SHA256SUMS.txt missing 1 line
    aud103_total += 1
    p = mk_pub("sums_missing_line")
    lines = (p / pwa.SUMS_FILENAME).read_text(encoding="utf-8").splitlines()
    (p / pwa.SUMS_FILENAME).write_text("\n".join(lines[:-1]) + "\n", encoding="utf-8")
    er = enf_cmd(p)
    ok = er.returncode != 0
    print(f"[AUD-103] sums_missing_line: enf_exit={er.returncode} assertion={'PASS' if ok else 'FAIL'}")
    aud103_ok += int(ok)
    if not ok:
        failures.append("AUD-103 sums_missing_line")

    # 3. Extra unlisted file added to pub_dir after packaging
    aud103_total += 1
    p = mk_pub("extra_in_pub")
    (p / "extra.txt").write_text("unlisted\n", encoding="utf-8")
    er = enf_cmd(p)
    ok = er.returncode != 0
    print(f"[AUD-103] extra_in_pub: enf_exit={er.returncode} assertion={'PASS' if ok else 'FAIL'}")
    aud103_ok += int(ok)
    if not ok:
        failures.append("AUD-103 extra_in_pub")

    # 4. Extra unlisted file placed in raw_dir BEFORE packaging is excluded cleanly
    aud103_total += 1
    rr4, pp4 = mk_raw("103_extra_in_raw"), td / "cli_103_extra_in_raw_pub"
    (rr4 / "unlisted.log").write_text("do not upload\n", encoding="utf-8")
    pr4 = pkg_cmd(rr4, pp4)
    er4 = enf_cmd(pp4)
    files4 = sorted(f.name for f in pp4.iterdir())
    ok = pr4.returncode == 0 and er4.returncode == 0 and "unlisted.log" not in files4 and len(files4) == 5
    print(f"[AUD-103] extra_in_raw_excluded: pkg_exit={pr4.returncode} enf_exit={er4.returncode} assertion={'PASS' if ok else 'FAIL'}")
    aud103_ok += int(ok)
    if not ok:
        failures.append("AUD-103 extra_in_raw_excluded")

    # 5. Unexpected subdirectory added to pub_dir after packaging
    aud103_total += 1
    p = mk_pub("subdir_in_pub")
    (p / "sub").mkdir()
    er = enf_cmd(p)
    ok = er.returncode != 0
    print(f"[AUD-103] subdir_in_pub: enf_exit={er.returncode} assertion={'PASS' if ok else 'FAIL'}")
    aud103_ok += int(ok)
    if not ok:
        failures.append("AUD-103 subdir_in_pub")

    # 6. Hashed file modified after SHA256SUMS.txt generation
    aud103_total += 1
    p = mk_pub("tamper_after_hash")
    (p / "firefox-audit-report.json").write_text("{}\n", encoding="utf-8")
    er = enf_cmd(p)
    ok = er.returncode != 0 and "SHA-256 mismatch" in er.stderr
    print(f"[AUD-103] tamper_after_hash: enf_exit={er.returncode} assertion={'PASS' if ok else 'FAIL'}")
    aud103_ok += int(ok)
    if not ok:
        failures.append("AUD-103 tamper_after_hash")

    # 7. Build failure partial evidence (4 safe files without fixture_manifest.json)
    aud103_total += 1
    rr7, pp7 = td / "cli_103_bf_raw", td / "cli_103_bf_pub"
    rr7.mkdir()
    pr7 = pkg_cmd(rr7, pp7, build_outcome="failure", c_exit=-1, f_exit=-1)
    er7 = enf_cmd(pp7)
    files7 = sorted(f.name for f in pp7.iterdir())
    ok = pr7.returncode == 0 and er7.returncode != 0 and files7 == sorted((*pwa.HASHED_PUBLIC_FILES_BUILD_FAILED, pwa.SUMS_FILENAME))
    print(f"[AUD-103] build_failure_partial_4files: pkg_exit={pr7.returncode} enf_exit={er7.returncode} assertion={'PASS' if ok else 'FAIL'}")
    aud103_ok += int(ok)
    if not ok:
        failures.append("AUD-103 build_failure_partial_4files")

    # 8. Privacy leak leaves pub_dir empty and packager exits 1
    aud103_total += 1
    rr8, pp8 = mk_raw("103_privacy", lambda c, f, m: m.__setitem__("generator", "C:\\Users\\alice\\gen.exe")), td / "cli_103_privacy_pub"
    pr8 = pkg_cmd(rr8, pp8)
    files8 = list(pp8.iterdir()) if pp8.is_dir() else []
    ok = pr8.returncode != 0 and len(files8) == 0
    print(f"[AUD-103] privacy_leak_blocked: pkg_exit={pr8.returncode} pub_files={len(files8)} assertion={'PASS' if ok else 'FAIL'}")
    aud103_ok += int(ok)
    if not ok:
        failures.append("AUD-103 privacy_leak_blocked")

    return aud102_ok, aud102_total, aud103_ok, aud103_total, int(ok_ctrl)


def _make_consistent_ff_failure(ff_obj: dict[str, Any], reason: str = "Simulated Firefox boot failure") -> dict[str, Any]:
    """Mutate a synthetic Firefox report into a fully consistent FAIL state (AUD-104)."""
    ff = json.loads(json.dumps(ff_obj))
    ff["overallStatus"] = "FAIL"
    ff["checksPassed"] = False
    ff["checks"][0]["status"] = "FAIL"
    ff["checks"][0]["actual"] = {"canvas": None, "stage": "waiting_window_ready", "timedOut": False}
    ff["checks"][0]["detail"] = reason
    for item in ff["checks"][2:]:
        item["status"] = "BLOCKED"
        item["actual"] = None
        item["detail"] = f"Blocked by boot failure: {reason}"
    ff["checkCounts"] = {"PASS": 1, "FAIL": 1, "BLOCKED": len(ff["checks"]) - 2, "SKIPPED": 0}
    ff["failures"] = [f"gpui_boot_and_canvas: {reason}"]
    ff["bootFailure"] = {
        "kind": "gpui_graphics_unavailable",
        "stage": "waiting_window_ready",
        "reason": reason,
        "exceptionDetails": None,
    }
    ff["outputComparison"] = None
    ff["unexecutedReason"] = reason
    return ff


def run_aud104_regression_suite(
    td: Path,
    verify_dir: Path,
    real_raw_dir: Path,
    ff_installed: bool,
    bad_site: Path | None,
    failures: list[str],
) -> tuple[int, int]:
    """Verify AUD-104: same-origin real integration + mixed/unaligned rejections."""
    passed = 0
    total = 3

    # 104a: Real same-origin Chromium + fixture_manifest.json + aligned Firefox failure report
    raw_int = td / "aud104a_raw"
    pub_int = td / "aud104a_pub"
    raw_int.mkdir()
    real_chrom_src = real_raw_dir / "browser-audit-report.json"
    real_manifest_src = real_raw_dir / "fixture_manifest.json"
    if real_chrom_src.is_file() and real_manifest_src.is_file():
        chrom_obj = json.loads(real_chrom_src.read_text(encoding="utf-8"))
        int_sha = str(chrom_obj.get("commitSha") or "")
        int_env = str(chrom_obj.get("executionEnvironment") or "")
        shutil.copyfile(real_chrom_src, raw_int / "browser-audit-report.json")
        shutil.copyfile(real_manifest_src, raw_int / "fixture_manifest.json")
        src_mode = "real-raw-dir"
    else:
        int_sha = "INTEGR104"
        int_env = "integr-104"
        p_chrom = run_cmd([
            "node", str(CHROM_SCRIPT),
            "--verify-dir", str(verify_dir),
            "--commit-sha", int_sha,
            "--env-label", int_env,
            "--out-json", str(raw_int / "browser-audit-report.json"),
        ])
        if p_chrom.returncode != 0:
            print(f"[AUD-104a] real_chromium_plus_ff_fail_integration: chrom_exit={p_chrom.returncode} assertion=FAIL")
            failures.append("AUD-104a (fresh real Chromium run failed)")
            int_sha = ""
        manifest_fallback = verify_dir / "fixture_manifest.json"
        if manifest_fallback.is_file():
            shutil.copyfile(manifest_fallback, raw_int / "fixture_manifest.json")
        src_mode = "fresh-local-chromium"

    if int_sha and int_env and (raw_int / "fixture_manifest.json").is_file():
        ff_int_path = raw_int / "firefox-audit-report.json"
        if ff_installed and bad_site is not None:
            run_cmd([
                "node", str(FF_SCRIPT),
                "--verify-dir", str(verify_dir),
                "--site-root", str(bad_site),
                "--boot-timeout-ms", "5000",
                "--commit-sha", int_sha,
                "--env-label", int_env,
                "--out-json", str(ff_int_path),
            ])
        else:
            srv_int = MockBidiServer("exception")
            ws_int = srv_int.start()
            try:
                run_cmd([
                    "node", str(FF_SCRIPT),
                    "--verify-dir", str(verify_dir),
                    "--bidi-ws-override", ws_int,
                    "--commit-sha", int_sha,
                    "--env-label", int_env,
                    "--out-json", str(ff_int_path),
                ])
            finally:
                srv_int.close()

        p_pkg = run_cmd([
            sys.executable, str(PACKAGER),
            "--raw-dir", str(raw_int),
            "--pub-dir", str(pub_int),
            "--commit-sha", int_sha,
            "--env-label", int_env,
            "--build-outcome", "success",
            "--chromium-exit", "0",
            "--firefox-exit", "1",
        ])
        p_enf = run_cmd([
            sys.executable, str(PACKAGER),
            "--enforce",
            "--pub-dir", str(pub_int),
            "--commit-sha", int_sha,
            "--env-label", int_env,
        ])
        sum_int = json.loads((pub_int / "wasm-verification-summary.json").read_text(encoding="utf-8")) if (pub_int / "wasm-verification-summary.json").is_file() else {}
        files_int = sorted(f.name for f in pub_int.iterdir()) if pub_int.is_dir() else []
        ok_int = (
            p_pkg.returncode == 0
            and p_enf.returncode != 0
            and files_int == sorted((*pwa.HASHED_PUBLIC_FILES_NORMAL, pwa.SUMS_FILENAME))
            and pwa.verify_publish_dir_and_sums(pub_int, pwa.HASHED_PUBLIC_FILES_NORMAL) == []
            and sum_int.get("overallPassed") is False
            and sum_int.get("integrityErrors") == []
            and sum_int.get("browsers", {}).get("chrome", {}).get("overallStatus") == "PASS"
            and sum_int.get("browsers", {}).get("edge", {}).get("overallStatus") == "PASS"
            and sum_int.get("browsers", {}).get("firefox", {}).get("overallStatus") == "FAIL"
        )
        print(f"[AUD-104a] real_chromium_plus_ff_fail_integration ({src_mode}): pkg_exit={p_pkg.returncode} enf_exit={p_enf.returncode} assertion={'PASS' if ok_int else 'FAIL'}")
        if ok_int:
            passed += 1
        else:
            b_st = {b: sum_int.get("browsers", {}).get(b, {}).get("overallStatus") for b in ("chrome", "edge", "firefox")}
            print(f"  diag: browsers={b_st} integrityErrors={sum_int.get('integrityErrors')}", file=sys.stderr)
            failures.append("AUD-104a (real same-origin integration)")
    elif "AUD-104a (fresh real Chromium run failed)" not in failures:
        print("[AUD-104a] real_chromium_plus_ff_fail_integration: missing fixture_manifest.json assertion=FAIL")
        failures.append("AUD-104a (missing fixture_manifest.json)")

    # 104b: Mixed synthetic Chromium + real fixture_manifest.json MUST be rejected by AUD-102
    raw_mix = td / "aud104b_raw"
    pub_mix = td / "aud104b_pub"
    c_mix, f_mix, _ = pwa._mk_passing_bundle("MIXTEST", "mix-test")
    f_mix_fail = _make_consistent_ff_failure(f_mix)
    raw_mix.mkdir()
    (raw_mix / "browser-audit-report.json").write_text(json.dumps(c_mix), encoding="utf-8")
    (raw_mix / "firefox-audit-report.json").write_text(json.dumps(f_mix_fail), encoding="utf-8")
    manifest_src = verify_dir / "fixture_manifest.json"
    if manifest_src.is_file():
        shutil.copyfile(manifest_src, raw_mix / "fixture_manifest.json")
        pm = run_cmd([
            sys.executable, str(PACKAGER),
            "--raw-dir", str(raw_mix), "--pub-dir", str(pub_mix),
            "--commit-sha", "MIXTEST", "--env-label", "mix-test",
            "--build-outcome", "success", "--chromium-exit", "0", "--firefox-exit", "1",
        ])
        em = run_cmd([
            sys.executable, str(PACKAGER), "--enforce",
            "--pub-dir", str(pub_mix), "--commit-sha", "MIXTEST", "--env-label", "mix-test",
        ])
        sm = json.loads((pub_mix / "wasm-verification-summary.json").read_text(encoding="utf-8")) if (pub_mix / "wasm-verification-summary.json").is_file() else {}
        ok_mix = (
            pm.returncode == 0
            and em.returncode != 0
            and sm.get("browsers", {}).get("chrome", {}).get("overallStatus") == "FAIL"
            and sm.get("browsers", {}).get("edge", {}).get("overallStatus") == "FAIL"
            and len(sm.get("integrityErrors", [])) > 0
        )
        print(f"[AUD-104b] mixed_syn_chrom_real_manifest_rejected: pkg_exit={pm.returncode} enf_exit={em.returncode} assertion={'PASS' if ok_mix else 'FAIL'}")
        if ok_mix:
            passed += 1
        else:
            failures.append("AUD-104b (mixed synthetic Chromium + real manifest not rejected)")
    else:
        print("[AUD-104b] mixed_syn_chrom_real_manifest_rejected: missing fixture_manifest.json assertion=FAIL")
        failures.append("AUD-104b (missing fixture_manifest.json)")

    # 104c: Unaligned Firefox commitSha/executionEnvironment MUST populate integrityErrors and fail enforce
    raw_sha = td / "aud104c_raw"
    pub_sha = td / "aud104c_pub"
    c_u, f_u, m_u = pwa._mk_passing_bundle("UNALIGNED", "unaligned-env")
    f_u_fail = _make_consistent_ff_failure(f_u)
    f_u_fail["commitSha"] = "LOCAL"
    f_u_fail["executionEnvironment"] = "local-windows-11-x64"
    pwa._write_raw(raw_sha, c_u, f_u_fail, m_u)
    pu = run_cmd([
        sys.executable, str(PACKAGER),
        "--raw-dir", str(raw_sha), "--pub-dir", str(pub_sha),
        "--commit-sha", "UNALIGNED", "--env-label", "unaligned-env",
        "--build-outcome", "success", "--chromium-exit", "0", "--firefox-exit", "1",
    ])
    eu = run_cmd([
        sys.executable, str(PACKAGER), "--enforce",
        "--pub-dir", str(pub_sha), "--commit-sha", "UNALIGNED", "--env-label", "unaligned-env",
    ])
    su = json.loads((pub_sha / "wasm-verification-summary.json").read_text(encoding="utf-8")) if (pub_sha / "wasm-verification-summary.json").is_file() else {}
    ie_u = su.get("integrityErrors", [])
    ok_u = (
        pu.returncode == 0
        and eu.returncode != 0
        and any("commitSha mismatch" in x for x in ie_u)
        and any("executionEnvironment mismatch" in x for x in ie_u)
    )
    print(f"[AUD-104c] unaligned_ff_sha_env_rejected: pkg_exit={pu.returncode} enf_exit={eu.returncode} assertion={'PASS' if ok_u else 'FAIL'}")
    if ok_u:
        passed += 1
    else:
        failures.append("AUD-104c (unaligned Firefox SHA/env not rejected)")

    return passed, total


def run_aud105_cli_suite(td: Path, failures: list[str]) -> tuple[int, int]:
    """Run 14 independent AUD-105 summary-only tamper + regenerated SHA256SUMS.txt CLI tests."""
    exp_sha = "abcdef1234567890abcdef1234567890abcdef12"
    exp_env = "synthetic-aud105-env"
    cases = [
        ("ff_web_bytes", lambda s: s["browsers"]["firefox"]["outputComparison"].__setitem__("webBytes", 1), "webBytes"),
        ("ff_req_check_count", lambda s: s["requiredCheckCountsByBrowser"].__setitem__("firefox", 0), "requiredCheckCountsByBrowser"),
        ("ff_exit_code", lambda s: s["browsers"]["firefox"].__setitem__("exitCode", 1), "exitCode"),
        ("checks_passed_int_1", lambda s: s["browsers"]["firefox"].__setitem__("checksPassed", 1), "checksPassed"),
        ("check_counts_bool", lambda s: s["browsers"]["firefox"]["checkCounts"].__setitem__("FAIL", False), "checkCounts"),
        ("required_browsers_missing", lambda s: s.__setitem__("requiredBrowsers", ["chrome", "edge"]), "requiredBrowsers"),
        ("required_browsers_duplicate", lambda s: s.__setitem__("requiredBrowsers", ["chrome", "edge", "firefox", "firefox"]), "requiredBrowsers"),
        ("req_check_counts_missing", lambda s: s.pop("requiredCheckCountsByBrowser", None), "requiredCheckCountsByBrowser"),
        ("chrom_api_sha", lambda s: s["browsers"]["chrome"]["outputComparison"].__setitem__("webSha256", "F" * 64), "chrome.outputComparison"),
        ("chrom_ui_sha", lambda s: s["browsers"]["chrome"]["uiInputComparison"].__setitem__("webSha256", "F" * 64), "chrome.uiInputComparison"),
        ("byte_identical_tamper", lambda s: s["browsers"]["firefox"]["outputComparison"].__setitem__("byteIdentical", False), "byteIdentical"),
        ("browser_integrity_errors", lambda s: s["browsers"]["firefox"].__setitem__("integrityErrors", ["injected"]), "integrityErrors"),
        ("missing_comparison_block", lambda s: s["browsers"]["chrome"].__setitem__("uiInputComparison", None), "uiInputComparison"),
        ("browser_id_mismatch", lambda s: s["browsers"]["firefox"].__setitem__("browser", "chrome"), "browser"),
    ]
    passed = 0
    for name, mut_fn, expected_substr in cases:
        rr = td / f"cli_105_{name}_raw"
        pp = td / f"cli_105_{name}_pub"
        pwa._write_raw(rr, *pwa._mk_passing_bundle(exp_sha, exp_env))
        pr = run_cmd([
            sys.executable, str(PACKAGER),
            "--raw-dir", str(rr), "--pub-dir", str(pp),
            "--commit-sha", exp_sha, "--env-label", exp_env,
            "--build-outcome", "success", "--chromium-exit", "0", "--firefox-exit", "0",
        ])
        assert pr.returncode == 0, f"setup AUD-105 {name} failed: {pr.stderr}"
        sp = pp / "wasm-verification-summary.json"
        sum_obj = json.loads(sp.read_text(encoding="utf-8"))
        mut_fn(sum_obj)
        sp.write_text(json.dumps(sum_obj, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        # Regenerate SHA256SUMS.txt WITHOUT re-running package_audit!
        lines = [f"{pwa.sha256_upper(pp / fn)}  {fn}" for fn in sorted(pwa.HASHED_PUBLIC_FILES_NORMAL)]
        (pp / pwa.SUMS_FILENAME).write_text("\n".join(lines) + "\n", encoding="utf-8")
        er = run_cmd([
            sys.executable, str(PACKAGER), "--enforce",
            "--pub-dir", str(pp), "--commit-sha", exp_sha, "--env-label", exp_env,
        ])
        ok = (
            er.returncode != 0
            and "SHA-256 mismatch" not in er.stderr
            and expected_substr in er.stderr
        )
        print(f"[AUD-105] {name}: enf_exit={er.returncode} assertion={'PASS' if ok else 'FAIL'}")
        if ok:
            passed += 1
        else:
            print(f"  stderr: {er.stderr.strip()}", file=sys.stderr)
            failures.append(f"AUD-105 {name}")
    return passed, len(cases)


def main() -> int:
    parser = argparse.ArgumentParser(description="Wasm audit negative & regression test suite")
    parser.add_argument("--verify-dir", type=Path, default=VERIFY_DIR, help="Fixture directory (default: work/wasm-verify)")
    parser.add_argument("--real-raw-dir", type=Path, default=REPO_ROOT / "work" / "wasm-raw-audit", help="Optional real CI raw audit dir")
    args = parser.parse_args()
    verify_dir = args.verify_dir.resolve()
    real_raw_dir = args.real_raw_dir.resolve()

    for req in ("synthetic_in.html", "windows_expected.html", "windows_ui_reading_expected.html", "synthetic_icon.png"):
        if not (verify_dir / req).is_file():
            print(f"NEGATIVE_SUITE_ABORTED: missing fixture {req} in {verify_dir.name}", file=sys.stderr)
            return 1

    failures: list[str] = []
    baseline_passed = 0
    ff_installed = Path(r"C:\Program Files\Mozilla Firefox\firefox.exe").is_file()

    with tempfile.TemporaryDirectory(prefix="wasm-neg-tests-") as tmp:
        td = Path(tmp)

        # Case 1: 1-byte tampered windows_expected.html
        bad_exp = td / "bad_expected_1byte.html"
        raw = bytearray((verify_dir / "windows_expected.html").read_bytes())
        raw[-1] ^= 0x01
        bad_exp.write_bytes(bytes(raw))

        c1_json = td / "case1_chrome.json"
        p1c = run_cmd(["node", str(CHROM_SCRIPT), "--verify-dir", str(verify_dir), "--required-browsers", "chrome", "--expected-override", str(bad_exp), "--out-json", str(c1_json)])
        c1_rep = json.loads(c1_json.read_text(encoding="utf-8"))
        c1_cm = check_map(c1_rep["results"][0])
        ok1c = p1c.returncode != 0 and c1_cm["nr08_windows_byte_parity"]["status"] == "FAIL" and c1_cm["nr08_windows_byte_parity"]["actual"]["bytes"] == len(raw)
        print(f"[Case 1a] expected_html_1byte_tamper (chrome): target_exit={p1c.returncode} assertion={'PASS' if ok1c else 'FAIL'}")
        if not ok1c:
            failures.append("Case 1a (chrome 1-byte tamper)")

        ok1f = True
        if ff_installed:
            f1_json = td / "case1_ff.json"
            p1f = run_cmd(["node", str(FF_SCRIPT), "--verify-dir", str(verify_dir), "--expected-override", str(bad_exp), "--out-json", str(f1_json)])
            f1_rep = json.loads(f1_json.read_text(encoding="utf-8"))
            f1_cm = check_map(f1_rep)
            ok1f = p1f.returncode != 0 and f1_cm["nr08_windows_byte_parity"]["status"] == "FAIL" and f1_cm["nr08_windows_byte_parity"]["actual"]["bytes"] == len(raw)
            print(f"[Case 1b] expected_html_1byte_tamper (firefox): target_exit={p1f.returncode} assertion={'PASS' if ok1f else 'FAIL'}")
            if not ok1f:
                failures.append("Case 1b (firefox 1-byte tamper)")
        if ok1c and ok1f:
            baseline_passed += 1

        # Case 2: Missing expected HTML
        missing_exp = td / "does_not_exist.html"
        c2_json = td / "case2_chrome.json"
        p2c = run_cmd(["node", str(CHROM_SCRIPT), "--verify-dir", str(verify_dir), "--required-browsers", "chrome", "--expected-override", str(missing_exp), "--out-json", str(c2_json)])
        c2_rep = json.loads(c2_json.read_text(encoding="utf-8"))
        ok2c = p2c.returncode != 0 and c2_rep["overallStatus"] == "BLOCKED"
        print(f"[Case 2a] expected_html_missing (chrome): target_exit={p2c.returncode} assertion={'PASS' if ok2c else 'FAIL'}")
        if not ok2c:
            failures.append("Case 2a (chrome missing expected)")

        f2_json = td / "case2_ff.json"
        p2f = run_cmd(["node", str(FF_SCRIPT), "--verify-dir", str(verify_dir), "--expected-override", str(missing_exp), "--out-json", str(f2_json)])
        f2_rep = json.loads(f2_json.read_text(encoding="utf-8"))
        f2_cm = check_map(f2_rep)
        ok2f = (
            p2f.returncode != 0
            and f2_rep["overallStatus"] == "BLOCKED"
            and f2_cm["xss_non_execution"]["status"] == "BLOCKED"
            and f2_cm["nr08_windows_byte_parity"]["actual"] is None
        )
        print(f"[Case 2b] expected_html_missing (firefox): target_exit={p2f.returncode} assertion={'PASS' if ok2f else 'FAIL'}")
        if not ok2f:
            failures.append("Case 2b (firefox missing expected)")
        if ok2c and ok2f:
            baseline_passed += 1

        # Case 3: GPUI boot failure (graphics unavailable message) in real headless Firefox
        bad_site: Path | None = None
        f3_json = td / "case3_boot_fail.json"
        if ff_installed:
            bad_site = td / "bad-site"
            sub = bad_site / "saga-seeker-skill-editor"
            sub.mkdir(parents=True)
            (sub / "index.html").write_text(
                '<!doctype html><html><body><div id="ssse-web-status">booting</div><script type="module" src="./app.js"></script></body></html>',
                encoding="utf-8",
            )
            (sub / "app.js").write_text(
                'window.__ssseBootDiag = { state: "failed", stage: "waiting_window_ready", timingsMs: { wasmInitMs: 1 }, bootErrorKind: "gpui_graphics_unavailable", bootError: "Failed to initialize browser graphics: Simulated adapter failure" };'
                'const p = document.createElement("p"); p.textContent = "Failed to initialize browser graphics: Simulated adapter failure"; document.body.appendChild(p);',
                encoding="utf-8",
            )
            p3 = run_cmd(["node", str(FF_SCRIPT), "--verify-dir", str(verify_dir), "--site-root", str(bad_site), "--boot-timeout-ms", "5000", "--out-json", str(f3_json)])
            f3_rep = json.loads(f3_json.read_text(encoding="utf-8"))
            f3_cm = check_map(f3_rep)
            ok3 = (
                p3.returncode != 0
                and f3_cm["gpui_boot_and_canvas"]["status"] == "FAIL"
                and f3_cm["xss_non_execution"]["status"] == "BLOCKED"
                and f3_cm["svg_rejection"]["status"] == "BLOCKED"
                and f3_cm["nr08_windows_byte_parity"]["status"] == "BLOCKED"
                and f3_cm["nr08_windows_byte_parity"]["actual"] is None
                and f3_rep["bootFailure"] is not None
                and f3_rep["bootFailure"]["kind"] == "gpui_graphics_unavailable"
            )
            print(f"[Case 3] gpui_boot_failure (real firefox): target_exit={p3.returncode} assertion={'PASS' if ok3 else 'FAIL'}")
            if ok3:
                baseline_passed += 1
            else:
                failures.append("Case 3 (gpui_boot_failure)")
        else:
            print("[Case 3] gpui_boot_failure: SKIPPED (firefox not installed)")

        # Case 4: BiDi exception
        srv4 = MockBidiServer("exception")
        ws4 = srv4.start()
        f4_json = td / "case4_bidi_exc.json"
        try:
            p4 = run_cmd(["node", str(FF_SCRIPT), "--verify-dir", str(verify_dir), "--bidi-ws-override", ws4, "--out-json", str(f4_json)])
        finally:
            srv4.close()
        f4_rep = json.loads(f4_json.read_text(encoding="utf-8"))
        f4_cm = check_map(f4_rep)
        ok4 = (
            p4.returncode != 0
            and f4_rep["bootFailure"]["kind"] == "bidi_js_exception"
            and f4_rep["bootFailure"]["exceptionDetails"] is not None
            and f4_cm["cross_origin_isolated_false"]["status"] == "BLOCKED"
            and f4_cm["xss_non_execution"]["status"] == "BLOCKED"
            and f4_cm["nr08_windows_byte_parity"]["actual"] is None
        )
        print(f"[Case 4] bidi_exception (mock BiDi): target_exit={p4.returncode} assertion={'PASS' if ok4 else 'FAIL'}")
        if ok4:
            baseline_passed += 1
        else:
            failures.append("Case 4 (bidi_exception)")

        # Case 5: Missing eval result (undefined)
        srv5 = MockBidiServer("undefined")
        ws5 = srv5.start()
        f5_json = td / "case5_missing_eval.json"
        try:
            p5 = run_cmd(["node", str(FF_SCRIPT), "--verify-dir", str(verify_dir), "--bidi-ws-override", ws5, "--out-json", str(f5_json)])
        finally:
            srv5.close()
        f5_rep = json.loads(f5_json.read_text(encoding="utf-8"))
        f5_cm = check_map(f5_rep)
        ok5 = (
            p5.returncode != 0
            and f5_rep["bootFailure"]["kind"] == "missing_eval_result"
            and f5_cm["cross_origin_isolated_false"]["status"] == "BLOCKED"
            and f5_cm["cross_origin_isolated_false"]["actual"] is None
            and f5_cm["xss_non_execution"]["status"] == "BLOCKED"
        )
        print(f"[Case 5] missing_eval_result (mock BiDi): target_exit={p5.returncode} assertion={'PASS' if ok5 else 'FAIL'}")
        if ok5:
            baseline_passed += 1
        else:
            failures.append("Case 5 (missing_eval_result)")

        # Case 6: Missing browser executable (both Firefox and Chrome w/ default chrome,edge required)
        f6_json = td / "case6_missing_ff.json"
        p6f = run_cmd(["node", str(FF_SCRIPT), "--verify-dir", str(verify_dir), "--firefox-bin", str(td / "no_firefox.exe"), "--out-json", str(f6_json)])
        f6_rep = json.loads(f6_json.read_text(encoding="utf-8"))
        ok6f = p6f.returncode != 0 and f6_rep["overallStatus"] == "BLOCKED"
        print(f"[Case 6a] missing_browser_executable (firefox): target_exit={p6f.returncode} assertion={'PASS' if ok6f else 'FAIL'}")
        if not ok6f:
            failures.append("Case 6a (missing firefox)")

        c6_json = td / "case6_missing_chrome.json"
        p6c = run_cmd(["node", str(CHROM_SCRIPT), "--verify-dir", str(verify_dir), "--chrome-bin", str(td / "no_chrome.exe"), "--out-json", str(c6_json)])
        c6_rep = json.loads(c6_json.read_text(encoding="utf-8"))
        by_b = {r["browser"]: r["overallStatus"] for r in c6_rep.get("results", [])}
        ok6c = p6c.returncode != 0 and by_b.get("chrome") == "BLOCKED" and not c6_rep["checksPassed"]
        print(f"[Case 6b] missing_browser_executable (chrome missing, edge present): target_exit={p6c.returncode} assertion={'PASS' if ok6c else 'FAIL'}")
        if not ok6c:
            failures.append("Case 6b (missing chrome while edge present)")
        if ok6f and ok6c:
            baseline_passed += 1

        # Case 7 (AUD-104): Self-contained synthetic bundle (Chrome/Edge PASS + consistent Firefox FAIL)
        # Never depends on external/stale VERIFY_DIR reports or real fixture_manifest.json.
        raw7 = td / "raw7"
        pub7 = td / "pub7"
        chrom7, ff7_base, manifest7 = pwa._mk_passing_bundle("NEGTEST", "neg-test")
        ff7_fail = _make_consistent_ff_failure(ff7_base)
        pwa._write_raw(raw7, chrom7, ff7_fail, manifest7)

        p7 = run_cmd([
            sys.executable, str(PACKAGER),
            "--raw-dir", str(raw7),
            "--pub-dir", str(pub7),
            "--commit-sha", "NEGTEST",
            "--env-label", "neg-test",
            "--build-outcome", "success",
            "--chromium-exit", "0",
            "--firefox-exit", "1",
        ])
        sum7 = json.loads((pub7 / "wasm-verification-summary.json").read_text(encoding="utf-8")) if (pub7 / "wasm-verification-summary.json").is_file() else {}
        files7 = sorted(f.name for f in pub7.iterdir()) if pub7.is_dir() else []
        sums_errs7 = pwa.verify_publish_dir_and_sums(pub7, pwa.HASHED_PUBLIC_FILES_NORMAL) if pub7.is_dir() else ["pub7 missing"]
        case7_checks = {
            "pkg_exit_0": p7.returncode == 0,
            "exact_5_files": files7 == sorted((*pwa.HASHED_PUBLIC_FILES_NORMAL, pwa.SUMS_FILENAME)),
            "sums_4_valid": len(sums_errs7) == 0,
            "chrome_pass": sum7.get("browsers", {}).get("chrome", {}).get("overallStatus") == "PASS" and sum7.get("browsers", {}).get("chrome", {}).get("checksPassed") is True and sum7.get("browsers", {}).get("chrome", {}).get("integrityErrors") == [],
            "edge_pass": sum7.get("browsers", {}).get("edge", {}).get("overallStatus") == "PASS" and sum7.get("browsers", {}).get("edge", {}).get("checksPassed") is True and sum7.get("browsers", {}).get("edge", {}).get("integrityErrors") == [],
            "firefox_fail": sum7.get("browsers", {}).get("firefox", {}).get("overallStatus") == "FAIL" and sum7.get("browsers", {}).get("firefox", {}).get("checksPassed") is False and sum7.get("browsers", {}).get("firefox", {}).get("integrityErrors") == [],
            "overall_false": sum7.get("overallPassed") is False,
            "no_integrity_errors": sum7.get("integrityErrors") == [],
        }
        ok7 = all(case7_checks.values())
        print(f"[Case 7] partial_browser_failure_preserves_evidence (self-contained): packager_exit={p7.returncode} assertion={'PASS' if ok7 else 'FAIL'}")
        if ok7:
            baseline_passed += 1
        else:
            b_st7 = {b: sum7.get("browsers", {}).get(b, {}).get("overallStatus") for b in ("chrome", "edge", "firefox")}
            failed_conds7 = [k for k, v in case7_checks.items() if not v]
            print(f"  diag: browsers={b_st7} failed_conditions={failed_conds7} integrityErrors={sum7.get('integrityErrors')} sumsErrs={sums_errs7}", file=sys.stderr)
            failures.append("Case 7 (partial failure evidence preservation)")

        # Case 8: CI failure maintained AFTER evidence is packaged (5 files & 4 hashes preserved)
        p8 = run_cmd([
            sys.executable, str(PACKAGER),
            "--enforce",
            "--pub-dir", str(pub7),
            "--commit-sha", "NEGTEST",
            "--env-label", "neg-test",
        ])
        files8 = sorted(f.name for f in pub7.iterdir()) if pub7.is_dir() else []
        sums_errs8 = pwa.verify_publish_dir_and_sums(pub7, pwa.HASHED_PUBLIC_FILES_NORMAL) if pub7.is_dir() else ["pub7 missing"]
        ok8 = (
            p8.returncode != 0
            and files8 == sorted((*pwa.HASHED_PUBLIC_FILES_NORMAL, pwa.SUMS_FILENAME))
            and len(sums_errs8) == 0
        )
        print(f"[Case 8] ci_failure_maintained_after_evidence_packaged: enforce_exit={p8.returncode} assertion={'PASS' if ok8 else 'FAIL'}")
        if ok8:
            baseline_passed += 1
        else:
            failures.append("Case 8 (enforce non-zero exit after packaging)")

        # AUD-102 / AUD-103 / AUD-104 / AUD-105 regression suites
        a102_ok, a102_tot, a103_ok, a103_tot, ctrl_ok = run_aud102_103_cli_suite(td, failures)
        a104_ok, a104_tot = run_aud104_regression_suite(td, verify_dir, real_raw_dir, ff_installed, bad_site, failures)
        a105_ok, a105_tot = run_aud105_cli_suite(td, failures)

    # Required check ID sync check (JS <-> Python)
    sync_errs = verify_required_id_sync()
    ok_sync = len(sync_errs) == 0
    print(f"[ID Sync Check] verify_browsers/verify_firefox <-> package_wasm_audit: assertion={'PASS' if ok_sync else 'FAIL'}")
    if sync_errs:
        for e in sync_errs:
            print("  FAIL:", e, file=sys.stderr)
        failures.append("ID sync check")

    # Workflow trigger & structure verification (AUD-100 / AUD-101 / AUD-102 / AUD-103)
    wf_errs = verify_workflows()
    ok_wf = len(wf_errs) == 0
    print(f"[Workflow Check] rust-r0 manual-only + rust-product clean staging/enforce: assertion={'PASS' if ok_wf else 'FAIL'}")
    if wf_errs:
        for e in wf_errs:
            print("  FAIL:", e, file=sys.stderr)
        failures.append("Workflow check")

    if failures:
        print(f"WASM_NEGATIVE_SUITE_FAILED: {', '.join(failures)}", file=sys.stderr)
        return 1
    print(
        f"WASM_NEGATIVE_SUITE_OK "
        f"(baseline={baseline_passed}/8, ctrl={ctrl_ok}/1, aud102_cli={a102_ok}/{a102_tot}, "
        f"aud103_cli={a103_ok}/{a103_tot}, aud104_reg={a104_ok}/{a104_tot}, aud105_cli={a105_ok}/{a105_tot}, "
        f"id_sync=1/1, workflow_check=1/1)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
