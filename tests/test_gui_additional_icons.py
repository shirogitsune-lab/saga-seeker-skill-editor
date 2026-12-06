from __future__ import annotations

import base64
from datetime import datetime, timezone
from pathlib import Path
from uuid import UUID

from PySide6.QtCore import QEvent, QObject, QSettings, Qt
from PySide6.QtGui import QColor, QImage
from PySide6.QtTest import QTest
from PySide6.QtWidgets import QApplication, QFileDialog, QMessageBox, QPushButton
import pytest

from saga_seeker_skill_editor.core.character_sheet import (
    CharacterSheetDraft, create_character_sheet, load_character_sheet, render_character_sheet,
)
from saga_seeker_skill_editor.core.file_writer import SaveError, atomic_save_bytes
from saga_seeker_skill_editor.core.phase0_candidate_sheet import GenerationInputs
from saga_seeker_skill_editor.gui.image_crop_dialog import ImageCropDialog
from saga_seeker_skill_editor.gui.image_pipeline import ImageSafetyError
from saga_seeker_skill_editor.gui.main_window import MainWindow
from saga_seeker_skill_editor.gui.theme_manager import ThemeId, ThemeManager
from saga_seeker_skill_editor.resources import resource_path


@pytest.fixture
def editor(monkeypatch, tmp_path):
    monkeypatch.setenv("QT_QPA_PLATFORM", "offscreen")
    monkeypatch.setattr("saga_seeker_skill_editor.gui.main_window.load_voice_catalog", lambda: ())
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
    assert "42 / 20" in view.count.text()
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
    assert view.items.count() == 1 and view.delete_button.isEnabled()
    view.delete_button.click()
    assert view.items.count() == 0 and view.restore_button.isEnabled()
    view.restore_button.click()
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


@pytest.mark.parametrize("source_format", ["PNG", "JPEG", "WEBP"])
def test_register_image_on_new_sheet_after_success(editor, tmp_path, monkeypatch, source_format):
    app, window, _source, _raw, _objects, _uri = editor
    assert window.create_new_sheet()
    window.show()
    window.activateWindow()
    window.edit_tabs.setCurrentWidget(window.voice_and_icons_view)
    view = window.additional_icons_editor
    app.processEvents()
    assert "0 / 8" in view.capacity.text() and view.register_button.isEnabled()
    assert not window.unsaved_changes
    picked = tmp_path / f"icon-{source_format}.input"
    image = QImage(30, 20, QImage.Format.Format_RGB32)
    image.fill(QColor("blue"))
    assert image.save(str(picked), source_format)
    monkeypatch.setattr(QFileDialog, "getOpenFileName", lambda *_args: (str(picked), ""))
    monkeypatch.setattr(ImageCropDialog, "exec", lambda _dialog: ImageCropDialog.DialogCode.Accepted)
    view.register_button.setFocus()
    QTest.keyClick(view.register_button, Qt.Key.Key_Space)
    app.processEvents()

    assert view.purpose.hasFocus()
    assert view.items.count() == 1 and view.items.currentRow() == 0
    assert not view.preview.pixmap().isNull() and window.unsaved_changes
    assert "1 / 8" in view.capacity.text()
    assert "0 / 20" in view.count.text()
    assert view.purpose.text() == "" and not window.save_action.isEnabled()
    assert view.delete_button.text() == "追加を取り消す"
    view.delete_button.click()
    assert view.items.count() == 0 and not window.unsaved_changes
    assert view.register_button.hasFocus()
    view.register_button.click()
    view.purpose.setText("新規の用途")
    assert window.save_action.isEnabled()

    target = tmp_path / "created.html"
    monkeypatch.setattr(window, "_confirm_advisory_warnings", lambda _warnings: True)
    monkeypatch.setattr(QFileDialog, "getSaveFileName", lambda *_args, **_kwargs: (str(target), ""))
    assert window.save_as()
    assert window.load_path(target)
    saved = window.sheet
    assert [icon.label for icon in saved.sub_icons] == ["新規の用途"]
    decoded = QImage.fromData(base64.b64decode(saved.sub_icons[0].data_uri.split(",", 1)[1]), "WEBP")
    assert (decoded.width(), decoded.height()) == (512, 512)
    assert not window.unsaved_changes


