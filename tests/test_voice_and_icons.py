from __future__ import annotations

import base64
from dataclasses import asdict
from datetime import datetime, timezone
import json
from uuid import UUID

import pytest

from saga_seeker_skill_editor.core.character_sheet import (
    CharacterSheetDraft,
    CharacterSheetRenderError,
    create_character_sheet,
    load_character_sheet,
    render_character_sheet,
    validate_rendered_character_sheet,
)
from saga_seeker_skill_editor.core.default_skill_catalog import load_default_skill_catalog
from saga_seeker_skill_editor.core.personality_catalog import load_personality_catalog
from saga_seeker_skill_editor.core.personality_editor import render_personality_assignment
from saga_seeker_skill_editor.core.phase0_candidate_sheet import (
    GenerationInputs,
    build_full_probe_document,
    render_candidate_html,
)
from saga_seeker_skill_editor.core.sheet_editor import render_name_description_edit
from saga_seeker_skill_editor.core.voice_catalog import VoicePreset
from saga_seeker_skill_editor.resources import resource_path


@pytest.fixture
def legacy_sheet() -> bytes:
    return create_character_sheet(
        icon_webp=b"synthetic-main-icon",
        generation=GenerationInputs(
            uuid_factory=lambda: UUID("123e4567-e89b-42d3-a456-426614174000"),
            clock=lambda: datetime(2026, 12, 5, tzinfo=timezone.utc),
            local_timezone=timezone.utc,
        ),
    )


def with_members(raw: bytes, members: bytes) -> bytes:
    assert raw.count(b'"data": {') == 1
    return raw.replace(b'"data": {', b'"data": {\r\n    ' + members + b',', 1)


def test_old_sheet_leaves_voice_and_icons_unset(legacy_sheet: bytes) -> None:
    sheet = load_character_sheet(legacy_sheet)
    assert sheet.voice_id is None
    assert sheet.sub_icons == ()
    assert sheet.diagnostic_baseline.for_section("voiceId").json_bytes == b""
    assert sheet.diagnostic_baseline.for_section("subIcons").json_count == 0
    assert render_character_sheet(sheet, CharacterSheetDraft.from_sheet(sheet)) == legacy_sheet


@pytest.mark.parametrize("voice_token", [b'null', b'""', b'"synthetic-unknown"'])
def test_new_sheet_preserves_both_json_fields_during_other_edits(
    legacy_sheet: bytes, voice_token: bytes
) -> None:
    image = resource_path("assets/カナリア.webp").read_bytes()
    uri = "data:image/webp;base64," + base64.b64encode(image).decode("ascii")
    icons = [
        {"label": label, "icon": {"mime": "image/webp", "dataUri": uri}, "other": {"label": "opaque"}}
        for label in ("一番", "二番", " ")
    ]
    members = br'"voice\u0049d"  : ' + voice_token + b',  "subIcons" : ' + json.dumps(icons).encode("ascii")
    raw = with_members(legacy_sheet, members)
    sheet = load_character_sheet(raw)
    assert sheet.voice_id == (json.loads(voice_token) or None)
    assert [icon.label for icon in sheet.sub_icons] == ["一番", "二番", " "]
    assert [icon.data_uri for icon in sheet.sub_icons] == [uri, uri, uri]
    draft = CharacterSheetDraft.from_sheet(sheet)
    assert render_character_sheet(sheet, draft) == raw
    draft.set_name("別名")
    rendered = render_character_sheet(sheet, draft)
    assert rendered == raw.replace(b'"name": ""', '"name": "別名"'.encode(), 1).replace(
        ">（未入力）<".encode(), ">別名<".encode(), 1
    )
    assert validate_rendered_character_sheet(sheet, rendered).sub_icons == sheet.sub_icons
    with pytest.raises(CharacterSheetRenderError):
        validate_rendered_character_sheet(
            sheet, rendered.replace(br'"voice\u0049d"', b'"voiceId"', 1)
        )
    with pytest.raises(CharacterSheetRenderError):
        validate_rendered_character_sheet(
            sheet, rendered.replace(b'"opaque"', b'"altered"', 1)
        )


