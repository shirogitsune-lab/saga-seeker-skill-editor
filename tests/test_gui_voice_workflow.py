from datetime import datetime, timezone
from pathlib import Path
from uuid import UUID

from PySide6.QtCore import QItemSelectionModel, QSettings, Qt
from PySide6.QtTest import QTest
from PySide6.QtWidgets import QApplication, QDialog, QFileDialog
import pytest

from saga_seeker_skill_editor.core.character_sheet import (
    CharacterSheetDraft, create_character_sheet, load_character_sheet, render_character_sheet,
)
from saga_seeker_skill_editor.core.file_writer import SaveError
from saga_seeker_skill_editor.core.phase0_candidate_sheet import GenerationInputs
from saga_seeker_skill_editor.core.voice_catalog import VoiceCatalogError, VoicePreset
from saga_seeker_skill_editor.gui.main_window import MainWindow
from saga_seeker_skill_editor.gui.theme_manager import ThemeManager
from saga_seeker_skill_editor.gui.voice_selection_dialog import VoiceSelectionDialog


VOICES = (
    VoicePreset("voice-nine", "female", "adult", "bright", "合成声A", "Synthetic A", "合成A", "快活な声"),
    VoicePreset("voice-two", "male", "young", "calm", "合成声B", "Synthetic B", "合成B", "やさしい声"),
)


@pytest.fixture
def app(monkeypatch: pytest.MonkeyPatch) -> QApplication:
    monkeypatch.setenv("QT_QPA_PLATFORM", "offscreen")
    return QApplication.instance() or QApplication([])


def _window(app: QApplication, temp: Path) -> MainWindow:
    settings = QSettings(str(temp / "qt.ini"), QSettings.Format.IniFormat)
    return MainWindow(theme_manager=ThemeManager(app, settings=settings))


def _source(path: Path, members: bytes) -> bytes:
    sheet = load_character_sheet(create_character_sheet(
        icon_webp=b"synthetic-main-icon",
        generation=GenerationInputs(
            uuid_factory=lambda: UUID("123e4567-e89b-42d3-a456-426614174000"),
            clock=lambda: datetime(2026, 12, 5, tzinfo=timezone.utc),
            local_timezone=timezone.utc,
        ),
    ))
    draft = CharacterSheetDraft.from_sheet(sheet)
    draft.set_name("Synthetic")
    raw = render_character_sheet(sheet, draft)
    raw = raw.replace(b'"data": {', b'"data": {' + members + b',', 1)
    path.write_bytes(raw)
    return raw


def test_voice_dialog_search_filters_and_explicit_keyboard_selection(app: QApplication) -> None:
    dialog = VoiceSelectionDialog(VOICES, "未設定")
    dialog.show()
    app.processEvents()
    assert dialog.results.topLevelItemCount() == 2
    assert [dialog.results.topLevelItem(i).text(0) for i in range(2)] == ["合成声A", "合成声B"]
    for query, expected in (("VOICE-TWO", "合成声B"), ("快活", "合成声A"), ("合成声B", "合成声B")):
        dialog.search.setText(query)
        assert dialog.results.topLevelItemCount() == 1
        assert dialog.results.topLevelItem(0).text(0) == expected
    dialog.search.clear()
    dialog.gender.setCurrentIndex(dialog.gender.findData("male"))
    dialog.age.setCurrentIndex(dialog.age.findData("adult"))
    assert dialog.results.topLevelItemCount() == 0
    assert "条件" in dialog.result_count.text()
    assert not dialog.apply_button.isEnabled()
    dialog.age.setCurrentIndex(dialog.age.findData("young"))
    dialog.mood.setCurrentIndex(dialog.mood.findData("bright"))
    assert dialog.results.topLevelItemCount() == 0
    dialog.mood.setCurrentIndex(dialog.mood.findData("calm"))
    assert dialog.results.topLevelItemCount() == 1
    dialog.results.setCurrentItem(
        dialog.results.topLevelItem(0), 0, QItemSelectionModel.SelectionFlag.NoUpdate,
    )
    assert not dialog.apply_button.isEnabled()
    assert dialog.selected_voice() is None
    dialog.results.setCurrentItem(dialog.results.topLevelItem(0))
    dialog.search.setFocus()
    QTest.keyClick(dialog.search, Qt.Key.Key_Return)
    assert dialog.result() != QDialog.DialogCode.Accepted
    dialog.apply_button.setFocus()
    QTest.keyClick(dialog.apply_button, Qt.Key.Key_Space)
    assert dialog.result() == QDialog.DialogCode.Accepted
    assert dialog.selected_voice() == VOICES[1]


