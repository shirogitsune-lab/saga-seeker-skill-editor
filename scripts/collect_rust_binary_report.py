#!/usr/bin/env python3
"""Collect anonymized Windows PE DLL import tables and S3-09 synthetic WebP q90 sizes (AUD-78).

Explicitly distinguishes:
- `product_binary`: `SagaSeekerCharacterSheetEditor.exe` (re-verify final release binary before distribution)
- `encoder_linked_test_binary`: `s3_image_pipeline` test executable (actually links `image` + `webp` + `libwebp-sys`)

Outputs only anonymized relative/basename identifiers (zero absolute local paths).
"""

from __future__ import annotations

import argparse
import glob
import json
import re
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

IMAGE_SUBSYSTEM_WINDOWS_GUI = 2
IMAGE_SUBSYSTEM_WINDOWS_CUI = 3
PE_SUBSYSTEM_NAMES: dict[int, str] = {
    IMAGE_SUBSYSTEM_WINDOWS_GUI: "IMAGE_SUBSYSTEM_WINDOWS_GUI",
    IMAGE_SUBSYSTEM_WINDOWS_CUI: "IMAGE_SUBSYSTEM_WINDOWS_CUI",
}


def parse_pe_subsystem(path: Path) -> tuple[int, str]:
    """Parse Windows PE32+ Optional Header Subsystem field (offset opt+68) using pure stdlib."""
    data = path.read_bytes()
    if len(data) < 0x40 or data[:2] != b"MZ":
        raise ValueError(f"{path.name}: not a valid MZ/PE binary")
    pe_off = struct.unpack_from("<I", data, 0x3C)[0]
    if pe_off + 24 + 70 > len(data) or data[pe_off : pe_off + 4] != b"PE\0\0":
        raise ValueError(f"{path.name}: missing or truncated PE header")
    opt_off = pe_off + 24
    magic = struct.unpack_from("<H", data, opt_off)[0]
    if magic != 0x20B:
        raise ValueError(f"{path.name}: expected PE32+ (0x20b), got {magic:#x}")
    subsystem = struct.unpack_from("<H", data, opt_off + 68)[0]
    name = PE_SUBSYSTEM_NAMES.get(subsystem, f"UNKNOWN_SUBSYSTEM_{subsystem}")
    return subsystem, name


def validate_product_subsystem(
    *, binary_name: str, subsystem: int, expected: int, profile_label: str
) -> None:
    if subsystem != expected:
        actual_name = PE_SUBSYSTEM_NAMES.get(subsystem, f"UNKNOWN_{subsystem}")
        expected_name = PE_SUBSYSTEM_NAMES.get(expected, f"UNKNOWN_{expected}")
        raise ValueError(
            f"{binary_name} ({profile_label}): expected PE Subsystem {expected} "
            f"({expected_name}), got {subsystem} ({actual_name})"
        )


def _make_minimal_pe32plus(subsystem: int) -> bytes:
    """Build a minimal valid PE32+ byte sequence for --self-test (zero imports)."""
    pe_off = 0x40
    opt_size = 0xF0
    buf = bytearray(pe_off + 24 + opt_size)
    buf[0:2] = b"MZ"
    struct.pack_into("<I", buf, 0x3C, pe_off)
    buf[pe_off : pe_off + 4] = b"PE\0\0"
    struct.pack_into("<H", buf, pe_off + 6, 0)  # NumberOfSections
    struct.pack_into("<H", buf, pe_off + 20, opt_size)  # SizeOfOptionalHeader
    opt_off = pe_off + 24
    struct.pack_into("<H", buf, opt_off, 0x20B)  # PE32+
    struct.pack_into("<H", buf, opt_off + 68, subsystem)
    return bytes(buf)


