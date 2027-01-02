#!/usr/bin/env node
// SPDX-License-Identifier: AGPL-3.0-only
// Zero-dependency Firefox (Gecko) WebDriver BiDi verification harness (AUD-97 / AUD-99).
// Features:
// - Explicit 4-state check model: PASS / FAIL / BLOCKED / SKIPPED
// - Staged boot telemetry capture (window.__ssseBootDiag) on both success and failure/timeout
// - Software WebGL/WebRender prefs inside isolated temp profile for GPU-less CI runners
// - Strict BiDi eval unwrapping (never coerces exceptions/missing results to {})
// - Precondition gating (post-boot checks are BLOCKED if GPUI boot fails; never false XSS/0 B)
// - Missing Firefox binary or fixture marks all checks BLOCKED and exits non-zero (no silent skip)

import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { spawn, spawnSync } from "node:child_process";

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
  ".css": "text/css; charset=utf-8",
};

const EXPECTED_NAME = "白銀 花子";
const EXPECTED_READING = "しろがね はなこ";
const EXPECTED_BASIC = "一行目\n二行目（Web⇔Windows 往復 <>&\"'）";

const REQUIRED_CHECK_IDS = [
  "gpui_boot_and_canvas",
  "cross_origin_isolated_false",
  "synthetic_html_load",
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

const FIREFOX_PREFS = {
  "webgl.force-enabled": true,
  "gfx.webrender.software": true,
  "layers.acceleration.disabled": false,
  "datareporting.policy.dataSubmissionEnabled": false,
  "toolkit.telemetry.enabled": false,
};

function parseArgs(argv) {
  const args = {
    commitSha: process.env.GITHUB_SHA || "LOCAL",
    envLabel: process.env.GITHUB_ACTIONS ? "github-actions-windows-2025" : "local-windows-11-x64",
    expectedOverride: null,
    outJson: path.join(DEFAULT_VERIFY_DIR, "firefox-audit-report.json"),
    siteRoot: DEFAULT_SITE_ROOT,
    verifyDir: DEFAULT_VERIFY_DIR,
    firefoxBin: "C:\\Program Files\\Mozilla Firefox\\firefox.exe",
    bidiWsOverride: null,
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
    else if (a === "--firefox-bin" && argv[i + 1]) args.firefoxBin = argv[++i];
    else if (a === "--bidi-ws-override" && argv[i + 1]) args.bidiWsOverride = argv[++i];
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

function countStatuses(checksArr) {
  const counts = { PASS: 0, FAIL: 0, BLOCKED: 0, SKIPPED: 0 };
  for (const c of checksArr) {
    if (c.status in counts) counts[c.status]++;
  }
  return counts;
}

function detectFirefoxVersion(firefoxBin) {
  try {
    const res = spawnSync(firefoxBin, ["--version"], { encoding: "utf-8", timeout: 5000 });
    const text = (res.stdout || res.stderr || "").trim();
    return text ? sanitizeText(text) : null;
  } catch {
    return null;
  }
}

function writeFirefoxUserJs(profileDir) {
  const lines = Object.entries(FIREFOX_PREFS).map(
    ([k, v]) => `user_pref(${JSON.stringify(k)}, ${JSON.stringify(v)});`
  );
  fs.writeFileSync(path.join(profileDir, "user.js"), lines.join("\n") + "\n", "utf-8");
}

function unwrapBidiEval(resp) {
  if (!resp || typeof resp !== "object") {
    return { ok: false, kind: "missing_eval_result", reason: "BiDi response was empty or non-object", exceptionDetails: null };
  }
  if (resp.error) {
    return {
      ok: false,
      kind: "bidi_protocol_error",
      reason: sanitizeText(`${resp.error}: ${resp.message || ""}`),
      exceptionDetails: null,
    };
  }
  const resultObj = resp.result;
  if (!resultObj || typeof resultObj !== "object") {
    return { ok: false, kind: "missing_eval_result", reason: "BiDi response missing result object", exceptionDetails: null };
  }
  if (resultObj.type === "exception" || resultObj.exceptionDetails) {
    const ed = resultObj.exceptionDetails || {};
    const sanitizedEx = {
      text: sanitizeText(ed.text || ed.exception?.value || "JavaScript exception"),
      lineNumber: typeof ed.lineNumber === "number" ? ed.lineNumber : null,
      columnNumber: typeof ed.columnNumber === "number" ? ed.columnNumber : null,
    };
    return {
      ok: false,
      kind: "bidi_js_exception",
      reason: sanitizedEx.text,
      exceptionDetails: sanitizedEx,
    };
  }
  const inner = resultObj.result;
  if (!inner || inner.type !== "string" || typeof inner.value !== "string") {
    return {
      ok: false,
      kind: "missing_eval_result",
      reason: `Expected string eval result, got type=${inner?.type ?? "missing"}`,
      exceptionDetails: null,
    };
  }
  try {
    return { ok: true, value: JSON.parse(inner.value) };
  } catch (err) {
    return {
      ok: false,
      kind: "invalid_eval_json",
      reason: sanitizeText(err?.message || err),
      exceptionDetails: null,
    };
  }
}

function writeReport(outJson, report) {
  fs.mkdirSync(path.dirname(outJson), { recursive: true });
  fs.writeFileSync(outJson, JSON.stringify(report, null, 2) + "\n", "utf-8");
}

function finalizeReport({
  args,
  browserVersion,
  checksMap,
  bootDiagnostics,
  bootFailure,
  graphicsBackendLog,
  consoleErrors,
  serverHits,
  outputComparison,
  unexecutedReason,
  executionConfig,
  extra = {},
}) {
  const checks = Array.from(checksMap.values());
  const checkCounts = countStatuses(checks);
  const overallPassed =
    checkCounts.PASS === REQUIRED_CHECK_IDS.length &&
    checkCounts.FAIL === 0 &&
    checkCounts.BLOCKED === 0 &&
    checkCounts.SKIPPED === 0;
  const overallStatus = overallPassed
    ? "PASS"
    : checkCounts.FAIL > 0
      ? "FAIL"
      : "BLOCKED";
  const failures = checks
    .filter((c) => c.status === "FAIL")
    .map((c) => `${c.id}: ${c.detail || "failed"}`);

  return {
    schemaVersion: 2,
    commitSha: args.commitSha,
    executionEnvironment: args.envLabel,
    browser: "firefox",
    browserVersion: browserVersion || null,
    method: args.bidiWsOverride
      ? "mock WebDriver BiDi endpoint"
      : "window.__ssseWeb test API via WebDriver BiDi",
    executionConfig,
    overallStatus,
    checksPassed: overallPassed,
    checkCounts,
    checks,
    failures,
    bootFailure: bootFailure || null,
    bootDiagnostics: bootDiagnostics || null,
    graphicsBackendLog: graphicsBackendLog ? sanitizeText(graphicsBackendLog) : null,
    consoleErrors: (consoleErrors || []).slice(0, 20).map(sanitizeText),
    outputComparison: outputComparison || null,
    unexecutedReason: unexecutedReason ? sanitizeText(unexecutedReason) : null,
    serverHitsDuringEdit: serverHits || [],
    undeterminedScope: [
      "real UI keyboard/IME input on Firefox (WebDriver BiDi API path only)",
      "physical Japanese IME composition/candidate-window positioning",
      "interactive desktop window / 200% zoom / OS high-contrast visual check",
    ],
    ...extra,
  };
}

function makeBidiClient(wsUrl) {
  const ws = new WebSocket(wsUrl);
  let nextId = 1;
  const pending = new Map();
  const logs = [];
  const consoleErrors = [];
  const ready = new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error("WebSocket BiDi connect timeout")), 10000);
    ws.addEventListener("open", () => {
      clearTimeout(timer);
      resolve();
    });
    ws.addEventListener("error", (ev) => {
      clearTimeout(timer);
      reject(new Error(`WebSocket BiDi connection error: ${ev?.message || "error"}`));
    });
  });
  ws.addEventListener("message", (ev) => {
    let m;
    try {
      m = JSON.parse(String(ev.data));
    } catch {
      return;
    }
    if (m.id && pending.has(m.id)) {
      const resolver = pending.get(m.id);
      pending.delete(m.id);
      resolver(m);
    } else if (m.method === "log.entryAdded") {
      const line = `${m.params?.level || "info"}: ${m.params?.text || ""}`;
      logs.push(line);
      if (m.params?.level === "error" || m.params?.level === "warn") {
        consoleErrors.push(line);
      }
    }
  });
  const send = (method, params = {}, timeoutMs = 15000) =>
    new Promise((resolve, reject) => {
      const cid = nextId++;
      const timer = setTimeout(() => {
        if (pending.has(cid)) {
          pending.delete(cid);
          reject(new Error(`BiDi command timed out: ${method} (${timeoutMs} ms)`));
        }
      }, timeoutMs);
      pending.set(cid, (msg) => {
        clearTimeout(timer);
        resolve(msg);
      });
      ws.send(JSON.stringify({ id: cid, method, params }));
    });
  return { ws, ready, send, logs, consoleErrors };
}

