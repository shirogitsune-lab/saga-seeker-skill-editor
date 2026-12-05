from __future__ import annotations

import base64
from datetime import datetime, timezone
from pathlib import Path
from uuid import UUID

from PySide6.QtCore import QSettings, Qt
from PySide6.QtGui import QColor, QImage
from PySide6.QtTest import QTest
from PySide6.QtWidgets import QApplication, QFileDialog, QMessageBox
import pytest

from saga_seeker_skill_editor.core.character_sheet import (
    CharacterSheetDraft, create_character_sheet, load_character_sheet, render_character_sheet,
)
from saga_seeker_skill_editor.core.file_writer import SaveError
from saga_seeker_skill_editor.core.phase0_candidate_sheet import GenerationInputs
from saga_seeker_skill_editor.gui.image_crop_dialog import ImageCropDialog
from saga_seeker_skill_editor.gui.image_pipeline import ImageSafetyError
from saga_seeker_skill_editor.gui.main_window import MainWindow
from saga_seeker_skill_editor.gui.theme_manager import ThemeId, ThemeManager
from saga_seeker_skill_editor.resources import resource_path


@pytest.fixture
def editor(monkeypatch, tmp_path):
    monkeypatch.setenv("QT_QPA_PLATFORM", "offscreen")
    app = QApplication.instance() or QApplication([])
    settings = QSettings(str(tmp_path / "qt.ini"), QSettings.Format.IniFormat)
    window = MainWindow(theme_manager=ThemeManager(app, settings=settings))
    source = tmp_path / "source.html"
    initial = load_character_sheet(create_character_sheet(
        icon_webp=b"synthetic-main-icon",
        generation=GenerationInputs(
            uuid_factory=lambda: UUID("123e4567-e89b-42d3-a456-426614174000"),
            clock=lambda: datetime(2026, 12, 5, tzinfo=timezone.utc),
            local_timezone=timezone.utc,
        ),
    ))
    draft = CharacterSheetDraft.from_sheet(initial)
    draft.set_name("Synthetic")
    raw = render_character_sheet(initial, draft)
    uri = b"data:image/webp;base64," + base64.b64encode(resource_path("assets/カナリア.webp").read_bytes())
    media = b'"icon": {"mime":"image/webp","dataUri":"' + uri + b'","unknown":19}'
    first = b'{ "label":"one", ' + media + b',"future":1 }'
    second = b'{ "label":"two", ' + media + b',"future":2 }'
    third = b'{ "label":"three", ' + media + b',"future":3 }'
    raw = raw.replace(
        b'"data": {',
        b'"data": { "voiceId" : "unknown-voice", "subIcons" : [ ' + first + b', ' + second + b', ' + third + b' ],',
        1,
    )
    source.write_bytes(raw)
    assert window.load_path(source)
    window.edit_tabs.setCurrentWidget(window.voice_and_icons_view)
    yield app, window, source, raw, (first, second, third), uri
    window.reset_edits()
    window.close()
    window.deleteLater()


