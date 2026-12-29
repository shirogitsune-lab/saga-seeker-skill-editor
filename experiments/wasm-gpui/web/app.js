// SPDX-License-Identifier: AGPL-3.0-only
import init, {
  start_gpui_web,
  is_gpui_ready,
  focus_name_reading_input,
  load_html_bytes,
  get_ui_snapshot,
  apply_web_edits,
  trigger_undo,
  trigger_redo,
  toggle_inline_compare,
  export_edited_html_bytes,
  save_web_recovery,
  restore_web_recovery,
  clear_web_recovery,
  decode_crop_resize_512_rgba,
} from "./pkg/wasm_gpui.js";

const statusEl = document.getElementById("ssse-web-status");
const fileInput = document.getElementById("html-file-input");

async function boot() {
  const t0 = performance.now();
  await init();
  let fontBytes = undefined;
  try {
    const resp = await fetch("./fonts/latin.ttf");
    if (resp.ok) {
      fontBytes = new Uint8Array(await resp.arrayBuffer());
    }
  } catch (_) {}
  start_gpui_web(fontBytes);

  const waitReady = () =>
    new Promise((resolve) => {
      const check = () => {
        if (is_gpui_ready()) resolve();
        else setTimeout(check, 20);
      };
      check();
    });
  await waitReady();
  const bootMs = Math.round(performance.now() - t0);
  statusEl.textContent = `Saga & Seeker キャラクターシートエディタ Web（GPUI Kit 起動完了 ${bootMs} ms／端末内完結・外部送信なし）`;

  window.__ssseWeb = {
    bootMs,
    isReady: is_gpui_ready,
    focusNameReadingInput: focus_name_reading_input,
    loadHtmlBytes: load_html_bytes,
    getSnapshot: () => JSON.parse(get_ui_snapshot()),
    applyEdits: apply_web_edits,
    undo: trigger_undo,
    redo: trigger_redo,
    toggleCompare: toggle_inline_compare,
    exportHtmlBytes: export_edited_html_bytes,
    saveRecovery: save_web_recovery,
    restoreRecovery: restore_web_recovery,
    clearRecovery: clear_web_recovery,
    decodeCropResize512Rgba: decode_crop_resize_512_rgba,
    async encode512RgbaToWebpBrowser(rgbaU8, quality = 0.90) {
      const canvas = document.createElement("canvas");
      canvas.width = 512;
      canvas.height = 512;
      const ctx = canvas.getContext("2d");
      const imgData = new ImageData(new Uint8ClampedArray(rgbaU8), 512, 512);
      ctx.putImageData(imgData, 0, 0);
      const blob = await new Promise((res) => canvas.toBlob(res, "image/webp", quality));
      if (!blob) throw new Error("canvas.toBlob('image/webp') returned null");
      return new Uint8Array(await blob.arrayBuffer());
    },
  };

  fileInput.addEventListener("change", async () => {
    const file = fileInput.files && fileInput.files[0];
    if (!file) return;
    const buf = new Uint8Array(await file.arrayBuffer());
    try {
      load_html_bytes(file.name, buf);
      statusEl.textContent = `読込済み: ${file.name}（${buf.length} B／外部送信なし）`;
    } catch (err) {
      statusEl.textContent = `読込エラー: ${err}`;
    }
  });

  document.getElementById("btn-web-open").addEventListener("click", () => {
    fileInput.value = "";
    fileInput.click();
  });
  document.getElementById("btn-web-download").addEventListener("click", () => {
    try {
      const out = export_edited_html_bytes();
      statusEl.textContent = `別名ダウンロード開始（${out.length} B／保存完了はブラウザ確認）`;
    } catch (err) {
      statusEl.textContent = `出力エラー: ${err}`;
    }
  });
  document.getElementById("btn-web-clear-rec").addEventListener("click", () => {
    clear_web_recovery();
    statusEl.textContent = "ブラウザ内の復旧控えを消去しました。";
  });
}

boot().catch((err) => {
  statusEl.textContent = `起動エラー: ${err}`;
  console.error("[SSSE-WEB] boot error:", err);
});