def test_register_existing_to_capacity_cancellations_and_save_retry(editor, tmp_path, monkeypatch):
    app, window, source, raw, (_first, second, third), old_uri = editor
    view = window.additional_icons_editor
    view.purpose.setText("pending")
    original_draft = window.character_draft
    before = render_character_sheet(window.sheet, original_draft)
    webp = resource_path("assets/カナリア.webp").read_bytes()
    picked = tmp_path / "webp.input"
    picked.write_bytes(webp)

    monkeypatch.setattr(QFileDialog, "getOpenFileName", lambda *_args: ("", ""))
    view.register_button.click()
    monkeypatch.setattr(QFileDialog, "getOpenFileName", lambda *_args: (str(picked), ""))
    monkeypatch.setattr(ImageCropDialog, "exec", lambda _dialog: ImageCropDialog.DialogCode.Rejected)
    view.register_button.click()

    errors = []
    monkeypatch.setattr(window, "_present_error_dialog", errors.append)
    picked.write_bytes(b"\x89PNG\r\n\x1a\nbroken")
    view.register_button.click()
    assert len(errors) == 1
    picked.write_bytes(webp)
    monkeypatch.setattr(ImageCropDialog, "exec", lambda _dialog: ImageCropDialog.DialogCode.Accepted)
    def fail_conversion(_dialog):
        raise ImageSafetyError("synthetic encoder failure")
    with monkeypatch.context() as failure:
        failure.setattr(ImageCropDialog, "processed_webp", fail_conversion)
        view.register_button.click()
    assert len(errors) == 2
    assert render_character_sheet(window.sheet, original_draft) == before
    assert view.items.count() == 3 and view.items.currentRow() == 0
    assert view.purpose.text() == "pending" and window.unsaved_changes

    for index in range(4, 9):
        view.register_button.click()
        assert view.items.count() == index and view.items.currentRow() == index - 1
        view.purpose.setText(f"new {index}")
        app.processEvents()
    assert "8 / 8" in view.capacity.text() and "上限" in view.capacity.text()
    assert not view.register_button.isEnabled()
    monkeypatch.setattr(QFileDialog, "getOpenFileName", lambda *_args: pytest.fail("opened at capacity"))
    view.register_button.click()
    assert view.items.count() == 8

    target = tmp_path / "eight.html"
    monkeypatch.setattr(QFileDialog, "getSaveFileName", lambda *_args, **_kwargs: (str(target), ""))
    def fail_write(*_args, **_kwargs):
        raise SaveError("synthetic atomic write failure")
    with monkeypatch.context() as failure:
        failure.setattr("saga_seeker_skill_editor.gui.main_window.atomic_save_bytes", fail_write)
        assert not window.save_as() and not target.exists()
    assert window.character_draft is original_draft
    assert view.items.count() == 8 and window.unsaved_changes
    assert window.save_as()
    saved = target.read_bytes()
    assert second in saved and third in saved and saved.count(old_uri) >= 3
    assert source.read_bytes() == raw
    assert window.load_path(target)
    assert not window.unsaved_changes and view.items.count() == 8
    assert not view.register_button.isEnabled()