async function main() {
  const args = parseArgs(process.argv);
  const checksMap = makeChecksMap("BLOCKED", "Not executed");
  const executionConfig = {
    headless: true,
    bootTimeoutMs: args.bootTimeoutMs,
    maxBootTimeoutMs: MAX_BOOT_TIMEOUT_MS,
    profilePrefs: FIREFOX_PREFS,
    subpath: SUBPATH,
    headersMode: "standard-github-pages-no-coop-coep",
  };

  // Precondition 1: Firefox executable (skip only when using mock BiDi endpoint).
  let browserVersion = null;
  if (!args.bidiWsOverride) {
    if (!fs.existsSync(args.firefoxBin)) {
      const reason = "Firefox executable not installed";
      const report = finalizeReport({
        args,
        browserVersion: null,
        checksMap: makeChecksMap("BLOCKED", reason),
        bootDiagnostics: null,
        bootFailure: { kind: "missing_browser", stage: "precondition", reason, exceptionDetails: null },
        graphicsBackendLog: null,
        consoleErrors: [],
        serverHits: [],
        outputComparison: null,
        unexecutedReason: reason,
        executionConfig,
      });
      writeReport(args.outJson, report);
      console.log(`WASM_FIREFOX_VERIFY: overallStatus=BLOCKED PASS=0 FAIL=0 BLOCKED=${REQUIRED_CHECK_IDS.length} reason=${reason}`);
      process.exit(1);
    }
    browserVersion = detectFirefoxVersion(args.firefoxBin);
  } else {
    browserVersion = "mock-bidi";
  }

  // Precondition 2: Required fixtures.
  const synPath = path.join(args.verifyDir, "synthetic_in.html");
  const winExpectedPath = args.expectedOverride || path.join(args.verifyDir, "windows_expected.html");
  const pngPath = path.join(args.verifyDir, "synthetic_icon.png");

  for (const [label, fp] of [
    ["synthetic_in.html", synPath],
    ["windows_expected.html", winExpectedPath],
    ["synthetic_icon.png", pngPath],
  ]) {
    if (!fs.existsSync(fp)) {
      const reason = `Required fixture missing: ${label}`;
      const report = finalizeReport({
        args,
        browserVersion,
        checksMap: makeChecksMap("BLOCKED", reason),
        bootDiagnostics: null,
        bootFailure: { kind: "missing_fixture", stage: "precondition", reason, exceptionDetails: null },
        graphicsBackendLog: null,
        consoleErrors: [],
        serverHits: [],
        outputComparison: null,
        unexecutedReason: reason,
        executionConfig,
      });
      writeReport(args.outJson, report);
      console.log(`WASM_FIREFOX_VERIFY: overallStatus=BLOCKED PASS=0 FAIL=0 BLOCKED=${REQUIRED_CHECK_IDS.length} reason=${reason}`);
      process.exit(1);
    }
  }

  const winBuf = fs.readFileSync(winExpectedPath);
  const synArr = Array.from(fs.readFileSync(synPath));
  const pngArr = Array.from(fs.readFileSync(pngPath));

  // Local static HTTP server (standard GitHub Pages headers, NO COOP/COEP).
  const serverHits = [];
  const server = http.createServer((req, res) => {
    const cleanUrl = (req.url || "/").split("?")[0];
    let rel = cleanUrl;
    if (rel.endsWith("/")) rel += "index.html";
    const fp = path.join(args.siteRoot, rel.replace(/^\/+/, ""));
    if (!fp.startsWith(args.siteRoot) || !fs.existsSync(fp) || fs.statSync(fp).isDirectory()) {
      serverHits.push({ url: cleanUrl, status: 404, bytes: 0 });
      res.writeHead(404);
      res.end();
      return;
    }
    const d = fs.readFileSync(fp);
    serverHits.push({ url: cleanUrl, status: 200, bytes: d.length });
    res.writeHead(200, {
      "Content-Type": MIME[path.extname(fp).toLowerCase()] || "application/octet-stream",
      "Cache-Control": "no-store",
    });
    res.end(d);
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const port = server.address().port;
  const url = `http://127.0.0.1:${port}${SUBPATH}`;

  let ff = null;
  let ws = null;
  let bootDiagnostics = null;
  let bootFailure = null;
  let outputComparison = null;
  let logs = [];
  let consoleErrors = [];
  let serverHitsDuringEdit = [];

  try {
    let wsUrl = args.bidiWsOverride;
    if (!wsUrl) {
      const dbgPort = 19822 + Math.floor(Math.random() * 200);
      const prof = path.join(args.verifyDir, "profile-firefox");
      fs.rmSync(prof, { recursive: true, force: true });
      fs.mkdirSync(prof, { recursive: true });
      writeFirefoxUserJs(prof);

      ff = spawn(
        args.firefoxBin,
        ["--headless", `--remote-debugging-port=${dbgPort}`, "-profile", prof, "about:blank"],
        { stdio: ["ignore", "pipe", "pipe"] }
      );
      let ffOut = "";
      ff.stderr.on("data", (d) => (ffOut += d.toString()));
      ff.stdout.on("data", (d) => (ffOut += d.toString()));

      for (let i = 0; i < 60; i++) {
        const m = ffOut.match(/ws:\/\/127\.0\.0\.1:\d+/);
        if (m) {
          wsUrl = `${m[0]}/session`;
          break;
        }
        await new Promise((r) => setTimeout(r, 200));
      }
      if (!wsUrl) {
        bootFailure = {
          kind: "firefox_bidi_startup_failed",
          stage: "browser_launch",
          reason: sanitizeText(ffOut || "BiDi endpoint not printed within 12s"),
          exceptionDetails: null,
        };
        setCheck(checksMap, "gpui_boot_and_canvas", "FAIL", null, "ready", bootFailure.reason);
        const report = finalizeReport({
          args,
          browserVersion,
          checksMap,
          bootDiagnostics: null,
          bootFailure,
          graphicsBackendLog: null,
          consoleErrors: [],
          serverHits: [],
          outputComparison: null,
          unexecutedReason: "Firefox BiDi endpoint did not start",
          executionConfig,
        });
        writeReport(args.outJson, report);
        console.log(`WASM_FIREFOX_VERIFY: overallStatus=FAIL PASS=0 FAIL=1 BLOCKED=${REQUIRED_CHECK_IDS.length - 1} reason=bidi_startup_failed`);
        process.exit(1);
      }
    }

    const client = makeBidiClient(wsUrl);
    ws = client.ws;
    logs = client.logs;
    consoleErrors = client.consoleErrors;
    await client.ready;
    await client.send("session.new", { capabilities: {} });
    await client.send("session.subscribe", { events: ["log.entryAdded"] });
    const tree = await client.send("browsingContext.getTree", {});
    const ctx = tree?.result?.contexts?.[0]?.context;
    if (!ctx) {
      throw new Error("BiDi browsingContext.getTree returned no context");
    }
    await client.send("browsingContext.navigate", { context: ctx, url, wait: "complete" }, 20000);

    // Stage 1: Wait for GPUI boot or early failure; always capture window.__ssseBootDiag.
    const bootResp = await client.send(
      "script.callFunction",
      {
        target: { context: ctx },
        awaitPromise: true,
        functionDeclaration: `async function(timeoutMs) {
          const deadline = Date.now() + timeoutMs;
          while (Date.now() < deadline) {
            const diag = window.__ssseBootDiag || null;
            if (diag && diag.state === "failed") {
              const c = document.querySelector("canvas");
              return JSON.stringify({
                ok: false,
                timedOut: false,
                diag,
                canvas: c ? [c.width, c.height] : null,
                crossOriginIsolated: typeof window.crossOriginIsolated === "boolean" ? window.crossOriginIsolated : null,
                hasWebGpu: Boolean(navigator.gpu),
                userAgent: navigator.userAgent,
                statusText: document.getElementById("ssse-web-status")?.textContent || "",
              });
            }
            if (window.__ssseWeb && window.__ssseWeb.isReady()) {
              const c = document.querySelector("canvas");
              return JSON.stringify({
                ok: true,
                timedOut: false,
                diag,
                bootMs: window.__ssseWeb.bootMs,
                canvas: c ? [c.width, c.height] : null,
                crossOriginIsolated: typeof window.crossOriginIsolated === "boolean" ? window.crossOriginIsolated : null,
                hasWebGpu: Boolean(navigator.gpu),
                userAgent: navigator.userAgent,
                statusText: document.getElementById("ssse-web-status")?.textContent || "",
              });
            }
            await new Promise((r) => setTimeout(r, 50));
          }
          const c = document.querySelector("canvas");
          return JSON.stringify({
            ok: false,
            timedOut: true,
            diag: window.__ssseBootDiag || null,
            canvas: c ? [c.width, c.height] : null,
            crossOriginIsolated: typeof window.crossOriginIsolated === "boolean" ? window.crossOriginIsolated : null,
            hasWebGpu: Boolean(navigator.gpu),
            userAgent: navigator.userAgent,
            statusText: document.getElementById("ssse-web-status")?.textContent || "",
          });
        }`,
        arguments: [{ type: "number", value: args.bootTimeoutMs }],
      },
      args.bootTimeoutMs + 10000
    );

    const bootEval = unwrapBidiEval(bootResp);
    if (!bootEval.ok) {
      bootFailure = {
        kind: bootEval.kind,
        stage: "boot_eval",
        reason: bootEval.reason,
        exceptionDetails: bootEval.exceptionDetails,
      };
      setCheck(checksMap, "gpui_boot_and_canvas", "FAIL", null, "ready", `${bootEval.kind}: ${bootEval.reason}`);
      // crossOriginIsolated was NOT obtained -> stays BLOCKED (never assumed true).
      const report = finalizeReport({
        args,
        browserVersion,
        checksMap,
        bootDiagnostics: null,
        bootFailure,
        graphicsBackendLog: logs.find((l) => l.includes("Browser graphics initialized")) || null,
        consoleErrors,
        serverHits: [],
        outputComparison: null,
        unexecutedReason: `Boot evaluation failed: ${bootEval.kind}`,
        executionConfig,
        extra: { bootServerRequests: serverHits },
      });
      writeReport(args.outJson, report);
      const cc = report.checkCounts;
      console.log(`WASM_FIREFOX_VERIFY: overallStatus=FAIL PASS=${cc.PASS} FAIL=${cc.FAIL} BLOCKED=${cc.BLOCKED} reason=${bootEval.kind}`);
      process.exit(1);
    }

    const bootVal = bootEval.value;
    bootDiagnostics = bootVal.diag || null;

    if (typeof bootVal.crossOriginIsolated === "boolean") {
      setCheck(
        checksMap,
        "cross_origin_isolated_false",
        bootVal.crossOriginIsolated === false ? "PASS" : "FAIL",
        bootVal.crossOriginIsolated,
        false,
        bootVal.crossOriginIsolated === false ? null : "Expected crossOriginIsolated=false for GitHub Pages"
      );
    } else {
      setCheck(checksMap, "cross_origin_isolated_false", "BLOCKED", null, false, "crossOriginIsolated value was not obtained");
    }

    const hasCanvas = Array.isArray(bootVal.canvas) && bootVal.canvas[0] > 0 && bootVal.canvas[1] > 0;
    if (!bootVal.ok || !hasCanvas) {
      const stage = bootDiagnostics?.stage || "unknown";
      const kind = bootVal.timedOut
        ? "boot_timeout"
        : bootDiagnostics?.bootErrorKind || (hasCanvas ? "boot_failed" : "canvas_missing");
      const reason = bootVal.timedOut
        ? `GPUI boot timed out after ${args.bootTimeoutMs} ms at stage=${stage}`
        : bootDiagnostics?.bootError || (!hasCanvas ? "canvas missing or zero-sized" : "GPUI boot did not complete");
      bootFailure = { kind, stage, reason: sanitizeText(reason), exceptionDetails: null };
      setCheck(checksMap, "gpui_boot_and_canvas", "FAIL", { canvas: bootVal.canvas, stage, timedOut: Boolean(bootVal.timedOut) }, "ready + canvas > 0", reason);

      // Gate ALL post-boot checks as BLOCKED (do NOT invoke window.__ssseWeb!).
      for (const id of REQUIRED_CHECK_IDS.slice(2)) {
        setCheck(checksMap, id, "BLOCKED", null, "executed", `Blocked by boot failure (${kind})`);
      }

      const report = finalizeReport({
        args,
        browserVersion,
        checksMap,
        bootDiagnostics,
        bootFailure,
        graphicsBackendLog: logs.find((l) => l.includes("Browser graphics initialized")) || null,
        consoleErrors,
        serverHits: [],
        outputComparison: null,
        unexecutedReason: `GPUI boot failed: ${kind} at stage=${stage}`,
        executionConfig,
        extra: { bootServerRequests: serverHits, userAgent: bootVal.userAgent || null, bootMs: bootVal.bootMs ?? null },
      });
      writeReport(args.outJson, report);
      const cc = report.checkCounts;
      console.log(`WASM_FIREFOX_VERIFY: overallStatus=FAIL PASS=${cc.PASS} FAIL=${cc.FAIL} BLOCKED=${cc.BLOCKED} reason=${kind}`);
      process.exit(1);
    }

    setCheck(checksMap, "gpui_boot_and_canvas", "PASS", { bootMs: bootVal.bootMs, canvas: bootVal.canvas }, "ready + canvas > 0");
    const bootHitsBeforeEdit = serverHits.length;

    // Stage 2: Post-boot individual functional & safety checks.
    const testResp = await client.send(
      "script.callFunction",
      {
        target: { context: ctx },
        awaitPromise: true,
        functionDeclaration: `async function(synBytes, pngBytes) {
          const out = { stepErrors: {} };
          let exported = null;
          let loadOk = false;
          try {
            const tL = performance.now();
            window.__ssseWeb.loadHtmlBytes("synthetic_in.html", new Uint8Array(synBytes));
            out.loadMs = Math.round(performance.now() - tL);
            out.loadedSnap = window.__ssseWeb.getSnapshot();
            loadOk = true;
          } catch (e) {
            out.stepErrors.load = String(e);
          }

          if (loadOk) {
            try {
              const tE = performance.now();
              window.__ssseWeb.applyEdits(
                ${JSON.stringify(EXPECTED_NAME)},
                ${JSON.stringify(EXPECTED_READING)},
                ${JSON.stringify(EXPECTED_BASIC)},
                "S"
              );
              out.editMs = Math.round(performance.now() - tE);
              out.afterEdit = window.__ssseWeb.getSnapshot();
            } catch (e) {
              out.stepErrors.edit = String(e);
            }

            try {
              out.compareToggle = [window.__ssseWeb.toggleCompare(), window.__ssseWeb.toggleCompare()];
            } catch (e) {
              out.stepErrors.compare = String(e);
            }

            try {
              window.__ssseWeb.undo();
              out.afterUndo = window.__ssseWeb.getSnapshot();
              window.__ssseWeb.redo();
              out.afterRedo = window.__ssseWeb.getSnapshot();
            } catch (e) {
              out.stepErrors.undoRedo = String(e);
            }

            try {
              const recPayload = window.__ssseWeb.saveRecovery();
              out.recPayloadHasDraft2 = recPayload.startsWith("SSSE-DRAFT-2");
              out.recPayloadHasReading = recPayload.includes("name_reading=");
            } catch (e) {
              out.stepErrors.recovery = String(e);
            }

            try {
              const tX = performance.now();
              exported = Array.from(window.__ssseWeb.exportHtmlBytes());
              out.exportMs = Math.round(performance.now() - tX);
              out.outBytes = exported;
            } catch (e) {
              out.stepErrors.export = String(e);
            }

            try {
              window.__ssseXssFired = false;
              let malformedErr = null;
              try {
                window.__ssseWeb.loadHtmlBytes("bad.html", new TextEncoder().encode("<html><body><script>window.__ssseXssFired=1</script></body></html>"));
              } catch (e) {
                malformedErr = String(e);
              }
              out.malformedErr = malformedErr;
              out.stillIntact = window.__ssseWeb.getSnapshot();
              out.xssFired = Boolean(window.__ssseXssFired);
            } catch (e) {
              out.stepErrors.malformed = String(e);
            }

            if (exported) {
              try {
                let guard = 0;
                while (window.__ssseWeb.getSnapshot().dirty && guard < 20) {
                  window.__ssseWeb.undo();
                  guard++;
                }
                window.__ssseWeb.loadHtmlBytes("reloaded.html", new Uint8Array(exported));
                out.reloadedSnap = window.__ssseWeb.getSnapshot();
              } catch (e) {
                out.stepErrors.reload = String(e);
              }

              try {
                const roStr = new TextDecoder().decode(new Uint8Array(exported)).replace('"1.0.0"', '"9.9.9"');
                window.__ssseWeb.loadHtmlBytes("ro.html", new TextEncoder().encode(roStr));
                out.roSnap = window.__ssseWeb.getSnapshot();
                let roEditErr = null;
                try {
                  window.__ssseWeb.applyEdits("禁止", "", "", "A");
                } catch (e) {
                  roEditErr = String(e);
                }
                out.roEditErr = roEditErr;
              } catch (e) {
                out.stepErrors.readonly = String(e);
              }
            }
            try { window.__ssseWeb.clearRecovery(); } catch (_) {}
          }

          try {
            let svgErr = null;
            try {
              window.__ssseWeb.decodeCropResize512Rgba(new TextEncoder().encode("<svg onload=alert(1)></svg>"));
            } catch (e) {
              svgErr = String(e);
            }
            out.svgChecked = true;
            out.svgErr = svgErr;
          } catch (e) {
            out.stepErrors.svg = String(e);
          }

          try {
            const tImg0 = performance.now();
            const rgba = window.__ssseWeb.decodeCropResize512Rgba(new Uint8Array(pngBytes));
            const decodeResizeMs = Math.round(performance.now() - tImg0);
            out.rgbaBytes = rgba.length;
            out.decodeResizeMs = decodeResizeMs;
            try {
              const tImg1 = performance.now();
              const webp = await window.__ssseWeb.encode512RgbaToWebpBrowser(rgba, 0.90);
              const webpEncodeMs = Math.round(performance.now() - tImg1);
              out.webp = {
                bytes: webp.length,
                magicRiff: String.fromCharCode(...webp.slice(0, 4)),
                magicWebp: String.fromCharCode(...webp.slice(8, 12)),
                encodeMs: webpEncodeMs,
              };
            } catch (e) {
              out.stepErrors.webp = String(e);
            }
          } catch (e) {
            out.stepErrors.pngDecode = String(e);
          }

          return JSON.stringify(out);
        }`,
        arguments: [
          { type: "array", value: synArr.map((b) => ({ type: "number", value: b })) },
          { type: "array", value: pngArr.map((b) => ({ type: "number", value: b })) },
        ],
      },
      25000
    );

    serverHitsDuringEdit = serverHits.slice(bootHitsBeforeEdit);
    const testEval = unwrapBidiEval(testResp);
    if (!testEval.ok) {
      bootFailure = {
        kind: testEval.kind,
        stage: "post_boot_eval",
        reason: testEval.reason,
        exceptionDetails: testEval.exceptionDetails,
      };
      for (const id of REQUIRED_CHECK_IDS.slice(2)) {
        setCheck(checksMap, id, "BLOCKED", null, "evaluated", `Post-boot eval failed (${testEval.kind}): ${testEval.reason}`);
      }
      const report = finalizeReport({
        args,
        browserVersion,
        checksMap,
        bootDiagnostics,
        bootFailure,
        graphicsBackendLog: logs.find((l) => l.includes("Browser graphics initialized")) || null,
        consoleErrors,
        serverHits: serverHitsDuringEdit,
        outputComparison: null,
        unexecutedReason: `Post-boot evaluation failed: ${testEval.kind}`,
        executionConfig,
      });
      writeReport(args.outJson, report);
      const cc = report.checkCounts;
      console.log(`WASM_FIREFOX_VERIFY: overallStatus=FAIL PASS=${cc.PASS} FAIL=${cc.FAIL} BLOCKED=${cc.BLOCKED} reason=${testEval.kind}`);
      process.exit(1);
    }

    const p = testEval.value;
    const se = p.stepErrors || {};

    // synthetic_html_load
    if (se.load) setCheck(checksMap, "synthetic_html_load", "FAIL", null, "loaded=true, dirty=false", se.load);
    else if (p.loadedSnap?.loaded === true && p.loadedSnap?.dirty === false) setCheck(checksMap, "synthetic_html_load", "PASS", { loadMs: p.loadMs }, "loaded=true, dirty=false");
    else setCheck(checksMap, "synthetic_html_load", "FAIL", p.loadedSnap ?? null, "loaded=true, dirty=false", "Initial load snapshot mismatch");

    // edit_and_name_reading
    if (se.load) setCheck(checksMap, "edit_and_name_reading", "BLOCKED", null, "edited", "Blocked by load failure");
    else if (se.edit) setCheck(checksMap, "edit_and_name_reading", "FAIL", null, "edited", se.edit);
    else if (p.afterEdit?.dirty === true && p.afterEdit?.name === EXPECTED_NAME && p.afterEdit?.nameReading === EXPECTED_READING && p.afterEdit?.basicSettings === EXPECTED_BASIC && p.afterEdit?.strength === "S") {
      setCheck(checksMap, "edit_and_name_reading", "PASS", { editMs: p.editMs, name: p.afterEdit.name, nameReading: p.afterEdit.nameReading, strength: p.afterEdit.strength }, "exact edited snapshot");
    } else {
      setCheck(checksMap, "edit_and_name_reading", "FAIL", p.afterEdit ?? null, "exact edited snapshot", "afterEdit mismatch");
    }

    // compare_toggle
    if (se.load) setCheck(checksMap, "compare_toggle", "BLOCKED", null, ["InlineThreePane", "Hidden"], "Blocked by load failure");
    else if (se.compare) setCheck(checksMap, "compare_toggle", "FAIL", null, ["InlineThreePane", "Hidden"], se.compare);
    else if (p.compareToggle?.[0] === "InlineThreePane" && p.compareToggle?.[1] === "Hidden") {
      setCheck(checksMap, "compare_toggle", "PASS", p.compareToggle, ["InlineThreePane", "Hidden"]);
    } else {
      setCheck(checksMap, "compare_toggle", "FAIL", p.compareToggle ?? null, ["InlineThreePane", "Hidden"], "compareToggle mismatch");
    }

    // undo_redo
    if (se.load || se.edit) setCheck(checksMap, "undo_redo", "BLOCKED", null, "E -> S", "Blocked by load/edit failure");
    else if (se.undoRedo) setCheck(checksMap, "undo_redo", "FAIL", null, "E -> S", se.undoRedo);
    else if (p.afterUndo?.dirty === true && p.afterUndo?.strength === "E" && p.afterRedo?.dirty === true && p.afterRedo?.strength === "S") {
      setCheck(checksMap, "undo_redo", "PASS", { afterUndoStrength: "E", afterRedoStrength: "S" }, "E -> S");
    } else {
      setCheck(checksMap, "undo_redo", "FAIL", { afterUndo: p.afterUndo, afterRedo: p.afterRedo }, "E -> S", "Undo/Redo mismatch");
    }

    // recovery_payload
    if (se.load || se.edit) setCheck(checksMap, "recovery_payload", "BLOCKED", null, "SSSE-DRAFT-2 + name_reading=", "Blocked by load/edit failure");
    else if (se.recovery) setCheck(checksMap, "recovery_payload", "FAIL", null, "SSSE-DRAFT-2 + name_reading=", se.recovery);
    else if (p.recPayloadHasDraft2 === true && p.recPayloadHasReading === true) {
      setCheck(checksMap, "recovery_payload", "PASS", { hasDraft2: true, hasNameReading: true }, "SSSE-DRAFT-2 + name_reading=");
    } else {
      setCheck(checksMap, "recovery_payload", "FAIL", { hasDraft2: p.recPayloadHasDraft2, hasNameReading: p.recPayloadHasReading }, "SSSE-DRAFT-2 + name_reading=", "Recovery payload mismatch");
    }

    // nr08_windows_byte_parity (never treat missing output as 0 bytes!)
    if (se.load || se.edit) {
      setCheck(checksMap, "nr08_windows_byte_parity", "BLOCKED", null, { bytes: winBuf.length, sha256: sha256Hex(winBuf) }, "Blocked by load/edit failure");
    } else if (!Array.isArray(p.outBytes)) {
      setCheck(checksMap, "nr08_windows_byte_parity", "FAIL", null, { bytes: winBuf.length, sha256: sha256Hex(winBuf) }, se.export || "Export output bytes were not obtained");
    } else {
      const ffBuf = Buffer.from(p.outBytes);
      const ffSha = sha256Hex(ffBuf);
      const winSha = sha256Hex(winBuf);
      const identical = Buffer.compare(winBuf, ffBuf) === 0;
      outputComparison = { windowsBytes: winBuf.length, webBytes: ffBuf.length, windowsSha256: winSha, webSha256: ffSha, byteIdentical: identical };
      setCheck(
        checksMap,
        "nr08_windows_byte_parity",
        identical ? "PASS" : "FAIL",
        { bytes: ffBuf.length, sha256: ffSha },
        { bytes: winBuf.length, sha256: winSha },
        identical ? null : `Output differs from Windows expected (${ffBuf.length} B vs ${winBuf.length} B)`
      );
    }

    // malformed_html_rejection & xss_non_execution
    if (se.load || se.edit) {
      setCheck(checksMap, "malformed_html_rejection", "BLOCKED", null, "rejected + intact", "Blocked by load/edit failure");
      setCheck(checksMap, "xss_non_execution", "BLOCKED", null, false, "Blocked by load/edit failure");
    } else if (se.malformed) {
      setCheck(checksMap, "malformed_html_rejection", "FAIL", null, "rejected + intact", se.malformed);
      setCheck(checksMap, "xss_non_execution", "BLOCKED", null, false, "Malformed script test threw unexpected error");
    } else {
      const rejected = Boolean(p.malformedErr);
      const intact = p.stillIntact?.name === EXPECTED_NAME && p.stillIntact?.dirty === true;
      setCheck(checksMap, "malformed_html_rejection", rejected && intact ? "PASS" : "FAIL", { rejected, intact }, { rejected: true, intact: true }, rejected && intact ? null : "Malformed HTML rejection or state preservation failed");
      if (typeof p.xssFired === "boolean") {
        setCheck(checksMap, "xss_non_execution", p.xssFired === false ? "PASS" : "FAIL", p.xssFired, false, p.xssFired ? "XSS script executed" : null);
      } else {
        setCheck(checksMap, "xss_non_execution", "BLOCKED", null, false, "xssFired boolean was not evaluated");
      }
    }

    // exported_html_reload
    if (!Array.isArray(p.outBytes)) {
      setCheck(checksMap, "exported_html_reload", "BLOCKED", null, "reloaded snapshot", "Blocked because export bytes were unavailable");
    } else if (se.reload) {
      setCheck(checksMap, "exported_html_reload", "FAIL", null, "reloaded snapshot", se.reload);
    } else if (p.reloadedSnap?.loaded === true && p.reloadedSnap?.dirty === false && p.reloadedSnap?.name === EXPECTED_NAME && p.reloadedSnap?.nameReading === EXPECTED_READING && p.reloadedSnap?.basicSettings === EXPECTED_BASIC && p.reloadedSnap?.strength === "S") {
      setCheck(checksMap, "exported_html_reload", "PASS", p.reloadedSnap, "clean reloaded snapshot");
    } else {
      setCheck(checksMap, "exported_html_reload", "FAIL", p.reloadedSnap ?? null, "clean reloaded snapshot", "Reload snapshot mismatch");
    }

    // readonly_protection
    if (!Array.isArray(p.outBytes)) {
      setCheck(checksMap, "readonly_protection", "BLOCKED", null, "read-only rejected", "Blocked because export bytes were unavailable");
    } else if (se.readonly) {
      setCheck(checksMap, "readonly_protection", "FAIL", null, "read-only rejected", se.readonly);
    } else if (p.roSnap?.wholeSheetReadOnly === true && Boolean(p.roEditErr)) {
      setCheck(checksMap, "readonly_protection", "PASS", { wholeSheetReadOnly: true, editRejected: true }, { wholeSheetReadOnly: true, editRejected: true });
    } else {
      setCheck(checksMap, "readonly_protection", "FAIL", { wholeSheetReadOnly: p.roSnap?.wholeSheetReadOnly, editRejected: Boolean(p.roEditErr) }, { wholeSheetReadOnly: true, editRejected: true }, "Read-only enforcement failed");
    }

    // svg_rejection
    if (p.svgChecked === true) {
      setCheck(checksMap, "svg_rejection", p.svgErr ? "PASS" : "FAIL", { rejected: Boolean(p.svgErr) }, { rejected: true }, p.svgErr ? null : "SVG payload was accepted");
    } else {
      setCheck(checksMap, "svg_rejection", "BLOCKED", null, { rejected: true }, se.svg || "SVG rejection check did not execute");
    }

    // png_decode_512_rgba & canvas_webp_q90
    if (se.pngDecode) {
      setCheck(checksMap, "png_decode_512_rgba", "FAIL", null, 512 * 512 * 4, se.pngDecode);
      setCheck(checksMap, "canvas_webp_q90", "BLOCKED", null, "RIFF..WEBP", "Blocked by PNG decode failure");
    } else if (typeof p.rgbaBytes === "number") {
      const okRgba = p.rgbaBytes === 512 * 512 * 4;
      setCheck(checksMap, "png_decode_512_rgba", okRgba ? "PASS" : "FAIL", { rgbaBytes: p.rgbaBytes, decodeResizeMs: p.decodeResizeMs }, 512 * 512 * 4, okRgba ? null : `Unexpected RGBA bytes ${p.rgbaBytes}`);
      if (!okRgba) {
        setCheck(checksMap, "canvas_webp_q90", "BLOCKED", null, "RIFF..WEBP", "Blocked by invalid RGBA output");
      } else if (se.webp) {
        setCheck(checksMap, "canvas_webp_q90", "FAIL", null, "RIFF..WEBP", se.webp);
      } else if (p.webp && p.webp.bytes > 0 && p.webp.magicRiff === "RIFF" && p.webp.magicWebp === "WEBP") {
        setCheck(checksMap, "canvas_webp_q90", "PASS", p.webp, "RIFF..WEBP (> 0 B)");
      } else {
        setCheck(checksMap, "canvas_webp_q90", "FAIL", p.webp ?? null, "RIFF..WEBP (> 0 B)", "Canvas WebP output invalid");
      }
    } else {
      setCheck(checksMap, "png_decode_512_rgba", "BLOCKED", null, 512 * 512 * 4, "PNG decode did not return byte length");
      setCheck(checksMap, "canvas_webp_q90", "BLOCKED", null, "RIFF..WEBP", "Blocked by missing RGBA result");
    }

    // zero_unexpected_network_during_edit
    setCheck(
      checksMap,
      "zero_unexpected_network_during_edit",
      serverHitsDuringEdit.length === 0 ? "PASS" : "FAIL",
      { serverHitsCount: serverHitsDuringEdit.length },
      { serverHitsCount: 0 },
      serverHitsDuringEdit.length === 0 ? null : `Unexpected server hits during edit: ${serverHitsDuringEdit.length}`
    );

    const report = finalizeReport({
      args,
      browserVersion,
      checksMap,
      bootDiagnostics,
      bootFailure: null,
      graphicsBackendLog: logs.find((l) => l.includes("Browser graphics initialized")) || null,
      consoleErrors,
      serverHits: serverHitsDuringEdit,
      outputComparison,
      unexecutedReason: null,
      executionConfig,
      extra: {
        bootMs: bootVal.bootMs ?? null,
        loadMs: p.loadMs ?? null,
        editMs: p.editMs ?? null,
        exportMs: p.exportMs ?? null,
        canvas: bootVal.canvas,
        crossOriginIsolated: bootVal.crossOriginIsolated,
        hasWebGpu: bootVal.hasWebGpu,
        userAgent: bootVal.userAgent || null,
        bootServerRequests: serverHits.slice(0, bootHitsBeforeEdit),
      },
    });
    writeReport(args.outJson, report);
    const cc = report.checkCounts;
    console.log(`WASM_FIREFOX_VERIFY: overallStatus=${report.overallStatus} PASS=${cc.PASS} FAIL=${cc.FAIL} BLOCKED=${cc.BLOCKED} SKIPPED=${cc.SKIPPED}`);
    if (!report.checksPassed) {
      for (const f of report.failures) console.error("  FAIL:", f);
      process.exit(1);
    }
  } finally {
    try { ws?.close(); } catch (_) {}
    try { ff?.kill(); } catch (_) {}
    server.close();
  }
}

main().catch((err) => {
  const args = parseArgs(process.argv);
  const msg = sanitizeText(err?.message || err);
  const report = finalizeReport({
    args,
    browserVersion: null,
    checksMap: makeChecksMap("BLOCKED", `Unhandled harness error: ${msg}`),
    bootDiagnostics: null,
    bootFailure: { kind: "harness_exception", stage: "harness", reason: msg, exceptionDetails: null },
    graphicsBackendLog: null,
    consoleErrors: [],
    serverHits: [],
    outputComparison: null,
    unexecutedReason: msg,
    executionConfig: { headless: true, bootTimeoutMs: args.bootTimeoutMs, maxBootTimeoutMs: MAX_BOOT_TIMEOUT_MS, subpath: SUBPATH },
  });
  writeReport(args.outJson, report);
  console.error("WASM_FIREFOX_VERIFY_ERROR:", msg);
  process.exit(1);
});