def run_self_test() -> int:
    with tempfile.TemporaryDirectory(prefix="pe-subsys-selftest-") as td:
        base = Path(td)
        gui_exe = base / "gui.exe"
        cui_exe = base / "cui.exe"
        gui_exe.write_bytes(_make_minimal_pe32plus(IMAGE_SUBSYSTEM_WINDOWS_GUI))
        cui_exe.write_bytes(_make_minimal_pe32plus(IMAGE_SUBSYSTEM_WINDOWS_CUI))

        # (a) release GUI passes
        s_gui, n_gui = parse_pe_subsystem(gui_exe)
        assert (s_gui, n_gui) == (2, "IMAGE_SUBSYSTEM_WINDOWS_GUI")
        validate_product_subsystem(
            binary_name="gui.exe",
            subsystem=s_gui,
            expected=IMAGE_SUBSYSTEM_WINDOWS_GUI,
            profile_label="release",
        )
        # (b) release CUI rejected
        s_cui, n_cui = parse_pe_subsystem(cui_exe)
        assert (s_cui, n_cui) == (3, "IMAGE_SUBSYSTEM_WINDOWS_CUI")
        try:
            validate_product_subsystem(
                binary_name="cui.exe",
                subsystem=s_cui,
                expected=IMAGE_SUBSYSTEM_WINDOWS_GUI,
                profile_label="release",
            )
        except ValueError:
            pass
        else:
            print("COLLECT_BINARY_REPORT_SELFTEST_FAILED: release CUI was accepted", file=sys.stderr)
            return 1
        # (c) debug CUI passes
        validate_product_subsystem(
            binary_name="cui.exe",
            subsystem=s_cui,
            expected=IMAGE_SUBSYSTEM_WINDOWS_CUI,
            profile_label="debug",
        )
        # (d) debug GUI rejected
        try:
            validate_product_subsystem(
                binary_name="gui.exe",
                subsystem=s_gui,
                expected=IMAGE_SUBSYSTEM_WINDOWS_CUI,
                profile_label="debug",
            )
        except ValueError:
            pass
        else:
            print("COLLECT_BINARY_REPORT_SELFTEST_FAILED: debug GUI was accepted", file=sys.stderr)
            return 1

        # (e) CLI --require-release rejects missing release binary
        rust_root = base / "rust_e"
        (rust_root / "target" / "debug" / "deps").mkdir(parents=True)
        (rust_root / "target" / "release").mkdir(parents=True)
        (rust_root / "target" / "debug" / "SagaSeekerCharacterSheetEditor.exe").write_bytes(
            _make_minimal_pe32plus(IMAGE_SUBSYSTEM_WINDOWS_CUI)
        )
        (rust_root / "target" / "debug" / "deps" / "s3_image_pipeline-test.exe").write_bytes(
            _make_minimal_pe32plus(IMAGE_SUBSYSTEM_WINDOWS_CUI)
        )
        out_e = base / "out_e.json"
        rc_e = subprocess.run(
            [sys.executable, str(Path(__file__).resolve()), "--rust-dir", str(rust_root), "--require-release", "--out", str(out_e)],
            capture_output=True,
            text=True,
            check=False,
        )
        if rc_e.returncode == 0 or out_e.exists():
            print("COLLECT_BINARY_REPORT_SELFTEST_FAILED: missing release with --require-release was accepted", file=sys.stderr)
            return 1

        # (f) CLI --require-release rejects release binary with CUI subsystem (3)
        rel_exe = rust_root / "target" / "release" / "SagaSeekerCharacterSheetEditor.exe"
        rel_exe.write_bytes(_make_minimal_pe32plus(IMAGE_SUBSYSTEM_WINDOWS_CUI))
        out_f = base / "out_f.json"
        rc_f = subprocess.run(
            [sys.executable, str(Path(__file__).resolve()), "--rust-dir", str(rust_root), "--require-release", "--out", str(out_f)],
            capture_output=True,
            text=True,
            check=False,
        )
        if rc_f.returncode == 0 or out_f.exists():
            print("COLLECT_BINARY_REPORT_SELFTEST_FAILED: release CUI with --require-release was accepted", file=sys.stderr)
            return 1

        # (g) CLI --require-release accepts debug(3) + release(2) + encoder(3) and writes report fields
        rel_exe.write_bytes(_make_minimal_pe32plus(IMAGE_SUBSYSTEM_WINDOWS_GUI))
        out_g = base / "out_g.json"
        rc_g = subprocess.run(
            [sys.executable, str(Path(__file__).resolve()), "--rust-dir", str(rust_root), "--require-release", "--out", str(out_g)],
            capture_output=True,
            text=True,
            check=False,
        )
        if rc_g.returncode != 0 or not out_g.is_file():
            print(
                f"COLLECT_BINARY_REPORT_SELFTEST_FAILED: valid release+debug failed rc={rc_g.returncode} stderr={rc_g.stderr}",
                file=sys.stderr,
            )
            return 1
        rep_g = json.loads(out_g.read_text(encoding="utf-8"))
        assert rep_g["release_pe_verified"] is True, rep_g
        assert rep_g["require_release_enforced"] is True, rep_g
        assert rep_g["verified_profiles"] == ["debug", "release"], rep_g
        assert rep_g["expected_subsystems"] == {
            "product_binary_debug": IMAGE_SUBSYSTEM_WINDOWS_CUI,
            "product_binary_release": IMAGE_SUBSYSTEM_WINDOWS_GUI,
        }, rep_g
        subsystems = {b["role"].split(" ", 1)[0]: b["pe_subsystem"] for b in rep_g["binaries"]}
        assert subsystems["product_binary_debug"] == IMAGE_SUBSYSTEM_WINDOWS_CUI, subsystems
        assert subsystems["product_binary_release"] == IMAGE_SUBSYSTEM_WINDOWS_GUI, subsystems

    print("COLLECT_BINARY_REPORT_SELFTEST_OK (7/7 PE Subsystem cases passed)")
    return 0