def test_save_legacy_sheet_with_voice_new_icon_and_name(editor, tmp_path, monkeypatch):
    from saga_seeker_skill_editor.core.voice_catalog import VoicePreset
    from saga_seeker_skill_editor.gui.voice_selection_dialog import VoiceSelectionDialog

    app, _previous_window, _source, raw, objects, _uri = editor
    old_fields = (
        b' "voiceId" : "unknown-voice", "subIcons" : [ ' + b", ".join(objects) + b" ],"
    )
    assert raw.count(old_fields) == 1
    original = raw.replace(old_fields, b"", 1)
    source = tmp_path / "legacy.html"
    source.write_bytes(original)
    voice = VoicePreset("synthetic-s4", "female", "adult", "calm", "検証用音声", "Test", "Test", "検証")
    monkeypatch.setattr("saga_seeker_skill_editor.gui.main_window.load_voice_catalog", lambda: (voice,))
    settings = QSettings(str(tmp_path / "legacy.ini"), QSettings.Format.IniFormat)
    window = MainWindow(theme_manager=ThemeManager(app, settings=settings))
    try:
        assert window.load_path(source)
        name = window.character_details_editor.name_edit
        name.selectAll()
        QTest.keyClicks(name, "Edited")
        window.edit_tabs.setCurrentWidget(window.voice_and_icons_view)

        def choose(dialog):
            dialog.results.setCurrentItem(dialog.results.topLevelItem(0))
            dialog.apply_button.click()
            return dialog.result()

        monkeypatch.setattr(VoiceSelectionDialog, "exec", choose)
        window.voice_and_icons_view.choose_voice.click()
        view = window.additional_icons_editor
        picked = resource_path("assets/カナリア.webp")
        monkeypatch.setattr(QFileDialog, "getOpenFileName", lambda *_args: (str(picked), ""))
        monkeypatch.setattr(ImageCropDialog, "exec", lambda _dialog: ImageCropDialog.DialogCode.Accepted)
        view.register_button.click()
        view.purpose.setText("複合編集")
        output = tmp_path / "combined.html"
        monkeypatch.setattr(QFileDialog, "getSaveFileName", lambda *_args, **_kwargs: (str(output), ""))
        assert window.save_as()
        assert window.load_path(output)
        assert window.sheet.character_name == "Edited"
        assert window.sheet.voice_id == voice.id
        assert [icon.label for icon in window.sheet.sub_icons] == ["複合編集"]
        assert source.read_bytes() == original
    finally:
        window.reset_edits()
        window.close()
        window.deleteLater()


def test_remove_voice_and_last_icon_in_gui_with_cancel_undo_and_save_retry(editor, tmp_path, monkeypatch):
    _app, window, _source, raw, objects, _uri = editor
    source = tmp_path / "last.html"
    only_one = raw.replace(b", ".join(objects), objects[0], 1)
    source.write_bytes(only_one)
    assert window.load_path(source)
    voice = window.voice_and_icons_view
    icons = window.additional_icons_editor
    assert voice.clear_voice.isEnabled() and icons.delete_button.isEnabled()
    voice.clear_voice.click()
    assert "解除" in voice.voice_hint.text()
    assert voice.clear_voice.text() == "解除を取り消す"
    voice.clear_voice.click()
    assert voice.voice.text() == "unknown-voice" and not window.unsaved_changes

    icons.purpose.setText("🐈" * 11)
    assert icons.purpose.text() == "🐈" * 11 and "22 / 20" in icons.count.text()
    assert not window.save_action.isEnabled()
    icons.purpose.setText("🐈" * 10)
    assert "20 / 20" in icons.count.text() and window.save_action.isEnabled()

    monkeypatch.setattr(QMessageBox, "exec", lambda *_args: QMessageBox.StandardButton.Cancel)
    icons.delete_button.click()
    assert icons.items.count() == 1 and icons.purpose.text() == "🐈" * 10
    monkeypatch.setattr(QMessageBox, "exec", lambda *_args: QMessageBox.StandardButton.Yes)
    icons.delete_button.click()
    assert icons.items.count() == 0 and icons.restore_button.isEnabled()
    icons.restore_button.click()
    assert icons.items.count() == 1 and icons.purpose.text() == "🐈" * 10
    assert not icons.preview.pixmap().isNull()

    voice.clear_voice.click()
    icons.delete_button.click()
    target = tmp_path / "removed.html"
    monkeypatch.setattr(window, "_present_error_dialog", lambda _error: None)
    monkeypatch.setattr(QFileDialog, "getSaveFileName", lambda *a, **kw: (str(source), ""))
    assert not window.save_as()
    assert source.read_bytes() == only_one
    monkeypatch.setattr(QFileDialog, "getSaveFileName", lambda *a, **kw: (str(target), ""))

    def fail_write(*_args, **_kwargs):
        raise SaveError("synthetic write failure")

    with monkeypatch.context() as failure:
        failure.setattr("saga_seeker_skill_editor.gui.main_window.atomic_save_bytes", fail_write)
        assert not window.save_as() and not target.exists()
    assert window.unsaved_changes and voice.clear_voice.isEnabled() and icons.restore_button.isEnabled()
    assert window.save_as()
    assert source.read_bytes() == only_one
    expected = only_one.replace(
        b' "voiceId" : "unknown-voice", "subIcons" : [ ' + objects[0] + b' ],', b"  ", 1
    )
    assert target.read_bytes() == expected
    assert window.load_path(target)
    assert "voiceId" not in window.sheet.data["data"] and "subIcons" not in window.sheet.data["data"]
    assert not window.unsaved_changes and not voice.clear_voice.isEnabled()
    assert not icons.restore_button.isVisible()


