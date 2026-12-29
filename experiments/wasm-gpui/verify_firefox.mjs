#!/usr/bin/env node
// SPDX-License-Identifier: AGPL-3.0-only
// Zero-dependency Firefox (Gecko) WebDriver BiDi verification harness for the Plan 1 GPUI Kit Wasm prototype.

import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { spawn } from "node:child_process";

const SITE_ROOT = path.resolve("work/wasm-site");
const VERIFY_DIR = path.resolve("work/wasm-verify");
const SUBPATH = "/saga-seeker-skill-editor/";
const MIME = {
  ".html": "text/html; charset=utf-8",
  ".js": "application/javascript; charset=utf-8",
  ".wasm": "application/wasm",
  ".ttf": "font/ttf",
};

function sha256Hex(buf) {
  return crypto.createHash("sha256").update(buf).digest("hex").toUpperCase();
}

async function main() {
  const exe = "C:\\Program Files\\Mozilla Firefox\\firefox.exe";
  if (!fs.existsSync(exe)) {
    console.log("Firefox not installed; skipping.");
    return;
  }
  const serverHits = [];
  const server = http.createServer((req, res) => {
    const cleanUrl = (req.url || "/").split("?")[0];
    let rel = cleanUrl;
    if (rel.endsWith("/")) rel += "index.html";
    const fp = path.join(SITE_ROOT, rel.replace(/^\/+/, ""));
    if (!fs.existsSync(fp) || fs.statSync(fp).isDirectory()) {
      serverHits.push({ url: cleanUrl, status: 404 });
      res.writeHead(404);
      res.end();
      return;
    }
    const d = fs.readFileSync(fp);
    serverHits.push({ url: cleanUrl, status: 200, bytes: d.length });
    res.writeHead(200, {
      "Content-Type": MIME[path.extname(fp)] || "application/octet-stream",
      "Cache-Control": "no-store",
    });
    res.end(d);
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const port = server.address().port;
  const url = `http://127.0.0.1:${port}${SUBPATH}`;

  const dbgPort = 19822 + Math.floor(Math.random() * 200);
  const prof = path.join(VERIFY_DIR, "profile-firefox");
  fs.rmSync(prof, { recursive: true, force: true });
  fs.mkdirSync(prof, { recursive: true });

  const ff = spawn(
    exe,
    ["--headless", `--remote-debugging-port=${dbgPort}`, "-profile", prof, "about:blank"],
    { stdio: ["ignore", "pipe", "pipe"] }
  );
  let ffOut = "";
  ff.stderr.on("data", (d) => (ffOut += d.toString()));
  ff.stdout.on("data", (d) => (ffOut += d.toString()));

  try {
    let wsUrl = null;
    for (let i = 0; i < 40; i++) {
      const m = ffOut.match(/ws:\/\/127\.0\.0\.1:\d+/);
      if (m) {
        wsUrl = `${m[0]}/session`;
        break;
      }
      await new Promise((r) => setTimeout(r, 200));
    }
    if (!wsUrl) {
      throw new Error(`Firefox BiDi endpoint not found: ${ffOut.slice(0, 400)}`);
    }

    const ws = new WebSocket(wsUrl);
    await new Promise((r) => ws.addEventListener("open", r));
    let id = 1;
    const pending = new Map();
    const logs = [];
    ws.addEventListener("message", (ev) => {
      const m = JSON.parse(String(ev.data));
      if (m.id && pending.has(m.id)) {
        pending.get(m.id)(m);
        pending.delete(m.id);
      } else if (m.method === "log.entryAdded") {
        logs.push(`${m.params.level}: ${m.params.text}`);
      }
    });
    const send = (method, params = {}) =>
      new Promise((res) => {
        const cid = id++;
        pending.set(cid, res);
        ws.send(JSON.stringify({ id: cid, method, params }));
      });

    await send("session.new", { capabilities: {} });
    await send("session.subscribe", { events: ["log.entryAdded"] });
    const tree = await send("browsingContext.getTree", {});
    const ctx = tree.result.contexts[0].context;
    await send("browsingContext.navigate", { context: ctx, url, wait: "complete" });

    const syn = Array.from(fs.readFileSync(path.join(VERIFY_DIR, "synthetic_in.html")));
    const bootHitsBeforeEdit = serverHits.length;

    const evalRes = await send("script.callFunction", {
      target: { context: ctx },
      awaitPromise: true,
      functionDeclaration: `async function(synBytes) {
        const deadline = Date.now() + 20000;
        while (!(window.__ssseWeb && window.__ssseWeb.isReady())) {
          if (Date.now() > deadline) {
            return JSON.stringify({
              ok: false,
              status: document.getElementById("ssse-web-status")?.textContent || "",
              body: document.body.innerText.slice(0, 400),
            });
          }
          await new Promise((r) => setTimeout(r, 50));
        }
        const tL = performance.now();
        window.__ssseWeb.loadHtmlBytes("synthetic_in.html", new Uint8Array(synBytes));
        const loadMs = Math.round(performance.now() - tL);
        const tE = performance.now();
        window.__ssseWeb.applyEdits(
          "白銀 花子",
          "しろがね はなこ",
          "一行目\\n二行目（Web⇔Windows 往復 <>&\\"'）",
          "S"
        );
        const editMs = Math.round(performance.now() - tE);
        const cmp1 = window.__ssseWeb.toggleCompare();
        const cmp2 = window.__ssseWeb.toggleCompare();
        window.__ssseWeb.undo();
        const afterUndo = window.__ssseWeb.getSnapshot();
        window.__ssseWeb.redo();
        const afterRedo = window.__ssseWeb.getSnapshot();
        const tX = performance.now();
        const out = Array.from(window.__ssseWeb.exportHtmlBytes());
        const exportMs = Math.round(performance.now() - tX);
        const c = document.querySelector("canvas");
        return JSON.stringify({
          ok: true,
          bootMs: window.__ssseWeb.bootMs,
          loadMs,
          editMs,
          exportMs,
          canvas: c ? [c.width, c.height] : null,
          crossOriginIsolated: window.crossOriginIsolated,
          hasWebGpu: Boolean(navigator.gpu),
          userAgent: navigator.userAgent,
          compareToggle: [cmp1, cmp2],
          afterUndoStrength: afterUndo.strength,
          afterRedoStrength: afterRedo.strength,
          outBytes: out,
        });
      }`,
      arguments: [{ type: "array", value: syn.map((b) => ({ type: "number", value: b })) }],
    });

    const jsonStr = evalRes.result?.result?.value;
    const parsed = JSON.parse(jsonStr);
    const serverHitsDuringEdit = serverHits.slice(bootHitsBeforeEdit);
    const winBuf = fs.readFileSync(path.join(VERIFY_DIR, "windows_expected.html"));
    const ffBuf = parsed.ok ? Buffer.from(parsed.outBytes) : Buffer.alloc(0);

    const summary = {
      browser: "firefox",
      ok: parsed.ok,
      bootMs: parsed.bootMs,
      loadMs: parsed.loadMs,
      editMs: parsed.editMs,
      exportMs: parsed.exportMs,
      canvas: parsed.canvas,
      crossOriginIsolated: parsed.crossOriginIsolated,
      hasWebGpu: parsed.hasWebGpu,
      userAgent: parsed.userAgent,
      compareToggle: parsed.compareToggle,
      afterUndoStrength: parsed.afterUndoStrength,
      afterRedoStrength: parsed.afterRedoStrength,
      graphicsBackendLog: logs.find((l) => l.includes("Browser graphics initialized")) || null,
      windowsBytes: winBuf.length,
      webBytes: ffBuf.length,
      windowsSha256: sha256Hex(winBuf),
      webSha256: parsed.ok ? sha256Hex(ffBuf) : null,
      byteIdenticalToWindows: parsed.ok && Buffer.compare(winBuf, ffBuf) === 0,
      serverHitsDuringEdit,
    };
    fs.writeFileSync(
      path.join(VERIFY_DIR, "firefox-audit-report.json"),
      JSON.stringify(summary, null, 2) + "\n",
      "utf-8"
    );
    console.log(JSON.stringify(summary, null, 2));
    ws.close();
  } finally {
    try { ff.kill(); } catch (_) {}
    server.close();
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