WEBP_SIZE_RE = re.compile(
    r"S3-09 measured WebP q90 sizes:\s*png_quadrants_512=(\d+)\s*bytes,\s*cropped_webp_512=(\d+)\s*bytes"
)


def parse_pe_imports(path: Path) -> list[str]:
    """Parse Windows PE32+ Import Directory DLL names using pure stdlib."""
    data = path.read_bytes()
    if len(data) < 0x40 or data[:2] != b"MZ":
        raise ValueError(f"{path.name}: not a valid MZ/PE binary")
    pe_off = struct.unpack_from("<I", data, 0x3C)[0]
    if data[pe_off : pe_off + 4] != b"PE\0\0":
        raise ValueError(f"{path.name}: missing PE signature")
    num_sec = struct.unpack_from("<H", data, pe_off + 6)[0]
    opt_size = struct.unpack_from("<H", data, pe_off + 20)[0]
    opt_off = pe_off + 24
    magic = struct.unpack_from("<H", data, opt_off)[0]
    if magic != 0x20B:
        raise ValueError(f"{path.name}: expected PE32+ (0x20b), got {magic:#x}")
    imp_rva, _imp_size = struct.unpack_from("<II", data, opt_off + 112 + 8)
    if imp_rva == 0:
        return []
    sec_off = opt_off + opt_size
    secs: list[tuple[int, int, int]] = []
    for i in range(num_sec):
        s = sec_off + i * 40
        vsize, va, rsize, roff = struct.unpack_from("<IIII", data, s + 8)
        secs.append((va, max(vsize, rsize), roff))

    def rva2off(rva: int) -> int:
        for va, sz, roff in secs:
            if va <= rva < va + sz:
                return roff + (rva - va)
        raise ValueError(f"{path.name}: unmapped RVA {rva:#x}")

    off = rva2off(imp_rva)
    dlls: list[str] = []
    while True:
        _, _, _, name_rva, _ = struct.unpack_from("<IIIII", data, off)
        if name_rva == 0:
            break
        noff = rva2off(name_rva)
        end = data.index(b"\0", noff)
        dlls.append(data[noff:end].decode("ascii"))
        off += 20
    return dlls


