"""Read-only view of the voice and additional icons saved in a sheet."""

from PySide6.QtCore import Qt
from PySide6.QtGui import QImage, QPixmap
from PySide6.QtWidgets import QFrame, QHBoxLayout, QLabel, QScrollArea, QVBoxLayout, QWidget

from saga_seeker_skill_editor.core.character_sheet import CharacterSheet, load_character_sheet
from saga_seeker_skill_editor.gui.image_pipeline import ImageSafetyError, inspect_image_bytes


class VoiceAndIconsView(QScrollArea):
    def __init__(self) -> None:
        super().__init__()
        self.setWidgetResizable(True)
        self.setFrameShape(QFrame.Shape.NoFrame)
        panel = QWidget()
        layout = QVBoxLayout(panel)

        voice_panel = QFrame()
        voice_panel.setObjectName("editorPanel")
        voice_layout = QVBoxLayout(voice_panel)
        voice_layout.addWidget(QLabel("キャラクターボイス"))
        self.voice = QLabel()
        self.voice.setTextFormat(Qt.TextFormat.PlainText)
        self.voice.setTextInteractionFlags(
            Qt.TextInteractionFlag.TextSelectableByMouse | Qt.TextInteractionFlag.TextSelectableByKeyboard
        )
        self.voice.setWordWrap(True)
        voice_layout.addWidget(self.voice)
        self.voice_hint = QLabel("ボイス名を確認できないため、保存されている識別名を表示しています。")
        self.voice_hint.setWordWrap(True)
        voice_layout.addWidget(self.voice_hint)
        layout.addWidget(voice_panel)

        icon_panel = QFrame()
        icon_panel.setObjectName("editorPanel")
        self.icons = QVBoxLayout(icon_panel)
        self.icons.addWidget(QLabel("追加アイコン"))
        layout.addWidget(icon_panel)
        layout.addStretch()
        self.setWidget(panel)
        panel.setAutoFillBackground(False)
        self.viewport().setAutoFillBackground(False)
        self.viewport().setProperty("glassViewport", True)

    def set_sheet(self, sheet: CharacterSheet, thumbnails: tuple[QPixmap, ...]) -> None:
        diagnostics = sheet.diagnostic_baseline
        voice = diagnostics.for_section("voiceId")
        if voice.editable:
            self.voice.setText(sheet.voice_id or "ボイスは設定されていません。")
        else:
            self.voice.setText("保存されているボイスを確認できません。")
        self.voice_hint.setVisible(voice.editable and bool(sheet.voice_id))
        while self.icons.count() > 1:
            widget = self.icons.takeAt(1).widget()
            widget.setParent(None)
            widget.deleteLater()

        icons = diagnostics.for_section("subIcons")
        if not icons.editable:
            self.icons.addWidget(QLabel("保存されている追加アイコンを確認できません。"))
            return
        if not sheet.sub_icons:
            self.icons.addWidget(QLabel("追加アイコンはありません。"))
            return
        for index, (icon, thumbnail) in enumerate(zip(sheet.sub_icons, thumbnails, strict=True), start=1):
            row = QWidget()
            layout = QHBoxLayout(row)
            preview = QLabel()
            preview.setAccessibleName(f"追加アイコン{index}の画像")
            preview.setPixmap(thumbnail)
            layout.addWidget(preview)
            purpose = icon.label if icon.label.strip() else "用途の記入なし"
            label = QLabel(purpose)
            label.setTextFormat(Qt.TextFormat.PlainText)
            label.setAccessibleName(f"追加アイコン{index}の用途 {purpose}")
            label.setWordWrap(True)
            layout.addWidget(label, 1)
            self.icons.addWidget(row)


def load_sheet_for_view(raw: bytes) -> tuple[CharacterSheet, tuple[QPixmap, ...]]:
    thumbnails: list[QPixmap] = []
    sheet = load_character_sheet(
        raw, verify_additional_icon=lambda encoded: thumbnails.append(_thumbnail(encoded))
    )
    return sheet, tuple(thumbnails)


def _thumbnail(encoded: bytes) -> QPixmap:
    if inspect_image_bytes(encoded).format_name != "webp":
        raise ImageSafetyError("unsupported additional icon format")
    image = QImage.fromData(encoded, "WEBP")
    if image.isNull():
        raise ImageSafetyError("additional icon could not be decoded")
    return QPixmap.fromImage(image.scaled(
        80, 80, Qt.AspectRatioMode.KeepAspectRatio, Qt.TransformationMode.SmoothTransformation
    ))
