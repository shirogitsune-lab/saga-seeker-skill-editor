"""Explicit selection of one catalog voice."""

from PySide6.QtCore import Qt
from PySide6.QtGui import QKeyEvent
from PySide6.QtWidgets import (
    QComboBox, QDialog, QDialogButtonBox, QHBoxLayout, QHeaderView,
    QLabel, QLineEdit, QPushButton, QTreeWidget, QTreeWidgetItem, QVBoxLayout, QWidget,
)

from saga_seeker_skill_editor.core.voice_catalog import (
    AGE_LABELS, GENDER_LABELS, MOOD_LABELS, VoicePreset,
)


class VoiceSelectionDialog(QDialog):
    def __init__(
        self, catalog: tuple[VoicePreset, ...], current: str, parent: QWidget | None = None,
    ) -> None:
        super().__init__(parent)
        self._catalog = catalog
        self._by_id = {voice.id: voice for voice in catalog}
        self.setWindowTitle("ボイスを選ぶ")
        self.resize(720, 500)
        current_label = QLabel(f"現在の設定　{current}")
        current_label.setTextFormat(Qt.TextFormat.PlainText)
        current_label.setWordWrap(True)

        self.search = QLineEdit()
        self.search.setAccessibleName("ボイスを検索")
        self.search.setPlaceholderText("ボイス名、声の特徴、識別名")
        self.search.setClearButtonEnabled(True)
        search_label = QLabel("検索")
        search_label.setBuddy(self.search)
        search_row = QHBoxLayout()
        search_row.addWidget(search_label)
        search_row.addWidget(self.search, 1)

        filters = QHBoxLayout()
        self.gender = self._add_filter(filters, "性別", GENDER_LABELS)
        self.age = self._add_filter(filters, "年齢", AGE_LABELS)
        self.mood = self._add_filter(filters, "雰囲気", MOOD_LABELS)

        self.result_count = QLabel()
        self.result_count.setWordWrap(True)
        self.results = QTreeWidget()
        self.results.setAccessibleName("ボイスの検索結果")
        self.results.setColumnCount(4)
        self.results.setHeaderLabels(["ボイス名", "性別", "年齢", "雰囲気"])
        self.results.setRootIsDecorated(False)
        self.results.setUniformRowHeights(True)
        header = self.results.header()
        header.setSectionResizeMode(QHeaderView.ResizeMode.ResizeToContents)
        header.setSectionResizeMode(0, QHeaderView.ResizeMode.Stretch)

        self.details = QLabel()
        self.details.setTextFormat(Qt.TextFormat.PlainText)
        self.details.setWordWrap(True)
        self.details.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        buttons = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel)
        self.apply_button = buttons.button(QDialogButtonBox.StandardButton.Ok)
        self.apply_button.setText("このボイスに設定")
        buttons.button(QDialogButtonBox.StandardButton.Cancel).setText("キャンセル")
        for button in buttons.buttons():
            button.setAutoDefault(False)
            button.setDefault(False)
        buttons.accepted.connect(self.accept)
        buttons.rejected.connect(self.reject)

        layout = QVBoxLayout(self)
        layout.addWidget(current_label)
        layout.addLayout(search_row)
        layout.addLayout(filters)
        layout.addWidget(self.result_count)
        layout.addWidget(self.results, 1)
        layout.addWidget(self.details)
        layout.addWidget(buttons)
        self.search.textChanged.connect(self._refresh)
        for combo in (self.gender, self.age, self.mood):
            combo.currentIndexChanged.connect(self._refresh)
        self.results.itemSelectionChanged.connect(self._show_candidate)
        self._refresh()
        self.search.setFocus()

    @staticmethod
    def _add_filter(row: QHBoxLayout, name: str, choices: dict[str, str]) -> QComboBox:
        label = QLabel(name)
        combo = QComboBox()
        combo.setAccessibleName(f"{name}で絞り込む")
        combo.addItem("すべて", None)
        for key, display in choices.items():
            combo.addItem(display, key)
        label.setBuddy(combo)
        row.addWidget(label)
        row.addWidget(combo, 1)
        return combo

    def selected_voice(self) -> VoicePreset | None:
        selected = self.results.selectedItems()
        return self._by_id.get(selected[0].data(0, Qt.ItemDataRole.UserRole)) if selected else None

    def accept(self) -> None:
        if self.selected_voice() is not None:
            super().accept()

    def keyPressEvent(self, event: QKeyEvent) -> None:  # noqa: N802
        if event.key() in (Qt.Key.Key_Return, Qt.Key.Key_Enter):
            focused = self.focusWidget()
            if isinstance(focused, QPushButton):
                focused.click()
            event.accept()
            return
        super().keyPressEvent(event)

    def _refresh(self) -> None:
        query = self.search.text().strip().casefold()
        gender, age, mood = (combo.currentData() for combo in (self.gender, self.age, self.mood))
        self.results.clear()
        for voice in self._catalog:
            if gender is not None and voice.gender != gender:
                continue
            if age is not None and voice.age != age:
                continue
            if mood is not None and voice.mood != mood:
                continue
            if query and not any(query in text.casefold() for text in (voice.ja, voice.en, voice.zh, voice.tone, voice.id)):
                continue
            item = QTreeWidgetItem([
                voice.ja, GENDER_LABELS[voice.gender], AGE_LABELS[voice.age], MOOD_LABELS[voice.mood],
            ])
            item.setData(0, Qt.ItemDataRole.UserRole, voice.id)
            self.results.addTopLevelItem(item)
        count = self.results.topLevelItemCount()
        self.result_count.setText(f"検索結果 {count}件" if count else "条件に合うボイスがありません。検索や絞り込みの条件を変更してください。")
        self._show_candidate()

    def _show_candidate(self) -> None:
        voice = self.selected_voice()
        self.apply_button.setEnabled(voice is not None)
        self.details.setText(f"{voice.tone}\n識別名　{voice.id}" if voice else "")
