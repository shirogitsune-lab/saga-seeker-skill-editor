#!/usr/bin/env python3
"""Sanitize and verify public Rust supply-chain audit artifacts (AUD-55).

Reads raw local audit outputs (CycloneDX 1.5 SBOMs, cargo tree features/duplicates,
cargo-about notices, cargo-audit JSON), rewrites local `path+file://` and workspace
absolute paths consistently across both definitions and dependency references, verifies
all CycloneDX/NOTICE/privacy invariants, and writes public-safe files + `SHA256SUMS.txt`.

Never prints matched secret or private strings on failure.

Usage:
  python scripts/sanitize_rust_audit.py --raw-dir work/r3-s1-audit --out-dir work/public-audit --commit-sha <sha>
  python scripts/sanitize_rust_audit.py --self-test
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import os
import re
import shutil
import sys
import tempfile
from pathlib import Path

PATH_FILE_REF_RE = re.compile(
    r"path\+file:///[^#\"]+?/(rust/crates/[A-Za-z0-9._\-]+)#([A-Za-z0-9._\-+]+)(.*)"
)
LOCAL_PARENS_PATH_RE = re.compile(
    r"\(([A-Za-z]:[/\\][^)\r\n]+?[/\\](rust[/\\]crates[/\\][A-Za-z0-9._\-]+))\)"
)
UNIX_PARENS_PATH_RE = re.compile(
    r"\((/[^)\r\n]+?/(rust/crates/[A-Za-z0-9._\-]+))\)"
)

FORBIDDEN_PATTERNS: tuple[tuple[str, re.Pattern[str]], ...] = (
    ("file-uri", re.compile(r"file://", re.IGNORECASE)),
    ("windows-users-path", re.compile(r"[A-Za-z]:[/\\]Users[/\\]", re.IGNORECASE)),
    ("unix-home-path", re.compile(r"(?:/home/|/Users/)[^\s/\"']+", re.IGNORECASE)),
    ("worktree-path", re.compile(r"\.codex[/\\]worktrees", re.IGNORECASE)),
    ("unapproved-icon", re.compile(r"app_icon_v3\.png", re.IGNORECASE)),
    ("private-voice-csv", re.compile(r"voice_presets\.csv", re.IGNORECASE)),
    ("private-fixtures", re.compile(r"private_fixtures", re.IGNORECASE)),
    ("github-token", re.compile(r"\b(?:ghp_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,})\b")),
    ("aws-key", re.compile(r"\bAKIA[0-9A-Z]{16}\b")),
)


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest().upper()


def _runtime_forbidden_literals() -> list[tuple[str, str]]:
    literals: list[tuple[str, str]] = []
    for env_key in ("USERNAME", "USER", "USERPROFILE", "HOME"):
        val = os.environ.get(env_key, "").strip()
        # Ignore overly short or generic runner usernames only if empty; always check >=3 chars.
        if len(val) >= 3 and val.lower() not in ("runner", "runneradmin", "root", "user"):
            literals.append((f"env-{env_key.lower()}", val))
    return literals


def check_no_forbidden_content(text: str, filename: str, extra_forbidden: tuple[str, ...] = ()) -> list[str]:
    """Return rule-level violation messages WITHOUT echoing any secret/private literal."""
    violations: list[str] = []
    for rule_name, pat in FORBIDDEN_PATTERNS:
        if pat.search(text):
            violations.append(f"[privacy:{rule_name}] forbidden pattern detected in {filename}")
    lowered = text.lower()
    for rule_name, lit in _runtime_forbidden_literals():
        if lit.lower() in lowered:
            violations.append(f"[privacy:{rule_name}] local identity/path detected in {filename}")
    for idx, lit in enumerate(extra_forbidden):
        if lit and lit.lower() in lowered:
            violations.append(f"[privacy:extra-{idx}] forbidden literal detected in {filename}")
    return violations


PURL_LOCAL_RE = re.compile(
    r"(pkg:cargo/[A-Za-z0-9._\-]+@[A-Za-z0-9._\-+]+)\?[^\s\"']*file(?:://|%3A%2F%2F)[^\s\"']*",
    re.IGNORECASE,
)


def sanitize_bom_ref(ref: str) -> str:
    m = PATH_FILE_REF_RE.fullmatch(ref)
    if m:
        return f"workspace:{m.group(1)}#{m.group(2)}{m.group(3)}"
    return ref


def sanitize_purl(purl: str) -> str:
    m = PURL_LOCAL_RE.fullmatch(purl)
    if m:
        return m.group(1)
    if "file://" in purl.lower() or "file%3a%2f%2f" in purl.lower():
        return purl.split("?", 1)[0]
    return purl


def read_text_auto(path: Path) -> str:
    raw = path.read_bytes()
    if raw.startswith(b"\xff\xfe") or raw.startswith(b"\xfe\xff"):
        return raw.decode("utf-16")
    if raw.startswith(b"\xef\xbb\xbf"):
        return raw.decode("utf-8-sig")
    return raw.decode("utf-8")


def sanitize_cyclonedx(raw_path: Path) -> tuple[dict, list[str]]:
    errors: list[str] = []
    data = json.loads(read_text_auto(raw_path))

    if data.get("bomFormat") != "CycloneDX":
        errors.append(f"[sbom-format] {raw_path.name}: unexpected bomFormat")

    ref_map: dict[str, str] = {}

    def rewrite_ref(val: str) -> str:
        if val in ref_map:
            return ref_map[val]
        new_val = sanitize_bom_ref(val)
        ref_map[val] = new_val
        return new_val

    defined_refs: set[str] = set()

    def walk_component(comp: dict) -> None:
        if isinstance(comp.get("bom-ref"), str):
            br = rewrite_ref(comp["bom-ref"])
            comp["bom-ref"] = br
            if br in defined_refs:
                errors.append(f"[sbom-dup-ref] {raw_path.name}: duplicate bom-ref detected")
            defined_refs.add(br)
        if isinstance(comp.get("purl"), str):
            comp["purl"] = sanitize_purl(comp["purl"])
        for sub in comp.get("components", []):
            if isinstance(sub, dict):
                walk_component(sub)

    meta_comp = data.get("metadata", {}).get("component")
    if isinstance(meta_comp, dict):
        walk_component(meta_comp)

    for comp in data.get("components", []):
        if isinstance(comp, dict):
            walk_component(comp)

    for dep in data.get("dependencies", []):
        if isinstance(dep, dict):
            if isinstance(dep.get("ref"), str):
                dep["ref"] = rewrite_ref(dep["ref"])
                if dep["ref"] not in defined_refs:
                    errors.append(f"[sbom-dangling-ref] {raw_path.name}: unresolved dependency ref")
            if isinstance(dep.get("dependsOn"), list):
                new_deps = []
                for d in dep["dependsOn"]:
                    if isinstance(d, str):
                        nd = rewrite_ref(d)
                        if nd not in defined_refs:
                            errors.append(
                                f"[sbom-dangling-dep] {raw_path.name}: unresolved dependsOn ref"
                            )
                        new_deps.append(nd)
                    else:
                        new_deps.append(d)
                dep["dependsOn"] = new_deps

    return data, errors


def sanitize_text_artifact(text: str) -> str:
    text = LOCAL_PARENS_PATH_RE.sub(
        lambda m: "(workspace:" + m.group(2).replace("\\", "/") + ")", text
    )
    text = UNIX_PARENS_PATH_RE.sub(lambda m: f"(workspace:{m.group(2)})", text)
    return text


def verify_sbom_matches_notices(sbom_data: dict, notices_text: str, filename: str) -> list[str]:
    """Verify every external (non-workspace) component in SBOM appears in notices.txt."""
    errors: list[str] = []
    for comp in sbom_data.get("components", []):
        if not isinstance(comp, dict):
            continue
        bom_ref = str(comp.get("bom-ref", ""))
        if bom_ref.startswith("workspace:"):
            continue
        name = comp.get("name", "")
        version = comp.get("version", "")
        if name and version and f"{name} {version}" not in notices_text and name not in notices_text:
            errors.append(f"[sbom-notice-mismatch] {filename}: external crate missing in notices.txt")
    return errors


def sanitize_directory(
    raw_dir: Path,
    out_dir: Path,
    *,
    commit_sha: str,
    extra_forbidden: tuple[str, ...] = (),
) -> list[str]:
    errors: list[str] = []
    out_dir.mkdir(parents=True, exist_ok=True)

    notices_raw = raw_dir / "notices.txt"
    notices_text = read_text_auto(notices_raw) if notices_raw.exists() else ""

    written_files: list[Path] = []

    for src in sorted(raw_dir.iterdir()):
        if not src.is_file():
            continue
        if src.name.endswith(".cdx.json"):
            sanitized_obj, sbom_errs = sanitize_cyclonedx(src)
            errors.extend(sbom_errs)
            if notices_text:
                errors.extend(verify_sbom_matches_notices(sanitized_obj, notices_text, src.name))
            serialized = json.dumps(sanitized_obj, ensure_ascii=False, indent=2) + "\n"
            errors.extend(check_no_forbidden_content(serialized, src.name, extra_forbidden))
            dst = out_dir / src.name
            dst.write_text(serialized, encoding="utf-8", newline="\n")
            written_files.append(dst)
        elif src.suffix in (".txt", ".json"):
            raw_text = read_text_auto(src)
            sanitized_text = sanitize_text_artifact(raw_text)
            errors.extend(check_no_forbidden_content(sanitized_text, src.name, extra_forbidden))
            dst = out_dir / src.name
            dst.write_text(sanitized_text, encoding="utf-8", newline="\n")
            written_files.append(dst)

    if errors:
        # Remove partially written public outputs if any privacy/integrity check failed
        for wf in written_files:
            wf.unlink(missing_ok=True)
        return errors

    meta = {
        "commit_sha": commit_sha,
        "generated_utc": dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "sanitized": True,
        "files": [p.name for p in written_files],
    }
    meta_path = out_dir / "audit-metadata.json"
    meta_path.write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8", newline="\n")
    written_files.append(meta_path)

    sums_lines = [f"{sha256_file(p)}  {p.name}" for p in sorted(written_files, key=lambda x: x.name)]
    sums_path = out_dir / "SHA256SUMS.txt"
    sums_path.write_text("\n".join(sums_lines) + "\n", encoding="utf-8", newline="\n")
    return []


def run_self_test() -> int:
    tmp = Path(tempfile.mkdtemp(prefix="sanitize-rust-audit-selftest-"))
    try:
        raw_ok = tmp / "raw_ok"
        out_ok = tmp / "out_ok"
        raw_ok.mkdir()

        sample_sbom = {
            "bomFormat": "CycloneDX",
            "specVersion": "1.5",
            "metadata": {
                "component": {
                    "type": "application",
                    "name": "sheet-desktop",
                    "version": "0.0.0-r3-s1",
                    "bom-ref": "path+file:///C:/Users/fakeuser/.codex/worktrees/rust-gpui/repo/rust/crates/sheet-desktop#0.0.0-r3-s1",
                }
            },
            "components": [
                {
                    "type": "library",
                    "name": "sheet-core",
                    "version": "0.0.0-r3-s1",
                    "bom-ref": "path+file:///C:/Users/fakeuser/.codex/worktrees/rust-gpui/repo/rust/crates/sheet-core#0.0.0-r3-s1",
                },
                {
                    "type": "library",
                    "name": "thiserror",
                    "version": "2.0.24",
                    "bom-ref": "pkg:cargo/thiserror@2.0.24",
                },
            ],
            "dependencies": [
                {
                    "ref": "path+file:///C:/Users/fakeuser/.codex/worktrees/rust-gpui/repo/rust/crates/sheet-desktop#0.0.0-r3-s1",
                    "dependsOn": [
                        "path+file:///C:/Users/fakeuser/.codex/worktrees/rust-gpui/repo/rust/crates/sheet-core#0.0.0-r3-s1"
                    ],
                },
                {
                    "ref": "path+file:///C:/Users/fakeuser/.codex/worktrees/rust-gpui/repo/rust/crates/sheet-core#0.0.0-r3-s1",
                    "dependsOn": ["pkg:cargo/thiserror@2.0.24"],
                },
                {"ref": "pkg:cargo/thiserror@2.0.24", "dependsOn": []},
            ],
        }
        (raw_ok / "sheet-desktop.cdx.json").write_text(json.dumps(sample_sbom), encoding="utf-8")
        (raw_ok / "features.txt").write_text(
            "sheet-desktop v0.0.0-r3-s1 (C:\\Users\\fakeuser\\.codex\\worktrees\\rust-gpui\\repo\\rust\\crates\\sheet-desktop)\n",
            encoding="utf-8",
        )
        (raw_ok / "notices.txt").write_text("thiserror 2.0.24\nMIT OR Apache-2.0\n", encoding="utf-8")

        errs = sanitize_directory(raw_ok, out_ok, commit_sha="0" * 40, extra_forbidden=("fakeuser",))
        if errs:
            print(f"SELF_TEST_FAILED(clean sanitize): {errs}", file=sys.stderr)
            return 1
        sanitized_sbom = json.loads((out_ok / "sheet-desktop.cdx.json").read_text(encoding="utf-8"))
        if sanitized_sbom["metadata"]["component"]["bom-ref"] != "workspace:rust/crates/sheet-desktop#0.0.0-r3-s1":
            print("SELF_TEST_FAILED(bom-ref rewrite mismatch)", file=sys.stderr)
            return 1
        if not (out_ok / "SHA256SUMS.txt").exists():
            print("SELF_TEST_FAILED(missing SHA256SUMS.txt)", file=sys.stderr)
            return 1

        # Negative test 1: leaked secret/forbidden path must block output
        raw_bad = tmp / "raw_bad"
        out_bad = tmp / "out_bad"
        raw_bad.mkdir()
        (raw_bad / "leaked.txt").write_text("C:\\Users\\secretperson\\private\\app_icon_v3.png\n", encoding="utf-8")
        errs_bad = sanitize_directory(raw_bad, out_bad, commit_sha="0" * 40)
        if not errs_bad:
            print("SELF_TEST_FAILED(leaked path not detected)", file=sys.stderr)
            return 1
        if any("secretperson" in e for e in errs_bad):
            print("SELF_TEST_FAILED(secret echoed in error message)", file=sys.stderr)
            return 1

        # Negative test 2: dangling dependency reference in SBOM must fail
        raw_dangling = tmp / "raw_dangling"
        out_dangling = tmp / "out_dangling"
        raw_dangling.mkdir()
        bad_sbom = json.loads(json.dumps(sample_sbom))
        bad_sbom["dependencies"][0]["dependsOn"].append("pkg:cargo/nonexistent@0.0.0")
        (raw_dangling / "sheet-desktop.cdx.json").write_text(json.dumps(bad_sbom), encoding="utf-8")
        errs_d = sanitize_directory(raw_dangling, out_dangling, commit_sha="0" * 40)
        if not any("[sbom-dangling-dep]" in e for e in errs_d):
            print(f"SELF_TEST_FAILED(dangling ref not detected): {errs_d}", file=sys.stderr)
            return 1
    finally:
        shutil.rmtree(tmp, ignore_errors=True)

    print("SANITIZE_RUST_AUDIT_SELFTEST_OK")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Sanitize and verify public Rust audit artifacts (AUD-55)")
    parser.add_argument("--raw-dir", type=Path, help="Directory with raw audit outputs")
    parser.add_argument("--out-dir", type=Path, help="Output directory for sanitized public artifacts")
    parser.add_argument("--commit-sha", default="local", help="Target commit SHA for metadata")
    parser.add_argument("--self-test", action="store_true", help="Run sanitizer self-tests")
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()

    if not args.raw_dir or not args.out_dir:
        parser.error("--raw-dir and --out-dir are required unless --self-test is set")

    errors = sanitize_directory(args.raw_dir, args.out_dir, commit_sha=args.commit_sha)
    if errors:
        print("SANITIZE_RUST_AUDIT_FAILED:", file=sys.stderr)
        for e in errors:
            print("  -", e, file=sys.stderr)
        return 1
    print("SANITIZE_RUST_AUDIT_OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
