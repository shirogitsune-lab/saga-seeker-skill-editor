from pathlib import Path
import subprocess
import sys

from saga_seeker_skill_editor import __version__


def test_windows_version_resource_matches_application(tmp_path: Path) -> None:
    root = Path(__file__).resolve().parents[1]
    destination = tmp_path / "windows-version.txt"
    subprocess.run(
        [sys.executable, str(root / "scripts/windows_version_info.py"), str(destination)],
        check=True,
    )
    text = destination.read_text(encoding="utf-8")
    parts = (*[int(part) for part in __version__.split(".")], 0)
    assert f"filevers={parts}" in text
    assert f"prodvers={parts}" in text
    assert f"StringStruct('FileVersion', '{__version__}')" in text
    assert f"StringStruct('ProductVersion', '{__version__}')" in text
