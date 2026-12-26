"""Compare a disposable R1-B run with an isolated, pinned v2.3.0 checkout."""
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

BASE = "27b38bf9e85b216e183fd66ac2367c9b1ce6e4cd"
VALUE = '日本語か\u3099𠮷\U000e0100🙂\r\n</script>&"\\\t\r末尾' + "長文" * 2048
ROOT = Path(__file__).resolve().parents[2]


def compare(directory: Path) -> None:
    from saga_seeker_skill_editor.core.character_sheet import (
        CharacterSheetDraft, load_character_sheet, render_character_sheet,
        validate_rendered_character_sheet,
    )
    raw = (directory / "original.html").read_bytes()
    before = hashlib.sha256(raw).hexdigest()
    assert before == "ca06854f49eeb6a03e4d8fbdfa1edd079283a3ef984c2619f4a09372b331f9a0"
    sheet = load_character_sheet(raw)
    assert sheet.diagnostic_baseline.for_section("profile").editable
    assert not sheet.diagnostic_baseline.for_section("skills").editable
    draft = CharacterSheetDraft.from_sheet(sheet)
    draft.set_profile("basicSettings", VALUE)
    expected = render_character_sheet(sheet, draft)
    actual = (directory / "edited.html").read_bytes()
    assert actual == expected
    result = validate_rendered_character_sheet(sheet, actual, draft=draft)
    assert result.data["data"]["profile"]["basicSettings"] == VALUE
    assert result.diagnostic_baseline.for_section("skills") == sheet.diagnostic_baseline.for_section("skills")
    assert result.data["data"]["skills"][0]["id"] == "ai-X"
    assert result.data["data"]["future"] == {"untouched": 42}
    print("original", before, "edited", hashlib.sha256(actual).hexdigest())


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=ROOT / "work/r1b") as tmp:
        root = Path(tmp)
        archive = root / "reference.zip"
        subprocess.run(["git", "archive", "--format=zip", "-o", archive, BASE,
                        "src/saga_seeker_skill_editor"], check=True, cwd=ROOT)
        with zipfile.ZipFile(archive) as source:
            source.extractall(root)
        sys.path.insert(0, str(root / "src"))
        compare(Path(sys.argv[1]))