def test_additional_icon_edits_validate_and_save_only_intended_bytes(editor, tmp_path, monkeypatch):
    app, window, source, raw, (first, second, third), uri = editor
    view = window.voice_and_icons_view.additional_icons
    view.items.setCurrentRow(1)
    assert view.purpose.text() == "two"
    assert not window.unsaved_changes
    view.purpose.setText("🐈" * 21)
    assert view.purpose.text() == "🐈" * 21
    assert "21" in view.count.text() and "20" in view.count.text()
    assert not window.save_button.isEnabled()
    monkeypatch.setattr(window, "_present_validation_error", lambda _message: None)
    assert not window.save_as()
    view.purpose.setText("two")
    assert not window.unsaved_changes and window.save_button.isEnabled()

    view.purpose.setText("three")
    assert "同じ用途" in view.hint.text() and window.save_button.isEnabled()
    view.purpose.setText("edited")
    view.move_up.click()
    assert view.items.currentRow() == 0 and view.purpose.text() == "edited"

    view.items.setCurrentRow(1)
    def cancel_delete(box):
        assert box.textFormat() == Qt.TextFormat.PlainText and "2" in box.text()
        assert box.defaultButton().text() == "キャンセル"
        return QMessageBox.StandardButton.Cancel

    monkeypatch.setattr(QMessageBox, "exec", cancel_delete)
    view.delete_button.click()
    assert view.items.count() == 3
    monkeypatch.setattr(QMessageBox, "exec", lambda *_args: QMessageBox.StandardButton.Yes)
    view.delete_button.click()
    assert view.items.count() == 2

    view.items.setCurrentRow(0)
    selected_image = tmp_path / "source.png"
    image = QImage(40, 20, QImage.Format.Format_RGB32)
    image.fill(QColor("blue"))
    for x in range(20):
        for y in range(20):
            image.setPixelColor(x, y, QColor("red"))
    assert image.save(str(selected_image))
    monkeypatch.setattr(QFileDialog, "getOpenFileName", lambda *_args: (str(selected_image), ""))

    def accept_crop(dialog):
        selected_image.write_bytes(b"changed after the file was read")
        dialog.x_spin.setValue(20)
        return ImageCropDialog.DialogCode.Accepted

    monkeypatch.setattr(ImageCropDialog, "exec", accept_crop)
    view.replace_button.click()
    assert view.items.currentRow() == 0 and view.purpose.text() == "edited"
    original_target = tmp_path / "edited.html"
    monkeypatch.setattr(window, "_present_error_dialog", lambda _error: None)
    monkeypatch.setattr(QFileDialog, "getSaveFileName", lambda *_args, **_kwargs: (str(source), ""))
    assert not window.save_as()
    monkeypatch.setattr(QFileDialog, "getSaveFileName", lambda *_args, **_kwargs: (str(original_target), ""))

    def fail_save(*_args, **_kwargs):
        raise SaveError("synthetic write failure")

    with monkeypatch.context() as failure:
        failure.setattr("saga_seeker_skill_editor.gui.main_window.atomic_save_bytes", fail_save)
        assert not window.save_as()
    assert not original_target.exists()
    assert window.unsaved_changes and view.purpose.text() == "edited"
    assert window.save_as()
    committed = original_target.read_bytes()
    assert source.read_bytes() == raw
    saved_sheet = load_character_sheet(committed)
    edited_uri = saved_sheet.sub_icons[0].data_uri.encode("ascii")
    decoded = QImage.fromData(base64.b64decode(edited_uri.split(b",", 1)[1]), "WEBP")
    assert (decoded.width(), decoded.height()) == (512, 512)
    chosen_color = decoded.pixelColor(256, 256)
    assert chosen_color.blue() > 230 and chosen_color.red() < 30
    expected = raw.replace(
        first + b", " + second + b", " + third,
        second.replace(b'"two"', b'"edited"').replace(uri, edited_uri) + b", " + third,
    )
    assert committed == expected
    assert [icon.label for icon in saved_sheet.sub_icons] == ["edited", "three"]
    assert window.load_path(original_target)
    assert view.items.count() == 2 and not window.unsaved_changes
    view.delete_button.click()
    assert view.items.count() == 1 and not view.delete_button.isEnabled()
    view.delete_button.click()
    assert view.items.count() == 1


