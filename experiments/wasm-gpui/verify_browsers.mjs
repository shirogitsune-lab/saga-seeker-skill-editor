#!/usr/bin/env node
// SPDX-License-Identifier: AGPL-3.0-only
// Real-browser verification harness for Chromium-family browsers (AUD-97 / AUD-99).
// Features:
// - Requires BOTH chrome and edge by default (no silent pass when one is missing)
// - Explicit 4-state check model: PASS / FAIL / BLOCKED / SKIPPED
// - Staged boot telemetry capture (window.__ssseBootDiag) on success, failure, and timeout
// - Separates real UI text input (uiInputMode) from deterministic test API (apiMode)
// - Strict fail-fast exit code 1 on any missing browser, missing fixture, boot error, or >= 1 B diff

import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import { spawn, spawnSync } from "node:child_process";
import crypto from "node:crypto";
import zlib from "node:zlib";

const DEFAULT_SITE_ROOT = path.resolve("work/wasm-site");
const DEFAULT_VERIFY_DIR = path.resolve("work/wasm-verify");
const SUBPATH = "/saga-seeker-skill-editor/";
const MAX_BOOT_TIMEOUT_MS = 30000;
const DEFAULT_BOOT_TIMEOUT_MS = 25000;

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".js": "application/javascript; charset=utf-8",
  ".wasm": "application/wasm",
  ".ttf": "font/ttf",
  ".png": "image/png",
  ".css": "text/css; charset=utf-8",
};

const EXPECTED_NAME = "白銀 花子";
const EXPECTED_READING = "しろがね はなこ";
const EXPECTED_BASIC = "一行目\n二行目（Web⇔Windows 往復 <>&\"'）";
const EXPECTED_UI_READING = "かな入力テスト";

const REQUIRED_CHECK_IDS = [
  "gpui_boot_and_canvas",
  "cross_origin_isolated_false",
  "synthetic_html_load",
  "ui_input_name_reading_roundtrip",
  "edit_and_name_reading",
  "compare_toggle",
  "undo_redo",
  "recovery_payload",
  "nr08_windows_byte_parity",
  "malformed_html_rejection",
  "xss_non_execution",
  "exported_html_reload",
  "readonly_protection",
  "svg_rejection",
  "png_decode_512_rgba",
  "canvas_webp_q90",
  "zero_unexpected_network_during_edit",
];

function parseArgs(argv) {
  const args = {
    commitSha: process.env.GITHUB_SHA || "LOCAL",
    envLabel: process.env.GITHUB_ACTIONS ? "github-actions-windows-2025" : "local-windows-11-x64",
    expectedOverride: null,
    outJson: path.join(DEFAULT_VERIFY_DIR, "browser-audit-report.json"),
    siteRoot: DEFAULT_SITE_ROOT,
    verifyDir: DEFAULT_VERIFY_DIR,
    requiredBrowsers: ["chrome", "edge"],
    chromeBin: "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
    edgeBin: "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
    bootTimeoutMs: DEFAULT_BOOT_TIMEOUT_MS,
  };
  for (let i = 2; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--commit-sha" && argv[i + 1]) args.commitSha = argv[++i];
    else if (a === "--env-label" && argv[i + 1]) args.envLabel = argv[++i];
    else if (a === "--expected-override" && argv[i + 1]) args.expectedOverride = path.resolve(argv[++i]);
    else if (a === "--out-json" && argv[i + 1]) args.outJson = path.resolve(argv[++i]);
    else if (a === "--site-root" && argv[i + 1]) args.siteRoot = path.resolve(argv[++i]);
    else if (a === "--verify-dir" && argv[i + 1]) args.verifyDir = path.resolve(argv[++i]);
    else if (a === "--required-browsers" && argv[i + 1]) {
      args.requiredBrowsers = argv[++i].split(",").map((s) => s.trim().toLowerCase()).filter(Boolean);
    } else if (a === "--browsers" && argv[i + 1]) {
      args.requiredBrowsers = argv[++i].split(",").map((s) => s.trim().toLowerCase()).filter(Boolean);
    } else if (a === "--chrome-bin" && argv[i + 1]) args.chromeBin = argv[++i];
    else if (a === "--edge-bin" && argv[i + 1]) args.edgeBin = argv[++i];
    else if (a === "--boot-timeout-ms" && argv[i + 1]) {
      const n = Number(argv[++i]);
      if (Number.isFinite(n) && n >= 1000) {
        args.bootTimeoutMs = Math.min(Math.round(n), MAX_BOOT_TIMEOUT_MS);
      }
    }
  }
  return args;
}

