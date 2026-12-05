import csv
import io
from pathlib import Path

import pytest

from saga_seeker_skill_editor.core import voice_catalog
from saga_seeker_skill_editor.core.voice_catalog import VoiceCatalogError, load_voice_catalog


HEADER = b"id,gender,age,mood,ja,en,zh,tone\r\n"
ROW = b"v01,female,adult,bright,Name,Name,Name,Description\r\n"


@pytest.fixture
def catalog_path(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    path = tmp_path / "voice_presets.csv"

    def resource(relative: str) -> Path:
        assert relative == "data/voice_presets.csv"
        return path

    monkeypatch.setattr(voice_catalog, "package_resource_path", resource)
    load_voice_catalog.cache_clear()
    yield path
    load_voice_catalog.cache_clear()


def test_reads_standard_csv_and_keeps_values_and_order(catalog_path: Path) -> None:
    text = io.StringIO(newline="")
    writer = csv.writer(text, lineterminator="\r\n")
    writer.writerow(HEADER.decode().strip().split(","))
    expected = [
        ("v09", "female", "adult", "bright", "声, その1", " Voice ", "声音", '1行目 "引用"\r\n2行目'),
        ("v02", "male", "kid", "calm", "声2", "Voice 2", "声音2", "穏やか"),
    ]
    writer.writerows(expected)
    catalog_path.write_bytes(text.getvalue().encode("utf-8-sig"))
    assert [tuple(vars(preset).values()) for preset in load_voice_catalog()] == expected


def test_accepts_utf8_lf_without_bom(catalog_path: Path) -> None:
    catalog_path.write_bytes((HEADER + ROW).replace(b"\r\n", b"\n"))
    assert load_voice_catalog()[0].id == "v01"


def test_catalog_limit_applies_to_file_not_individual_csv_fields(catalog_path: Path) -> None:
    original_limit = csv.field_size_limit()
    long_tone = b"x" * (original_limit + 1)
    catalog_path.write_bytes(HEADER + ROW.replace(b"Description", long_tone))
    assert load_voice_catalog()[0].tone == long_tone.decode("ascii")
    assert csv.field_size_limit() == original_limit


@pytest.mark.parametrize("raw", [
    None, b"", HEADER, b"{}\n",
    HEADER.replace(b"id,gender", b"gender,id") + ROW,
    HEADER.replace(b",tone", b",ja") + ROW,
    HEADER.replace(b",tone", b"") + ROW,
    HEADER.replace(b",tone", b",tone,extra") + ROW,
    HEADER + ROW + ROW,
    HEADER + ROW.replace(b"female", b"other"),
    HEADER + ROW.replace(b"adult", b"other"),
    HEADER + ROW.replace(b"bright", b"other"),
    HEADER + ROW.replace(b"Description", b"  "),
    HEADER + ROW.replace(b"Description", b""),
    HEADER + ROW.replace(b",Description", b""),
    HEADER + ROW.replace(b"Description", b"one,two"),
    HEADER + ROW.replace(b"Description", b'bare"quote'),
    HEADER + ROW.replace(b"Description", b'"unterminated'),
    HEADER + ROW.replace(b"Description", b'"closed"x'),
    HEADER + ROW.replace(b"Description", b"\x00"),
    HEADER + ROW.replace(b"Description", b"\xff"),
    HEADER + b"x" * (1024 * 1024),
], ids=[
    "missing", "empty", "header-only", "json", "reordered-columns", "duplicate-column",
    "missing-column", "extra-column", "duplicate-id", "unknown-gender", "unknown-age",
    "unknown-mood", "whitespace-only-field", "empty-field", "short-row", "extra-field",
    "bare-quote", "unclosed-quote", "text-after-quote", "nul", "invalid-utf8", "oversize",
])
def test_rejects_invalid_catalog_in_full(catalog_path: Path, raw: bytes | None) -> None:
    if raw is not None:
        catalog_path.write_bytes(raw)
    with pytest.raises(VoiceCatalogError):
        load_voice_catalog()
