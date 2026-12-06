"""Voice settings and additional icon editing."""

from PySide6.QtCore import Qt, Signal
from PySide6.QtWidgets import QDialog, QFrame, QHBoxLayout, QLabel, QPushButton, QScrollArea, QVBoxLayout, QWidget

from saga_seeker_skill_editor.core.voice_catalog import AGE_LABELS, GENDER_LABELS, MOOD_LABELS, VoicePreset
from saga_seeker_skill_editor.gui.additional_icons_editor import AdditionalIconsEditor
from saga_seeker_skill_editor.gui.voice_selection_dialog import VoiceSelectionDialog


class VoiceAndIconsView(QScrollArea):
    voice_selected = Signal(str)
    voice_clear_requested = Signal()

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
        self.clear_voice = QPushButton("ボイス設定を解除")
        self.clear_voice.setEnabled(False)
        self.clear_voice.clicked.connect(self.voice_clear_requested.emit)
        voice_actions = QHBoxLayout()
        voice_actions.addWidget(self.choose_voice)
        voice_actions.addWidget(self.clear_voice)
        voice_actions.addStretch()
        voice_layout.addLayout(voice_actions)
        layout.addWidget(voice_panel)

        self.additional_icons = AdditionalIconsEditor()
        layout.addWidget(self.additional_icons)
        layout.addStretch()
        self.setWidget(panel)
        panel.setAutoFillBackground(False)
        self.viewport().setAutoFillBackground(False)
        self.viewport().setProperty("glassViewport", True)

    def set_voice(
        self, voice_id: str | None, *, editable: bool, changed: bool, cleared: bool, has_saved_voice: bool
    ) -> None:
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
                hints.append("一覧にないボイスです。変更または解除するまで、現在の設定を保持します。")
        else:
            self.voice.setText("ボイスは設定されていません。")
        if cleared:
            hints.append("ボイスの解除はまだ保存されていません。")
        elif changed:
            hints.append("選んだボイスはまだ保存されていません。")
        if editable and not self._catalog:
            hints.append("ボイス一覧を読み込めないため、ボイスを選択できません。")
        self.choose_voice.setEnabled(editable and bool(self._catalog))
        if cleared:
            self.clear_voice.setText("解除を取り消す")
        elif changed and not has_saved_voice:
            self.clear_voice.setText("選択を取り消す")
        else:
            self.clear_voice.setText("ボイス設定を解除")
        self.clear_voice.setEnabled(editable and (voice_id is not None or cleared))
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
