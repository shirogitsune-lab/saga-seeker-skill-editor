"""GUI application bootstrap."""

from __future__ import annotations

import sys

from PySide6.QtCore import QCoreApplication, QSettings, QTimer, QTranslator
from PySide6.QtGui import QIcon
from PySide6.QtWidgets import QApplication

from saga_seeker_skill_editor.gui.main_window import MainWindow
from saga_seeker_skill_editor.gui.theme_manager import (
    APPLICATION_NAME,
    ORGANIZATION_NAME,
    ThemeId,
    ThemeManager,
)
from saga_seeker_skill_editor.gui.window_preferences import show_with_startup_display
from saga_seeker_skill_editor.resources import resource_path


class JapaneseDialogTranslator(QTranslator):
    """Translate the standard buttons used by the application's Qt dialogs."""

    _labels = {
        ("QPlatformTheme", "&Yes"): "はい(&Y)",
        ("QPlatformTheme", "&No"): "いいえ(&N)",
        ("QPlatformTheme", "Cancel"): "キャンセル",
        ("QPlatformTheme", "OK"): "確認",
        ("QMessageBox", "Show Details..."): "詳細を表示",
        ("QMessageBox", "Hide Details..."): "詳細を非表示",
    }

    def isEmpty(self) -> bool:  # noqa: N802
        return False

    def translate(
        self, context: str, sourceText: str, disambiguation: str | None = None, n: int = -1
    ) -> str | None:
        return self._labels.get((context, sourceText))


def run_gui(
    argv: list[str] | None = None,
    *,
    startup_theme: str | None = None,
    exit_after_ms: int | None = None,
) -> int:
    QCoreApplication.setOrganizationName(ORGANIZATION_NAME)
    QCoreApplication.setApplicationName(APPLICATION_NAME)
    app = QApplication(sys.argv if argv is None else argv)
    translator = JapaneseDialogTranslator(app)
    app.installTranslator(translator)
    theme_manager = ThemeManager(app, settings=QSettings(ORGANIZATION_NAME, APPLICATION_NAME))
    theme_manager.restore_theme()
    if startup_theme is not None:
        requested_theme = ThemeId(startup_theme)
        result = theme_manager.apply_theme(requested_theme, persist=False)
        if result.applied != requested_theme or result.used_fallback:
            return 3
    icon_path = resource_path("assets/kanaria.ico")
    if icon_path.exists():
        app.setWindowIcon(QIcon(str(icon_path)))
    window = MainWindow(theme_manager=theme_manager)
    if startup_theme is not None and window.personality_catalog_error:
        return 4
    if icon_path.exists():
        window.setWindowIcon(QIcon(str(icon_path)))
    show_with_startup_display(window, window.startup_display_mode)
    if exit_after_ms is not None:
        QTimer.singleShot(max(0, exit_after_ms), app.quit)
    return app.exec()