function sanitizeText(raw) {
  return String(raw ?? "")
    .replace(/file:\/\/\/[^\s"'<>]+/gi, "file:///<redacted>")
    .replace(/[A-Za-z]:[\\/][^\s"'<>]+/g, "<path>")
    .replace(/(?:\/home\/|\/Users\/)[^\s"'<>]+/g, "<path>")
    .replace(/https?:\/\/127\.0\.0\.1:\d+/g, "http://127.0.0.1:<port>")
    .slice(0, 600);
}

function sha256Hex(buf) {
  return crypto.createHash("sha256").update(buf).digest("hex").toUpperCase();
}

function makeChecksMap(defaultStatus = "BLOCKED", defaultDetail = "Precondition not met") {
  const map = new Map();
  for (const id of REQUIRED_CHECK_IDS) {
    map.set(id, { id, status: defaultStatus, actual: null, expected: null, detail: defaultDetail });
  }
  return map;
}

function setCheck(map, id, status, actual, expected, detail = null) {
  map.set(id, { id, status, actual, expected, detail: detail ? sanitizeText(detail) : null });
}

function countStatuses(checks) {
  const counts = { PASS: 0, FAIL: 0, BLOCKED: 0, SKIPPED: 0 };
  for (const c of checks) {
    if (c.status in counts) counts[c.status]++;
  }
  return counts;
}

function collectDeliverySizes(siteRoot) {
  const base = path.join(siteRoot, "saga-seeker-skill-editor");
  const files = ["index.html", "app.js", "pkg/wasm_gpui.js", "pkg/wasm_gpui_bg.wasm", "fonts/latin.ttf"];
  const sizes = {};
  for (const rel of files) {
    const full = path.join(base, rel);
    if (fs.existsSync(full)) {
      const raw = fs.readFileSync(full);
      const gz = zlib.gzipSync(raw, { level: 9 });
      sizes[rel] = { rawBytes: raw.length, gzipBytes: gz.length, sha256: sha256Hex(raw) };
    }
  }
  return sizes;
}

function detectBrowserVersion(exePath) {
  try {
    const res = spawnSync(exePath, ["--version"], { encoding: "utf-8", timeout: 5000 });
    const txt = (res.stdout || res.stderr || "").trim();
    return txt ? sanitizeText(txt) : null;
  } catch {
    return null;
  }
}

function finalizeBrowserResult(label, { browserVersion, checksMap, bootDiagnostics, bootFailure, unexecutedReason, extra = {} }) {
  const checks = Array.from(checksMap.values());
  const checkCounts = countStatuses(checks);
  const checksPassed =
    checkCounts.PASS === REQUIRED_CHECK_IDS.length &&
    checkCounts.FAIL === 0 &&
    checkCounts.BLOCKED === 0 &&
    checkCounts.SKIPPED === 0;
  const overallStatus = checksPassed ? "PASS" : checkCounts.FAIL > 0 ? "FAIL" : "BLOCKED";
  const failures = checks.filter((c) => c.status === "FAIL").map((c) => `${label} ${c.id}: ${c.detail || "failed"}`);
  return {
    browser: label,
    browserVersion: browserVersion || null,
    overallStatus,
    checksPassed,
    checkCounts,
    checks,
    failures,
    bootFailure: bootFailure || null,
    bootDiagnostics: bootDiagnostics || null,
    unexecutedReason: unexecutedReason ? sanitizeText(unexecutedReason) : null,
    ...extra,
  };
}

function startStaticServer(siteRoot) {
  const serverLogs = [];
  const server = http.createServer((req, res) => {
    const cleanUrl = (req.url || "/").split("?")[0];
    let rel = cleanUrl;
    if (rel.endsWith("/")) rel += "index.html";
    const filePath = path.join(siteRoot, rel.replace(/^\/+/, ""));
    if (!filePath.startsWith(siteRoot) || !fs.existsSync(filePath) || fs.statSync(filePath).isDirectory()) {
      serverLogs.push({ url: cleanUrl, status: 404, bytes: 0 });
      res.writeHead(404);
      res.end("Not Found");
      return;
    }
    const ext = path.extname(filePath).toLowerCase();
    const data = fs.readFileSync(filePath);
    serverLogs.push({ url: cleanUrl, status: 200, bytes: data.length });
    // Standard GitHub Pages static headers ONLY (explicitly NO COOP/COEP headers!).
    res.writeHead(200, {
      "Content-Type": MIME[ext] || "application/octet-stream",
      "Content-Length": String(data.length),
      "Cache-Control": "no-store",
    });
    res.end(data);
  });
  return new Promise((resolve) => {
    server.listen(0, "127.0.0.1", () => {
      const addr = server.address();
      resolve({ server, port: addr.port, serverLogs });
    });
  });
}

class CdpClient {
  constructor(wsUrl) {
    this.ws = new WebSocket(wsUrl);
    this.nextId = 1;
    this.pending = new Map();
    this.events = [];
    this.ready = new Promise((resolve, reject) => {
      const t = setTimeout(() => reject(new Error("CDP WebSocket connect timeout")), 10000);
      this.ws.addEventListener("open", () => { clearTimeout(t); resolve(); });
      this.ws.addEventListener("error", (e) => { clearTimeout(t); reject(e); });
    });
    this.ws.addEventListener("message", (ev) => {
      const msg = JSON.parse(String(ev.data));
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(JSON.stringify(msg.error)));
        else resolve(msg.result);
      } else if (msg.method) {
        this.events.push(msg);
      }
    });
  }
  send(method, params = {}) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }
  async evalJson(expression) {
    const res = await this.send("Runtime.evaluate", {
      expression,
      awaitPromise: true,
      returnByValue: true,
    });
    if (res.exceptionDetails) {
      throw new Error(`JS exception: ${sanitizeText(res.exceptionDetails.text || JSON.stringify(res.exceptionDetails))}`);
    }
    return res.result?.value;
  }
  close() {
    try { this.ws.close(); } catch (_) {}
  }
}

async function waitForDebugTarget(debugPort, timeoutMs = 20000) {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    try {
      const r = await fetch(`http://127.0.0.1:${debugPort}/json/list`);
      if (r.ok) {
        const list = await r.json();
        const page = list.find((t) => t.type === "page" && t.webSocketDebuggerUrl);
        if (page) return page;
      }
    } catch (_) {}
    await new Promise((r) => setTimeout(r, 150));
  }
  throw new Error(`Timed out waiting for CDP on port ${debugPort}`);
}

async function runChromiumBrowser(label, exePath, url, serverLogs, verifyDir, winExpectedBuf, winUiExpectedBuf, bootTimeoutMs) {
  const checksMap = makeChecksMap("BLOCKED", "Not executed");
  if (!fs.existsSync(exePath)) {
    const reason = `Required browser executable missing: ${label}`;
    return finalizeBrowserResult(label, {
      browserVersion: null,
      checksMap: makeChecksMap("BLOCKED", reason),
      bootDiagnostics: null,
      bootFailure: { kind: "missing_browser", stage: "precondition", reason, exceptionDetails: null },
      unexecutedReason: reason,
    });
  }

  const browserVersion = detectBrowserVersion(exePath);
  const debugPort = 19222 + Math.floor(Math.random() * 500);
  const profileDir = path.join(verifyDir, `profile-${label}`);
  fs.rmSync(profileDir, { recursive: true, force: true });
  fs.mkdirSync(profileDir, { recursive: true });

  const proc = spawn(
    exePath,
    [
      `--remote-debugging-port=${debugPort}`,
      `--user-data-dir=${profileDir}`,
      "--headless=new",
      "--no-first-run",
      "--no-default-browser-check",
      "--disable-background-networking",
      "--enable-unsafe-swiftshader",
      "--window-size=1280,820",
      "about:blank",
    ],
    { stdio: "ignore" }
  );

  let cdp = null;
  try {
    const page = await waitForDebugTarget(debugPort);
    cdp = new CdpClient(page.webSocketDebuggerUrl);
    await cdp.ready;
    await cdp.send("Page.enable");
    await cdp.send("Runtime.enable");
    await cdp.send("Log.enable");
    await cdp.send("Network.enable");
    await cdp.send("DOM.enable");
    await cdp.send("Page.navigate", { url });

    const bootVal = await cdp.evalJson(`
      new Promise((resolve) => {
        const deadline = Date.now() + ${bootTimeoutMs};
        const poll = () => {
          const diag = window.__ssseBootDiag || null;
          if (diag && diag.state === "failed") {
            const c = document.querySelector("canvas");
            resolve({
              ok: false,
              timedOut: false,
              diag,
              canvasCount: document.querySelectorAll("canvas").length,
              canvasWidth: c ? c.width : 0,
              canvasHeight: c ? c.height : 0,
              crossOriginIsolated: typeof window.crossOriginIsolated === "boolean" ? window.crossOriginIsolated : null,
              hasWebGpu: Boolean(navigator.gpu),
              usedJsHeapBytes: performance.memory ? performance.memory.usedJSHeapSize : null,
              statusText: document.getElementById("ssse-web-status")?.textContent || "",
              userAgent: navigator.userAgent,
            });
          } else if (window.__ssseWeb && window.__ssseWeb.isReady()) {
            const c = document.querySelector("canvas");
            resolve({
              ok: true,
              timedOut: false,
              diag,
              bootMs: window.__ssseWeb.bootMs,
              canvasCount: document.querySelectorAll("canvas").length,
              canvasWidth: c ? c.width : 0,
              canvasHeight: c ? c.height : 0,
              crossOriginIsolated: typeof window.crossOriginIsolated === "boolean" ? window.crossOriginIsolated : null,
              hasWebGpu: Boolean(navigator.gpu),
              usedJsHeapBytes: performance.memory ? performance.memory.usedJSHeapSize : null,
              statusText: document.getElementById("ssse-web-status")?.textContent || "",
              userAgent: navigator.userAgent,
            });
          } else if (Date.now() > deadline) {
            const c = document.querySelector("canvas");
            resolve({
              ok: false,
              timedOut: true,
              diag,
              canvasCount: document.querySelectorAll("canvas").length,
              canvasWidth: c ? c.width : 0,
              canvasHeight: c ? c.height : 0,
              crossOriginIsolated: typeof window.crossOriginIsolated === "boolean" ? window.crossOriginIsolated : null,
              hasWebGpu: Boolean(navigator.gpu),
              usedJsHeapBytes: performance.memory ? performance.memory.usedJSHeapSize : null,
              statusText: document.getElementById("ssse-web-status")?.textContent || "",
              userAgent: navigator.userAgent,
            });
          } else {
            setTimeout(poll, 50);
          }
        };
        poll();
      })
    `);

    const bootDiag = bootVal?.diag || null;
    if (typeof bootVal?.crossOriginIsolated === "boolean") {
      setCheck(checksMap, "cross_origin_isolated_false", bootVal.crossOriginIsolated === false ? "PASS" : "FAIL", bootVal.crossOriginIsolated, false, bootVal.crossOriginIsolated ? "Expected crossOriginIsolated=false" : null);
    } else {
      setCheck(checksMap, "cross_origin_isolated_false", "BLOCKED", null, false, "crossOriginIsolated not obtained");
    }

    const canvasOk = bootVal?.canvasCount >= 1 && bootVal?.canvasWidth > 0 && bootVal?.canvasHeight > 0;
    if (!bootVal?.ok || !canvasOk) {
      const stage = bootDiag?.stage || "unknown";
      const kind = bootVal?.timedOut ? "boot_timeout" : bootDiag?.bootErrorKind || (canvasOk ? "boot_failed" : "canvas_missing");
      const reason = bootVal?.timedOut
        ? `GPUI boot timed out after ${bootTimeoutMs} ms at stage=${stage}`
        : bootDiag?.bootError || "Canvas missing or boot failed";
      setCheck(checksMap, "gpui_boot_and_canvas", "FAIL", { canvasCount: bootVal?.canvasCount, stage }, "ready + canvas > 0", reason);
      for (const id of REQUIRED_CHECK_IDS.slice(2)) {
        setCheck(checksMap, id, "BLOCKED", null, "executed", `Blocked by boot failure (${kind})`);
      }
      return finalizeBrowserResult(label, {
        browserVersion,
        checksMap,
        bootDiagnostics: bootDiag,
        bootFailure: { kind, stage, reason: sanitizeText(reason), exceptionDetails: null },
        unexecutedReason: reason,
        extra: { ready: bootVal },
      });
    }

    setCheck(checksMap, "gpui_boot_and_canvas", "PASS", { bootMs: bootVal.bootMs, canvas: [bootVal.canvasWidth, bootVal.canvasHeight] }, "ready + canvas > 0");
    const reqCountAfterBoot = cdp.events.filter((e) => e.method === "Network.requestWillBeSent").length;
    const serverCountAfterBoot = serverLogs.length;

    // PART A: Real UI Input Verification (NO applyEdits API call!)
    const synInputPath = path.join(verifyDir, "synthetic_in.html");
    const doc = await cdp.send("DOM.getDocument");
    const fileNode = await cdp.send("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#html-file-input" });
    const tLoad0 = Date.now();
    await cdp.send("DOM.setFileInputFiles", { nodeId: fileNode.nodeId, files: [synInputPath] });
    const loadedSnap = await cdp.evalJson(`
      new Promise((resolve, reject) => {
        const deadline = Date.now() + 8000;
        const poll = () => {
          const s = window.__ssseWeb.getSnapshot();
          if (s.loaded) resolve(s);
          else if (Date.now() > deadline) reject("Timed out waiting for HTML load");
          else setTimeout(poll, 25);
        };
        poll();
      })
    `);
    const loadMs = Date.now() - tLoad0;
    const loadOk = loadedSnap?.loaded === true && loadedSnap?.dirty === false && loadedSnap?.wholeSheetReadOnly === false;
    setCheck(checksMap, "synthetic_html_load", loadOk ? "PASS" : "FAIL", { loadMs, loaded: loadedSnap?.loaded, dirty: loadedSnap?.dirty }, "loaded=true, dirty=false", loadOk ? null : "Initial load snapshot mismatch");

    await cdp.evalJson(`
      new Promise((resolve) => {
        window.__ssseWeb.focusNameReadingInput();
        requestAnimationFrame(() => requestAnimationFrame(() => {
          const ta = document.querySelector("textarea");
          if (ta) ta.focus();
          resolve(true);
        }));
      })
    `);
    await new Promise((r) => setTimeout(r, 150));
    await cdp.send("Input.insertText", { text: EXPECTED_UI_READING });
    await new Promise((r) => setTimeout(r, 200));

    const uiResult = await cdp.evalJson(`
      (() => {
        const afterInput = window.__ssseWeb.getSnapshot();
        const outBytes = Array.from(window.__ssseWeb.exportHtmlBytes());
        let undoCount = 0;
        while (window.__ssseWeb.getSnapshot().dirty && undoCount < 20) {
          window.__ssseWeb.undo();
          undoCount++;
        }
        window.__ssseWeb.loadHtmlBytes("ui_reloaded.html", new Uint8Array(outBytes));
        const afterReload = window.__ssseWeb.getSnapshot();
        return { afterInput, outBytes, afterReload };
      })()
    `);
    const uiExportedBuf = Buffer.from(uiResult.outBytes);
    const uiByteIdentical = Buffer.compare(winUiExpectedBuf, uiExportedBuf) === 0;
    const uiOk =
      uiResult.afterInput?.nameReading === EXPECTED_UI_READING &&
      uiResult.afterInput?.dirty === true &&
      uiResult.afterInput?.name === "" &&
      uiByteIdentical &&
      uiResult.afterReload?.nameReading === EXPECTED_UI_READING &&
      uiResult.afterReload?.dirty === false;
    setCheck(
      checksMap,
      "ui_input_name_reading_roundtrip",
      uiOk ? "PASS" : "FAIL",
      { bytes: uiExportedBuf.length, sha256: sha256Hex(uiExportedBuf), nameReading: uiResult.afterInput?.nameReading, byteIdentical: uiByteIdentical },
      { bytes: winUiExpectedBuf.length, sha256: sha256Hex(winUiExpectedBuf), nameReading: EXPECTED_UI_READING },
      uiOk ? null : "Real UI nameReading input or Windows parity mismatch"
    );

    // PART B: Deterministic Test-API Verification
    const synBytesArr = Array.from(fs.readFileSync(synInputPath));
    const apiResult = await cdp.evalJson(`
      (async () => {
        window.__ssseWeb.loadHtmlBytes("synthetic_in.html", new Uint8Array(${JSON.stringify(synBytesArr)}));
        window.__ssseXssFired = false;
        const tEdit0 = performance.now();
        window.__ssseWeb.applyEdits(
          ${JSON.stringify(EXPECTED_NAME)},
          ${JSON.stringify(EXPECTED_READING)},
          ${JSON.stringify(EXPECTED_BASIC)},
          "S"
        );
        const afterEdit = window.__ssseWeb.getSnapshot();
        const cmp1 = window.__ssseWeb.toggleCompare();
        const cmp2 = window.__ssseWeb.toggleCompare();
        window.__ssseWeb.undo();
        const afterUndo = window.__ssseWeb.getSnapshot();
        window.__ssseWeb.redo();
        const afterRedo = window.__ssseWeb.getSnapshot();
        const recPayload = window.__ssseWeb.saveRecovery();
        const tExp0 = performance.now();
        const outBytes = Array.from(window.__ssseWeb.exportHtmlBytes());
        const exportMs = Math.round(performance.now() - tExp0);
        const editMs = Math.round(performance.now() - tEdit0);
        return {
          afterEdit,
          cmp1,
          cmp2,
          afterUndo,
          afterRedo,
          recPayloadHasDraft2: recPayload.startsWith("SSSE-DRAFT-2"),
          recPayloadHasReading: recPayload.includes("name_reading="),
          exportMs,
          editMs,
          outBytes,
        };
      })()
    `);

    const exportedBuf = Buffer.from(apiResult.outBytes);
    fs.writeFileSync(path.join(verifyDir, `web_exported_${label}.html`), exportedBuf);
    const apiByteIdentical = Buffer.compare(winExpectedBuf, exportedBuf) === 0;

    const editOk = apiResult.afterEdit?.dirty === true && apiResult.afterEdit?.name === EXPECTED_NAME && apiResult.afterEdit?.nameReading === EXPECTED_READING && apiResult.afterEdit?.basicSettings === EXPECTED_BASIC && apiResult.afterEdit?.strength === "S";
    setCheck(checksMap, "edit_and_name_reading", editOk ? "PASS" : "FAIL", apiResult.afterEdit, "exact edited snapshot", editOk ? null : "afterEdit mismatch");
    const cmpOk = apiResult.cmp1 === "InlineThreePane" && apiResult.cmp2 === "Hidden";
    setCheck(checksMap, "compare_toggle", cmpOk ? "PASS" : "FAIL", [apiResult.cmp1, apiResult.cmp2], ["InlineThreePane", "Hidden"], cmpOk ? null : "compareToggle mismatch");
    const urOk = apiResult.afterUndo?.dirty === true && apiResult.afterUndo?.strength === "E" && apiResult.afterRedo?.dirty === true && apiResult.afterRedo?.strength === "S";
    setCheck(checksMap, "undo_redo", urOk ? "PASS" : "FAIL", { undo: apiResult.afterUndo?.strength, redo: apiResult.afterRedo?.strength }, "E -> S", urOk ? null : "Undo/Redo mismatch");
    const recOk = apiResult.recPayloadHasDraft2 === true && apiResult.recPayloadHasReading === true;
    setCheck(checksMap, "recovery_payload", recOk ? "PASS" : "FAIL", { hasDraft2: apiResult.recPayloadHasDraft2, hasNameReading: apiResult.recPayloadHasReading }, "SSSE-DRAFT-2 + name_reading=", recOk ? null : "recovery payload mismatch");
    setCheck(
      checksMap,
      "nr08_windows_byte_parity",
      apiByteIdentical ? "PASS" : "FAIL",
      { bytes: exportedBuf.length, sha256: sha256Hex(exportedBuf) },
      { bytes: winExpectedBuf.length, sha256: sha256Hex(winExpectedBuf) },
      apiByteIdentical ? null : `NR-08 output differs from Windows expected (${exportedBuf.length} B vs ${winExpectedBuf.length} B)`
    );

    const safetyAndReload = await cdp.evalJson(`
      (() => {
        let malformedErr = null;
        try {
          window.__ssseWeb.loadHtmlBytes("bad.html", new TextEncoder().encode("<html><body><script>window.__ssseXssFired=1</script></body></html>"));
        } catch (e) {
          malformedErr = String(e);
        }
        const stillIntact = window.__ssseWeb.getSnapshot();
        const xssAfterBad = Boolean(window.__ssseXssFired);

        let guard = 0;
        while (window.__ssseWeb.getSnapshot().dirty && guard < 20) {
          window.__ssseWeb.undo();
          guard++;
        }
        const reloadedBytes = new Uint8Array(${JSON.stringify(Array.from(exportedBuf))});
        window.__ssseWeb.loadHtmlBytes("reloaded.html", reloadedBytes);
        const reloadedSnap = window.__ssseWeb.getSnapshot();

        const roStr = new TextDecoder().decode(reloadedBytes).replace('"1.0.0"', '"9.9.9"');
        window.__ssseWeb.loadHtmlBytes("ro.html", new TextEncoder().encode(roStr));
        const roSnap = window.__ssseWeb.getSnapshot();
        let roEditErr = null;
        try {
          window.__ssseWeb.applyEdits("禁止", "", "", "A");
        } catch (e) {
          roEditErr = String(e);
        }
        window.__ssseWeb.clearRecovery();
        return { malformedErr, stillIntact, xssAfterBad, reloadedSnap, roSnap, roEditErr };
      })()
    `);

    const malOk = Boolean(safetyAndReload.malformedErr) && safetyAndReload.stillIntact?.name === EXPECTED_NAME && safetyAndReload.stillIntact?.dirty === true;
    setCheck(checksMap, "malformed_html_rejection", malOk ? "PASS" : "FAIL", { rejected: Boolean(safetyAndReload.malformedErr), intact: safetyAndReload.stillIntact?.name === EXPECTED_NAME }, { rejected: true, intact: true }, malOk ? null : "Malformed HTML rejection failed");
    setCheck(checksMap, "xss_non_execution", safetyAndReload.xssAfterBad === false ? "PASS" : "FAIL", safetyAndReload.xssAfterBad, false, safetyAndReload.xssAfterBad ? "XSS script executed" : null);
    const relOk = safetyAndReload.reloadedSnap?.loaded === true && safetyAndReload.reloadedSnap?.dirty === false && safetyAndReload.reloadedSnap?.name === EXPECTED_NAME && safetyAndReload.reloadedSnap?.nameReading === EXPECTED_READING && safetyAndReload.reloadedSnap?.basicSettings === EXPECTED_BASIC && safetyAndReload.reloadedSnap?.strength === "S";
    setCheck(checksMap, "exported_html_reload", relOk ? "PASS" : "FAIL", safetyAndReload.reloadedSnap, "clean reloaded snapshot", relOk ? null : "Reload snapshot mismatch");
    const roOk = safetyAndReload.roSnap?.wholeSheetReadOnly === true && Boolean(safetyAndReload.roEditErr);
    setCheck(checksMap, "readonly_protection", roOk ? "PASS" : "FAIL", { wholeSheetReadOnly: safetyAndReload.roSnap?.wholeSheetReadOnly, editRejected: Boolean(safetyAndReload.roEditErr) }, { wholeSheetReadOnly: true, editRejected: true }, roOk ? null : "Read-only enforcement failed");

    const pngArr = Array.from(fs.readFileSync(path.join(verifyDir, "synthetic_icon.png")));
    const imageCheck = await cdp.evalJson(`
      (async () => {
        const input = new Uint8Array(${JSON.stringify(pngArr)});
        const t0 = performance.now();
        const rgba = window.__ssseWeb.decodeCropResize512Rgba(input);
        const decodeResizeMs = Math.round(performance.now() - t0);
        const t1 = performance.now();
        const webp = await window.__ssseWeb.encode512RgbaToWebpBrowser(rgba, 0.90);
        const webpEncodeMs = Math.round(performance.now() - t1);
        const magicRiff = String.fromCharCode(...webp.slice(0, 4));
        const magicWebp = String.fromCharCode(...webp.slice(8, 12));
        let svgErr = null;
        try {
          window.__ssseWeb.decodeCropResize512Rgba(new TextEncoder().encode("<svg onload=alert(1)></svg>"));
        } catch (e) {
          svgErr = String(e);
        }
        return { rgbaBytes: rgba.length, webpBytes: webp.length, magicRiff, magicWebp, decodeResizeMs, webpEncodeMs, svgErr };
      })()
    `);

    setCheck(checksMap, "svg_rejection", imageCheck.svgErr ? "PASS" : "FAIL", { rejected: Boolean(imageCheck.svgErr) }, { rejected: true }, imageCheck.svgErr ? null : "SVG payload was not rejected");
    const rgbaOk = imageCheck.rgbaBytes === 512 * 512 * 4;
    setCheck(checksMap, "png_decode_512_rgba", rgbaOk ? "PASS" : "FAIL", { rgbaBytes: imageCheck.rgbaBytes, decodeResizeMs: imageCheck.decodeResizeMs }, 512 * 512 * 4, rgbaOk ? null : `Unexpected RGBA bytes ${imageCheck.rgbaBytes}`);
    const webpOk = imageCheck.webpBytes > 0 && imageCheck.magicRiff === "RIFF" && imageCheck.magicWebp === "WEBP";
    setCheck(checksMap, "canvas_webp_q90", webpOk ? "PASS" : "FAIL", { webpBytes: imageCheck.webpBytes, magicRiff: imageCheck.magicRiff, magicWebp: imageCheck.magicWebp, encodeMs: imageCheck.webpEncodeMs }, "RIFF..WEBP (> 0 B)", webpOk ? null : "Invalid WebP output");

    const allNetReqs = cdp.events.filter((e) => e.method === "Network.requestWillBeSent").map((e) => e.params.request.url);
    const externalReqs = allNetReqs.filter((u) => !u.startsWith("http://127.0.0.1:") && !u.startsWith("blob:") && !u.startsWith("data:"));
    const requestsDuringEdit = allNetReqs.slice(reqCountAfterBoot).filter((u) => !u.startsWith("blob:"));
    const serverHitsDuringEdit = serverLogs.slice(serverCountAfterBoot);
    const netOk = externalReqs.length === 0 && requestsDuringEdit.length === 0 && serverHitsDuringEdit.length === 0;
    setCheck(checksMap, "zero_unexpected_network_during_edit", netOk ? "PASS" : "FAIL", { externalCount: externalReqs.length, editNonBlobCount: requestsDuringEdit.length, serverHitsCount: serverHitsDuringEdit.length }, { externalCount: 0, editNonBlobCount: 0, serverHitsCount: 0 }, netOk ? null : "Unexpected network activity during edit");

    const shot = await cdp.send("Page.captureScreenshot", { format: "png" });
    fs.writeFileSync(path.join(verifyDir, `screenshot-${label}.png`), Buffer.from(shot.data, "base64"));

    return finalizeBrowserResult(label, {
      browserVersion,
      checksMap,
      bootDiagnostics: bootDiag,
      bootFailure: null,
      unexecutedReason: null,
      extra: {
        ready: bootVal,
        loadMs,
        uiInputMode: {
          method: "real-file-input + focus_name_reading_input + CDP Input.insertText (no applyEdits API)",
          inputText: EXPECTED_UI_READING,
          exportedBytes: uiExportedBuf.length,
          exportedSha256: sha256Hex(uiExportedBuf),
          windowsExpectedBytes: winUiExpectedBuf.length,
          windowsExpectedSha256: sha256Hex(winUiExpectedBuf),
          byteIdenticalToWindows: uiByteIdentical,
          afterInput: uiResult.afterInput,
          afterReload: uiResult.afterReload,
        },
        apiMode: {
          method: "window.__ssseWeb.applyEdits test API",
          editMs: apiResult.editMs,
          exportMs: apiResult.exportMs,
          exportedBytes: exportedBuf.length,
          exportedSha256: sha256Hex(exportedBuf),
          windowsExpectedBytes: winExpectedBuf.length,
          windowsExpectedSha256: sha256Hex(winExpectedBuf),
          byteIdenticalToWindows: apiByteIdentical,
          compareToggle: [apiResult.cmp1, apiResult.cmp2],
          afterUndoStrength: apiResult.afterUndo?.strength,
          afterRedoStrength: apiResult.afterRedo?.strength,
          recPayloadHasDraft2: apiResult.recPayloadHasDraft2,
          recPayloadHasReading: apiResult.recPayloadHasReading,
          xssFired: safetyAndReload.xssAfterBad,
          imageCheck,
        },
        networkAudit: {
          observedScope: "CDP Network.requestWillBeSent + local HTTP server logs (headless single-origin)",
          totalBootRequests: reqCountAfterBoot,
          externalRequests: externalReqs,
          nonBlobRequestsDuringEdit: requestsDuringEdit,
          serverHitsDuringEdit,
        },
      },
    });
  } catch (err) {
    const msg = sanitizeText(err?.message || err);
    setCheck(checksMap, "gpui_boot_and_canvas", "FAIL", null, "completed", msg);
    return finalizeBrowserResult(label, {
      browserVersion,
      checksMap,
      bootDiagnostics: null,
      bootFailure: { kind: "harness_exception", stage: "cdp", reason: msg, exceptionDetails: null },
      unexecutedReason: msg,
    });
  } finally {
    try { cdp?.close(); } catch (_) {}
    try { proc.kill(); } catch (_) {}
  }
}

async function main() {
  const args = parseArgs(process.argv);
  fs.mkdirSync(args.verifyDir, { recursive: true });

  const synPath = path.join(args.verifyDir, "synthetic_in.html");
  const winExpectedPath = args.expectedOverride || path.join(args.verifyDir, "windows_expected.html");
  const winUiExpectedPath = path.join(args.verifyDir, "windows_ui_reading_expected.html");
  const pngPath = path.join(args.verifyDir, "synthetic_icon.png");

  for (const [label, fp] of [
    ["synthetic_in.html", synPath],
    ["windows_expected.html", winExpectedPath],
    ["windows_ui_reading_expected.html", winUiExpectedPath],
    ["synthetic_icon.png", pngPath],
  ]) {
    if (!fs.existsSync(fp)) {
      const reason = `Required fixture missing: ${label}`;
      const results = args.requiredBrowsers.map((b) =>
        finalizeBrowserResult(b, {
          browserVersion: null,
          checksMap: makeChecksMap("BLOCKED", reason),
          bootDiagnostics: null,
          bootFailure: { kind: "missing_fixture", stage: "precondition", reason, exceptionDetails: null },
          unexecutedReason: reason,
        })
      );
      const report = {
        schemaVersion: 2,
        commitSha: args.commitSha,
        executionEnvironment: args.envLabel,
        subpath: SUBPATH,
        headersMode: "standard-github-pages-no-coop-coep",
        requiredBrowsers: args.requiredBrowsers,
        overallStatus: "BLOCKED",
        checksPassed: false,
        failures: [],
        unexecutedReason: reason,
        deliverySizes: collectDeliverySizes(args.siteRoot),
        results,
      };
      fs.mkdirSync(path.dirname(args.outJson), { recursive: true });
      fs.writeFileSync(args.outJson, JSON.stringify(report, null, 2) + "\n", "utf-8");
      console.log(`WASM_CHROMIUM_VERIFY: overallStatus=BLOCKED required=${args.requiredBrowsers.join(",")} reason=${reason}`);
      process.exit(1);
    }
  }

  const winExpectedBuf = fs.readFileSync(winExpectedPath);
  const winUiExpectedBuf = fs.readFileSync(winUiExpectedPath);

  const exeMap = { chrome: args.chromeBin, edge: args.edgeBin };
  const { server, port, serverLogs } = await startStaticServer(args.siteRoot);
  const url = `http://127.0.0.1:${port}${SUBPATH}`;
  const results = [];
  try {
    for (const label of args.requiredBrowsers) {
      const exe = exeMap[label] || "";
      const beforeIdx = serverLogs.length;
      const res = await runChromiumBrowser(label, exe, url, serverLogs, args.verifyDir, winExpectedBuf, winUiExpectedBuf, args.bootTimeoutMs);
      res.bootServerRequests = serverLogs.slice(beforeIdx);
      results.push(res);
    }
  } finally {
    server.close();
  }

  const allFailures = results.flatMap((r) => r.failures);
  const allPassed = results.length === args.requiredBrowsers.length && results.every((r) => r.checksPassed);
  const overallStatus = allPassed ? "PASS" : results.some((r) => r.overallStatus === "FAIL") ? "FAIL" : "BLOCKED";

  let fixtureManifest = null;
  const manifestPath = path.join(args.verifyDir, "fixture_manifest.json");
  if (fs.existsSync(manifestPath)) {
    fixtureManifest = JSON.parse(fs.readFileSync(manifestPath, "utf-8"));
  }

  const report = {
    schemaVersion: 2,
    commitSha: args.commitSha,
    executionEnvironment: args.envLabel,
    subpath: SUBPATH,
    headersMode: "standard-github-pages-no-coop-coep",
    requiredBrowsers: args.requiredBrowsers,
    overallStatus,
    checksPassed: allPassed,
    failures: allFailures,
    undeterminedScope: [
      "physical Japanese IME composition/candidate-window positioning (not covered by CDP Input.insertText)",
      "real interactive desktop window / 200% zoom / OS high-contrast visual check",
    ],
    fixtureManifest,
    deliverySizes: collectDeliverySizes(args.siteRoot),
    results,
  };

  fs.mkdirSync(path.dirname(args.outJson), { recursive: true });
  fs.writeFileSync(args.outJson, JSON.stringify(report, null, 2) + "\n", "utf-8");
  console.log(`WASM_CHROMIUM_VERIFY: overallStatus=${overallStatus} checksPassed=${allPassed} browsers=${results.map((r) => `${r.browser}:${r.overallStatus}`).join(",")} failures=${allFailures.length}`);
  if (!allPassed) {
    for (const f of allFailures) console.error("  FAIL:", f);
    process.exit(1);
  }
}

main().catch((err) => {
  console.error("WASM_CHROMIUM_VERIFY_ERROR:", sanitizeText(err?.message || err));
  process.exit(1);
});
