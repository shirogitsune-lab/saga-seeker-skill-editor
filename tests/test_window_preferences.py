from __future__ import annotations

import os
from pathlib import Path

import pytest

pytest.importorskip("PySide6")
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from PySide6.QtCore import QSettings, QSize  # noqa: E402
from PySide6.QtGui import QScreen  # noqa: E402
from PySide6.QtWidgets import QApplication, QDialogButtonBox, QMainWindow, QScrollArea  # noqa: E402

from saga_seeker_skill_editor.gui.image_crop_dialog import ImageCropDialog  # noqa: E402
from saga_seeker_skill_editor.gui.main_window import MainWindow  # noqa: E402
from saga_seeker_skill_editor.gui.theme_manager import ThemeManager  # noqa: E402
from saga_seeker_skill_editor.gui.window_preferences import (  # noqa: E402
    DEFAULT_STARTUP_DISPLAY,
    STARTUP_DISPLAY_KEY,
    StartupDisplayMode,
    restore_startup_display,
    show_with_startup_display,
)
from saga_seeker_skill_editor.resources import resource_path  # noqa: E402


def _app() -> QApplication:
    app = QApplication.instance()
    if app is None:
        app = QApplication([])
    return app


def _settings(path: Path) -> QSettings:
    return QSettings(str(path), QSettings.Format.IniFormat)


def test_unset_and_invalid_startup_display_use_safe_windowed_default(tmp_path: Path) -> None:
    settings = _settings(tmp_path / "settings.ini")
    assert DEFAULT_STARTUP_DISPLAY == StartupDisplayMode.WINDOWED
    assert restore_startup_display(settings) == StartupDisplayMode.WINDOWED
    assert not settings.contains(STARTUP_DISPLAY_KEY)

    settings.setValue(STARTUP_DISPLAY_KEY, "invalid")
    assert restore_startup_display(settings) == StartupDisplayMode.WINDOWED
    assert settings.value(STARTUP_DISPLAY_KEY) == StartupDisplayMode.WINDOWED.value


def test_startup_display_actions_are_exclusive_saved_and_restored(tmp_path: Path) -> None:
    settings_path = tmp_path / "settings.ini"
    first_manager = ThemeManager(_app(), settings=_settings(settings_path))
    first_manager.restore_theme()
    first = MainWindow(theme_manager=first_manager)

    assert first.startup_display_action_group.isExclusive()
    assert set(first.startup_display_actions) == set(StartupDisplayMode)
    assert first.startup_display_actions[StartupDisplayMode.WINDOWED].isChecked()
    assert first.startup_display_actions[StartupDisplayMode.MAXIMIZED].text() == "最大化表示"

    first.startup_display_actions[StartupDisplayMode.MAXIMIZED].trigger()

    assert first.startup_display_mode == StartupDisplayMode.MAXIMIZED
    assert first_manager.settings.value(STARTUP_DISPLAY_KEY) == "maximized"
    assert sum(action.isChecked() for action in first.startup_display_actions.values()) == 1

    second_manager = ThemeManager(_app(), settings=_settings(settings_path))
    second_manager.restore_theme()
    second = MainWindow(theme_manager=second_manager)
    assert second.startup_display_mode == StartupDisplayMode.MAXIMIZED
    assert second.startup_display_actions[StartupDisplayMode.MAXIMIZED].isChecked()


class _RecordingWindow(QMainWindow):
    def __init__(self) -> None:
        super().__init__()
        self.presentation = ""

    def show(self) -> None:
        self.presentation = "windowed"

    def showMaximized(self) -> None:  # noqa: N802
        self.presentation = "maximized"


@pytest.mark.parametrize(
    ("mode", "expected"),
    [
        (StartupDisplayMode.WINDOWED, "windowed"),
        (StartupDisplayMode.MAXIMIZED, "maximized"),
    ],
)
def test_startup_display_controls_how_window_is_shown(
    mode: StartupDisplayMode,
    expected: str,
) -> None:
    _app()
    window = _RecordingWindow()
    show_with_startup_display(window, mode)
    assert window.presentation == expected



def test_small_work_area_keeps_state_and_save_inside_all_editor_tabs(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    app = _app()
    monkeypatch.setattr(QScreen, "availableSize", lambda _screen: QSize(960, 516))
    manager = ThemeManager(app, settings=_settings(tmp_path / "compact.ini"))
    window = MainWindow(theme_manager=manager)
    assert window.width() <= 960 and window.height() < 516
    assert window.create_new_sheet()
    window.resize(944, 480)
    window.show()
    try:
        for index in range(window.edit_tabs.count()):
            window.edit_tabs.setCurrentIndex(index)
            app.processEvents()
            assert window.height() <= 480
            for control in (window.status_label, window.save_button):
                bounds = control.rect().translated(control.mapTo(window, control.rect().topLeft()))
                assert window.rect().contains(bounds)
                assert control.isVisible()
            assert window.edit_tabs.currentWidget().height() > 0
        window.edit_tabs.setCurrentIndex(window.memory_tab_index)
        memories = window.edit_tabs.currentWidget()
        assert isinstance(memories, QScrollArea)
        assert memories.verticalScrollBar().maximum() > 0
    finally:
        window.close()


def test_crop_controls_fit_under_preview_in_small_work_area() -> None:
    app = _app()
    dialog = ImageCropDialog(resource_path("assets/カナリア.webp").read_bytes())
    dialog.resize(580, 440)
    dialog.show()
    try:
        app.processEvents()
        assert dialog.height() <= 440
        buttons = dialog.findChild(QDialogButtonBox)
        assert dialog.rect().contains(buttons.geometry())
        assert dialog.x_spin.isVisible()
    finally:
        dialog.reject()
