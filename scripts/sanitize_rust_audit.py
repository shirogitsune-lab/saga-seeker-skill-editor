#!/usr/bin/env python3
"""Sanitize and verify public Rust supply-chain audit artifacts (AUD-55 / AUD-61).

Reads raw local audit outputs (CycloneDX 1.5 SBOMs for all 3 workspace crates,
cargo tree features/duplicates, cargo-about notices, cargo-audit JSON), rewrites local
`path+file://` and workspace absolute paths consistently across both definitions and
dependency references, enforces exact (name, version) parity between the union of all
external SBOM dependencies and `notices.txt`, checks privacy rules, and writes public-safe
files + `SHA256SUMS.txt`.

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

REQUIRED_SBOMS: tuple[str, ...] = (
    "sheet-core.cdx.json",
    "sheet-app.cdx.json",
    "sheet-desktop.cdx.json",
)

PATH_FILE_REF_RE = re.compile(
    r"path\+file:///[^#\"]+?/(rust/crates/[A-Za-z0-9._\-]+)#([A-Za-z0-9._\-+]+)(.*)"
)
LOCAL_PARENS_PATH_RE = re.compile(
    r"\(([A-Za-z]:[/\\][^)\r\n]+?[/\\](rust[/\\]crates[/\\][A-Za-z0-9._\-]+))\)"
)
UNIX_PARENS_PATH_RE = re.compile(
    r"\((/[^)\r\n]+?/(rust/crates/[A-Za-z0-9._\-]+))\)"
)
NOTICE_CRATE_LINE_RE = re.compile(
    r"^- ([A-Za-z0-9][A-Za-z0-9._\-]*)\s+([0-9][A-Za-z0-9._+\-]*)(?:\s+.*)?$"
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
        if len(val) >= 3 and val.lower() not in ("runner", "runneradmin", "root", "user"):
            literals.append((f"env-{env_key.lower()}", val))
    return literals


def check_no_forbidden_content(
    text: str, filename: str, extra_forbidden: tuple[str, ...] = ()
) -> list[str]:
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


def sanitize_cyclonedx(raw_path: Path) -> tuple[dict, set[tuple[str, str]], list[str]]:
    errors: list[str] = []
    external_crates: set[tuple[str, str]] = set()
    try:
        data = json.loads(read_text_auto(raw_path))
    except Exception as exc:
        return {}, external_crates, [f"[sbom-parse] {raw_path.name}: failed to parse JSON ({exc})"]

    if not isinstance(data, dict) or data.get("bomFormat") != "CycloneDX":
        errors.append(f"[sbom-format] {raw_path.name}: unexpected bomFormat")
        return {}, external_crates, errors

    ref_map: dict[str, str] = {}

    def rewrite_ref(val: str) -> str:
        if val in ref_map:
            return ref_map[val]
        new_val = sanitize_bom_ref(val)
        ref_map[val] = new_val
        return new_val

    defined_refs: set[str] = set()

    def walk_component(comp: dict, *, is_root_meta: bool = False) -> None:
        br = ""
        if isinstance(comp.get("bom-ref"), str):
            br = rewrite_ref(comp["bom-ref"])
            comp["bom-ref"] = br
            if br in defined_refs:
                errors.append(f"[sbom-dup-ref] {raw_path.name}: duplicate bom-ref detected")
            defined_refs.add(br)
        if isinstance(comp.get("purl"), str):
            comp["purl"] = sanitize_purl(comp["purl"])

        if not is_root_meta and not br.startswith("workspace:"):
            name = comp.get("name")
            version = comp.get("version")
            if isinstance(name, str) and name.strip() and isinstance(version, str) and version.strip():
                external_crates.add((name.strip(), version.strip()))
            else:
                errors.append(
                    f"[sbom-invalid-component] {raw_path.name}: external component missing name/version"
                )

        for sub in comp.get("components", []):
            if isinstance(sub, dict):
                walk_component(sub, is_root_meta=is_root_meta)

    meta_comp = data.get("metadata", {}).get("component")
    if isinstance(meta_comp, dict):
        walk_component(meta_comp, is_root_meta=True)

    for comp in data.get("components", []):
        if isinstance(comp, dict):
            walk_component(comp, is_root_meta=False)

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

    return data, external_crates, errors


def sanitize_text_artifact(text: str) -> str:
    text = LOCAL_PARENS_PATH_RE.sub(
        lambda m: "(workspace:" + m.group(2).replace("\\", "/") + ")", text
    )
    text = UNIX_PARENS_PATH_RE.sub(lambda m: f"(workspace:{m.group(2)})", text)
    return text


def parse_notice_crates(notices_text: str) -> set[tuple[str, str]]:
    """Extract exact (crate_name, crate_version) pairs from cargo-about `notices.txt` lines.

    Expects lines rendered by `experiments/notices.hbs`:
        - <crate.name> <crate.version> [crate.repository]
    Legitimate duplicate entries across multiple license blocks collapse into the set,
    while distinct versions of the same crate remain distinct pairs.
    """
    crates: set[tuple[str, str]] = set()
    for line in notices_text.splitlines():
        m = NOTICE_CRATE_LINE_RE.match(line.strip())
        if m:
            crates.add((m.group(1), m.group(2)))
    return crates


WORKSPACE_CRATE_NAMES = frozenset({"sheet-core", "sheet-app", "sheet-desktop"})
TREE_CRATE_RE = re.compile(r"([A-Za-z0-9_-]+)\s+v([0-9][^\s(]*)")


def parse_active_tree_crates(features_text: str) -> set[tuple[str, str]]:
    """Extract active external (name, version) pairs from `cargo tree --locked -e features`."""
    crates: set[tuple[str, str]] = set()
    for name, version in TREE_CRATE_RE.findall(features_text):
        if name not in WORKSPACE_CRATE_NAMES:
            crates.add((name, version))
    return crates


def verify_sbom_union_matches_notices(
    sbom_external_crates: set[tuple[str, str]],
    notices_text: str,
    *,
    active_tree_crates: set[tuple[str, str]] | None = None,
) -> list[str]:
    """Verify exact (name, version) set equality between active crates, SBOM union, and notices.txt."""
    errors: list[str] = []
    if not notices_text.strip():
        return ["[notice-empty] notices.txt is empty"]

    notice_crates = parse_notice_crates(notices_text)
    if not notice_crates:
        return ["[notice-empty] notices.txt contains no parseable '- <name> <version>' crate entries"]

    if active_tree_crates is not None:
        # Active target dependencies from `cargo tree --locked --target x86_64-pc-windows-msvc`
        # must match `notices.txt` 1-to-1 and be a subset of the CycloneDX SBOM union
        # (cargo-cyclonedx 0.5.10 also lists inactive optional Cargo.lock crates).
        missing_in_notice = sorted(active_tree_crates - notice_crates)
        extra_in_notice = sorted(notice_crates - active_tree_crates)
        missing_in_sbom = sorted(active_tree_crates - sbom_external_crates)
        for name, version in missing_in_notice:
            errors.append(
                f"[sbom-notice-missing] active crate {name} {version} is missing from notices.txt"
            )
        for name, version in extra_in_notice:
            errors.append(
                f"[sbom-notice-extra] crate {name} {version} in notices.txt is absent from active target tree"
            )
        for name, version in missing_in_sbom:
            errors.append(
                f"[sbom-active-missing] active crate {name} {version} is missing from SBOM union"
            )
    else:
        missing_in_notice = sorted(sbom_external_crates - notice_crates)
        extra_in_notice = sorted(notice_crates - sbom_external_crates)
        for name, version in missing_in_notice:
            errors.append(
                f"[sbom-notice-missing] external crate {name} {version} in SBOM union is missing from notices.txt"
            )
        for name, version in extra_in_notice:
            errors.append(
                f"[sbom-notice-extra] crate {name} {version} in notices.txt is absent from SBOM union"
            )

    # AUD-78: When libwebp-sys is present in the SBOM union, notices.txt must also include
    # the upstream vendored libwebp copyright and BSD-3-Clause license text (not only the MIT wrapper).
    if any(name == "libwebp-sys" for name, _version in sbom_external_crates):
        required_snippets = (
            "Copyright (c) 2010, Google Inc. All rights reserved.",
            "Redistribution and use in source and binary forms",
            "Neither the name of Google nor the names of its contributors",
        )
        for snippet in required_snippets:
            if snippet not in notices_text:
                errors.append(
                    f"[notice-upstream-libwebp-missing] libwebp-sys is in SBOM union but notices.txt is missing upstream libwebp BSD-3-Clause text ({snippet!r})"
                )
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

    # 1. Require all mandatory SBOM files and notices.txt
    for req_sbom in REQUIRED_SBOMS:
        if not (raw_dir / req_sbom).is_file():
            errors.append(f"[sbom-missing] required SBOM file missing: {req_sbom}")

    notices_raw = raw_dir / "notices.txt"
    if not notices_raw.is_file():
        errors.append("[notice-missing] required notices.txt file missing")
        notices_text = ""
    else:
        notices_text = read_text_auto(notices_raw)

    written_files: list[Path] = []
    sbom_external_union: set[tuple[str, str]] = set()
    seen_sboms = 0

    for src in sorted(raw_dir.iterdir()):
        if not src.is_file():
            continue
        if src.name.endswith(".cdx.json"):
            seen_sboms += 1
            sanitized_obj, ext_crates, sbom_errs = sanitize_cyclonedx(src)
            errors.extend(sbom_errs)
            sbom_external_union.update(ext_crates)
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

    features_raw = raw_dir / "features.txt"
    parsed_tree = (
        parse_active_tree_crates(read_text_auto(features_raw))
        if features_raw.is_file()
        else set()
    )
    active_tree_crates = parsed_tree if parsed_tree else None
    if notices_raw.is_file() and seen_sboms > 0:
        errors.extend(
            verify_sbom_union_matches_notices(
                sbom_external_union,
                notices_text,
                active_tree_crates=active_tree_crates,
            )
        )

    if errors:
        # Remove ALL partially written public outputs if any check failed
        for wf in written_files:
            wf.unlink(missing_ok=True)
        (out_dir / "audit-metadata.json").unlink(missing_ok=True)
        (out_dir / "SHA256SUMS.txt").unlink(missing_ok=True)
        return errors

    meta = {
        "commit_sha": commit_sha,
        "generated_utc": dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "sanitized": True,
        "external_crates_count": len(sbom_external_union),
        "active_external_crates_count": (
            len(active_tree_crates) if active_tree_crates is not None else len(sbom_external_union)
        ),
        "files": [p.name for p in written_files],
    }
    meta_path = out_dir / "audit-metadata.json"
    meta_path.write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8", newline="\n")
    written_files.append(meta_path)

    sums_lines = [f"{sha256_file(p)}  {p.name}" for p in sorted(written_files, key=lambda x: x.name)]
    sums_path = out_dir / "SHA256SUMS.txt"
    sums_path.write_text("\n".join(sums_lines) + "\n", encoding="utf-8", newline="\n")
    return []


def _make_sample_workspace_sboms(
    raw_dir: Path,
    *,
    external_deps: list[tuple[str, str]],
) -> None:
    """Create minimal valid CycloneDX 1.5 SBOMs for all 3 workspace crates."""
    base_prefix = "path+file:///C:/Users/fakeuser/.codex/worktrees/rust-gpui/repo/rust/crates"
    for crate in ("sheet-core", "sheet-app", "sheet-desktop"):
        root_ref = f"{base_prefix}/{crate}#0.0.0-r3-s1"
        comps = []
        dep_refs = []
        deps = []
        if crate == "sheet-desktop":
            core_ref = f"{base_prefix}/sheet-core#0.0.0-r3-s1"
            comps.append(
                {
                    "type": "library",
                    "name": "sheet-core",
                    "version": "0.0.0-r3-s1",
                    "bom-ref": core_ref,
                }
            )
            dep_refs.append(core_ref)
            deps.append({"ref": core_ref, "dependsOn": []})
        for name, ver in external_deps:
            ref = f"pkg:cargo/{name}@{ver}"
            comps.append({"type": "library", "name": name, "version": ver, "bom-ref": ref})
            dep_refs.append(ref)
            deps.append({"ref": ref, "dependsOn": []})
        sbom = {
            "bomFormat": "CycloneDX",
            "specVersion": "1.5",
            "metadata": {
                "component": {
                    "type": "library" if crate != "sheet-desktop" else "application",
                    "name": crate,
                    "version": "0.0.0-r3-s1",
                    "bom-ref": root_ref,
                }
            },
            "components": comps,
            "dependencies": [{"ref": root_ref, "dependsOn": dep_refs}, *deps],
        }
        (raw_dir / f"{crate}.cdx.json").write_text(json.dumps(sbom), encoding="utf-8")


def run_self_test() -> int:
    tmp = Path(tempfile.mkdtemp(prefix="sanitize-rust-audit-selftest-"))
    try:
        # 1. Clean 3-SBOM + multi-license NOTICE (including dual-licensed crate listed twice)
        raw_ok = tmp / "raw_ok"
        out_ok = tmp / "out_ok"
        raw_ok.mkdir()
        _make_sample_workspace_sboms(
            raw_ok,
            external_deps=[("thiserror", "2.0.24"), ("sha2", "0.10.9")],
        )
        (raw_ok / "features.txt").write_text(
            "sheet-desktop v0.0.0-r3-s1 (C:\\Users\\fakeuser\\.codex\\worktrees\\rust-gpui\\repo\\rust\\crates\\sheet-desktop)\n",
            encoding="utf-8",
        )
        (raw_ok / "notices.txt").write_text(
            "MIT License (MIT)\n"
            "- thiserror 2.0.24 https://github.com/dtolnay/thiserror\n"
            "- sha2 0.10.9 https://github.com/RustCrypto/hashes\n\n"
            "Apache License 2.0 (Apache-2.0)\n"
            "- thiserror 2.0.24 https://github.com/dtolnay/thiserror\n"
            "- sha2 0.10.9 https://github.com/RustCrypto/hashes\n",
            encoding="utf-8",
        )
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

        # 2. Version mismatch: SBOM has sha2 0.10.9, NOTICE has sha2 0.0.0 (AUD-61 repro!)
        raw_ver = tmp / "raw_ver"
        out_ver = tmp / "out_ver"
        raw_ver.mkdir()
        _make_sample_workspace_sboms(raw_ver, external_deps=[("sha2", "0.10.9")])
        (raw_ver / "notices.txt").write_text("MIT (MIT)\n- sha2 0.0.0\n", encoding="utf-8")
        errs_ver = sanitize_directory(raw_ver, out_ver, commit_sha="0" * 40)
        if not any("[sbom-notice-missing]" in e for e in errs_ver) or not any(
            "[sbom-notice-extra]" in e for e in errs_ver
        ):
            print(f"SELF_TEST_FAILED(version mismatch not detected): {errs_ver}", file=sys.stderr)
            return 1
        if list(out_ver.iterdir()):
            print("SELF_TEST_FAILED(outputs not cleaned on version mismatch)", file=sys.stderr)
            return 1

        # 3. Missing notices.txt (AUD-61 repro!)
        raw_nonotice = tmp / "raw_nonotice"
        out_nonotice = tmp / "out_nonotice"
        raw_nonotice.mkdir()
        _make_sample_workspace_sboms(raw_nonotice, external_deps=[("sha2", "0.10.9")])
        errs_nn = sanitize_directory(raw_nonotice, out_nonotice, commit_sha="0" * 40)
        if not any("[notice-missing]" in e for e in errs_nn):
            print(f"SELF_TEST_FAILED(missing notice not detected): {errs_nn}", file=sys.stderr)
            return 1

        # 4. Empty notices.txt
        raw_empty = tmp / "raw_empty"
        out_empty = tmp / "out_empty"
        raw_empty.mkdir()
        _make_sample_workspace_sboms(raw_empty, external_deps=[("sha2", "0.10.9")])
        (raw_empty / "notices.txt").write_text("   \n\n", encoding="utf-8")
        errs_emp = sanitize_directory(raw_empty, out_empty, commit_sha="0" * 40)
        if not any("[notice-empty]" in e for e in errs_emp):
            print(f"SELF_TEST_FAILED(empty notice not detected): {errs_emp}", file=sys.stderr)
            return 1

        # 5. Missing mandatory SBOM
        raw_nosbom = tmp / "raw_nosbom"
        out_nosbom = tmp / "out_nosbom"
        raw_nosbom.mkdir()
        _make_sample_workspace_sboms(raw_nosbom, external_deps=[("sha2", "0.10.9")])
        (raw_nosbom / "sheet-core.cdx.json").unlink()
        (raw_nosbom / "notices.txt").write_text("MIT (MIT)\n- sha2 0.10.9\n", encoding="utf-8")
        errs_ns = sanitize_directory(raw_nosbom, out_nosbom, commit_sha="0" * 40)
        if not any("[sbom-missing]" in e for e in errs_ns):
            print(f"SELF_TEST_FAILED(missing SBOM not detected): {errs_ns}", file=sys.stderr)
            return 1

        # 6. Partial package name match must NOT pass (`sha2` vs `sha2-asm`)
        raw_partial = tmp / "raw_partial"
        out_partial = tmp / "out_partial"
        raw_partial.mkdir()
        _make_sample_workspace_sboms(raw_partial, external_deps=[("sha2", "0.10.9")])
        (raw_partial / "notices.txt").write_text("MIT (MIT)\n- sha2-asm 0.10.9\n", encoding="utf-8")
        errs_part = sanitize_directory(raw_partial, out_partial, commit_sha="0" * 40)
        if not any("[sbom-notice-missing]" in e for e in errs_part):
            print(f"SELF_TEST_FAILED(partial name match passed): {errs_part}", file=sys.stderr)
            return 1

        # 7. Multiple versions of the same package: missing one version must fail
        raw_multi = tmp / "raw_multi"
        out_multi = tmp / "out_multi"
        raw_multi.mkdir()
        _make_sample_workspace_sboms(
            raw_multi,
            external_deps=[("windows-targets", "0.52.6"), ("windows-targets", "0.53.0")],
        )
        (raw_multi / "notices.txt").write_text(
            "MIT (MIT)\n- windows-targets 0.52.6\n", encoding="utf-8"
        )
        errs_m = sanitize_directory(raw_multi, out_multi, commit_sha="0" * 40)
        if not any("[sbom-notice-missing]" in e and "0.53.0" in e for e in errs_m):
            print(f"SELF_TEST_FAILED(multi-version missing not detected): {errs_m}", file=sys.stderr)
            return 1

        # 8. Leaked secret/forbidden path must block output without echoing secret
        raw_bad = tmp / "raw_bad"
        out_bad = tmp / "out_bad"
        raw_bad.mkdir()
        _make_sample_workspace_sboms(raw_bad, external_deps=[("sha2", "0.10.9")])
        (raw_bad / "notices.txt").write_text("MIT (MIT)\n- sha2 0.10.9\n", encoding="utf-8")
        (raw_bad / "leaked.txt").write_text(
            "C:\\Users\\secretperson\\private\\app_icon_v3.png\n", encoding="utf-8"
        )
        errs_bad = sanitize_directory(raw_bad, out_bad, commit_sha="0" * 40)
        if not any("[privacy:" in e for e in errs_bad):
            print("SELF_TEST_FAILED(leaked path not detected)", file=sys.stderr)
            return 1
        if any("secretperson" in e for e in errs_bad):
            print("SELF_TEST_FAILED(secret echoed in error message)", file=sys.stderr)
            return 1
        if list(out_bad.iterdir()):
            print("SELF_TEST_FAILED(outputs not cleaned on privacy violation)", file=sys.stderr)
            return 1

        # 9. Dangling dependency reference in SBOM must fail
        raw_dangling = tmp / "raw_dangling"
        out_dangling = tmp / "out_dangling"
        raw_dangling.mkdir()
        _make_sample_workspace_sboms(raw_dangling, external_deps=[("sha2", "0.10.9")])
        (raw_dangling / "notices.txt").write_text("MIT (MIT)\n- sha2 0.10.9\n", encoding="utf-8")
        bad_sbom = json.loads((raw_dangling / "sheet-desktop.cdx.json").read_text(encoding="utf-8"))
        bad_sbom["dependencies"][0]["dependsOn"].append("pkg:cargo/nonexistent@0.0.0")
        (raw_dangling / "sheet-desktop.cdx.json").write_text(json.dumps(bad_sbom), encoding="utf-8")
        errs_d = sanitize_directory(raw_dangling, out_dangling, commit_sha="0" * 40)
        if not any("[sbom-dangling-dep]" in e for e in errs_d):
            print(f"SELF_TEST_FAILED(dangling ref not detected): {errs_d}", file=sys.stderr)
            return 1

        # 10. Duplicate bom-ref in SBOM must fail
        raw_dup = tmp / "raw_dup"
        out_dup = tmp / "out_dup"
        raw_dup.mkdir()
        _make_sample_workspace_sboms(raw_dup, external_deps=[("sha2", "0.10.9")])
        (raw_dup / "notices.txt").write_text("MIT (MIT)\n- sha2 0.10.9\n", encoding="utf-8")
        dup_sbom = json.loads((raw_dup / "sheet-desktop.cdx.json").read_text(encoding="utf-8"))
        dup_sbom["components"].append(dict(dup_sbom["components"][-1]))
        (raw_dup / "sheet-desktop.cdx.json").write_text(json.dumps(dup_sbom), encoding="utf-8")
        errs_dup = sanitize_directory(raw_dup, out_dup, commit_sha="0" * 40)
        if not any("[sbom-dup-ref]" in e for e in errs_dup):
            print(f"SELF_TEST_FAILED(duplicate bom-ref not detected): {errs_dup}", file=sys.stderr)
            return 1

        # 11. AUD-78: libwebp-sys without upstream libwebp BSD-3-Clause text in notices.txt must fail
        raw_lws = tmp / "raw_lws"
        out_lws = tmp / "out_lws"
        raw_lws.mkdir()
        _make_sample_workspace_sboms(raw_lws, external_deps=[("libwebp-sys", "0.9.6")])
        (raw_lws / "notices.txt").write_text(
            "MIT License (MIT)\n- libwebp-sys 0.9.6\n", encoding="utf-8"
        )
        errs_lws = sanitize_directory(raw_lws, out_lws, commit_sha="0" * 40)
        if not any("[notice-upstream-libwebp-missing]" in e for e in errs_lws):
            print(
                f"SELF_TEST_FAILED(missing upstream libwebp notice not detected): {errs_lws}",
                file=sys.stderr,
            )
            return 1
        (raw_lws / "notices.txt").write_text(
            "MIT License (MIT)\n- libwebp-sys 0.9.6\n\n"
            "Copyright (c) 2010, Google Inc. All rights reserved.\n"
            "Redistribution and use in source and binary forms\n"
            "Neither the name of Google nor the names of its contributors\n",
            encoding="utf-8",
        )
        errs_lws_ok = sanitize_directory(raw_lws, out_lws, commit_sha="0" * 40)
        if errs_lws_ok:
            print(f"SELF_TEST_FAILED(valid upstream libwebp notice failed): {errs_lws_ok}", file=sys.stderr)
            return 1
    finally:
        shutil.rmtree(tmp, ignore_errors=True)

    print("SANITIZE_RUST_AUDIT_SELFTEST_OK (11/11 cases passed)")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Sanitize and verify public Rust audit artifacts (AUD-55 / AUD-61)"
    )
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
