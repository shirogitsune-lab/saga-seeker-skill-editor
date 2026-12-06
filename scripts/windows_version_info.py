"""Write the Windows executable metadata used by both PyInstaller modes."""

from pathlib import Path
import sys

from saga_seeker_skill_editor import __version__


def main(destination: Path) -> None:
    parts = (*map(int, __version__.split(".")), 0)
    destination.write_text(
        f"""VSVersionInfo(
  ffi=FixedFileInfo(filevers={parts}, prodvers={parts},
                    mask=0x3f, flags=0, OS=0x40004, fileType=1, subtype=0, date=(0, 0)),
  kids=[
    StringFileInfo([StringTable('041104B0', [
      StringStruct('FileDescription', 'Saga & Seeker Character Sheet Editor'),
      StringStruct('FileVersion', '{__version__}'),
      StringStruct('OriginalFilename', 'SagaSeekerSkillEditor.exe'),
      StringStruct('ProductName', 'Saga & Seeker Character Sheet Editor'),
      StringStruct('ProductVersion', '{__version__}')
    ])]),
    VarFileInfo([VarStruct('Translation', [1041, 1200])])
  ]
)
""",
        encoding="utf-8",
    )


if __name__ == "__main__":
    main(Path(sys.argv[1]))