def test_additional_icon_cancel_and_invalid_image_keep_the_draft(editor, tmp_path, monkeypatch):
    app, window, source, raw, _objects, _uri = editor
    view = window.voice_and_icons_view.additional_icons
    view.purpose.setText("pending")
    current_draft = window.character_draft
    pending = render_character_sheet(window.sheet, current_draft)
    monkeypatch.setattr(QFileDialog, "getOpenFileName", lambda *_args: ("", ""))
    view.replace_button.click()
    assert render_character_sheet(window.sheet, current_draft) == pending

    valid = tmp_path / "image.webp"
    valid.write_bytes(resource_path("assets/カナリア.webp").read_bytes())
    monkeypatch.setattr(QFileDialog, "getOpenFileName", lambda *_args: (str(valid), ""))
    monkeypatch.setattr(ImageCropDialog, "exec", lambda _dialog: ImageCropDialog.DialogCode.Rejected)
    view.replace_button.click()
    errors = []
    monkeypatch.setattr(window, "_present_error_dialog", errors.append)
    valid.write_bytes(b"invalid image")
    view.replace_button.click()
    assert len(errors) == 1

    valid.write_bytes(resource_path("assets/カナリア.webp").read_bytes())
    monkeypatch.setattr(ImageCropDialog, "exec", lambda _dialog: ImageCropDialog.DialogCode.Accepted)

    def fail_encode(_dialog):
        raise ImageSafetyError("synthetic encoding failure")

    monkeypatch.setattr(ImageCropDialog, "processed_webp", fail_encode)
    view.replace_button.click()
    assert len(errors) == 2
    assert render_character_sheet(window.sheet, current_draft) == pending
    assert window.character_draft is current_draft
    assert view.purpose.text() == "pending" and window.unsaved_changes
    assert source.read_bytes() == raw

    window.reset_edits()
    assert view.purpose.text() == "one" and not window.unsaved_changes



def test_additional_icon_selection_and_focus_in_three_themes(editor):
    app, window, _source, _raw, _objects, _uri = editor
    view = window.voice_and_icons_view.additional_icons
    window.show()
    window.activateWindow()
    for theme in ThemeId:
        assert window.theme_manager.apply_theme(theme, persist=False).applied == theme
        view.items.setCurrentRow(0)
        view.items.setFocus()
        app.processEvents()
        assert view.items.hasFocus()
        assert view.items.accessibleName() == "追加アイコンの登録順"
        QTest.keyClick(view.items, Qt.Key.Key_Down)
        assert view.purpose.text() == "two"
        assert view.purpose.accessibleName() == "追加アイコン2の用途"
        assert not window.unsaved_changes

        QTest.keyClick(view.items, Qt.Key.Key_Tab)
        assert view.purpose.hasFocus()
        assert "20文字" in view.purpose.accessibleDescription()
        view.move_up.setFocus()
        QTest.keyClick(view.move_up, Qt.Key.Key_Space)
        assert view.items.hasFocus()
        assert view.items.currentRow() == 0 and view.purpose.text() == "two"
        assert window.unsaved_changes
        window.reset_edits()
        assert not window.unsaved_changes


def test_invalid_icon_purpose_does_not_block_markdown(editor, tmp_path, monkeypatch):
    _app, window, _source, _raw, _objects, _uri = editor
    view = window.voice_and_icons_view.additional_icons
    view.purpose.setText("🐈" * 21)
    monkeypatch.setattr(window, "_present_validation_error", lambda _message: None)
    output = tmp_path / "character.md"
    monkeypatch.setattr(QFileDialog, "getSaveFileName", lambda *_args, **_kwargs: (str(output), ""))
    assert window.export_ai_markdown()
    exported = output.read_text(encoding="utf-8")
    assert "Synthetic" in exported and "🐈" not in exported
    assert view.purpose.text() == "🐈" * 21 and window.unsaved_changes


def test_edited_purpose_preserves_existing_nonbreaking_space(editor, tmp_path):
    _app, window, _source, raw, _objects, _uri = editor
    source = tmp_path / "label-with-space.html"
    updated = raw.replace(b'"one"', '"A\u00a0B"'.encode(), 1)
    source.write_bytes(updated)
    assert window.load_path(source)
    purpose = window.voice_and_icons_view.additional_icons.purpose
    purpose.end(False)
    QTest.keyClick(purpose, Qt.Key.Key_X)
    assert window.unsaved_changes
    QTest.keyClick(purpose, Qt.Key.Key_Backspace)
    assert not window.unsaved_changes
    assert render_character_sheet(window.sheet, window.character_draft) == updated
