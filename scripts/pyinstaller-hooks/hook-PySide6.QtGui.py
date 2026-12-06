"""Keep the stock QtGui hook and omit the unused Windows PDF and QML input plugins."""

from pathlib import PureWindowsPath

from PyInstaller.utils.hooks.qt import add_qt6_dependencies


hiddenimports, binaries, datas = add_qt6_dependencies(__file__)
binaries = [
    entry for entry in binaries
    if PureWindowsPath(entry[0]).name.lower()
    not in {"qpdf.dll", "qtvirtualkeyboardplugin.dll"}
]