def test_saved_duplicate_purposes_still_warn_when_over_utf16_limit(editor, tmp_path):
    _app, window, _source, raw, _objects, _uri = editor
    legacy = ("🐈" * 11).encode()
    duplicate = tmp_path / "duplicate-legacy.html"
    duplicate.write_bytes(raw.replace(b'"one"', b'"' + legacy + b'"', 1).replace(
        b'"two"', b'"' + legacy + b'"', 1
    ))
    assert window.load_path(duplicate)
    view = window.additional_icons_editor
    assert "同じ用途" in view.hint.text() and "20文字分" in view.hint.text()
    assert window.save_action.isEnabled() and not window.unsaved_changes



def test_footer_returns_to_current_invalid_icon_in_display_order(editor, monkeypatch):
    app, window, source, raw, _, _ = editor
    window.resize(944, 480)
    window.show()
    window.activateWindow()
    app.processEvents()
    view = window.voice_and_icons_view.additional_icons
    with monkeypatch.context() as mocked_dialogs:
        mocked_dialogs.setattr(QFileDialog, "getSaveFileName", lambda *_a, **_k: (str(source), ""))
        mocked_dialogs.setattr(QMessageBox, "exec", lambda *_a: QMessageBox.StandardButton.Ok)
        assert not window.save_as()
    assert "原本" in window.status_detail_label.text()

    view.items.setCurrentRow(0)
    view.purpose.setFocus()
    view.purpose.setText("🐈" * 11)
    assert app.focusWidget() is view.purpose
    view.items.setCurrentRow(2)
    view.purpose.setText("   ")
    view.move_up.click()
    view.move_up.click()
    monkeypatch.setattr(QMessageBox, "exec", lambda *_: QMessageBox.StandardButton.Yes)
    view.items.setCurrentRow(2)
    view.delete_button.click()

    window.edit_tabs.setCurrentIndex(window.basic_tab_index)
    app.processEvents()
    assert not window.save_button.isEnabled()
    assert "追加アイコン1" in window.status_detail_label.text()
    assert "2件" in window.status_detail_label.text()
    repair, = [button for button in window.status_bar.findChildren(QPushButton)
               if "用途を修正" in button.text() and button.isVisible()]
    window.reset_button.setFocus()
    QTest.keyClick(window.reset_button, Qt.Key.Key_Tab, Qt.KeyboardModifier.ShiftModifier)
    assert app.focusWidget() is repair
    QTest.keyClick(repair, Qt.Key.Key_Space)
    app.processEvents()
    assert window.edit_tabs.currentWidget() is window.voice_and_icons_view
    assert view.items.currentRow() == 0
    assert view.purpose.text() == "   "
    assert app.focusWidget() is view.purpose

    view.purpose.setText("three")
    assert "追加アイコン2" in window.status_detail_label.text()
    repair.click()
    app.processEvents()
    assert view.items.currentRow() == 1
    assert view.purpose.text() == "🐈" * 11
    assert app.focusWidget() is view.purpose
    view.purpose.setText("🐈" * 10)
    assert not repair.isVisible()
    assert window.save_button.isEnabled()
    assert source.read_bytes() == raw



