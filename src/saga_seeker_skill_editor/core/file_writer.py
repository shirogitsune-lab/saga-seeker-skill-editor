"""Atomic file writing helpers."""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
import os
import tempfile


class SaveError(OSError):
    """Raised when a save operation cannot be completed safely."""


class OriginalSheetOverwriteError(SaveError):
    """Raised when a destination would replace the loaded original sheet."""


@dataclass(frozen=True)
class OriginalSheetFile:
    resolved_path: Path
    file_stat: os.stat_result


ValidatePath = Callable[[Path], None]


def check_save_destination(
    resolved_path: Path, originals: tuple[OriginalSheetFile, ...]
) -> bool:
    """Check an absolute, resolved destination and report whether it exists."""
    if any(str(resolved_path) == str(original.resolved_path) for original in originals):
        raise OriginalSheetOverwriteError("destination is the original sheet")
    try:
        destination_stat = resolved_path.stat()
    except FileNotFoundError:
        return False
    if any(os.path.samestat(destination_stat, original.file_stat) for original in originals):
        raise OriginalSheetOverwriteError("destination refers to the original sheet")
    return True


def atomic_save_bytes(
    destination: Path,
    content: bytes,
    *,
    overwrite_confirmed: bool = False,
    validate_temp_path: ValidatePath | None = None,
    originals: tuple[OriginalSheetFile, ...] = (),
) -> None:
    """Write bytes through a same-directory temporary file and replace atomically.

    The caller must perform any user-facing overwrite confirmation before
    setting ``overwrite_confirmed``.
    """

    tmp_path: Path | None = None
    fd = -1
    try:
        destination = destination.resolve()
        if check_save_destination(destination, originals) and not overwrite_confirmed:
            raise SaveError(f"destination already exists: {destination}")
        fd, tmp_name = tempfile.mkstemp(
            prefix=f".{destination.name}.",
            suffix=".tmp",
            dir=destination.parent,
        )
        tmp_path = Path(tmp_name)
        with os.fdopen(fd, "wb") as handle:
            fd = -1
            handle.write(content)
            handle.flush()
            os.fsync(handle.fileno())

        if validate_temp_path is not None:
            validate_temp_path(tmp_path)

        if check_save_destination(destination.resolve(), originals) and not overwrite_confirmed:
            raise SaveError(f"destination already exists: {destination}")
        os.replace(tmp_path, destination)
        tmp_path = None
    except Exception as exc:
        if fd != -1:
            os.close(fd)
        if tmp_path is not None:
            try:
                tmp_path.unlink()
            except FileNotFoundError:
                pass
        if isinstance(exc, SaveError):
            raise
        raise SaveError(str(exc)) from exc