@pytest.mark.parametrize("members", [b'"subIcons": []', b'"voiceId": "unknown-id", "subIcons": []'])
def test_voice_choice_cancel_commit_save_and_reload(
    app: QApplication, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, members: bytes
) -> None:
    launches = []

    def load():
        launches.append(True)
        return VOICES

    monkeypatch.setattr("saga_seeker_skill_editor.gui.main_window.load_voice_catalog", load)
    window = _window(app, tmp_path)
    assert launches == [True]
    source = tmp_path / "original.html"
    original = _source(source, members)
    assert window.load_path(source)
    view = window.voice_and_icons_view
    if b"unknown-id" in members:
        assert view.voice.text() == "unknown-id"
    monkeypatch.setattr(VoiceSelectionDialog, "exec", lambda _dialog: QDialog.DialogCode.Rejected)
    view.choose_voice.click()
    assert not window.unsaved_changes

    def choose(dialog):
        dialog.search.setText("やさしい")
        dialog.results.setCurrentItem(dialog.results.topLevelItem(0))
        dialog.apply_button.click()
        return dialog.result()

    monkeypatch.setattr(VoiceSelectionDialog, "exec", choose)
    view.choose_voice.click()
    assert view.voice.text() == "合成声B"
    assert "まだ保存されていません" in view.voice_hint.text()
    assert window.unsaved_changes
    if b"unknown-id" not in members:
        assert view.clear_voice.text() == "選択を取り消す"
        window.edit_tabs.setCurrentWidget(view)
        window.show()
        window.activateWindow()
        app.processEvents()
        view.clear_voice.setFocus()
        assert view.clear_voice.hasFocus()
        QTest.keyClick(view.clear_voice, Qt.Key.Key_Space)
        assert view.choose_voice.hasFocus()
        assert not window.unsaved_changes and not view.clear_voice.isEnabled()
        window.hide()
        view.choose_voice.click()
    monkeypatch.setattr(window, "_present_error_dialog", lambda _error: None)
    monkeypatch.setattr(QFileDialog, "getSaveFileName", lambda *a, **kw: (str(source), ""))
    assert not window.save_as()
    assert window.unsaved_changes and view.voice.text() == "合成声B"
    assert source.read_bytes() == original
    output = tmp_path / "copy.html"
    monkeypatch.setattr(QFileDialog, "getSaveFileName", lambda *a, **kw: (str(output), ""))

    def fail_save(*_args, **_kwargs):
        raise SaveError("write failed")

    with monkeypatch.context() as save_failure:
        save_failure.setattr("saga_seeker_skill_editor.gui.main_window.atomic_save_bytes", fail_save)
        assert not window.save_as()
    assert not output.exists() and source.read_bytes() == original
    assert window.unsaved_changes and view.voice.text() == "合成声B"
    assert window.save_as()
    assert source.read_bytes() == original
    assert load_character_sheet(output.read_bytes()).voice_id == "voice-two"
    assert not window.unsaved_changes
    assert view.voice.text() == "合成声B" and "まだ保存されていません" not in view.voice_hint.text()
    assert window.load_path(output)
    assert view.voice.text() == "合成声B"
    assert launches == [True]


def test_unavailable_catalog_keeps_unknown_voice_and_other_edits_working(
    app: QApplication, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    def unavailable():
        raise VoiceCatalogError("private catalog path")

    monkeypatch.setattr("saga_seeker_skill_editor.gui.main_window.load_voice_catalog", unavailable)
    window = _window(app, tmp_path)
    source = tmp_path / "original.html"
    members = b'"voiceId": "unknown-id", "subIcons": []'
    raw = _source(source, members)
    assert window.load_path(source)
    view = window.voice_and_icons_view
    assert not view.choose_voice.isEnabled()
    assert view.voice.text() == "unknown-id"
    assert "選択" in view.voice_hint.text() and "private catalog path" not in view.voice_hint.text()
    name = window.character_details_editor.name_edit
    name.selectAll()
    name.insert("Edited")
    output = tmp_path / "edited.html"
    monkeypatch.setattr(QFileDialog, "getSaveFileName", lambda *a, **kw: (str(output), ""))
    assert window.save_as()
    assert members in output.read_bytes()
    assert source.read_bytes() == raw