@pytest.mark.parametrize(("members", "section"), [
    (b'"voiceId": 42, "subIcons": []', "voiceId"),
    (br'"voiceId": "first", "voice\u0049d": "last"', "voiceId"),
    (b'"subIcons": null', "subIcons"),
    (b'"subIcons": [' + b",".join([b"{}"] * 9) + b"]", "subIcons"),
    (b'"subIcons": [{"label":"x","icon":{"mime":"image/webp","dataUri":"https://example.invalid/icon"}}]', "subIcons"),
    (b'"subIcons": [{"label":"x","icon":{"mime":"image/webp","dataUri":"data:image/webp;base64,!!!!"}}]', "subIcons"),
    (b'"subIcons": [{"label":"x","icon":{"mime":"image/webp","dataUri":"data:image/webp;base64,AAAA"}}]', "subIcons"),
    (b'"subIcons": [{"label":"x","label":"y","icon":{}}]', "subIcons"),
])
def test_bad_new_section_is_preserved_while_other_fields_are_editable(
    legacy_sheet: bytes, members: bytes, section: str
) -> None:
    raw = with_members(legacy_sheet, members)
    sheet = load_character_sheet(raw)
    assert not sheet.whole_sheet_read_only
    diagnostic = sheet.diagnostic_baseline.for_section(section)
    assert not diagnostic.editable and diagnostic.diagnostic_codes
    assert sheet.diagnostic_baseline.for_section("name").editable
    draft = CharacterSheetDraft.from_sheet(sheet)
    draft.set_name("Safe edit")
    rendered = render_character_sheet(sheet, draft)
    assert members in rendered
    assert validate_rendered_character_sheet(sheet, rendered).diagnostic_baseline.for_section(section) == diagnostic


def test_duplicate_data_key_makes_the_entire_sheet_read_only(legacy_sheet: bytes) -> None:
    raw = legacy_sheet.replace(b'"data": {', br'"da\u0074a": {}, "data": {', 1)
    sheet = load_character_sheet(raw)
    assert sheet.whole_sheet_read_only
    with pytest.raises(CharacterSheetRenderError):
        validate_rendered_character_sheet(sheet, raw)


def test_existing_sections_keep_voice_and_additional_icon_members_byte_for_byte() -> None:
    image = resource_path("assets/カナリア.webp").read_bytes()
    personalities = load_personality_catalog()
    document = build_full_probe_document(
        icon_webp=image,
        generation=GenerationInputs(
            uuid_factory=lambda: UUID("123e4567-e89b-42d3-a456-426614174000"),
            clock=lambda: datetime(2026, 12, 5, tzinfo=timezone.utc),
            local_timezone=timezone.utc,
        ),
        default_skill=asdict(load_default_skill_catalog()[0]),
        personality_keyword=personalities[0].as_dict(),
    )
    del document["data"]["characterId"]
    icon = {"label": "用途", "icon": document["data"]["icon"], "extra": {"kept": True}}
    members = b'"voiceId" : "saved-voice", "subIcons" : ' + json.dumps([icon]).encode("ascii")
    raw = with_members(render_candidate_html(document), members)
    sheet = load_character_sheet(raw)
    for edit in (
        lambda draft: draft.set_name("Edited"),
        lambda draft: draft.set_profile("appearance", "Edited"),
        lambda draft: draft.set_status("luck", "A"),
        lambda draft: draft.set_icon_webp(b"synthetic-main-icon-replacement"),
        lambda draft: draft.set_memory_field(0, "title", "Edited"),
    ):
        draft = CharacterSheetDraft.from_sheet(sheet)
        edit(draft)
        rendered = render_character_sheet(sheet, draft)
        assert rendered != raw and members in rendered
        assert "characterId" not in validate_rendered_character_sheet(sheet, rendered).data["data"]
    for rendered in (
        render_name_description_edit(sheet, index=1, name="Edited", description="Description"),
        render_personality_assignment(sheet, index=0, keyword=personalities[1]),
    ):
        assert rendered != raw and members in rendered
        assert "characterId" not in validate_rendered_character_sheet(sheet, rendered).data["data"]


