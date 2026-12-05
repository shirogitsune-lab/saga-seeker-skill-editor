"""Load the application voice catalog without altering its values or order."""

import csv
from collections.abc import Iterator
from dataclasses import dataclass
from functools import lru_cache
import io
import re
from threading import Lock

from saga_seeker_skill_editor.resources import package_resource_path


_COLUMNS = ("id", "gender", "age", "mood", "ja", "en", "zh", "tone")
_MAX_CSV_BYTES = 1024 * 1024
# csv.reader(strict=True) still allows bare quotes in an unquoted field.
_CSV_FIELD = re.compile(r'(?:[^,"\r\n]*|"(?:[^"]|"")*")(?:,|\r\n|\n|\Z)')
_CSV_READ_LOCK = Lock()
GENDER_LABELS = {"female": "女性", "male": "男性"}
AGE_LABELS = {"adult": "成人", "young": "若年", "kid": "子供", "senior": "高齢"}
MOOD_LABELS = {
    "bright": "明るい", "strong": "力強い", "gentle": "優しい", "quirky": "個性的",
    "mysterious": "神秘的", "cool": "クール", "calm": "落ち着いた",
}


class VoiceCatalogError(ValueError):
    """The catalog is unavailable or invalid as a whole."""


@dataclass(frozen=True)
class VoicePreset:
    id: str
    gender: str
    age: str
    mood: str
    ja: str
    en: str
    zh: str
    tone: str


@lru_cache(maxsize=1)
def load_voice_catalog() -> tuple[VoicePreset, ...]:
    path = package_resource_path("data/voice_presets.csv")
    try:
        with path.open("rb") as file:
            raw = file.read(_MAX_CSV_BYTES + 1)
        if len(raw) > _MAX_CSV_BYTES:
            raise VoiceCatalogError("voice catalog is larger than 1 MiB")
        text = raw.decode("utf-8-sig")
        if "\x00" in text:
            raise VoiceCatalogError("voice catalog contains a null character")
        cursor = 0
        while cursor < len(text):
            field = _CSV_FIELD.match(text, cursor)
            if field is None:
                raise VoiceCatalogError("voice catalog quoting is invalid")
            cursor = field.end()
        return _read_presets(text)
    except (OSError, UnicodeError, csv.Error) as exc:
        raise VoiceCatalogError("voice catalog could not be read") from exc


def _read_presets(text: str) -> tuple[VoicePreset, ...]:
    # The file is already bounded. Avoid the CSV module's smaller default field limit.
    with _CSV_READ_LOCK:
        previous_limit = csv.field_size_limit()
        if len(text) > previous_limit:
            csv.field_size_limit(len(text))
        try:
            return _parse_rows(csv.reader(io.StringIO(text, newline=""), strict=True))
        finally:
            if len(text) > previous_limit:
                csv.field_size_limit(previous_limit)


def _parse_rows(reader: Iterator[list[str]]) -> tuple[VoicePreset, ...]:
    if tuple(next(reader, [])) != _COLUMNS:
        raise VoiceCatalogError("voice catalog columns are invalid")
    voices: dict[str, VoicePreset] = {}
    for row in reader:
        if len(row) != len(_COLUMNS) or any(not value.strip() for value in row):
            raise VoiceCatalogError("voice catalog has an invalid row")
        preset = VoicePreset(*row)
        if (
            preset.gender not in GENDER_LABELS
            or preset.age not in AGE_LABELS
            or preset.mood not in MOOD_LABELS
        ):
            raise VoiceCatalogError("voice catalog has an invalid filter value")
        if preset.id in voices:
            raise VoiceCatalogError("voice catalog has a duplicate ID")
        voices[preset.id] = preset
    if not voices:
        raise VoiceCatalogError("voice catalog is empty")
    return tuple(voices.values())
