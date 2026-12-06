"""Manage additional icons through the character sheet draft."""

from pathlib import Path

from PySide6.QtCore import QSignalBlocker, QSize, Qt, Signal
from PySide6.QtGui import QIcon, QImage, QPixmap
from PySide6.QtWidgets import (
    QFileDialog, QFrame, QHBoxLayout, QLabel, QListWidget, QListWidgetItem,
    QLineEdit, QMessageBox, QPushButton, QVBoxLayout, QWidget,
)

from saga_seeker_skill_editor.core.additional_icons import (
    MAX_ADDITIONAL_ICONS, MAX_ADDITIONAL_ICON_LABEL_LENGTH, additional_icon_label_length,
)
from saga_seeker_skill_editor.core.character_sheet import (
    CharacterSheet, CharacterSheetDraft, CharacterSheetRenderError, load_character_sheet,
)
from saga_seeker_skill_editor.gui.image_crop_dialog import ImageCropDialog
from saga_seeker_skill_editor.gui.image_pipeline import (
    ImageSafetyError, inspect_image_bytes, read_image_bytes,
)


class AdditionalIconsEditor(QFrame):
    changed = Signal()
    image_error = Signal(str)

    def __init__(self) -> None:
        super().__init__()
        self.setObjectName("editorPanel")
        self._draft: CharacterSheetDraft | None = None
        self._thumbnails: dict[int, QPixmap] = {}
        self._last_removed_thumbnail: QPixmap | None = None
        self._editable = False
        self.message = QLabel()
        self.message.setWordWrap(True)
        self.restore_button = QPushButton("削除を取り消す")
        self.restore_button.hide()
        self.restore_button.clicked.connect(self._restore_last)
        empty_state = QHBoxLayout()
        empty_state.addWidget(self.message, 1)
        empty_state.addWidget(self.restore_button)
        self.capacity = QLabel()
        self.capacity.setWordWrap(True)
        self.register_button = QPushButton("画像を追加")
        self.register_button.setAccessibleName("追加アイコンの画像を追加")
        self.register_button.setEnabled(False)
        registration = QHBoxLayout()
        registration.addWidget(self.capacity, 1)
        registration.addWidget(self.register_button)
        self.items = QListWidget()
        self.items.setAccessibleName("追加アイコンの登録順")
        self.items.setIconSize(QSize(44, 44))
        self.items.setMinimumHeight(116)
        self.items.setMaximumHeight(144)

        self.details = QWidget()
        self.selected_icon = QLabel()
        self.preview = QLabel()
        self.preview.setAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter)
        self.purpose = QLineEdit()
        self.purpose.setMaxLength(2_147_483_647)  # Keep input beyond the displayed limit for correction.
        self.purpose.setAccessibleName("選択中の追加アイコンの用途")
        purpose_label = QLabel("用途")
        purpose_label.setBuddy(self.purpose)
        self.count = QLabel()
        self.count.setToolTip("絵文字など、一部の文字は2文字分として数えます。")
        self.hint = QLabel()
        self.hint.setWordWrap(True)
        self.move_up = QPushButton("上へ移動")
        self.move_down = QPushButton("下へ移動")
        self.replace_button = QPushButton("画像を差し替える")
        self.delete_button = QPushButton("削除")
        actions = QHBoxLayout()
        for button in (self.replace_button, self.move_up, self.move_down, self.delete_button):
            actions.addWidget(button)
        actions.addStretch()

        details = QVBoxLayout(self.details)
        details.setContentsMargins(0, 0, 0, 0)
        details.addWidget(self.selected_icon)
        purpose_fields = QVBoxLayout()
        purpose_fields.addWidget(purpose_label)
        purpose_fields.addWidget(self.purpose)
        purpose_fields.addWidget(self.count)
        purpose_fields.addWidget(self.hint)
        editor = QHBoxLayout()
        editor.addWidget(self.preview)
        editor.addLayout(purpose_fields, 1)
        details.addLayout(editor)
        details.addLayout(actions)

        layout = QVBoxLayout(self)
        layout.addWidget(QLabel("追加アイコン"))
        layout.addLayout(registration)
        layout.addLayout(empty_state)
        layout.addWidget(self.items)
        layout.addWidget(self.details)
        self.register_button.clicked.connect(self._register_image)
        self.items.currentRowChanged.connect(self._show_selected)
        self.purpose.textChanged.connect(self._edit_label)
        self.move_up.clicked.connect(lambda: self._move(-1))
        self.move_down.clicked.connect(lambda: self._move(1))
        self.replace_button.clicked.connect(self._replace_image)
        self.delete_button.clicked.connect(self._delete)
        self.items.hide()
        self.details.hide()

    def set_sheet(
        self,
        sheet: CharacterSheet,
        draft: CharacterSheetDraft,
        thumbnails: tuple[QPixmap, ...],
    ) -> None:
        self._draft = draft
        editable = sheet.diagnostic_baseline.for_section("subIcons").editable
        self._editable = editable
        self._last_removed_thumbnail = None
        self.capacity.setVisible(editable)
        self.register_button.setVisible(editable)
        self._thumbnails = dict(zip(draft.additional_icon_order, thumbnails, strict=True)) if editable else {}
        self._refresh_items(0)

    def thumbnails(self) -> tuple[QPixmap, ...]:
        if self._draft is None:
            return ()
        return tuple(self._thumbnails[token] for token in self._draft.additional_icon_order)

    def _refresh_items(self, row: int) -> None:
        order = self._draft.additional_icon_order
        with QSignalBlocker(self.items):
            self.items.clear()
            for index, token in enumerate(order):
                item = QListWidgetItem(QIcon(self._thumbnails[token]), self._item_text(index, token))
                self.items.addItem(item)
            self.items.setCurrentRow(row if order else -1)
        can_restore = self._draft.can_restore_last_additional_icon
        self.message.setVisible(not order)
        if can_restore:
            self.message.setText("最後の追加アイコンの削除はまだ保存されていません。")
        else:
            self.message.setText(
                "追加アイコンはありません。" if self._editable else "保存されている追加アイコンを確認できません。"
            )
        self.restore_button.setVisible(can_restore)
        self.restore_button.setEnabled(can_restore)
        self.items.setVisible(bool(order))
        reached_limit = len(order) == MAX_ADDITIONAL_ICONS
        note = "（上限に達しました）" if reached_limit else ""
        self.capacity.setText(f"登録済み　{len(order)} / {MAX_ADDITIONAL_ICONS}件{note}")
        self.register_button.setEnabled(self._draft.can_register_additional_icon)
        self._show_selected(self.items.currentRow())

    def _item_text(self, row: int, token: int) -> str:
        label = self._draft.additional_icon(token).label
        return f"{row + 1}. {label if label.strip() else '用途の記入なし'}"

    def _show_selected(self, row: int) -> None:
        self.details.setVisible(row >= 0)
        if row < 0:
            return
        order = self._draft.additional_icon_order
        token = order[row]
        label = self._draft.additional_icon(token).label
        self.selected_icon.setText(f"編集中のアイコン　{row + 1} / {len(order)}")
        self.preview.setPixmap(self._thumbnails[token])
        self.preview.setAccessibleName(f"追加アイコン{row + 1}の画像")
        self.purpose.setAccessibleName(f"追加アイコン{row + 1}の用途")
        with QSignalBlocker(self.purpose):
            self.purpose.setText(label)
        self.move_up.setEnabled(row > 0)
        self.move_down.setEnabled(row + 1 < len(order))
        self.delete_button.setEnabled(self._draft.can_delete_additional_icon)
        unsaved_only = token < 0 and not self._draft.deleting_last_saved_additional_icon
        self.delete_button.setText("追加を取り消す" if unsaved_only else "削除")
        self.delete_button.setAccessibleName(
            f"追加アイコン{row + 1}の追加を取り消す" if unsaved_only else f"追加アイコン{row + 1}を削除"
        )
        self.replace_button.setAccessibleName(f"追加アイコン{row + 1}の画像を差し替える")
        self._show_label_hint(label, token)

    def _edit_label(self) -> None:
        row = self.items.currentRow()
        if row < 0:
            return
        token = self._draft.additional_icon_order[row]
        label = self.purpose.text()
        self._draft.set_additional_icon_label(token, label)
        self.items.item(row).setText(self._item_text(row, token))
        self._show_label_hint(label, token)
        self.changed.emit()

    def _show_label_hint(self, label: str, token: int) -> None:
        maximum = MAX_ADDITIONAL_ICON_LABEL_LENGTH
        length = additional_icon_label_length(label)
        self.count.setText(f"用途　{length} / {maximum}文字分")
        message = ""
        if token in self._draft.invalid_additional_icon_labels:
            if length > maximum:
                message = f"用途を{maximum}文字分以内にしてください。絵文字などは2文字分として数えます。"
            elif not label.strip():
                message = "用途を入力してください。空白だけでは保存できません。"
            else:
                message = "用途に使用できない文字が含まれています。"
        elif length > maximum:
            message = f"保存済みの用途です。変更するときは{maximum}文字分以内にしてください。"
        if label.strip() and any(
            other != token and self._draft.additional_icon(other).label == label
            for other in self._draft.additional_icon_order
        ):
            message = "\n".join(filter(None, (message, "同じ用途の追加アイコンがあります。")))
        self.hint.setText(message)
        self.hint.setVisible(bool(message))
        self.purpose.setAccessibleDescription(" ".join(filter(None, (self.count.text(), message))))

    def _move(self, offset: int) -> None:
        row = self.items.currentRow()
        token = self._draft.additional_icon_order[row]
        self._draft.move_additional_icon(token, offset)
        self._refresh_items(row + offset)
        self.items.setFocus()
        self.changed.emit()

    def _delete(self) -> None:
        row = self.items.currentRow()
        order = self._draft.additional_icon_order
        token = order[row]
        last_saved = self._draft.deleting_last_saved_additional_icon
        if token >= 0 or last_saved:
            label = self._draft.additional_icon(token).label
            purpose = label if label.strip() else "記入なし"
            confirmation = QMessageBox(self)
            confirmation.setWindowTitle("追加アイコンの削除")
            confirmation.setIcon(QMessageBox.Icon.Question)
            confirmation.setTextFormat(Qt.TextFormat.PlainText)
            confirmation.setText(f"追加アイコン{row + 1}（用途　{purpose}）を削除しますか？")
            confirmation.setInformativeText(
                "保存すると、編集済みシートの追加アイコンは0件になります。"
                if last_saved else "保存すると、編集済みシートからこの画像と用途が削除されます。"
            )
            confirmation.setStandardButtons(QMessageBox.StandardButton.Yes | QMessageBox.StandardButton.Cancel)
            confirmation.button(QMessageBox.StandardButton.Yes).setText("削除")
            confirmation.button(QMessageBox.StandardButton.Cancel).setText("キャンセル")
            confirmation.setDefaultButton(QMessageBox.StandardButton.Cancel)
            try:
                if confirmation.exec() != QMessageBox.StandardButton.Yes:
                    return
            finally:
                confirmation.deleteLater()
        self._draft.delete_additional_icon(token)
        thumbnail = self._thumbnails.pop(token)
        if last_saved:
            self._last_removed_thumbnail = thumbnail
        self._refresh_items(min(row, len(order) - 2))
        if last_saved:
            self.restore_button.setFocus()
        else:
            (self.items if self.items.count() else self.register_button).setFocus()
        self.changed.emit()

    def _restore_last(self) -> None:
        if self._last_removed_thumbnail is None:
            return
        token = self._draft.restore_last_additional_icon()
        self._thumbnails[token] = self._last_removed_thumbnail
        self._last_removed_thumbnail = None
        self._refresh_items(0)
        self.items.setFocus()
        self.changed.emit()

    def _register_image(self) -> None:
        if self._draft is not None and self._draft.can_register_additional_icon:
            self._change_image(token=None)

    def _replace_image(self) -> None:
        row = self.items.currentRow()
        self._change_image(token=self._draft.additional_icon_order[row])

    def _change_image(self, *, token: int | None) -> None:
        selected, _ = QFileDialog.getOpenFileName(
            self, "追加アイコンの画像を選ぶ", "", "画像 (*.png *.jpg *.jpeg *.webp)",
        )
        if not selected:
            return

        preview = QPixmap()

        def verify(encoded: bytes) -> tuple[int, int]:
            nonlocal preview
            image = _decode_icon(encoded)
            preview = _thumbnail(image)
            return image.width(), image.height()

        registering = token is None
        row = len(self._draft.additional_icon_order) if registering else self.items.currentRow()
        try:
            dialog = ImageCropDialog(read_image_bytes(Path(selected)), self)
            dialog.setWindowTitle(f"追加アイコン{row + 1}の画像を切り抜く")
            try:
                if dialog.exec() != ImageCropDialog.DialogCode.Accepted:
                    return
                webp = dialog.processed_webp()
            finally:
                dialog.deleteLater()
            if registering:
                token = self._draft.register_additional_icon(webp, verify=verify)
            else:
                self._draft.set_additional_icon_webp(token, webp, verify=verify)
        except (ImageSafetyError, CharacterSheetRenderError) as exc:
            self.image_error.emit(str(exc))
            return
        self._thumbnails[token] = preview
        if registering:
            self._last_removed_thumbnail = None
            self._refresh_items(row)
            self.purpose.setFocus()
        else:
            self.items.item(row).setIcon(QIcon(preview))
            self.preview.setPixmap(preview)
        self.changed.emit()


def load_sheet_for_view(raw: bytes) -> tuple[CharacterSheet, tuple[QPixmap, ...]]:
    thumbnails: list[QPixmap] = []
    sheet = load_character_sheet(
        raw,
        verify_additional_icon=lambda encoded: thumbnails.append(_thumbnail(_decode_icon(encoded))),
    )
    if not sheet.diagnostic_baseline.for_section("subIcons").editable:
        thumbnails.clear()
    return sheet, tuple(thumbnails)


def _decode_icon(encoded: bytes) -> QImage:
    if inspect_image_bytes(encoded).format_name != "webp":
        raise ImageSafetyError("unsupported additional icon format")
    image = QImage.fromData(encoded, "WEBP")
    if image.isNull():
        raise ImageSafetyError("additional icon could not be decoded")
    return image


def _thumbnail(image: QImage) -> QPixmap:
    return QPixmap.fromImage(image.scaled(
        80, 80, Qt.AspectRatioMode.KeepAspectRatio, Qt.TransformationMode.SmoothTransformation
    ))