def voice_preset(id: str) -> VoicePreset:
    return VoicePreset(id, "female", "adult", "bright", "合成ボイス", "Synthetic", "合成", "落ち着いた声")


def test_inserts_voice_only_at_end_of_data_object(legacy_sheet: bytes) -> None:
    raw = with_members(
        legacy_sheet,
        b'"subIcons": [], "unknown": {"voiceId": "nested", "text": "<comma, brace }>" }',
    ).replace(b"\n", b"\r\n")
    raw = raw.replace(b"\r\r\n", b"\r\n")
    sheet = load_character_sheet(raw)
    draft = CharacterSheetDraft.from_sheet(sheet)
    catalog = (voice_preset("voice2"),)
    draft.set_voice_id("voice2", catalog)
    rendered = render_character_sheet(sheet, draft)
    assert b"\r\n  }\r\n}</script>" in raw
    expected = raw.replace(
        b"\r\n  }\r\n}</script>",
        b',"voiceId":"voice2"\r\n  }\r\n}</script>',
        1,
    )
    assert rendered == expected
    assert validate_rendered_character_sheet(sheet, rendered, draft=draft, voice_catalog=catalog).voice_id == "voice2"
    with pytest.raises(CharacterSheetRenderError):
        validate_rendered_character_sheet(sheet, rendered)
    with pytest.raises(CharacterSheetRenderError):
        validate_rendered_character_sheet(sheet, rendered, draft=draft, voice_catalog=(voice_preset("another"),))


@pytest.mark.parametrize("old", [b"null", b'""', b'"unknown-id"', b'"before"'])
def test_replaces_only_voice_value_even_with_escaped_key(
    legacy_sheet: bytes, old: bytes
) -> None:
    member = br'"voice\u0049d" : ' + old
    raw = with_members(legacy_sheet, member + b', "subIcons": []')
    sheet = load_character_sheet(raw)
    draft = CharacterSheetDraft.from_sheet(sheet)
    preset = voice_preset("after</script>&")
    draft.set_voice_id(preset.id, (preset,))
    candidate = render_character_sheet(sheet, draft)
    expected_member = br'"voice\u0049d" : "after\u003c/script\u003e\u0026"'
    assert candidate == raw.replace(member, expected_member, 1)
    assert validate_rendered_character_sheet(sheet, candidate, draft=draft, voice_catalog=(preset,)).voice_id == preset.id
    with pytest.raises(CharacterSheetRenderError):
        validate_rendered_character_sheet(sheet, candidate.replace(b"after", b"wrong", 1), draft=draft, voice_catalog=(preset,))
    with pytest.raises(CharacterSheetRenderError):
        validate_rendered_character_sheet(sheet, candidate.replace(b'"subIcons": []', b'"subIcons": 1', 1), draft=draft, voice_catalog=(preset,))


def test_only_catalog_member_can_change_voice_and_selecting_baseline_reverts(
    legacy_sheet: bytes,
) -> None:
    raw = with_members(legacy_sheet, br'"voiceId": "voice\u0031"')
    sheet = load_character_sheet(raw)
    draft = CharacterSheetDraft.from_sheet(sheet)
    catalog = (voice_preset("voice1"), voice_preset("voice2"))
    with pytest.raises(ValueError):
        draft.set_voice_id("missing", catalog)
    assert not draft.has_changes
    draft.set_voice_id("voice1", catalog)
    assert render_character_sheet(sheet, draft) == raw
    draft.set_voice_id("voice2", catalog)
    assert draft.has_changes
    draft.set_voice_id("voice1", catalog)
    assert not draft.has_changes and render_character_sheet(sheet, draft) == raw


