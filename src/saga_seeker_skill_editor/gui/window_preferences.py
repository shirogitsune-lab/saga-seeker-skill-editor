"""Persistent window display preferences."""

from __future__ import annotations

from enum import Enum

from PySide6.QtCore import QSettings, QSize
from PySide6.QtGui import QGuiApplication
from PySide6.QtWidgets import QMainWindow, QStyle, QWidget


STARTUP_DISPLAY_KEY = "window/startup_display"


class StartupDisplayMode(str, Enum):
    WINDOWED = "windowed"
    MAXIMIZED = "maximized"


DEFAULT_STARTUP_DISPLAY = StartupDisplayMode.WINDOWED


def restore_startup_display(settings: QSettings) -> StartupDisplayMode:
    value = settings.value(STARTUP_DISPLAY_KEY)
    if value is None:
        return DEFAULT_STARTUP_DISPLAY
    try:
        return StartupDisplayMode(str(value))
    except ValueError:
        settings.setValue(STARTUP_DISPLAY_KEY, DEFAULT_STARTUP_DISPLAY.value)
        settings.sync()
        return DEFAULT_STARTUP_DISPLAY


def save_startup_display(settings: QSettings, mode: StartupDisplayMode) -> None:
    settings.setValue(STARTUP_DISPLAY_KEY, mode.value)
    settings.sync()


def fit_to_work_area(window: QWidget) -> None:
    parent = window.parentWidget()
    screen = QGuiApplication.screenAt(parent.window().frameGeometry().center()) if parent else None
    screen = screen or QGuiApplication.primaryScreen()
    if screen is None:
        return
    available = screen.availableSize()
    style = window.style()
    frame = 2 * style.pixelMetric(QStyle.PixelMetric.PM_DefaultFrameWidth, None, window)
    title = style.pixelMetric(QStyle.PixelMetric.PM_TitleBarHeight, None, window)
    maximum = available - QSize(frame, title + frame)
    if window.width() > maximum.width() or window.height() > maximum.height():
        window.resize(window.size().boundedTo(maximum))


def show_with_startup_display(window: QMainWindow, mode: StartupDisplayMode) -> None:
    if mode == StartupDisplayMode.MAXIMIZED:
        window.showMaximized()
    else:
        window.show()
