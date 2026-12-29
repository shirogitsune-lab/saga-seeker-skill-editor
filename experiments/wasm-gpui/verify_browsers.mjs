#!/usr/bin/env node
// SPDX-License-Identifier: AGPL-3.0-only
// Real-browser verification harness for the Plan 1 GPUI Kit Wasm prototype (AUD-97).
// Drives Chromium-family browsers (Chrome / Edge) via zero-dependency CDP over a local
// GitHub-Pages-style subpath HTTP server (/saga-seeker-skill-editor/) without COOP/COEP headers.
// Fails with non-zero exit code on ANY missing expected file, boot failure, assertion mismatch,
// UI input mismatch, or >= 1 byte diff against Windows expected output.

import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import { spawn } from "node:child_process";
import crypto from "node:crypto";
import zlib from "node:zlib";

const SITE_ROOT = path.resolve("work/wasm-site");
const VERIFY_DIR = path.resolve("work/wasm-verify");
const SUBPATH = "/saga-seeker-skill-editor/";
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

function parseArgs(argv) {
  const args = {
    commitSha: process.env.GITHUB_SHA || "LOCAL",
    envLabel: process.env.GITHUB_ACTIONS ? "github-actions-windows-2025" : "local-windows-11-x64",
    expectedOverride: null,
    outJson: path.join(VERIFY_DIR, "browser-audit-report.json"),
    browsers: null,
  };
  for (let i = 2; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--commit-sha" && argv[i + 1]) args.commitSha = argv[++i];
    else if (a === "--env-label" && argv[i + 1]) args.envLabel = argv[++i];
    else if (a === "--expected-override" && argv[i + 1]) args.expectedOverride = path.resolve(argv[++i]);
    else if (a === "--out-json" && argv[i + 1]) args.outJson = path.resolve(argv[++i]);
    else if (a === "--browsers" && argv[i + 1]) args.browsers = argv[++i].split(",").map((s) => s.trim().toLowerCase());
  }
  return args;
}

function sha256Hex(buf) {
  return crypto.createHash("sha256").update(buf).digest("hex").toUpperCase();
}

function assertCond(cond, msg, failures) {
  if (!cond) failures.push(msg);
}