def is_standard_windows_dll(dll: str) -> bool:
    low = dll.lower()
    return (
        low
        in {
            "kernel32.dll",
            "ntdll.dll",
            "user32.dll",
            "advapi32.dll",
            "bcryptprimitives.dll",
            "userenv.dll",
            "ws2_32.dll",
            "vcruntime140.dll",
            "vcruntime140_1.dll",
            "ucrtbase.dll",
            # Standard Windows 11 inbox GUI / DirectX / DirectWrite / UIAutomation DLLs (GPUI Kit R4-G1)
            "combase.dll",
            "comctl32.dll",
            "d3d11.dll",
            "dcomp.dll",
            "dwmapi.dll",
            "dwrite.dll",
            "dxgi.dll",
            "gdi32.dll",
            "gdiplus.dll",
            "icuuc.dll",
            "imm32.dll",
            "ole32.dll",
            "oleaut32.dll",
            "shell32.dll",
            "uiautomationcore.dll",
            "winmm.dll",
        }
        or low.startswith("api-ms-win-")
    )


def inspect_binary(path: Path, *, role: str, expected_subsystem: int | None = None) -> dict:
    dlls = parse_pe_imports(path)
    pe_subsystem, pe_subsystem_name = parse_pe_subsystem(path)
    if expected_subsystem is not None:
        validate_product_subsystem(
            binary_name=path.name,
            subsystem=pe_subsystem,
            expected=expected_subsystem,
            profile_label=role,
        )
    non_standard = [d for d in dlls if not is_standard_windows_dll(d)]
    return {
        "binary_name": path.name,
        "role": role,
        "size_bytes": path.stat().st_size,
        "pe_subsystem": pe_subsystem,
        "pe_subsystem_name": pe_subsystem_name,
        "imported_dlls": dlls,
        "non_standard_third_party_dlls": non_standard,
    }


