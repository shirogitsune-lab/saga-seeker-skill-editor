from __future__ import annotations

import base64
from datetime import datetime, timedelta, timezone
import json
import os
from pathlib import Path
import subprocess
from uuid import UUID

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from PySide6.QtCore import QSettings
from PySide6.QtGui import QCloseEvent
from PySide6.QtWidgets import QApplication, QFileDialog, QLabel, QMessageBox
import pytest

from saga_seeker_skill_editor.core.character_sheet import (
    CharacterSheetDraft,
    create_character_sheet,
    load_character_sheet,
    render_character_sheet,
)
from saga_seeker_skill_editor.core.markdown_interchange import render_ai_markdown
from saga_seeker_skill_editor.core.phase0_candidate_sheet import GenerationInputs
from saga_seeker_skill_editor.gui.main_window import LeaveChoice, MainWindow
from saga_seeker_skill_editor.gui.theme_manager import ThemeManager
from saga_seeker_skill_editor.resources import resource_path


def _app() -> QApplication:
    return QApplication.instance() or QApplication([])


def _generation() -> GenerationInputs:
    return GenerationInputs(
        uuid_factory=lambda: UUID("123e4567-e89b-42d3-a456-426614174000"),
        clock=lambda: datetime(
            2026,
            7,
            24,
            3,
            4,
            5,
            123456,
            tzinfo=timezone.utc,
        ),
        local_timezone=timezone(timedelta(hours=9)),
    )


def _named_sheet_bytes() -> bytes:
    sheet = load_character_sheet(
        create_character_sheet(
            icon_webp=b"synthetic-webp",
            generation=_generation(),
        )
    )
    draft = CharacterSheetDraft.from_sheet(sheet)
    draft.set_name("V2 Workflow")
    return render_character_sheet(sheet, draft)


def test_start_screen_can_create_new_sheet_and_editor_has_six_tabs(tmp_path: Path) -> None:
    settings = QSettings(str(tmp_path / "settings.ini"), QSettings.Format.IniFormat)
    window = MainWindow(theme_manager=ThemeManager(_app(), settings=settings))

    assert window.create_new_sheet()

    assert window.sheet is not None
    assert window.current_path is None
    assert window.edit_tabs.count() == 6
    assert [
        window.edit_tabs.tabText(index)
        for index in range(window.edit_tabs.count())
    ] == ["基本情報", "ステータス", "スキル", "性格キーワード", "思い出", "ボイス・追加アイコン"]
    assert window.windowTitle() == "Saga & Seeker キャラクターシートエディター"
    assert window.save_button.isEnabled()