function collectDeliverySizes() {
  const base = path.join(SITE_ROOT, "saga-seeker-skill-editor");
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

function startStaticServer() {
  const serverLogs = [];
  const server = http.createServer((req, res) => {
    const cleanUrl = (req.url || "/").split("?")[0];
    let rel = cleanUrl;
    if (rel.endsWith("/")) rel += "index.html";
    const filePath = path.join(SITE_ROOT, rel.replace(/^\/+/, ""));
    if (!filePath.startsWith(SITE_ROOT) || !fs.existsSync(filePath) || fs.statSync(filePath).isDirectory()) {
      serverLogs.push({ url: cleanUrl, status: 404 });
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
      this.ws.addEventListener("open", () => resolve());
      this.ws.addEventListener("error", (e) => reject(e));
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
      throw new Error(`JS exception: ${JSON.stringify(res.exceptionDetails)}`);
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

async function runChromiumBrowser(label, exePath, url, serverLogs, winExpectedBuf, winUiExpectedBuf) {
  const debugPort = 19222 + Math.floor(Math.random() * 500);
  const profileDir = path.join(VERIFY_DIR, `profile-${label}`);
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

  const failures = [];
  try {
    const page = await waitForDebugTarget(debugPort);
    const cdp = new CdpClient(page.webSocketDebuggerUrl);
    await cdp.ready;
    await cdp.send("Page.enable");
    await cdp.send("Runtime.enable");
    await cdp.send("Log.enable");
    await cdp.send("Network.enable");
    await cdp.send("DOM.enable");
    await cdp.send("Page.navigate", { url });

    const ready = await cdp.evalJson(`
      new Promise((resolve, reject) => {
        const deadline = Date.now() + 25000;
        const poll = () => {
          if (window.__ssseWeb && window.__ssseWeb.isReady()) {
            const c = document.querySelector("canvas");
            resolve({
              bootMs: window.__ssseWeb.bootMs,
              canvasCount: document.querySelectorAll("canvas").length,
              canvasWidth: c ? c.width : 0,
              canvasHeight: c ? c.height : 0,
              crossOriginIsolated: window.crossOriginIsolated,
              hasWebGpu: Boolean(navigator.gpu),
              usedJsHeapBytes: performance.memory ? performance.memory.usedJSHeapSize : null,
              statusText: document.getElementById("ssse-web-status")?.textContent || "",
              userAgent: navigator.userAgent,
            });
          } else if (Date.now() > deadline) {
            reject("Timed out: status=" + (document.getElementById("ssse-web-status")?.textContent || ""));
          } else {
            setTimeout(poll, 50);
          }
        };
        poll();
      })
    `);

    assertCond(ready.canvasCount >= 1 && ready.canvasWidth > 0 && ready.canvasHeight > 0, `${label}: canvas not rendered`, failures);
    assertCond(ready.crossOriginIsolated === false, `${label}: expected crossOriginIsolated=false`, failures);

    const reqCountAfterBoot = cdp.events.filter((e) => e.method === "Network.requestWillBeSent").length;
    const serverCountAfterBoot = serverLogs.length;

    // -----------------------------------------------------------------------
    // PART A: Real UI Input Verification (NO applyEdits API call!)
    // Upload synthetic_in.html via real <input type="file">, focus the live GPUI
    // `読み仮名（任意）` input widget, dispatch real CDP Input.insertText, export,
    // compare byte-for-byte against Windows expected output, and reload.
    // -----------------------------------------------------------------------
    const synInputPath = path.join(VERIFY_DIR, "synthetic_in.html");
    const doc = await cdp.send("DOM.getDocument");
    const fileNode = await cdp.send("DOM.querySelector", {
      nodeId: doc.root.nodeId,
      selector: "#html-file-input",
    });
    const tLoad0 = Date.now();
    await cdp.send("DOM.setFileInputFiles", {
      nodeId: fileNode.nodeId,
      files: [synInputPath],
    });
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

    assertCond(loadedSnap.loaded === true && loadedSnap.dirty === false && loadedSnap.wholeSheetReadOnly === false, `${label}: initial load snapshot mismatch`, failures);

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
        // Undo back to clean so we can reload exported UI bytes cleanly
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
    assertCond(uiResult.afterInput.nameReading === EXPECTED_UI_READING, `${label} uiInputMode: expected nameReading='${EXPECTED_UI_READING}', got '${uiResult.afterInput.nameReading}'`, failures);
    assertCond(uiResult.afterInput.dirty === true, `${label} uiInputMode: expected dirty=true after UI input`, failures);
    assertCond(uiResult.afterInput.name === "", `${label} uiInputMode: name must remain empty`, failures);
    assertCond(uiByteIdentical, `${label} uiInputMode: exported HTML differs from Windows expected (${uiExportedBuf.length} B vs ${winUiExpectedBuf.length} B)`, failures);
    assertCond(uiResult.afterReload.nameReading === EXPECTED_UI_READING && uiResult.afterReload.dirty === false, `${label} uiInputMode: reload mismatch`, failures);

    // -----------------------------------------------------------------------
    // PART B: Deterministic Test-API Verification (NR-08 parity, Undo/Redo,
    // Compare toggle, Recovery, XSS/Malformed/ReadOnly, Image PNG->WebP/SVG)
    // -----------------------------------------------------------------------
    const synBytesArr = Array.from(fs.readFileSync(synInputPath));
    const apiResult = await cdp.evalJson(`
      (async () => {
        window.__ssseWeb.loadHtmlBytes("synthetic_in.html", new Uint8Array(${JSON.stringify(synBytesArr)}));
        const xssFired = Boolean(window.__ssseXssFired);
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
          xssFired,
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
    fs.writeFileSync(path.join(VERIFY_DIR, `web_exported_${label}.html`), exportedBuf);
    const apiByteIdentical = Buffer.compare(winExpectedBuf, exportedBuf) === 0;

    assertCond(apiResult.afterEdit.dirty === true && apiResult.afterEdit.name === EXPECTED_NAME && apiResult.afterEdit.nameReading === EXPECTED_READING && apiResult.afterEdit.basicSettings === EXPECTED_BASIC && apiResult.afterEdit.strength === "S", `${label} apiMode: afterEdit snapshot mismatch`, failures);
    assertCond(apiResult.cmp1 === "InlineThreePane" && apiResult.cmp2 === "Hidden", `${label} apiMode: compareToggle mismatch (${apiResult.cmp1}, ${apiResult.cmp2})`, failures);
    assertCond(apiResult.afterUndo.dirty === true && apiResult.afterUndo.strength === "E", `${label} apiMode: afterUndo mismatch`, failures);
    assertCond(apiResult.afterRedo.dirty === true && apiResult.afterRedo.strength === "S", `${label} apiMode: afterRedo mismatch`, failures);
    assertCond(apiResult.recPayloadHasDraft2 && apiResult.recPayloadHasReading, `${label} apiMode: recovery payload missing SSSE-DRAFT-2 or name_reading`, failures);
    assertCond(apiByteIdentical, `${label} apiMode: NR-08 output differs from Windows expected (${exportedBuf.length} B vs ${winExpectedBuf.length} B)`, failures);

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

    assertCond(Boolean(safetyAndReload.malformedErr), `${label}: malformed HTML was not rejected`, failures);
    assertCond(safetyAndReload.stillIntact.name === EXPECTED_NAME && safetyAndReload.stillIntact.dirty === true, `${label}: active sheet clobbered by malformed load`, failures);
    assertCond(!apiResult.xssFired && !safetyAndReload.xssAfterBad, `${label}: XSS script executed`, failures);
    assertCond(safetyAndReload.reloadedSnap.loaded === true && safetyAndReload.reloadedSnap.dirty === false && safetyAndReload.reloadedSnap.name === EXPECTED_NAME && safetyAndReload.reloadedSnap.nameReading === EXPECTED_READING && safetyAndReload.reloadedSnap.basicSettings === EXPECTED_BASIC && safetyAndReload.reloadedSnap.strength === "S", `${label}: reloaded snapshot mismatch`, failures);
    assertCond(safetyAndReload.roSnap.wholeSheetReadOnly === true && Boolean(safetyAndReload.roEditErr), `${label}: read-only enforcement failed`, failures);

    const pngPath = path.join(VERIFY_DIR, "synthetic_icon.png");
    const pngArr = Array.from(fs.readFileSync(pngPath));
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
        return {
          rgbaBytes: rgba.length,
          webpBytes: webp.length,
          magicRiff,
          magicWebp,
          decodeResizeMs,
          webpEncodeMs,
          svgErr,
        };
      })()
    `);

    assertCond(imageCheck.rgbaBytes === 512 * 512 * 4, `${label}: unexpected RGBA length ${imageCheck.rgbaBytes}`, failures);
    assertCond(imageCheck.webpBytes > 0 && imageCheck.magicRiff === "RIFF" && imageCheck.magicWebp === "WEBP", `${label}: invalid WebP output`, failures);
    assertCond(Boolean(imageCheck.svgErr), `${label}: SVG payload was not rejected`, failures);

    const allNetReqs = cdp.events
      .filter((e) => e.method === "Network.requestWillBeSent")
      .map((e) => e.params.request.url);
    const externalReqs = allNetReqs.filter(
      (u) => !u.startsWith("http://127.0.0.1:") && !u.startsWith("blob:") && !u.startsWith("data:")
    );
    const requestsDuringEdit = allNetReqs.slice(reqCountAfterBoot).filter((u) => !u.startsWith("blob:"));
    const serverHitsDuringEdit = serverLogs.slice(serverCountAfterBoot);

    assertCond(externalReqs.length === 0, `${label}: unexpected external requests (${externalReqs.length})`, failures);
    assertCond(requestsDuringEdit.length === 0, `${label}: unexpected non-blob requests during edit (${requestsDuringEdit.length})`, failures);
    assertCond(serverHitsDuringEdit.length === 0, `${label}: unexpected server hits during edit (${serverHitsDuringEdit.length})`, failures);

    const shot = await cdp.send("Page.captureScreenshot", { format: "png" });
    fs.writeFileSync(path.join(VERIFY_DIR, `screenshot-${label}.png`), Buffer.from(shot.data, "base64"));

    cdp.close();
    return {
      browser: label,
      checksPassed: failures.length === 0,
      failures,
      ready,
      loadMs,
      uiInputMode: {
        method: "real-file-input + focus_name_reading_input + CDP Input.insertText (no applyEdits API)",
        inputText: EXPECTED_UI_READING,
        afterInput: uiResult.afterInput,
        exportedBytes: uiExportedBuf.length,
        exportedSha256: sha256Hex(uiExportedBuf),
        windowsExpectedBytes: winUiExpectedBuf.length,
        windowsExpectedSha256: sha256Hex(winUiExpectedBuf),
        byteIdenticalToWindows: uiByteIdentical,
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
        afterEdit: apiResult.afterEdit,
        compareToggle: [apiResult.cmp1, apiResult.cmp2],
        afterUndo: apiResult.afterUndo,
        afterRedo: apiResult.afterRedo,
        recPayloadHasDraft2: apiResult.recPayloadHasDraft2,
        recPayloadHasReading: apiResult.recPayloadHasReading,
        xssFired: apiResult.xssFired || safetyAndReload.xssAfterBad,
        safetyAndReload,
        imageCheck,
      },
      networkAudit: {
        observedScope: "CDP Network.requestWillBeSent + local HTTP server logs (headless single-origin)",
        totalBootRequests: reqCountAfterBoot,
        externalRequests: externalReqs,
        nonBlobRequestsDuringEdit: requestsDuringEdit,
        serverHitsDuringEdit,
      },
    };
  } finally {
    try { proc.kill(); } catch (_) {}
  }
}

async function main() {
  const args = parseArgs(process.argv);
  fs.mkdirSync(VERIFY_DIR, { recursive: true });

  const synPath = path.join(VERIFY_DIR, "synthetic_in.html");
  const winExpectedPath = args.expectedOverride || path.join(VERIFY_DIR, "windows_expected.html");
  const winUiExpectedPath = path.join(VERIFY_DIR, "windows_ui_reading_expected.html");
  const pngPath = path.join(VERIFY_DIR, "synthetic_icon.png");

  for (const [label, fp] of [
    ["synthetic_in.html", synPath],
    ["windows_expected.html", winExpectedPath],
    ["windows_ui_reading_expected.html", winUiExpectedPath],
    ["synthetic_icon.png", pngPath],
  ]) {
    if (!fs.existsSync(fp)) {
      throw new Error(`Required fixture missing: ${label}`);
    }
  }

  const winExpectedBuf = fs.readFileSync(winExpectedPath);
  const winUiExpectedBuf = fs.readFileSync(winUiExpectedPath);

  const { server, port, serverLogs } = await startStaticServer();
  const url = `http://127.0.0.1:${port}${SUBPATH}`;
  const results = [];
  const allCandidates = [
    ["chrome", "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"],
    ["edge", "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe"],
  ];
  const candidates = allCandidates.filter(([lbl, exe]) => {
    if (args.browsers && !args.browsers.includes(lbl)) return false;
    return fs.existsSync(exe);
  });

  if (candidates.length === 0) {
    server.close();
    throw new Error("No Chromium-family browser executable found (chrome/edge)");
  }

  try {
    for (const [label, exe] of candidates) {
      const beforeIdx = serverLogs.length;
      const res = await runChromiumBrowser(label, exe, url, serverLogs, winExpectedBuf, winUiExpectedBuf);
      res.bootServerRequests = serverLogs.slice(beforeIdx);
      results.push(res);
    }
  } finally {
    server.close();
  }

  const allFailures = results.flatMap((r) => r.failures);
  const checksPassed = results.length > 0 && allFailures.length === 0;

  let fixtureManifest = null;
  const manifestPath = path.join(VERIFY_DIR, "fixture_manifest.json");
  if (fs.existsSync(manifestPath)) {
    fixtureManifest = JSON.parse(fs.readFileSync(manifestPath, "utf-8"));
  }

  const report = {
    commitSha: args.commitSha,
    executionEnvironment: args.envLabel,
    subpath: SUBPATH,
    headersMode: "standard-github-pages-no-coop-coep",
    checksPassed,
    failures: allFailures,
    undeterminedScope: [
      "physical Japanese IME composition/candidate-window positioning (not covered by CDP Input.insertText)",
      "real interactive desktop window / 200% zoom / OS high-contrast visual check",
    ],
    fixtureManifest,
    deliverySizes: collectDeliverySizes(),
    results,
  };

  fs.mkdirSync(path.dirname(args.outJson), { recursive: true });
  fs.writeFileSync(args.outJson, JSON.stringify(report, null, 2) + "\n", "utf-8");
  console.log(
    `WASM_CHROMIUM_VERIFY: checksPassed=${checksPassed} browsers=${results.map((r) => r.browser).join(",")} failures=${allFailures.length}`
  );
  if (!checksPassed) {
    for (const f of allFailures) console.error("  FAIL:", f);
    process.exit(1);
  }
}

main().catch((err) => {
  console.error("WASM_CHROMIUM_VERIFY_ERROR:", err?.message || err);
  process.exit(1);
});
