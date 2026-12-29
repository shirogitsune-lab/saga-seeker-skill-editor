// SPDX-License-Identifier: AGPL-3.0-only
// AUD-99: Staged boot diagnostics, graphics pre-probe (bounded WebGPU requestAdapter + WebGL2 check),
// JS/Promise/Wasm-panic/graphics-unavailable capture, and clean bridge to the shared GPUI Kit view.

import init, {
  start_gpui_web,
  is_gpui_ready,
  get_boot_telemetry_json,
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

const bootDiag = {
  state: "booting",
  stage: "module_loaded",
  timingsMs: {
    wasmInitMs: null,
    fontFetchMs: null,
    webgpuProbeMs: null,
    webgl2ProbeMs: null,
    gpuiStartCallMs: null,
    readyWaitMs: null,
    firstFrameMs: null,
    totalBootMs: null,
  },
  httpFetches: [],
  webgpuProbe: {
    apiPresent: false,
    adapterResolved: false,
    timedOut: false,
    error: null,
    ms: null,
  },
  webgl2Probe: {
    available: false,
    version: null,
    vendor: null,
    renderer: null,
    unmaskedRenderer: null,
    error: null,
    ms: null,
  },
  selectedBackendPref: "auto",
  jsErrors: [],
  unhandledRejections: [],
  rustTelemetry: null,
  bootErrorKind: null,
  bootError: null,
};

window.__ssseBootDiag = bootDiag;

function sanitizeMsg(raw) {
  return String(raw || "")
    .replace(/https?:\/\/127\.0\.0\.1:\d+/g, "http://127.0.0.1:<port>")
    .replace(/[A-Za-z]:\\[^\s"'<>]+/g, "<path>")
    .slice(0, 600);
}

window.addEventListener("error", (ev) => {
  bootDiag.jsErrors.push({
    message: sanitizeMsg(ev.message || ev.error?.message || "unknown error"),
    line: ev.lineno ?? null,
    column: ev.colno ?? null,
  });
});

window.addEventListener("unhandledrejection", (ev) => {
  const reason = ev.reason;
  bootDiag.unhandledRejections.push({
    message: sanitizeMsg(reason?.message || reason),
  });
});

function probeWebGl2() {
  const t0 = performance.now();
  const out = {
    available: false,
    version: null,
    vendor: null,
    renderer: null,
    unmaskedRenderer: null,
    error: null,
    ms: null,
  };
  try {
    const canvas = document.createElement("canvas");
    const gl = canvas.getContext("webgl2", { antialias: false });
    if (!gl) {
      out.error = "getContext('webgl2') returned null";
    } else {
      out.available = true;
      out.version = String(gl.getParameter(gl.VERSION) || "");
      out.vendor = String(gl.getParameter(gl.VENDOR) || "");
      out.renderer = String(gl.getParameter(gl.RENDERER) || "");
      const dbg = gl.getExtension("WEBGL_debug_renderer_info");
      if (dbg) {
        out.unmaskedRenderer = String(gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL) || "");
      }
      const lose = gl.getExtension("WEBGL_lose_context");
      if (lose) lose.loseContext();
    }
  } catch (err) {
    out.error = sanitizeMsg(err?.message || err);
  }
  out.ms = Math.round(performance.now() - t0);
  return out;
}

async function probeWebGpuBounded(timeoutMs = 3000) {
  const t0 = performance.now();
  const out = {
    apiPresent: Boolean(navigator.gpu && typeof navigator.gpu.requestAdapter === "function"),
    adapterResolved: false,
    timedOut: false,
    error: null,
    ms: null,
  };
  if (!out.apiPresent) {
    out.ms = Math.round(performance.now() - t0);
    return out;
  }
  let timerId = null;
  try {
    const adapter = await Promise.race([
      navigator.gpu.requestAdapter().then((a) => ({ kind: "resolved", adapter: a })),
      new Promise((resolve) => {
        timerId = setTimeout(() => resolve({ kind: "timeout" }), timeoutMs);
      }),
    ]);
    if (adapter.kind === "timeout") {
      out.timedOut = true;
      out.error = `navigator.gpu.requestAdapter() timed out after ${timeoutMs} ms`;
    } else if (adapter.adapter) {
      out.adapterResolved = true;
    } else {
      out.error = "navigator.gpu.requestAdapter() returned null";
    }
  } catch (err) {
    out.error = sanitizeMsg(err?.message || err);
  } finally {
    if (timerId !== null) clearTimeout(timerId);
  }
  out.ms = Math.round(performance.now() - t0);
  return out;
}

function findGraphicsUnavailableMessage() {
  for (const p of document.querySelectorAll("body > p")) {
    const txt = (p.textContent || "").trim();
    if (txt.startsWith("Failed to initialize browser graphics:")) {
      return txt;
    }
  }
  return null;
}

function safeReadRustTelemetry() {
  try {
    const raw = get_boot_telemetry_json();
    const parsed = JSON.parse(raw);
    bootDiag.rustTelemetry = parsed;
    return parsed;
  } catch (err) {
    bootDiag.rustTelemetry = { readError: sanitizeMsg(err?.message || err) };
    return null;
  }
}

function failBoot(kind, message) {
  bootDiag.state = "failed";
  bootDiag.stage = "failed";
  bootDiag.bootErrorKind = kind;
  bootDiag.bootError = sanitizeMsg(message);
  safeReadRustTelemetry();
  if (statusEl) {
    statusEl.textContent = `起動エラー (${kind}): ${bootDiag.bootError}`;
  }
  return new Error(`${kind}: ${bootDiag.bootError}`);
}

async function boot() {
  const tBoot0 = performance.now();

  bootDiag.stage = "wasm_init";
  const tWasm0 = performance.now();
  try {
    await init();
  } catch (err) {
    throw failBoot("wasm_init_error", err?.message || err);
  }
  bootDiag.timingsMs.wasmInitMs = Math.round(performance.now() - tWasm0);

  bootDiag.stage = "font_fetch";
  const tFont0 = performance.now();
  let fontBytes = undefined;
  const fontUrl = "./fonts/latin.ttf";
  try {
    const resp = await fetch(fontUrl);
    if (resp.ok) {
      const ab = await resp.arrayBuffer();
      fontBytes = new Uint8Array(ab);
      bootDiag.httpFetches.push({
        url: fontUrl,
        status: resp.status,
        ok: true,
        bytes: fontBytes.length,
        error: null,
      });
    } else {
      bootDiag.httpFetches.push({
        url: fontUrl,
        status: resp.status,
        ok: false,
        bytes: 0,
        error: `HTTP ${resp.status}`,
      });
    }
  } catch (err) {
    bootDiag.httpFetches.push({
      url: fontUrl,
      status: null,
      ok: false,
      bytes: 0,
      error: sanitizeMsg(err?.message || err),
    });
  }
  bootDiag.timingsMs.fontFetchMs = Math.round(performance.now() - tFont0);

  bootDiag.stage = "graphics_probe";
  bootDiag.webgl2Probe = probeWebGl2();
  bootDiag.timingsMs.webgl2ProbeMs = bootDiag.webgl2Probe.ms;
  bootDiag.webgpuProbe = await probeWebGpuBounded(3000);
  bootDiag.timingsMs.webgpuProbeMs = bootDiag.webgpuProbe.ms;
  bootDiag.selectedBackendPref = bootDiag.webgpuProbe.adapterResolved ? "auto" : "webgl";

  bootDiag.stage = "gpui_start";
  const tStart0 = performance.now();
  try {
    start_gpui_web(fontBytes, bootDiag.selectedBackendPref);
  } catch (err) {
    throw failBoot("wasm_panic", err?.message || err);
  }
  bootDiag.timingsMs.gpuiStartCallMs = Math.round(performance.now() - tStart0);

  bootDiag.stage = "waiting_window_ready";
  const tWait0 = performance.now();
  await new Promise((resolve, reject) => {
    const check = () => {
      const rt = safeReadRustTelemetry();
      if (rt && rt.wasmPanic) {
        reject(failBoot("wasm_panic", rt.wasmPanic));
        return;
      }
      if (rt && rt.openWindowError) {
        reject(failBoot("open_window_error", rt.openWindowError));
        return;
      }
      const gfxErr = findGraphicsUnavailableMessage();
      if (gfxErr) {
        reject(failBoot("gpui_graphics_unavailable", gfxErr));
        return;
      }
      if (is_gpui_ready()) {
        resolve();
        return;
      }
      setTimeout(check, 25);
    };
    check();
  });
  bootDiag.timingsMs.readyWaitMs = Math.round(performance.now() - tWait0);

  bootDiag.stage = "first_frame";
  const tFrame0 = performance.now();
  await new Promise((resolve) => requestAnimationFrame(() => resolve()));
  bootDiag.timingsMs.firstFrameMs = Math.round(performance.now() - tFrame0);
  const bootMs = Math.round(performance.now() - tBoot0);
  bootDiag.timingsMs.totalBootMs = bootMs;
  bootDiag.state = "ready";
  bootDiag.stage = "ready";
  safeReadRustTelemetry();

  statusEl.textContent = `Saga & Seeker キャラクターシートエディタ Web（GPUI Kit 起動完了 ${bootMs} ms／端末内完結・外部送信なし）`;

  window.__ssseWeb = {
    bootMs,
    isReady: is_gpui_ready,
    getBootTelemetry: () => JSON.parse(get_boot_telemetry_json()),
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
  if (bootDiag.state !== "failed") {
    failBoot("boot_exception", err?.message || err);
  }
  console.error("[SSSE-WEB] boot error:", err);
});