def find_latest_matching(patterns: list[str]) -> Path | None:
    candidates: list[Path] = []
    for pat in patterns:
        for hit in glob.glob(pat):
            p = Path(hit)
            if p.is_file():
                candidates.append(p)
    if not candidates:
        return None
    candidates.sort(key=lambda p: p.stat().st_mtime, reverse=True)
    return candidates[0]


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Collect anonymized Windows PE imports, PE Subsystem, and S3-09 WebP size metrics (AUD-78 / AUD-136)"
    )
    parser.add_argument("--rust-dir", type=Path, help="Path to rust/ workspace")
    parser.add_argument("--out", type=Path, help="Output JSON path")
    parser.add_argument(
        "--run-size-probe",
        action="store_true",
        help="Run `cargo test -p sheet-core --test s3_image_pipeline --locked -- --nocapture` to capture S3-09 sizes",
    )
    parser.add_argument(
        "--require-release",
        action="store_true",
        help="Fail if target/release/SagaSeekerCharacterSheetEditor.exe is missing (AUD-136)",
    )
    parser.add_argument(
        "--self-test",
        action="store_true",
        help="Run PE Subsystem validator self-test and exit",
    )
    args = parser.parse_args()
    if args.self_test:
        return run_self_test()
    if args.rust_dir is None or args.out is None:
        parser.error("--rust-dir and --out are required unless --self-test is specified")

    rust_dir = args.rust_dir.resolve()
    webp_sizes: dict[str, int] | None = None
    if args.run_size_probe:
        proc = subprocess.run(
            [
                "cargo",
                "test",
                "-p",
                "sheet-core",
                "--test",
                "s3_image_pipeline",
                "s3_09_real_image_decode_exif_crop_and_512_webp_q90",
                "--locked",
                "--",
                "--nocapture",
            ],
            cwd=rust_dir,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            check=False,
        )
        if proc.returncode != 0:
            print(proc.stdout, file=sys.stderr)
            print(proc.stderr, file=sys.stderr)
            return proc.returncode
        m = WEBP_SIZE_RE.search(proc.stdout)
        if not m:
            print("COLLECT_BINARY_REPORT_FAILED: S3-09 WebP size line not found", file=sys.stderr)
            return 1
        webp_sizes = {
            "png_quadrants_512x512_webp_q90_bytes": int(m.group(1)),
            "cropped_webp_512x512_webp_q90_bytes": int(m.group(2)),
        }

    binaries: list[dict] = []
    verified_profiles: list[str] = []
    release_pe_verified = False
    prod_debug = rust_dir / "target" / "debug" / "SagaSeekerCharacterSheetEditor.exe"
    if prod_debug.is_file():
        binaries.append(
            inspect_binary(
                prod_debug,
                role="product_binary_debug (v3 Desktop; CUI console preserved for dev diagnostics)",
                expected_subsystem=IMAGE_SUBSYSTEM_WINDOWS_CUI,
            )
        )
        verified_profiles.append("debug")
    prod_release = rust_dir / "target" / "release" / "SagaSeekerCharacterSheetEditor.exe"
    if prod_release.is_file():
        binaries.append(
            inspect_binary(
                prod_release,
                role="product_binary_release (v3 Desktop; GUI subsystem required per AUD-136)",
                expected_subsystem=IMAGE_SUBSYSTEM_WINDOWS_GUI,
            )
        )
        verified_profiles.append("release")
        release_pe_verified = True
    elif args.require_release:
        print(
            "COLLECT_BINARY_REPORT_FAILED: --require-release set but target/release/SagaSeekerCharacterSheetEditor.exe not found",
            file=sys.stderr,
        )
        return 1
    if not binaries:
        print(
            "COLLECT_BINARY_REPORT_FAILED: renamed product binary SagaSeekerCharacterSheetEditor.exe not found",
            file=sys.stderr,
        )
        return 1

    s3_test_exe = find_latest_matching(
        [
            str(rust_dir / "target" / "debug" / "build" / "sheet-core" / "*" / "out" / "s3_image_pipeline-*.exe"),
            str(rust_dir / "target" / "debug" / "deps" / "s3_image_pipeline-*.exe"),
        ]
    )
    if s3_test_exe is None:
        print(
            "COLLECT_BINARY_REPORT_FAILED: encoder-linked s3_image_pipeline test binary not found",
            file=sys.stderr,
        )
        return 1
    binaries.append(
        inspect_binary(
            s3_test_exe,
            role="encoder_linked_test_binary (links image + webp + libwebp-sys)",
        )
    )

    for b in binaries:
        if b["non_standard_third_party_dlls"]:
            print(
                f"COLLECT_BINARY_REPORT_FAILED: unexpected third-party DLLs in {b['binary_name']}: {b['non_standard_third_party_dlls']}",
                file=sys.stderr,
            )
            return 1

    report = {
        "schema": "aud-78-binary-and-size-report-v1",
        "reproduce_commands": [
            "cd rust && cargo build --workspace --locked",
            "cd rust && cargo build --release -p sheet-desktop --bin SagaSeekerCharacterSheetEditor --locked",
            "python scripts/collect_rust_binary_report.py --rust-dir rust --run-size-probe --require-release --out work/binary-and-size-report.json",
        ],
        "pre_release_note": "Product binary must be re-verified after R4 GUI and release packaging link all final crates.",
        "release_pe_verified": release_pe_verified,
        "require_release_enforced": bool(args.require_release),
        "verified_profiles": verified_profiles,
        "expected_subsystems": {
            "product_binary_debug": IMAGE_SUBSYSTEM_WINDOWS_CUI,
            "product_binary_release": IMAGE_SUBSYSTEM_WINDOWS_GUI,
        },
        "binaries": binaries,
        "synthetic_webp_q90_sizes": webp_sizes,
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(f"COLLECT_BINARY_REPORT_OK: {len(binaries)} binaries verified, 0 third-party DLLs")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