@pytest.mark.parametrize("member", [b'"voiceId": 42', b'"voiceId": "one", "voiceId": "two"'])
def test_unreadable_voice_cannot_be_replaced(legacy_sheet: bytes, member: bytes) -> None:
    draft = CharacterSheetDraft.from_sheet(load_character_sheet(with_members(legacy_sheet, member)))
    with pytest.raises(CharacterSheetRenderError):
        draft.set_voice_id("voice1", (voice_preset("voice1"),))
    assert not draft.has_changes


def test_edit_additional_icon_purpose_changes_only_its_token(legacy_sheet: bytes) -> None:
    uri = base64.b64encode(resource_path("assets/カナリア.webp").read_bytes())
    first = (
        br'{ "other": {"label":"opaque"}, "l\u0061bel" : "first", "icon": '
        br'{"mime":"image/webp", "dataUri":"data:image/webp;base64,' + uri + b'"} }'
    )
    raw = with_members(legacy_sheet, b'"voiceId" : "unknown", "subIcons" : [ ' + first + b" ]")
    sheet = load_character_sheet(raw)
    draft = CharacterSheetDraft.from_sheet(sheet)
    draft.set_additional_icon_label(0, '用途</script>&"\n')
    expected = raw.replace(b'"first"', '"用途\\u003c/script\\u003e\\u0026\\"\\n"'.encode("utf-8"), 1)

    assert draft.has_changes
    assert render_character_sheet(sheet, draft) == expected
    saved = validate_rendered_character_sheet(sheet, expected, draft=draft)
    assert saved.sub_icons[0].label == '用途</script>&"\n'
    with pytest.raises(CharacterSheetRenderError):
        validate_rendered_character_sheet(
            sheet, expected.replace(b'"opaque"', b'"mutated"', 1), draft=draft
        )

    draft.set_additional_icon_label(0, "first")
    assert not draft.has_changes
    assert render_character_sheet(sheet, draft) == raw



@pytest.fixture
def ordered_icons(legacy_sheet: bytes) -> tuple[bytes, bytes, bytes, bytes]:
    media = base64.b64encode(resource_path("assets/カナリア.webp").read_bytes())
    image = b'"icon" : {"mime":"image/webp", "dataUri":"data:image/webp;base64,' + media + b'", "retained":4}'
    first = b'{ "label" : "first", ' + image + b', "future":{"key":1} }'
    second = b'{"label":"second",' + image + b',"future":{"key":2}}'
    third = b'{ "label" : "third", ' + image + b', "future":{"key":3} }'
    raw = with_members(
        legacy_sheet, b'"voiceId" :"unknown", "subIcons" : [ ' + first + b',\r\n ' + second + b',\t' + third + b' ]'
    )
    return raw, first, second, third


def test_reorder_and_delete_additional_icons_preserve_surviving_objects(ordered_icons) -> None:
    raw, first, second, third = ordered_icons
    sheet = load_character_sheet(raw)
    draft = CharacterSheetDraft.from_sheet(sheet)
    draft.move_additional_icon(2, -1)
    assert render_character_sheet(sheet, draft) == raw.replace(
        first + b',\r\n ' + second + b',\t' + third,
        first + b',\r\n ' + third + b',\t' + second,
    )
    draft.move_additional_icon(2, 1)
    assert not draft.has_changes
    draft.move_additional_icon(1, -1)
    draft.set_additional_icon_label(1, "edited")
    draft.delete_additional_icon(0)
    expected = raw.replace(
        first + b',\r\n ' + second + b',\t' + third,
        second.replace(b'"second"', b'"edited"') + b',\t' + third,
    )
    assert render_character_sheet(sheet, draft) == expected
    saved = validate_rendered_character_sheet(sheet, expected, draft=draft)
    assert [icon.label for icon in saved.sub_icons] == ["edited", "third"]

    draft.set_additional_icon_label(2, " ")
    assert draft.invalid_additional_icon_labels == (2,)
    draft.delete_additional_icon(2)
    assert not draft.invalid_additional_icon_labels
    one = render_character_sheet(sheet, draft)
    assert one == raw.replace(
        first + b',\r\n ' + second + b',\t' + third,
        second.replace(b'"second"', b'"edited"'),
    )
    with pytest.raises(CharacterSheetRenderError):
        draft.delete_additional_icon(1)
    assert render_character_sheet(sheet, draft) == one


