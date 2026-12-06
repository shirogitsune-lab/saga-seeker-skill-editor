from __future__ import annotations

import os

import pytest

pytest.importorskip("PySide6")
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from PySide6.QtCore import Qt  # noqa: E402
from PySide6.QtTest import QTest  # noqa: E402
from PySide6.QtWidgets import QApplication, QDialogButtonBox, QMessageBox  # noqa: E402
from saga_seeker_skill_editor.gui import app as gui_app  # noqa: E402


def test_japanese_qt_buttons_keep_roles_defaults_and_keyboard_behavior() -> None:
    app = QApplication.instance() or QApplication([])
    translator = gui_app.JapaneseDialogTranslator(app)
    assert app.installTranslator(translator)
    try:
        buttons = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel)
        assert buttons.button(QDialogButtonBox.StandardButton.Ok).text() == "確認"
        cancel = buttons.button(QDialogButtonBox.StandardButton.Cancel)
        assert cancel.text() == "キャンセル"
        assert buttons.buttonRole(cancel) == QDialogButtonBox.ButtonRole.RejectRole

        box = QMessageBox()
        yes, no = QMessageBox.StandardButton.Yes, QMessageBox.StandardButton.No
        box.setStandardButtons(yes | no)
        box.setDefaultButton(no)
        box.setDetailedText("診断")
        assert box.button(yes).text() == "はい(&Y)"
        assert box.button(no).text() == "いいえ(&N)"
        details = next(button for button in box.buttons() if button.text() == "詳細を表示")
        box.show()
        details.click()
        assert details.text() == "詳細を非表示"
        box.defaultButton().setFocus()
        QTest.keyClick(box, Qt.Key.Key_Return)
        assert box.result() == no
        box.show()
        QTest.keyClick(box, Qt.Key.Key_Escape)
        assert box.result() == no
        box.close()
    finally:
        app.removeTranslator(translator)
