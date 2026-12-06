from pathlib import Path
import runpy
import sys
from types import ModuleType


def test_frozen_qt_gui_hook_drops_only_the_unused_pdf_and_virtual_keyboard_plugins(monkeypatch):
    hook = Path(__file__).resolve().parents[1] / "scripts/pyinstaller-hooks/hook-PySide6.QtGui.py"
    generated_binaries = [
        (r"C:\Qt\plugins\imageformats\qpdf.dll", "PySide6/plugins/imageformats"),
        (r"C:\Qt\plugins\platforminputcontexts\qtvirtualkeyboardplugin.dll", "PySide6/plugins/platforminputcontexts"),
        (r"C:\Qt\plugins\platforms\qwindows.dll", "PySide6/plugins/platforms"),
        (r"C:\Qt\plugins\imageformats\qjpeg.dll", "PySide6/plugins/imageformats"),
        (r"C:\Qt\plugins\imageformats\qwebp.dll", "PySide6/plugins/imageformats"),
    ]
    imports = ["PySide6.QtCore"]
    resources = [("qtbase_ja.qm", "PySide6/translations")]
    qt = ModuleType("PyInstaller.utils.hooks.qt")

    def stock_hook(hook_filename):
        assert hook_filename == str(hook)
        return imports, generated_binaries, resources

    qt.add_qt6_dependencies = stock_hook
    monkeypatch.setitem(sys.modules, qt.__name__, qt)
    result = runpy.run_path(str(hook))

    assert result["binaries"] == generated_binaries[2:]
    assert result["hiddenimports"] == imports
    assert result["datas"] == resources
