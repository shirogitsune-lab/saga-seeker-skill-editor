#!/usr/bin/env node
// SPDX-License-Identifier: AGPL-3.0-only
// Zero-dependency Firefox (Gecko) WebDriver BiDi verification harness for the Plan 1 GPUI Kit Wasm prototype (AUD-97).
// Individually verifies boot, WebGL2/WebGPU graphics init, edit, Undo/Redo, Compare toggle,
// Windows byte-for-byte parity, exported HTML reload, malformed/XSS non-execution, read-only enforcement,
// SVG rejection, PNG->512x512 RGBA->Canvas WebP q=0.90, and zero server hits during edit.
// Exits non-zero on ANY failure or >= 1 byte diff.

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

const EXPECTED_NAME = "白銀 花子";
const EXPECTED_READING = "しろがね はなこ";
const EXPECTED_BASIC = "一行目\n二行目（Web⇔Windows 往復 <>&\"'）";

function parseArgs(argv) {
  const args = {
    commitSha: process.env.GITHUB_SHA || "LOCAL",
    envLabel: process.env.GITHUB_ACTIONS ? "github-actions-windows-2025" : "local-windows-11-x64",
    expectedOverride: null,
    outJson: path.join(VERIFY_DIR, "firefox-audit-report.json"),
    allowMissingBrowser: false,
  };
  for (let i = 2; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--commit-sha" && argv[i + 1]) args.commitSha = argv[++i];
    else if (a === "--env-label" && argv[i + 1]) args.envLabel = argv[++i];
    else if (a === "--expected-override" && argv[i + 1]) args.expectedOverride = path.resolve(argv[++i]);
    else if (a === "--out-json" && argv[i + 1]) args.outJson = path.resolve(argv[++i]);
    else if (a === "--allow-missing-browser") args.allowMissingBrowser = true;
  }
  return args;
}

function sha256Hex(buf) {
  return crypto.createHash("sha256").update(buf).digest("hex").toUpperCase();
}

function assertCond(cond, msg, failures) {
  if (!cond) failures.push(msg);
}