def test_save_paints_before_work_and_rejects_competing_operations(editor, tmp_path, monkeypatch):
    app, window, source, original, _, _ = editor
    window.show()
    app.processEvents()
    view = window.additional_icons_editor
    view.items.setCurrentRow(0)
    view.purpose.setText("edited")
    destination = tmp_path / "saved.html"
    paint_messages = []
    writes = []
    picks = []

    class FooterPaintRecorder(QObject):
        def eventFilter(self, target, event):  # noqa: N802
            if event.type() == QEvent.Type.Paint:
                paint_messages.append(window.status_detail_label.text())
            return False

    recorder = FooterPaintRecorder(window)
    window.status_detail_label.installEventFilter(recorder)

    def select_destination(*_args, **_kwargs):
        assert any("編集内容を確認" in message for message in paint_messages)
        picks.append(destination)
        assert not window.save_action.isEnabled()
        assert not window.open_action.isEnabled()
        assert not window.new_button.isEnabled()
        assert not window.close()
        assert not window.load_path(destination)
        assert not window.create_new_sheet()
        assert not window.save_as()
        return str(destination), ""

    def write_once(path, data, **options):
        assert any("書き込んでいます" in message for message in paint_messages)
        writes.append(path)
        if len(writes) == 1:
            raise SaveError("synthetic write failure")
        atomic_save_bytes(path, data, **options)

    monkeypatch.setattr(QFileDialog, "getSaveFileName", select_destination)
    monkeypatch.setattr(QMessageBox, "exec", lambda *_: QMessageBox.StandardButton.Ok)
    monkeypatch.setattr("saga_seeker_skill_editor.gui.main_window.atomic_save_bytes", write_once)

    assert not window.save_as()
    assert not destination.exists()
    assert view.purpose.text() == "edited"
    assert window.unsaved_changes and window.save_button.isEnabled() and window.open_action.isEnabled()
    assert "書き込めませんでした" in window.status_detail_label.text()

    paint_messages.clear()
    assert window.save_as()
    assert not window.unsaved_changes and window.save_button.isEnabled()
    assert "保存しました" in window.status_detail_label.text()
    assert picks == [destination, destination]
    assert len(writes) == 2 and all(path.samefile(destination) for path in writes)
    assert b'"edited"' in destination.read_bytes()
    assert source.read_bytes() == original



def test_canceling_save_from_keyboard_restores_save_focus(editor, monkeypatch):
    app, window, source, original, _, _ = editor
    window.show()
    window.activateWindow()
    app.processEvents()
    view = window.additional_icons_editor
    view.items.setCurrentRow(0)
    view.purpose.setText("edited")
    window.save_button.setFocus()
    assert app.focusWidget() is window.save_button
    monkeypatch.setattr(QFileDialog, "getSaveFileName", lambda *_a, **_k: ("", ""))

    QTest.keyClick(window.save_button, Qt.Key.Key_Space)
    app.processEvents()

    assert app.focusWidget() is window.save_button
    assert window.save_button.isEnabled() and window.unsaved_changes
    assert view.purpose.text() == "edited"
    assert source.read_bytes() == original