def test_unchanged_save_is_exact_and_destination_becomes_new_baseline(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    _app()
    raw = _named_sheet_bytes()
    source = tmp_path / "source.html"
    destination = tmp_path / "saved.html"
    source.write_bytes(raw)
    window = MainWindow()
    assert window.load_path(source)
    monkeypatch.setattr(window, "_choose_save_path", lambda: destination)

    assert window.save_as()

    assert destination.read_bytes() == raw
    assert window.current_path == destination
    assert window.sheet is not None
    assert window.sheet.raw_html == raw
    assert not window.unsaved_changes


def test_v2_basic_status_and_memory_edits_save_together(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    _app()
    source = tmp_path / "source.html"
    destination = tmp_path / "saved.html"
    source.write_bytes(_named_sheet_bytes())
    window = MainWindow()
    assert window.load_path(source)
    window.character_details_editor.profile_edits["background"].insertPlainText(
        "編集済み経歴"
    )
    window.status_editor.rank_boxes["luck"].setCurrentText("A")
    window.memory_editor.add_normal_memory()
    window.memory_editor.field_edits["title"].insert("編集済み思い出")
    monkeypatch.setattr(window, "_choose_save_path", lambda: destination)

    assert window.save_as()

    saved = load_character_sheet(destination.read_bytes())
    assert saved.data["data"]["profile"]["background"] == "編集済み経歴"
    assert saved.data["data"]["status"]["luck"] == "A"
    assert saved.data["data"]["memories"][0]["title"] == "編集済み思い出"


def test_unknown_format_version_disables_all_conversion_saves(tmp_path: Path) -> None:
    _app()
    source = tmp_path / "future.html"
    source.write_bytes(
        _named_sheet_bytes().replace(
            b'"formatVersion": "1.0.0"',
            b'"formatVersion": "9.0.0"',
            1,
        )
    )
    window = MainWindow()

    assert window.load_path(source)

    assert window.sheet is not None
    assert window.sheet.whole_sheet_read_only
    assert not window.save_button.isEnabled()


def test_warning_counts_python_code_points_and_does_not_block_output() -> None:
    _app()
    sheet = load_character_sheet(_named_sheet_bytes())
    draft = CharacterSheetDraft.from_sheet(sheet)
    draft.set_name("名" * 21)
    draft.set_profile("basicSettings", "e\u0301" * 501)
    rendered = load_character_sheet(render_character_sheet(sheet, draft))

    warnings = MainWindow._advisory_warnings(rendered)

    assert "キャラクター名が20文字を超えています（21文字）" in warnings
    assert "基本設定が1000文字を超えています（1002文字）" in warnings


@pytest.fixture
def original_sheet_session(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> tuple[MainWindow, Path, bytes, list[str]]:
    settings = QSettings(str(tmp_path / "settings.ini"), QSettings.Format.IniFormat)
    window = MainWindow(theme_manager=ThemeManager(_app(), settings=settings))
    source = tmp_path / "source.html"
    raw = _named_sheet_bytes()
    source.write_bytes(raw)
    assert window.load_path(source)
    monkeypatch.setattr(window, "_present_error_dialog", lambda _error: None)
    warnings: list[str] = []

    def confirm(_parent, title, *_args):
        warnings.append(title)
        return QMessageBox.StandardButton.Yes

    monkeypatch.setattr(QMessageBox, "warning", confirm)
    return window, source, raw, warnings


def _edit_name(window: MainWindow, value: str) -> None:
    edit = window.character_details_editor.name_edit
    edit.selectAll()
    edit.insert(value)
    assert window.unsaved_changes


def _select_destination(monkeypatch: pytest.MonkeyPatch, path: Path) -> None:
    monkeypatch.setattr(QFileDialog, "getSaveFileName", lambda *_args, **_options: (str(path), ""))


@pytest.mark.parametrize("alias_kind", ["exact", "relative", "case", "symlink", "junction", "hardlink"])
def test_save_as_rejects_original_and_aliases_before_overwrite_confirmation(
    original_sheet_session, monkeypatch: pytest.MonkeyPatch, alias_kind: str
) -> None:
    window, source, raw, warnings = original_sheet_session
    if alias_kind == "relative":
        monkeypatch.chdir(source.parent)
        destination = Path(source.name)
    elif alias_kind == "case":
        destination = source.with_name(source.name.upper())
        if not destination.exists():
            pytest.skip("this file system distinguishes letter case")
    elif alias_kind == "symlink":
        destination = source.with_name("symlink.html")
        try:
            destination.symlink_to(source)
        except OSError as error:
            if getattr(error, "winerror", None) == 1314:
                pytest.skip("this Windows account cannot create symbolic links")
            raise
    elif alias_kind == "junction":
        if os.name != "nt":
            pytest.skip("directory junctions require Windows")
        junction = source.parent / "nested" / "junction"
        junction.parent.mkdir()
        # Target a sibling so the test directory does not contain a junction cycle.
        directory = source.parent / "moved"
        directory.mkdir()
        moved = directory / source.name
        source.rename(moved)
        source = moved
        subprocess.run(
            ["cmd.exe", "/d", "/c", "mklink", "/J", str(junction), str(directory)],
            check=True,
            capture_output=True,
        )
        destination = junction / source.name
    elif alias_kind == "hardlink":
        destination = source.with_name("hardlink.html")
        destination.hardlink_to(source)
    else:
        destination = source
    assert destination.samefile(source)
    _select_destination(monkeypatch, destination)
    _edit_name(window, "Unsaved")

    assert not window.save_as()

    assert warnings == []
    assert destination.samefile(source)
    assert source.read_bytes() == raw
    assert window.unsaved_changes
    assert window.character_details_editor.current_name() == "Unsaved"


@pytest.mark.parametrize("reload_edited", [False, True], ids=["save", "save_and_reload"])
def test_first_original_stays_protected_after_saving_an_edited_sheet(
    original_sheet_session, monkeypatch: pytest.MonkeyPatch, reload_edited: bool
) -> None:
    window, source, raw, warnings = original_sheet_session
    edited = source.with_name("edited.html")
    _edit_name(window, "First save")
    _select_destination(monkeypatch, edited)
    assert window.save_as()
    if reload_edited:
        window.reload_current_file()
    _edit_name(window, "Second save")
    _select_destination(monkeypatch, source)

    assert not window.save_as()
    assert window.current_path == edited
    assert window.unsaved_changes
    assert warnings == []
    assert source.read_bytes() == raw

    _select_destination(monkeypatch, edited)
    assert window.save_as()
    assert warnings == ["上書き確認"]
    assert load_character_sheet(edited.read_bytes()).character_name == "Second save"
    assert source.read_bytes() == raw
    assert not window.unsaved_changes


@pytest.mark.parametrize("destination_kind", ["current_original", "next_original"])
def test_original_refusal_via_unsaved_dialog_blocks_switch_and_retains_draft(
    original_sheet_session, monkeypatch: pytest.MonkeyPatch, destination_kind: str
) -> None:
    window, source, raw, warnings = original_sheet_session
    second = source.with_name("second.html")
    second.write_bytes(raw)
    _edit_name(window, "Keep this draft")
    _select_destination(monkeypatch, source if destination_kind == "current_original" else second)
    monkeypatch.setattr(window, "_ask_unsaved_action", lambda: LeaveChoice.SAVE_AS)

    assert not window.load_path(second)

    assert warnings == []
    assert source.read_bytes() == second.read_bytes() == raw
    assert window.current_path == source
    assert window.unsaved_changes
    assert window.character_details_editor.current_name() == "Keep this draft"


@pytest.mark.parametrize("transition", ["reload", "new", "markdown_import", "close"])
def test_original_refusal_blocks_other_unsaved_dialog_transitions(
    original_sheet_session, monkeypatch: pytest.MonkeyPatch, transition: str
) -> None:
    window, source, raw, warnings = original_sheet_session
    _edit_name(window, "Keep this draft")
    _select_destination(monkeypatch, source)
    choices: list[LeaveChoice] = []

    def choose_save() -> LeaveChoice:
        choices.append(LeaveChoice.SAVE_AS)
        return LeaveChoice.SAVE_AS

    monkeypatch.setattr(window, "_ask_unsaved_action", choose_save)

    if transition == "reload":
        window.reload_current_file()
    elif transition == "new":
        assert not window.create_new_sheet()
    elif transition == "markdown_import":
        markdown = source.with_suffix(".md")
        markdown.write_bytes(render_ai_markdown(load_character_sheet(raw)))
        monkeypatch.setattr(window, "_confirm_markdown_import", lambda _plan: True)
        assert not window.import_markdown_path(markdown)
    else:
        event = QCloseEvent()
        window.closeEvent(event)
        assert not event.isAccepted()

    assert choices == [LeaveChoice.SAVE_AS]
    assert warnings == []
    assert source.read_bytes() == raw
    assert window.current_path == source
    assert window.unsaved_changes
    assert window.character_details_editor.current_name() == "Keep this draft"


def test_markdown_export_also_refuses_to_overwrite_original(
    original_sheet_session, monkeypatch: pytest.MonkeyPatch
) -> None:
    window, source, raw, warnings = original_sheet_session
    _edit_name(window, "Keep this draft")
    _select_destination(monkeypatch, source)

    assert not window.export_ai_markdown()

    assert warnings == []
    assert source.read_bytes() == raw
    assert window.current_path == source
    assert window.unsaved_changes


@pytest.mark.parametrize("export_markdown", [False, True], ids=["html", "markdown"])
def test_save_picker_leaves_overwrite_confirmation_to_application(
    original_sheet_session, monkeypatch: pytest.MonkeyPatch, export_markdown: bool
) -> None:
    window, source, raw, warnings = original_sheet_session
    picker_options: list[QFileDialog.Option] = []

    def select_original(*_args, options=QFileDialog.Option(0)):
        picker_options.append(options)
        return str(source), ""

    monkeypatch.setattr(QFileDialog, "getSaveFileName", select_original)
    if export_markdown:
        window.export_ai_markdown()
    else:
        window.save_action.trigger()

    assert len(picker_options) == 1
    assert picker_options[0] & QFileDialog.Option.DontConfirmOverwrite
    assert warnings == []
    assert source.read_bytes() == raw


def test_voice_and_icons_tab_shows_saved_values_without_edits(
    original_sheet_session, monkeypatch: pytest.MonkeyPatch
) -> None:
    window, source, raw, _ = original_sheet_session
    tab = window.edit_tabs.widget(5)
    empty_text = [label.text() for label in tab.findChildren(QLabel)]
    assert "ボイスは設定されていません。" in empty_text
    assert "追加アイコンはありません。" in empty_text

    encoded = base64.b64encode(resource_path("assets/カナリア.webp").read_bytes()).decode("ascii")
    icon = {"mime": "image/webp", "dataUri": "data:image/webp;base64," + encoded}
    fields = json.dumps({
        "voiceId": "<b>saved-voice</b>",
        "subIcons": [{"label": "喜び", "icon": icon}, {"label": "驚き", "icon": icon}],
    }, ensure_ascii=False).encode("utf-8")
    new = source.with_name("new.html")
    payload = raw.replace(b'"data": {', b'"data": {' + fields[1:-1] + b',', 1)
    new.write_bytes(payload.replace(b"<b>", br"\u003cb\u003e").replace(b"</b>", br"\u003c/b\u003e"))
    assert window.load_path(new)
    window.edit_tabs.setCurrentIndex(5)
    labels = tab.findChildren(QLabel)
    displayed = [label.text() for label in labels]
    assert "<b>saved-voice</b>" in displayed
    icons = tab.additional_icons
    assert [icons.items.item(row).text() for row in range(icons.items.count())] == [
        "1. 喜び", "2. 驚き"
    ]
    assert icons.items.accessibleName() == "追加アイコンの登録順"
    icons.items.setCurrentRow(1)
    assert icons.purpose.text() == "驚き"
    assert icons.purpose.accessibleName() == "追加アイコン2の用途"
    assert icons.preview.accessibleName() == "追加アイコン2の画像"
    assert not icons.preview.pixmap().isNull()
    assert not window.unsaved_changes
    target = source.with_name("copy.html")
    _select_destination(monkeypatch, target)
    assert window.save_as()
    assert target.read_bytes() == new.read_bytes()

    invalid = source.with_name("invalid.html")
    invalid.write_bytes(raw.replace(b'"data": {', b'"data": {"voiceId": 1, "subIcons": null,', 1))
    assert window.load_path(invalid)
    displayed = [label.text() for label in tab.findChildren(QLabel)]
    assert "保存されているボイスを確認できません。" in displayed
    assert "保存されている追加アイコンを確認できません。" in displayed
    assert icons.items.count() == 0
    assert not window.unsaved_changes


def test_undecodable_additional_icon_is_read_only_and_preserved_on_save(
    original_sheet_session, monkeypatch: pytest.MonkeyPatch
) -> None:
    window, source, raw, _ = original_sheet_session
    # A RIFF container with a complete chunk, but no decodable image.
    content = b"WEBPVP8 " + (16).to_bytes(4, "little") + bytes(16)
    webp = b"RIFF" + len(content).to_bytes(4, "little") + content
    uri = "data:image/webp;base64," + base64.b64encode(webp).decode("ascii")
    fields = json.dumps({"subIcons": [{"label": "broken", "icon": {"mime": "image/webp", "dataUri": uri}}]})
    invalid = source.with_name("broken-icon.html")
    invalid.write_bytes(raw.replace(b'"data": {', b'"data": {' + fields[1:-1].encode() + b',', 1))
    assert window.load_path(invalid)
    diagnostic = window.sheet.diagnostic_baseline.for_section("subIcons")
    assert not diagnostic.editable
    assert "保存されている追加アイコンを確認できません。" in [
        label.text() for label in window.edit_tabs.widget(5).findChildren(QLabel)
    ]
    _edit_name(window, "Other section")
    target = source.with_name("edited.html")
    _select_destination(monkeypatch, target)
    assert window.save_as()
    assert window.sheet.diagnostic_baseline.for_section("subIcons") == diagnostic
    assert fields[1:-1].encode() in target.read_bytes()