async function main() {
  const args = parseArgs(process.argv);
  const exe = "C:\\Program Files\\Mozilla Firefox\\firefox.exe";
  if (!fs.existsSync(exe)) {
    if (args.allowMissingBrowser) {
      console.log("WASM_FIREFOX_VERIFY_SKIPPED: firefox executable not installed");
      return;
    }
    throw new Error("Firefox executable not installed");
  }

  const synPath = path.join(VERIFY_DIR, "synthetic_in.html");
  const winExpectedPath = args.expectedOverride || path.join(VERIFY_DIR, "windows_expected.html");
  const pngPath = path.join(VERIFY_DIR, "synthetic_icon.png");

  for (const [label, fp] of [
    ["synthetic_in.html", synPath],
    ["windows_expected.html", winExpectedPath],
    ["synthetic_icon.png", pngPath],
  ]) {
    if (!fs.existsSync(fp)) {
      throw new Error(`Required fixture missing: ${label}`);
    }
  }

  const winBuf = fs.readFileSync(winExpectedPath);
  const synArr = Array.from(fs.readFileSync(synPath));
  const pngArr = Array.from(fs.readFileSync(pngPath));

  const serverHits = [];
  const server = http.createServer((req, res) => {
    const cleanUrl = (req.url || "/").split("?")[0];
    let rel = cleanUrl;
    if (rel.endsWith("/")) rel += "index.html";
    const fp = path.join(SITE_ROOT, rel.replace(/^\/+/, ""));
    if (!fp.startsWith(SITE_ROOT) || !fs.existsSync(fp) || fs.statSync(fp).isDirectory()) {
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

  const failures = [];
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

    // Wait for GPUI Kit Wasm boot BEFORE recording serverHits baseline so boot fetches are separated.
    const bootRes = await send("script.callFunction", {
      target: { context: ctx },
      awaitPromise: true,
      functionDeclaration: `async function() {
        const deadline = Date.now() + 25000;
        while (!(window.__ssseWeb && window.__ssseWeb.isReady())) {
          if (Date.now() > deadline) {
            return JSON.stringify({
              ok: false,
              status: document.getElementById("ssse-web-status")?.textContent || "",
            });
          }
          await new Promise((r) => setTimeout(r, 50));
        }
        const c = document.querySelector("canvas");
        return JSON.stringify({
          ok: true,
          bootMs: window.__ssseWeb.bootMs,
          canvas: c ? [c.width, c.height] : null,
          crossOriginIsolated: window.crossOriginIsolated,
          hasWebGpu: Boolean(navigator.gpu),
          userAgent: navigator.userAgent,
        });
      }`,
      arguments: [],
    });
    const bootParsed = JSON.parse(bootRes.result?.result?.value || '{"ok":false}');
    assertCond(bootParsed.ok === true, `firefox: GPUI boot failed (${bootParsed.status || "timeout"})`, failures);
    assertCond(Array.isArray(bootParsed.canvas) && bootParsed.canvas[0] > 0 && bootParsed.canvas[1] > 0, "firefox: canvas missing", failures);
    assertCond(bootParsed.crossOriginIsolated === false, "firefox: expected crossOriginIsolated=false", failures);

    const bootHitsBeforeEdit = serverHits.length;

    const evalRes = await send("script.callFunction", {
      target: { context: ctx },
      awaitPromise: true,
      functionDeclaration: `async function(synBytes, pngBytes) {
        const tL = performance.now();
        window.__ssseWeb.loadHtmlBytes("synthetic_in.html", new Uint8Array(synBytes));
        const loadMs = Math.round(performance.now() - tL);
        const loadedSnap = window.__ssseWeb.getSnapshot();

        const tE = performance.now();
        window.__ssseWeb.applyEdits(
          ${JSON.stringify(EXPECTED_NAME)},
          ${JSON.stringify(EXPECTED_READING)},
          ${JSON.stringify(EXPECTED_BASIC)},
          "S"
        );
        const editMs = Math.round(performance.now() - tE);
        const afterEdit = window.__ssseWeb.getSnapshot();
        const cmp1 = window.__ssseWeb.toggleCompare();
        const cmp2 = window.__ssseWeb.toggleCompare();
        window.__ssseWeb.undo();
        const afterUndo = window.__ssseWeb.getSnapshot();
        window.__ssseWeb.redo();
        const afterRedo = window.__ssseWeb.getSnapshot();
        const recPayload = window.__ssseWeb.saveRecovery();
        const tX = performance.now();
        const out = Array.from(window.__ssseWeb.exportHtmlBytes());
        const exportMs = Math.round(performance.now() - tX);

        // Individual safety & reload checks on Firefox (never piggybacked on NR-08):
        let malformedErr = null;
        try {
          window.__ssseWeb.loadHtmlBytes("bad.html", new TextEncoder().encode("<html><body><script>window.__ssseXssFired=1</script></body></html>"));
        } catch (e) {
          malformedErr = String(e);
        }
        const stillIntact = window.__ssseWeb.getSnapshot();
        const xssFired = Boolean(window.__ssseXssFired);

        let guard = 0;
        while (window.__ssseWeb.getSnapshot().dirty && guard < 20) {
          window.__ssseWeb.undo();
          guard++;
        }
        window.__ssseWeb.loadHtmlBytes("reloaded.html", new Uint8Array(out));
        const reloadedSnap = window.__ssseWeb.getSnapshot();

        const roStr = new TextDecoder().decode(new Uint8Array(out)).replace('"1.0.0"', '"9.9.9"');
        window.__ssseWeb.loadHtmlBytes("ro.html", new TextEncoder().encode(roStr));
        const roSnap = window.__ssseWeb.getSnapshot();
        let roEditErr = null;
        try {
          window.__ssseWeb.applyEdits("禁止", "", "", "A");
        } catch (e) {
          roEditErr = String(e);
        }
        window.__ssseWeb.clearRecovery();

        // Individual SVG rejection & PNG->512x512 RGBA->Canvas WebP q=0.90 check on Firefox:
        let svgErr = null;
        try {
          window.__ssseWeb.decodeCropResize512Rgba(new TextEncoder().encode("<svg onload=alert(1)></svg>"));
        } catch (e) {
          svgErr = String(e);
        }
        const tImg0 = performance.now();
        const rgba = window.__ssseWeb.decodeCropResize512Rgba(new Uint8Array(pngBytes));
        const decodeResizeMs = Math.round(performance.now() - tImg0);
        const tImg1 = performance.now();
        const webp = await window.__ssseWeb.encode512RgbaToWebpBrowser(rgba, 0.90);
        const webpEncodeMs = Math.round(performance.now() - tImg1);
        const magicRiff = String.fromCharCode(...webp.slice(0, 4));
        const magicWebp = String.fromCharCode(...webp.slice(8, 12));

        return JSON.stringify({
          loadMs,
          editMs,
          exportMs,
          loadedSnap,
          afterEdit,
          compareToggle: [cmp1, cmp2],
          afterUndo,
          afterRedo,
          recPayloadHasDraft2: recPayload.startsWith("SSSE-DRAFT-2"),
          recPayloadHasReading: recPayload.includes("name_reading="),
          outBytes: out,
          malformedErr,
          stillIntact,
          xssFired,
          reloadedSnap,
          roSnap,
          roEditErr,
          imageCheck: {
            rgbaBytes: rgba.length,
            webpBytes: webp.length,
            magicRiff,
            magicWebp,
            decodeResizeMs,
            webpEncodeMs,
            svgErr,
          },
        });
      }`,
      arguments: [
        { type: "array", value: synArr.map((b) => ({ type: "number", value: b })) },
        { type: "array", value: pngArr.map((b) => ({ type: "number", value: b })) },
      ],
    });

    const parsed = JSON.parse(evalRes.result?.result?.value || "{}");
    const serverHitsDuringEdit = serverHits.slice(bootHitsBeforeEdit);
    const ffBuf = Array.isArray(parsed.outBytes) ? Buffer.from(parsed.outBytes) : Buffer.alloc(0);
    const byteIdentical = ffBuf.length > 0 && Buffer.compare(winBuf, ffBuf) === 0;

    assertCond(parsed.loadedSnap?.loaded === true && parsed.loadedSnap?.dirty === false, "firefox: initial load snapshot mismatch", failures);
    assertCond(parsed.afterEdit?.dirty === true && parsed.afterEdit?.name === EXPECTED_NAME && parsed.afterEdit?.nameReading === EXPECTED_READING && parsed.afterEdit?.basicSettings === EXPECTED_BASIC && parsed.afterEdit?.strength === "S", "firefox: afterEdit mismatch", failures);
    assertCond(parsed.compareToggle?.[0] === "InlineThreePane" && parsed.compareToggle?.[1] === "Hidden", "firefox: compareToggle mismatch", failures);
    assertCond(parsed.afterUndo?.dirty === true && parsed.afterUndo?.strength === "E", "firefox: afterUndo mismatch", failures);
    assertCond(parsed.afterRedo?.dirty === true && parsed.afterRedo?.strength === "S", "firefox: afterRedo mismatch", failures);
    assertCond(parsed.recPayloadHasDraft2 && parsed.recPayloadHasReading, "firefox: recovery payload mismatch", failures);
    assertCond(byteIdentical, `firefox: NR-08 output differs from Windows expected (${ffBuf.length} B vs ${winBuf.length} B)`, failures);
    assertCond(Boolean(parsed.malformedErr), "firefox: malformed HTML not rejected", failures);
    assertCond(parsed.stillIntact?.name === EXPECTED_NAME && parsed.stillIntact?.dirty === true, "firefox: active sheet clobbered by malformed load", failures);
    assertCond(parsed.xssFired === false, "firefox: XSS script executed", failures);
    assertCond(parsed.reloadedSnap?.loaded === true && parsed.reloadedSnap?.dirty === false && parsed.reloadedSnap?.name === EXPECTED_NAME && parsed.reloadedSnap?.nameReading === EXPECTED_READING && parsed.reloadedSnap?.basicSettings === EXPECTED_BASIC && parsed.reloadedSnap?.strength === "S", "firefox: exported HTML reload mismatch", failures);
    assertCond(parsed.roSnap?.wholeSheetReadOnly === true && Boolean(parsed.roEditErr), "firefox: read-only enforcement failed", failures);
    assertCond(Boolean(parsed.imageCheck?.svgErr), "firefox: SVG payload not rejected", failures);
    assertCond(parsed.imageCheck?.rgbaBytes === 512 * 512 * 4, "firefox: unexpected RGBA byte length", failures);
    assertCond(parsed.imageCheck?.webpBytes > 0 && parsed.imageCheck?.magicRiff === "RIFF" && parsed.imageCheck?.magicWebp === "WEBP", "firefox: Canvas WebP q=0.90 output invalid", failures);
    assertCond(serverHitsDuringEdit.length === 0, `firefox: unexpected server hits during edit (${serverHitsDuringEdit.length})`, failures);

    const checksPassed = failures.length === 0;
    const summary = {
      commitSha: args.commitSha,
      executionEnvironment: args.envLabel,
      browser: "firefox",
      method: "window.__ssseWeb test API via WebDriver BiDi",
      checksPassed,
      failures,
      bootMs: bootParsed.bootMs,
      loadMs: parsed.loadMs,
      editMs: parsed.editMs,
      exportMs: parsed.exportMs,
      canvas: bootParsed.canvas,
      crossOriginIsolated: bootParsed.crossOriginIsolated,
      hasWebGpu: bootParsed.hasWebGpu,
      userAgent: bootParsed.userAgent,
      graphicsBackendLog: logs.find((l) => l.includes("Browser graphics initialized")) || null,
      compareToggle: parsed.compareToggle,
      afterUndoStrength: parsed.afterUndo?.strength,
      afterRedoStrength: parsed.afterRedo?.strength,
      reloadedSnap: parsed.reloadedSnap,
      malformedRejected: Boolean(parsed.malformedErr),
      xssFired: parsed.xssFired,
      readOnlyRejected: Boolean(parsed.roEditErr),
      imageCheck: parsed.imageCheck,
      windowsBytes: winBuf.length,
      webBytes: ffBuf.length,
      windowsSha256: sha256Hex(winBuf),
      webSha256: ffBuf.length > 0 ? sha256Hex(ffBuf) : null,
      byteIdenticalToWindows: byteIdentical,
      serverHitsDuringEdit,
    };

    fs.mkdirSync(path.dirname(args.outJson), { recursive: true });
    fs.writeFileSync(args.outJson, JSON.stringify(summary, null, 2) + "\n", "utf-8");
    console.log(`WASM_FIREFOX_VERIFY: checksPassed=${checksPassed} failures=${failures.length}`);
    ws.close();
    if (!checksPassed) {
      for (const f of failures) console.error("  FAIL:", f);
      process.exit(1);
    }
  } finally {
    try { ff.kill(); } catch (_) {}
    server.close();
  }
}

main().catch((err) => {
  console.error("WASM_FIREFOX_VERIFY_ERROR:", err?.message || err);
  process.exit(1);
});
