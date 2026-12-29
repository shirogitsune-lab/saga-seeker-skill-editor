#!/usr/bin/env node
// SPDX-License-Identifier: AGPL-3.0-only
// Real-browser verification harness for the Plan 1 GPUI Kit Wasm prototype.
// Drives Chromium-family browsers (Chrome / Edge) via zero-dependency CDP over a local
// GitHub-Pages-style subpath HTTP server (/saga-seeker-skill-editor/) without COOP/COEP headers.

import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import { spawn } from "node:child_process";
import crypto from "node:crypto";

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

function sha256Hex(buf) {
  return crypto.createHash("sha256").update(buf).digest("hex").toUpperCase();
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
        if (msg.method === "Runtime.consoleAPICalled") {
          const text = (msg.params.args || []).map((a) => a.value ?? a.description ?? "").join(" ");
          console.error(`[BROWSER ${msg.params.type}] ${text}`);
        } else if (msg.method === "Runtime.exceptionThrown") {
          console.error(`[BROWSER EXCEPTION] ${JSON.stringify(msg.params.exceptionDetails)}`);
        }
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

async function waitForDebugTarget(debugPort, timeoutMs = 15000) {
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

async function runChromiumBrowser(label, exePath, url, serverLogs) {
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

    // Wait for GPUI Kit Wasm to boot and open its shared MainWindow canvas!
    const ready = await cdp.evalJson(`
      new Promise((resolve, reject) => {
        const deadline = Date.now() + 20000;
        const poll = () => {
          if (window.__ssseWeb && window.__ssseWeb.isReady()) {
            const c = document.querySelector("canvas");
            const ua = navigator.userAgent;
            resolve({
              bootMs: window.__ssseWeb.bootMs,
              canvasCount: document.querySelectorAll("canvas").length,
              canvasWidth: c ? c.width : 0,
              canvasHeight: c ? c.height : 0,
              crossOriginIsolated: window.crossOriginIsolated,
              hasWebGpu: Boolean(navigator.gpu),
              usedJsHeapBytes: performance.memory ? performance.memory.usedJSHeapSize : null,
              statusText: document.getElementById("ssse-web-status")?.textContent || "",
              userAgent: ua,
            });
          } else if (Date.now() > deadline) {
            reject("Timed out: status=" + (document.getElementById("ssse-web-status")?.textContent || "") + " body=" + document.body.innerText.slice(0, 500));
          } else {
            setTimeout(poll, 50);
          }
        };
        poll();
      })
    `);

    const reqCountAfterBoot = cdp.events.filter((e) => e.method === "Network.requestWillBeSent").length;
    const serverCountAfterBoot = serverLogs.length;

    // 1. Upload synthetic HTML via REAL <input id="html-file-input">!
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
        const deadline = Date.now() + 5000;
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

    // 2. Verify XSS / executable HTML never ran & edit Name, nameReading, multiline profile, Status!
    const editResult = await cdp.evalJson(`
      (async () => {
        const xssFired = Boolean(window.__ssseXssFired);
        const tEdit0 = performance.now();
        window.__ssseWeb.applyEdits(
          "白銀 花子",
          "しろがね はなこ",
          "一行目\\n二行目（Web⇔Windows 往復 <>&\\"'）",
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

    const exportedBuf = Buffer.from(editResult.outBytes);
    fs.writeFileSync(path.join(VERIFY_DIR, `web_exported_${label}.html`), exportedBuf);

    // 3. Reload the exported HTML in a fresh read + test malformed & read-only rejection + recovery restore!
    const safetyAndReload = await cdp.evalJson(`
      (() => {
        // Malformed HTML must error without clobbering active sheet!
        let malformedErr = null;
        try {
          window.__ssseWeb.loadHtmlBytes("bad.html", new TextEncoder().encode("<html><body><script>window.__ssseXssFired=1</script></body></html>"));
        } catch (e) {
          malformedErr = String(e);
        }
        const stillIntact = window.__ssseWeb.getSnapshot();
        const xssAfterBad = Boolean(window.__ssseXssFired);

        // Undo back to clean so we can load the exported bytes and read-only sheet cleanly.
        while (window.__ssseWeb.getSnapshot().dirty) {
          window.__ssseWeb.undo();
        }
        const reloadedBytes = new Uint8Array(${JSON.stringify(Array.from(exportedBuf))});
        window.__ssseWeb.loadHtmlBytes("reloaded.html", reloadedBytes);
        const reloadedSnap = window.__ssseWeb.getSnapshot();

        // Read-only sheet (formatVersion 9.9.9)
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

    // 4. Synthetic PNG -> Wasm 512x512 RGBA crop/resize -> Browser Canvas WebP q=0.90 test!
    const pngPath = path.join(VERIFY_DIR, "synthetic_icon.png");
    let imageCheck = null;
    if (fs.existsSync(pngPath)) {
      const pngArr = Array.from(fs.readFileSync(pngPath));
      imageCheck = await cdp.evalJson(`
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
          // Oversized bogus PNG header rejection check
          let oversizedErr = null;
          try {
            window.__ssseWeb.decodeCropResize512Rgba(new TextEncoder().encode("<svg onload=alert(1)></svg>"));
          } catch (e) {
            oversizedErr = String(e);
          }
          return {
            rgbaBytes: rgba.length,
            webpBytes: webp.length,
            magicRiff,
            magicWebp,
            decodeResizeMs,
            webpEncodeMs,
            oversizedOrSvgErr: oversizedErr,
          };
        })()
      `);
    }

    // 5. Network audit: ZERO requests after boot, ZERO non-127.0.0.1 requests ever!
    const allNetReqs = cdp.events
      .filter((e) => e.method === "Network.requestWillBeSent")
      .map((e) => e.params.request.url);
    const externalReqs = allNetReqs.filter(
      (u) => !u.startsWith("http://127.0.0.1:") && !u.startsWith("blob:") && !u.startsWith("data:")
    );
    const requestsDuringEdit = allNetReqs.slice(reqCountAfterBoot).filter((u) => !u.startsWith("blob:"));
    const serverHitsDuringEdit = serverLogs.slice(serverCountAfterBoot);

    const shot = await cdp.send("Page.captureScreenshot", { format: "png" });
    fs.writeFileSync(path.join(VERIFY_DIR, `screenshot-${label}.png`), Buffer.from(shot.data, "base64"));

    cdp.close();
    return {
      browser: label,
      ready,
      loadMs,
      editMs: editResult.editMs,
      exportMs: editResult.exportMs,
      exportedBytes: exportedBuf.length,
      exportedSha256: sha256Hex(exportedBuf),
      loadedSnap,
      afterEdit: editResult.afterEdit,
      compareToggle: [editResult.cmp1, editResult.cmp2],
      afterUndo: editResult.afterUndo,
      afterRedo: editResult.afterRedo,
      recPayloadHasDraft2: editResult.recPayloadHasDraft2,
      recPayloadHasReading: editResult.recPayloadHasReading,
      xssFired: editResult.xssFired || safetyAndReload.xssAfterBad,
      safetyAndReload,
      imageCheck,
      networkAudit: {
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
  fs.mkdirSync(VERIFY_DIR, { recursive: true });
  const { server, port, serverLogs } = await startStaticServer();
  const url = `http://127.0.0.1:${port}${SUBPATH}`;
  const results = [];
  const candidates = [
    ["chrome", "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"],
    ["edge", "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe"],
  ];
  try {
    for (const [label, exe] of candidates) {
      if (!fs.existsSync(exe)) continue;
      const beforeIdx = serverLogs.length;
      const res = await runChromiumBrowser(label, exe, url, serverLogs);
      res.bootServerRequests = serverLogs.slice(beforeIdx);
      results.push(res);
    }
  } finally {
    server.close();
  }

  // Cross-platform byte parity against Windows expected output!
  const winExpectedPath = path.join(VERIFY_DIR, "windows_expected.html");
  let parity = null;
  if (fs.existsSync(winExpectedPath)) {
    const winBuf = fs.readFileSync(winExpectedPath);
    const winSha = sha256Hex(winBuf);
    parity = results.map((r) => {
      const webBuf = fs.readFileSync(path.join(VERIFY_DIR, `web_exported_${r.browser}.html`));
      return {
        browser: r.browser,
        windowsBytes: winBuf.length,
        webBytes: webBuf.length,
        windowsSha256: winSha,
        webSha256: sha256Hex(webBuf),
        byteIdentical: Buffer.compare(winBuf, webBuf) === 0,
      };
    });
  }

  const report = {
    subpath: SUBPATH,
    headersMode: "standard-github-pages-no-coop-coep",
    results,
    windowsWebParity: parity,
  };
  fs.writeFileSync(
    path.join(VERIFY_DIR, "browser-audit-report.json"),
    JSON.stringify(report, null, 2) + "\n",
    "utf-8"
  );
  console.log(JSON.stringify(report, null, 2));
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
