"""Bounded square-crop dialog for replacement character icons."""

from __future__ import annotations

from PySide6.QtCore import Qt
from PySide6.QtGui import QImage, QPixmap
from PySide6.QtWidgets import (
    QDialog,
    QDialogButtonBox,
    QFormLayout,
    QLabel,
    QSizePolicy,
    QSpinBox,
    QVBoxLayout,
)

from saga_seeker_skill_editor.gui.image_pipeline import (
    decode_image_for_crop,
    encode_webp_crop,
)

from saga_seeker_skill_editor.gui.window_preferences import fit_to_work_area


class ImageCropDialog(QDialog):
    def __init__(self, encoded: bytes, parent=None) -> None:
        source = decode_image_for_crop(encoded)
        super().__init__(parent)
        self.setWindowTitle("キャラクター画像を正方形に切り抜く")
        self._source = source
        self._preview_image = QImage()
        maximum_square = min(source.width(), source.height())
        self.x_spin = QSpinBox()
        self.y_spin = QSpinBox()
        self.size_spin = QSpinBox()
        self.size_spin.setRange(1, maximum_square)
        self.size_spin.setValue(maximum_square)
        self.x_spin.setRange(0, self._source.width() - maximum_square)
        self.y_spin.setRange(0, self._source.height() - maximum_square)
        self.x_spin.setValue((self._source.width() - maximum_square) // 2)
        self.y_spin.setValue((self._source.height() - maximum_square) // 2)
        self.x_spin.setAccessibleName("切抜き開始位置X")
        self.y_spin.setAccessibleName("切抜き開始位置Y")
        self.size_spin.setAccessibleName("切抜き正方形サイズ")

        self.preview = QLabel()
        self.preview.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.preview.setSizePolicy(QSizePolicy.Policy.Ignored, QSizePolicy.Policy.Ignored)
        self.preview.setMinimumSize(160, 160)
        self.preview.setAccessibleName("切抜き後の画像プレビュー")
        self.description = QLabel(
            f"{self._source.width()} × {self._source.height()} px / "
            "切り抜いた画像は512 × 512ピクセルになります。"
        )
        self.description.setWordWrap(True)
        self.description.setObjectName("mutedText")

        controls = QFormLayout()
        controls.addRow("左端 X", self.x_spin)
        controls.addRow("上端 Y", self.y_spin)
        controls.addRow("正方形サイズ", self.size_spin)
        buttons = QDialogButtonBox(
            QDialogButtonBox.StandardButton.Save
            | QDialogButtonBox.StandardButton.Cancel
        )
        buttons.button(QDialogButtonBox.StandardButton.Save).setText(
            "この画像を使う"
        )
        buttons.accepted.connect(self.accept)
        buttons.rejected.connect(self.reject)

        layout = QVBoxLayout(self)
        layout.addWidget(self.description)
        layout.addWidget(self.preview, 1)
        layout.addLayout(controls)
        layout.addWidget(buttons)

        self.size_spin.valueChanged.connect(self._crop_size_changed)
        self.x_spin.valueChanged.connect(self._update_preview)
        self.y_spin.valueChanged.connect(self._update_preview)
        self.resize(360, 485)
        fit_to_work_area(self)
        self._update_preview()

    def resizeEvent(self, event) -> None:  # noqa: N802
        super().resizeEvent(event)
        self._show_preview()

    def crop_box(self) -> tuple[int, int, int, int]:
        size = self.size_spin.value()
        return (self.x_spin.value(), self.y_spin.value(), size, size)

    def processed_webp(self) -> bytes:
        return encode_webp_crop(self._source, crop=self.crop_box())

    def _crop_size_changed(self, size: int) -> None:
        self.x_spin.setMaximum(self._source.width() - size)
        self.y_spin.setMaximum(self._source.height() - size)
        self._update_preview()

    def _update_preview(self) -> None:
        x, y, width, height = self.crop_box()
        cropped = self._source.copy(x, y, width, height)
        self._preview_image = cropped.scaled(
            320,
            320,
            Qt.AspectRatioMode.IgnoreAspectRatio,
            Qt.TransformationMode.SmoothTransformation,
        )
        self._show_preview()

    def _show_preview(self) -> None:
        if self._preview_image.isNull():
            return
        side = min(self.preview.width(), self.preview.height(), 320)
        scaled = self._preview_image.scaled(
            side, side,
            Qt.AspectRatioMode.KeepAspectRatio,
            Qt.TransformationMode.SmoothTransformation,
        )
        self.preview.setPixmap(QPixmap.fromImage(scaled))