@pytest.mark.parametrize("label", ["", "　 ", "🐈" * 21, "e\u0301" * 11])
def test_new_invalid_icon_purpose_remains_in_draft_and_blocks_rendering(ordered_icons, label) -> None:
    sheet = load_character_sheet(ordered_icons[0])
    draft = CharacterSheetDraft.from_sheet(sheet)
    draft.set_additional_icon_label(1, label)
    assert draft.additional_icon(1).label == label
    with pytest.raises(CharacterSheetRenderError):
        render_character_sheet(sheet, draft)
    draft.set_additional_icon_label(1, "🐈" * 20)
    assert load_character_sheet(render_character_sheet(sheet, draft)).sub_icons[1].label == "🐈" * 20


def test_replace_additional_icon_changes_only_its_nested_uri(ordered_icons) -> None:
    raw, first, _second, _third = ordered_icons
    sheet = load_character_sheet(raw)
    draft = CharacterSheetDraft.from_sheet(sheet)
    original = resource_path("assets/カナリア.webp").read_bytes()
    # Change a synthetic RIFF chunk outside the image stream to distinguish the replacement.
    replacement = original[:4] + (len(original) + 2).to_bytes(4, "little") + original[8:] + b"TEST\x02\x00\x00\x00xy"
    called = []
    def verify(payload: bytes) -> tuple[int, int]:
        called.append(payload)
        return (512, 512)

    draft.set_additional_icon_webp(0, replacement, verify=verify)
    assert called == [replacement]
    expected = raw.replace(first, first.replace(base64.b64encode(original), base64.b64encode(replacement)), 1)
    assert render_character_sheet(sheet, draft) == expected
    assert validate_rendered_character_sheet(sheet, expected, draft=draft).sub_icons[0].label == "first"

    with pytest.raises(CharacterSheetRenderError):
        draft.set_additional_icon_webp(0, original, verify=lambda _bytes: (32, 32))
    with pytest.raises(CharacterSheetRenderError):
        draft.set_additional_icon_webp(0, b"not a WebP", verify=verify)
    assert render_character_sheet(sheet, draft) == expected
    draft.set_additional_icon_webp(0, original, verify=verify)
    assert not draft.has_changes
    assert render_character_sheet(sheet, draft) == raw


@pytest.mark.parametrize("removed", [0, 1, 2])
def test_icon_deletion_leaves_untouched_separators(ordered_icons, removed: int) -> None:
    raw, first, second, third = ordered_icons
    sheet = load_character_sheet(raw)
    draft = CharacterSheetDraft.from_sheet(sheet)
    draft.delete_additional_icon(removed)
    deleted = (first + b",\r\n ", second + b",\t", b",\t" + third)[removed]
    assert render_character_sheet(sheet, draft) == raw.replace(deleted, b"", 1)


def test_icon_save_validation_rejects_changes_outside_the_icon_array(ordered_icons) -> None:
    sheet = load_character_sheet(ordered_icons[0])
    draft = CharacterSheetDraft.from_sheet(sheet)
    draft.set_additional_icon_label(0, "edited")
    candidate = render_character_sheet(sheet, draft)
    with pytest.raises(CharacterSheetRenderError):
        validate_rendered_character_sheet(
            sheet, candidate.replace(b"<head>", b"<head><!-- changed -->", 1), draft=draft
        )
