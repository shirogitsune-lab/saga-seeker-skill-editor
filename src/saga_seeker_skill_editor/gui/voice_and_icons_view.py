"""Voice selection and display of saved additional icons."""

from PySide6.QtCore import Qt, Signal
from PySide6.QtGui import QImage, QPixmap
from PySide6.QtWidgets import QDialog, QFrame, QHBoxLayout, QLabel, QPushButton, QScrollArea, QVBoxLayout, QWidget

from saga_seeker_skill_editor.core.character_sheet import CharacterSheet, load_character_sheet
from saga_seeker_skill_editor.core.voice_catalog import AGE_LABELS, GENDER_LABELS, MOOD_LABELS, VoicePreset
from saga_seeker_skill_editor.gui.image_pipeline import ImageSafetyError, inspect_image_bytes
from saga_seeker_skill_editor.gui.voice_selection_dialog import VoiceSelectionDialog


class VoiceAndIconsView(QScrollArea):
    voice_selected = Signal(str)

    def __init__(self, catalog: tuple[VoicePreset, ...]) -> None:
        super().__init__()
        self._catalog = catalog
        self._by_id = {preset.id: preset for preset in catalog}
        self.setWidgetResizable(True)
        self.setFrameShape(QFrame.Shape.NoFrame)
        panel = QWidget()
        layout = QVBoxLayout(panel)

        voice_panel = QFrame()
        voice_panel.setObjectName("editorPanel")
        voice_layout = QVBoxLayout(voice_panel)
        voice_layout.addWidget(QLabel("現在のボイス"))
        self.voice = QLabel()
        self.voice.setTextFormat(Qt.TextFormat.PlainText)
        self.voice.setTextInteractionFlags(
            Qt.TextInteractionFlag.TextSelectableByMouse | Qt.TextInteractionFlag.TextSelectableByKeyboard
        )
        self.voice.setWordWrap(True)
        voice_layout.addWidget(self.voice)
        self.voice_hint = QLabel()
        self.voice_hint.setTextFormat(Qt.TextFormat.PlainText)
        self.voice_hint.setWordWrap(True)
        voice_layout.addWidget(self.voice_hint)
        self.choose_voice = QPushButton("ボイスを選ぶ")
        self.choose_voice.setEnabled(False)
        self.choose_voice.clicked.connect(self._choose_voice)
        voice_layout.addWidget(self.choose_voice, alignment=Qt.AlignmentFlag.AlignLeft)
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

    def set_voice(self, voice_id: str | None, *, editable: bool, changed: bool) -> None:
        preset = self._by_id.get(voice_id) if voice_id is not None else None
        hints: list[str] = []
        if not editable:
            self.voice.setText("保存されているボイスを確認できません。")
        elif preset is not None:
            self.voice.setText(preset.ja)
            hints.extend((
                f"{GENDER_LABELS[preset.gender]}・{AGE_LABELS[preset.age]}・{MOOD_LABELS[preset.mood]}",
                preset.tone,
                f"識別名　{preset.id}",
            ))
        elif voice_id:
            self.voice.setText(voice_id)
            if self._catalog:
                hints.append("一覧にないボイスです。別のボイスを選ぶまで、現在の設定はそのままです。")
        else:
            self.voice.setText("ボイスは設定されていません。")
        if changed:
            hints.append("選んだボイスはまだ保存されていません。")
        if editable and not self._catalog:
            hints.append("ボイス一覧を読み込めないため、ボイスを選択できません。")
        self.choose_voice.setEnabled(editable and bool(self._catalog))
        self.voice_hint.setText("\n".join(hints))
        self.voice_hint.setVisible(bool(hints))

    def _choose_voice(self) -> None:
        dialog = VoiceSelectionDialog(self._catalog, self.voice.text(), self)
        try:
            if dialog.exec() == QDialog.DialogCode.Accepted:
                voice = dialog.selected_voice()
                if voice is not None:
                    self.voice_selected.emit(voice.id)
        finally:
            dialog.deleteLater()

    def set_sheet(self, sheet: CharacterSheet, thumbnails: tuple[QPixmap, ...]) -> None:
        while self.icons.count() > 1:
            widget = self.icons.takeAt(1).widget()
            widget.setParent(None)
            widget.deleteLater()

        icons = sheet.diagnostic_baseline.for_section("subIcons")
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
