"""Bounded, Qt-independent checks for existing embedded additional icons."""

import base64
from dataclasses import dataclass

ICON_DATA_URI_PREFIX = "data:image/webp;base64,"
MAX_ENCODED_IMAGE_BYTES = 64 * 1024 * 1024
MAX_ADDITIONAL_ICONS = 8
MAX_ADDITIONAL_ICON_LABEL_LENGTH = 20


@dataclass(frozen=True)
class AdditionalIcon:
    label: str
    data_uri: str


def additional_icon_label_length(label: str) -> int:
    """Count UTF-16 code units without encoding an unvalidated label."""
    return sum(2 if ord(character) > 0xFFFF else 1 for character in label)


def decode_additional_icon(data_uri: str) -> bytes:
    """Check the data URI and WebP container before invoking an image decoder."""
    if not data_uri.startswith(ICON_DATA_URI_PREFIX):
        raise ValueError("invalid additional icon URI")
    start = len(ICON_DATA_URI_PREFIX)
    if len(data_uri) - start > ((MAX_ENCODED_IMAGE_BYTES + 2) // 3) * 4:
        raise ValueError("additional icon exceeds the encoded image limit")
    encoded = base64.b64decode(data_uri[start:], validate=True)
    validate_webp_container(encoded)
    return encoded


def validate_webp_container(encoded: bytes) -> None:
    if (
        not 20 <= len(encoded) <= MAX_ENCODED_IMAGE_BYTES
        or encoded[:4] != b"RIFF"
        or encoded[8:12] != b"WEBP"
        or int.from_bytes(encoded[4:8], "little") + 8 != len(encoded)
    ):
        raise ValueError("invalid WebP container")
    cursor = 12
    has_image = False
    while cursor + 8 <= len(encoded):
        chunk = encoded[cursor : cursor + 4]
        length = int.from_bytes(encoded[cursor + 4 : cursor + 8], "little")
        # A VP8 key frame has a 10-byte header; VP8L has a 5-byte header.
        if (chunk == b"VP8 " and length > 10) or (chunk == b"VP8L" and length > 5):
            has_image = True
        cursor += 8 + length + length % 2
    if cursor != len(encoded) or not has_image:
        raise ValueError("invalid WebP image chunks")
