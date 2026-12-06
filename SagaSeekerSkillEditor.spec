# -*- mode: python ; coding: utf-8 -*-

from pathlib import Path
import sys


root = Path.cwd()
icon = root / "assets" / "kanaria.ico"
assets = root / "assets"
styles = root / "src" / "saga_seeker_skill_editor" / "gui" / "styles"
data = root / "src" / "saga_seeker_skill_editor" / "data"
catalogs = [
    (str(data / name), "saga_seeker_skill_editor/data")
    for name in ("personality_keywords.csv", "default_skills.csv", "voice_presets.csv")
    if name != "voice_presets.csv" or (data / name).is_file()
]

a = Analysis(
    ["src/saga_seeker_skill_editor/main.py"],
    pathex=[str(root / "src")],
    binaries=[],
    datas=[
        (str(assets), "assets"),
        (str(styles), "saga_seeker_skill_editor/gui/styles"),
        (str(root / "LICENSE"), "licenses/application"),
        (str(root / "docs" / "THIRD_PARTY_NOTICES.md"), "licenses"),
        (str(root / "docs" / "licenses"), "licenses"),
        (str(Path(sys.base_prefix) / "LICENSE.txt"), "licenses/python"),
    ] + catalogs,
    hiddenimports=[],
    hookspath=[str(root / "scripts" / "pyinstaller-hooks")],
    hooksconfig={},
    runtime_hooks=[],
    excludes=["PIL", "Pillow"],
    noarchive=False,
    optimize=0,
)
pyz = PYZ(a.pure)

exe = EXE(
    pyz,
    a.scripts,
    a.binaries,
    a.datas,
    [],
    name="SagaSeekerSkillEditor",
    debug=False,
    bootloader_ignore_signals=False,
    strip=False,
    upx=True,
    upx_exclude=[],
    runtime_tmpdir=None,
    console=False,
    disable_windowed_traceback=False,
    argv_emulation=False,
    target_arch=None,
    codesign_identity=None,
    entitlements_file=None,
    icon=str(icon),
    version=str(root / "work" / "pyinstaller-spec" / "windows-version.txt"),
)
