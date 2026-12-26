#!/usr/bin/env node
/**
 * Generates localized desktop GUI and TUI screenshots for EN, RU and ZH.
 *
 * - GUI shots render the real SolidJS frontend (`crates/chipacabra-gui/ui/dist`)
 *   with a mocked Tauri IPC bridge in headless Google Chrome at 2x Retina.
 * - TUI shots render real `ratatui` buffers exported by `chipacabra-cli`'s
 *   `export_tui_screenshot_frames` test inside a matching macOS terminal frame.
 * - Output files go to `docs/screenshots/{en,ru,zh}/*.png` (2296x1512 @2x).
 *
 * Usage: node scripts/gen-screenshots.mjs
 */

import { execFileSync, spawn } from "node:child_process";
import { createServer } from "node:http";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { createDemoMockData } from "./screenshots/data.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const GUI_UI_DIR = path.join(ROOT, "crates", "chipacabra-gui", "ui");
const GUI_DIST_DIR = path.join(GUI_UI_DIR, "dist");
const OUT_ROOT = path.join(ROOT, "docs", "screenshots");
const TEMP_DIR =
  process.env.TMPDIR && existsSync("/private/var/folders/tk/546vjf7s21x9zc72wz6stw940000gn/T/opencode")
    ? "/private/var/folders/tk/546vjf7s21x9zc72wz6stw940000gn/T/opencode"
    : path.join(ROOT, "target", "screenshots-tmp");

const CHROME_PATH = [
  process.env.CHROME_PATH,
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "/Applications/Chromium.app/Contents/MacOS/Chromium",
].find((candidate) => candidate && existsSync(candidate));

if (!CHROME_PATH) {
  throw new Error("Google Chrome or Chromium is required to render screenshots");
}

const LOGICAL_WIDTH = 1148;
const LOGICAL_HEIGHT = 756;
const SCALE = 2;

const LOCALES = ["en", "ru", "zh"];

const GUI_SHOTS = [
  { name: "gui-overview-dark", theme: "dark", view: "overview" },
  { name: "gui-overview-light", theme: "light", view: "overview" },
  { name: "gui-wsl2", theme: "dark", view: "wsl2" },
  { name: "gui-cleanup", theme: "dark", view: "cleanup" },
  { name: "gui-apps", theme: "dark", view: "apps" },
];

const TUI_SHOTS = [
  { name: "tui-overview-dark", theme: "dark" },
  { name: "tui-overview-light", theme: "light" },
  { name: "tui-cleanup", theme: "dark" },
  { name: "tui-apps", theme: "dark" },
];

function run(cmd, args, opts = {}) {
  execFileSync(cmd, args, { stdio: "inherit", ...opts });
}

function escapeHtml(value) {
  return String(value)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

/** Serializes a value as JSON that is safe to embed inside a `<script>` element. */
function jsonForScript(value) {
  return JSON.stringify(value)
    .replace(/</g, "\\u003c")
    .replace(/>/g, "\\u003e")
    .replace(/&/g, "\\u0026")
    .replace(/\u2028/g, "\\u2028")
    .replace(/\u2029/g, "\\u2029");
}

function backdropCss(theme) {
  if (theme === "light") {
    return `
      background:
        radial-gradient(circle at 16% 18%, rgba(64, 120, 242, 0.14), transparent 46%),
        radial-gradient(circle at 86% 82%, rgba(1, 132, 188, 0.12), transparent 44%),
        linear-gradient(140deg, #dde2ec 0%, #e7ebf3 52%, #f1f3f8 100%);
    `;
  }
  return `
    background:
      radial-gradient(circle at 16% 16%, rgba(97, 175, 239, 0.16), transparent 45%),
      radial-gradient(circle at 84% 84%, rgba(86, 182, 194, 0.13), transparent 45%),
      linear-gradient(140deg, #13161d 0%, #191e27 52%, #1d232e 100%);
  `;
}

function guiMockBootstrap(lang, theme, view, mockData) {
  return `
    <script>
      (function () {
        const LANG = ${jsonForScript(lang)};
        const THEME = ${jsonForScript(theme)};
        const VIEW = ${jsonForScript(view)};
        const MOCK = ${jsonForScript(mockData)};

        localStorage.setItem("chipacabra.language", LANG);
        localStorage.setItem("chipacabra.theme", THEME);
        document.documentElement.setAttribute("data-theme", THEME);
        document.documentElement.lang = LANG === "zh" ? "zh-CN" : LANG;

        let nextCallbackId = 1;
        const callbacks = new Map();

        window.__TAURI_INTERNALS__ = {
          transformCallback(cb) {
            const id = nextCallbackId++;
            callbacks.set(id, cb);
            return id;
          },
          unregisterCallback(id) {
            callbacks.delete(id);
          },
          async invoke(cmd, args) {
            if (cmd.startsWith("plugin:event|")) {
              return nextCallbackId++;
            }
            switch (cmd) {
              case "system_locale":
                return LANG;
              case "get_icon_color":
                return "mint";
              case "set_icon_color":
                return args?.color ?? "auto";
              case "check_updates":
                return MOCK.check;
              case "check_wsl_updates":
                return { updates: [], skipped: [], upToDate: [], errors: [], leftovers: [], unmanaged: [], wslApps: [] };
              case "maintenance_plan":
                return MOCK.maintenance;
              case "doctor_checks":
                return MOCK.doctor;
              case "operation_history":
                return MOCK.history;
              case "quarantine_list":
                return MOCK.quarantine;
              case "resume_active_install":
                return null;
              case "github_status":
                return MOCK.githubStatus;
              case "github_sync_info":
                return MOCK.syncInfo;
              case "touch_id_status":
                return MOCK.touchIdStatus;
              default:
                return null;
            }
          },
        };

        window.__SHOT_READY__ = false;

        async function sleep(ms) {
          return new Promise((resolve) => setTimeout(resolve, ms));
        }

        async function waitForSelector(selector, timeoutMs = 4000) {
          const started = Date.now();
          while (Date.now() - started < timeoutMs) {
            const el = document.querySelector(selector);
            if (el) return el;
            await sleep(25);
          }
          return null;
        }

        async function driveScene() {
          await waitForSelector(".nav-list .nav-item");
          await waitForSelector(".item-row");
          await sleep(120);

          const navButtons = document.querySelectorAll(".nav-list .nav-item");
          if (VIEW === "overview") {
            const rows = document.querySelectorAll(".item-row");
            if (rows[1]) rows[1].querySelector(".row-check")?.click();
            if (rows[2]) rows[2].querySelector(".row-check")?.click();
            if (rows[0]) rows[0].querySelector(".row-body")?.click();
          } else if (VIEW === "wsl2") {
            const distroToggles = document.querySelectorAll(".wsl-toggle");
            for (const btn of distroToggles) btn.click();
            await sleep(80);
            const wslSection = document.querySelector(".wsl-section");
            if (wslSection) {
              wslSection.scrollIntoView({ block: "start" });
              const firstWslRow = wslSection.querySelector(".item-row .row-body");
              if (firstWslRow) firstWslRow.click();
            }
          } else if (VIEW === "cleanup") {
            navButtons[3]?.click();
            await sleep(180);
            const firstLeftover = document.querySelector(".item-row .row-body");
            if (firstLeftover) firstLeftover.click();
          } else if (VIEW === "apps") {
            navButtons[2]?.click();
            await sleep(160);
            const appRows = document.querySelectorAll(".item-row");
            if (appRows[0]) appRows[0].querySelector(".row-body")?.click();
            if (appRows[1]) appRows[1].querySelector(".row-check")?.click();
            const dockToggles = document.querySelectorAll(".apps-dock .group-toggle");
            if (dockToggles[dockToggles.length - 1]) dockToggles[dockToggles.length - 1].click();
          } else if (VIEW === "settings") {
            const railButtons = document.querySelectorAll(".rail-footer .rail-action");
            const settingsBtn = railButtons[railButtons.length - 1];
            settingsBtn?.click();
            await sleep(180);
          }

          await sleep(180);
          window.__SHOT_READY__ = true;
        }

        window.addEventListener("load", () => {
          void driveScene();
        });
      })();
    </script>
  `;
}

function buildGuiShotHtml(indexHtml, lang, theme, view, mockData) {
  const frameCss = `
    <style>
      html, body {
        margin: 0;
        padding: 0;
        width: ${LOGICAL_WIDTH}px;
        height: ${LOGICAL_HEIGHT}px;
        overflow: hidden;
        ${backdropCss(theme)}
        display: flex;
        align-items: center;
        justify-content: center;
        -webkit-font-smoothing: antialiased;
      }
      .shot-frame {
        position: relative;
        width: 1068px;
        height: 676px;
        border-radius: 13px;
        overflow: hidden;
        box-shadow: ${
          theme === "light"
            ? "0 24px 64px rgba(24, 34, 56, 0.16), 0 6px 18px rgba(24, 34, 56, 0.08), 0 0 0 1px rgba(56, 58, 66, 0.14)"
            : "0 28px 72px rgba(0, 0, 0, 0.56), 0 8px 22px rgba(0, 0, 0, 0.34), 0 0 0 1px rgba(255, 255, 255, 0.09)"
        };
      }
      .shot-lights {
        position: absolute;
        top: 13px;
        left: 14px;
        display: flex;
        gap: 8px;
        z-index: 40;
        pointer-events: none;
      }
      .shot-light {
        width: 12px;
        height: 12px;
        border-radius: 50%;
        box-shadow: inset 0 0 0 0.5px rgba(0, 0, 0, 0.18);
      }
      .shot-light.close { background: #ff5f57; }
      .shot-light.min { background: #febc2e; }
      .shot-light.max { background: #28c840; }
      #root {
        width: 100% !important;
        height: 100% !important;
      }
      * {
        scrollbar-width: none !important;
      }
      *::-webkit-scrollbar {
        display: none !important;
      }
    </style>
  `;

  return indexHtml
    .replace("<head>", `<head>${frameCss}${guiMockBootstrap(lang, theme, view, mockData)}`)
    .replace(
      '<div id="root"></div>',
      `<div class="shot-frame">
        <div class="shot-lights" aria-hidden="true">
          <span class="shot-light close"></span>
          <span class="shot-light min"></span>
          <span class="shot-light max"></span>
        </div>
        <div id="root"></div>
      </div>`,
    );
}

function buildTuiShotHtml(frame, theme, title) {
  const isLight = theme === "light";
  const termBg = frame.bg;
  const barBg = isLight ? "#e5e5e8" : "#1c2026";
  const barBorder = isLight ? "rgba(56, 58, 66, 0.12)" : "rgba(255, 255, 255, 0.07)";
  const titleColor = isLight ? "#5b5f6b" : "#8b93a2";
  const cellW = 7.42;
  const cellH = 17;
  const gridW = (frame.cols * cellW).toFixed(2);
  const gridH = frame.rows * cellH;

  const snap = (px) => Math.round(px * SCALE) / SCALE;
  const BLOCK_GLYPHS = new Set(["▀", "▄", "█"]);

  const linesHtml = frame.lines
    .map((cells) => {
      // Merge consecutive 1-column cells with identical style for crisp kerning,
      // while keeping every 2-column CJK cell in its exact 2*cellW box and
      // rendering Unicode block elements as exact pixel-crisp half/full fills.
      const runs = [];
      for (const cell of cells) {
        const isBlock = cell.w === 1 && BLOCK_GLYPHS.has(cell.t);
        const prev = runs[runs.length - 1];
        if (
          !isBlock &&
          prev &&
          prev.single &&
          !prev.block &&
          cell.w === 1 &&
          prev.fg === cell.fg &&
          prev.bg === cell.bg &&
          prev.b === cell.b &&
          prev.d === cell.d
        ) {
          prev.t += cell.t;
          prev.w += 1;
        } else {
          runs.push({
            x: cell.x,
            w: cell.w,
            t: cell.t,
            fg: cell.fg,
            bg: cell.bg,
            b: cell.b,
            d: cell.d,
            single: cell.w === 1,
            block: isBlock,
          });
        }
      }
      const inner = runs
        .map((run) => {
          const left = snap(run.x * cellW);
          const width = snap((run.x + run.w) * cellW) - left;
          const styles = [`left:${left}px`, `width:${width}px`];
          if (run.block) {
            if (run.t === "▀") {
              styles.push(`background:linear-gradient(to bottom,${run.fg} 0 50%,${run.bg} 50% 100%)`);
            } else if (run.t === "▄") {
              styles.push(`background:linear-gradient(to bottom,${run.bg} 0 50%,${run.fg} 50% 100%)`);
            } else {
              styles.push(`background:${run.fg}`);
            }
            return `<span class="tui-run" style="${styles.join(";")}"></span>`;
          }
          styles.push(`color:${run.fg}`);
          if (run.bg !== termBg) styles.push(`background:${run.bg}`);
          if (run.b) styles.push("font-weight:700");
          if (run.d) styles.push("opacity:0.65");
          const cls = run.single ? "tui-run" : "tui-run wide";
          return `<span class="${cls}" style="${styles.join(";")}">${escapeHtml(run.t)}</span>`;
        })
        .join("");
      return `<div class="tui-line">${inner}</div>`;
    })
    .join("");

  return `<!doctype html>
<html>
<head>
  <meta charset="UTF-8" />
  <style>
    * { box-sizing: border-box; }
    html, body {
      margin: 0;
      padding: 0;
      width: ${LOGICAL_WIDTH}px;
      height: ${LOGICAL_HEIGHT}px;
      overflow: hidden;
      ${backdropCss(theme)}
      display: flex;
      align-items: center;
      justify-content: center;
      -webkit-font-smoothing: antialiased;
    }
    .term-window {
      width: 1068px;
      height: 676px;
      border-radius: 13px;
      overflow: hidden;
      background: ${termBg};
      display: flex;
      flex-direction: column;
      box-shadow: ${
        isLight
          ? "0 24px 64px rgba(24, 34, 56, 0.16), 0 6px 18px rgba(24, 34, 56, 0.08), 0 0 0 1px rgba(56, 58, 66, 0.14)"
          : "0 28px 72px rgba(0, 0, 0, 0.56), 0 8px 22px rgba(0, 0, 0, 0.34), 0 0 0 1px rgba(255, 255, 255, 0.09)"
      };
    }
    .term-bar {
      height: 36px;
      flex-shrink: 0;
      background: ${barBg};
      border-bottom: 1px solid ${barBorder};
      display: flex;
      align-items: center;
      justify-content: center;
      position: relative;
      font-family: -apple-system, BlinkMacSystemFont, "SF Pro Text", "PingFang SC", sans-serif;
      font-size: 12.5px;
      font-weight: 500;
      color: ${titleColor};
      letter-spacing: 0.01em;
    }
    .term-lights {
      position: absolute;
      left: 14px;
      display: flex;
      gap: 8px;
    }
    .term-light {
      width: 12px;
      height: 12px;
      border-radius: 50%;
      box-shadow: inset 0 0 0 0.5px rgba(0, 0, 0, 0.18);
    }
    .term-light.close { background: #ff5f57; }
    .term-light.min { background: #febc2e; }
    .term-light.max { background: #28c840; }
    .term-body {
      flex: 1;
      background: ${termBg};
      display: flex;
      align-items: center;
      justify-content: center;
      overflow: hidden;
    }
    .tui-grid {
      position: relative;
      width: ${gridW}px;
      height: ${gridH}px;
      font-family: "Menlo", "SF Mono", "PingFang SC", "Hiragino Sans GB", monospace;
      font-size: 12.3px;
      line-height: ${cellH}px;
      color: ${frame.fg};
      font-variant-ligatures: none;
    }
    .tui-line {
      position: relative;
      width: 100%;
      height: ${cellH}px;
      overflow: hidden;
    }
    .tui-run {
      position: absolute;
      top: 0;
      height: ${cellH}px;
      line-height: ${cellH}px;
      white-space: pre;
      overflow: hidden;
    }
    .tui-run.wide {
      display: flex;
      align-items: center;
      justify-content: center;
      font-size: 12px;
    }
  </style>
</head>
<body>
  <div class="term-window">
    <div class="term-bar">
      <div class="term-lights" aria-hidden="true">
        <span class="term-light close"></span>
        <span class="term-light min"></span>
        <span class="term-light max"></span>
      </div>
      <span>${escapeHtml(title)}</span>
    </div>
    <div class="term-body">
      <div class="tui-grid">${linesHtml}</div>
    </div>
  </div>
  <script>window.__SHOT_READY__ = true;</script>
</body>
</html>`;
}

function contentTypeFor(filePath) {
  if (filePath.endsWith(".js")) return "application/javascript; charset=utf-8";
  if (filePath.endsWith(".css")) return "text/css; charset=utf-8";
  if (filePath.endsWith(".svg")) return "image/svg+xml";
  if (filePath.endsWith(".png")) return "image/png";
  return "application/octet-stream";
}

async function startAssetServer(tuiFrames, mockData) {
  const indexHtml = readFileSync(path.join(GUI_DIST_DIR, "index.html"), "utf8");

  const server = createServer((req, res) => {
    const url = new URL(req.url || "/", "http://127.0.0.1");
    if (url.pathname === "/gui") {
      // Query parameters are mapped to fixed constants so no request text is
      // reflected into the rendered page.
      const langParam = url.searchParams.get("lang");
      const lang = langParam === "ru" ? "ru" : langParam === "zh" ? "zh" : "en";
      const themeParam = url.searchParams.get("theme");
      const theme = themeParam === "light" ? "light" : "dark";
      const viewParam = url.searchParams.get("view");
      const view =
        viewParam === "wsl2"
          ? "wsl2"
          : viewParam === "cleanup"
            ? "cleanup"
            : viewParam === "apps"
              ? "apps"
              : viewParam === "settings"
                ? "settings"
                : "overview";
      res.writeHead(200, {
        "Content-Type": "text/html; charset=utf-8",
        "X-Content-Type-Options": "nosniff",
      });
      res.end(buildGuiShotHtml(indexHtml, lang, theme, view, mockData));
      return;
    }
    if (url.pathname === "/tui") {
      const langParam = url.searchParams.get("lang");
      const lang = langParam === "ru" ? "ru" : langParam === "zh" ? "zh" : "en";
      const shotParam = url.searchParams.get("shot");
      const shot =
        shotParam === "tui-overview-light"
          ? "tui-overview-light"
          : shotParam === "tui-cleanup"
            ? "tui-cleanup"
            : shotParam === "tui-apps"
              ? "tui-apps"
              : "tui-overview-dark";
      const themeParam = url.searchParams.get("theme");
      const theme = themeParam === "light" ? "light" : "dark";
      const frame = tuiFrames[lang]?.[shot];
      if (!frame) {
        res.writeHead(404);
        res.end("missing frame");
        return;
      }
      const title = "cpc tui - chipacabra v0.22.0";
      res.writeHead(200, {
        "Content-Type": "text/html; charset=utf-8",
        "X-Content-Type-Options": "nosniff",
      });
      res.end(buildTuiShotHtml(frame, theme, title));
      return;
    }

    const rel = url.pathname.replace(/^\/+/, "");
    const assetPath = path.join(GUI_DIST_DIR, rel);
    if (assetPath.startsWith(GUI_DIST_DIR) && existsSync(assetPath)) {
      res.writeHead(200, { "Content-Type": contentTypeFor(assetPath) });
      res.end(readFileSync(assetPath));
      return;
    }

    res.writeHead(404);
    res.end("not found");
  });

  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const address = server.address();
  return { server, baseUrl: `http://127.0.0.1:${address.port}` };
}

async function launchChrome(profileDir) {
  const port = 9222 + Math.floor(Math.random() * 400);
  const proc = spawn(
    CHROME_PATH,
    [
      "--headless=new",
      "--disable-gpu",
      "--hide-scrollbars",
      "--no-first-run",
      "--no-default-browser-check",
      `--user-data-dir=${profileDir}`,
      `--remote-debugging-port=${port}`,
      `--window-size=${LOGICAL_WIDTH},${LOGICAL_HEIGHT}`,
      "about:blank",
    ],
    { stdio: "ignore" },
  );

  let wsUrl = null;
  for (let attempt = 0; attempt < 60; attempt += 1) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json/list`);
      const targets = await response.json();
      const page = targets.find((t) => t.type === "page" && t.webSocketDebuggerUrl);
      if (page) {
        wsUrl = page.webSocketDebuggerUrl;
        break;
      }
    } catch {
      // Chrome is still starting.
    }
    await new Promise((resolve) => setTimeout(resolve, 120));
  }
  if (!wsUrl) {
    proc.kill("SIGKILL");
    throw new Error("Could not connect to headless Chrome CDP");
  }

  const ws = new WebSocket(wsUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener("open", resolve, { once: true });
    ws.addEventListener("error", reject, { once: true });
  });

  let seq = 1;
  const pending = new Map();
  ws.addEventListener("message", (event) => {
    const msg = JSON.parse(String(event.data));
    if (msg.id && pending.has(msg.id)) {
      const { resolve, reject } = pending.get(msg.id);
      pending.delete(msg.id);
      if (msg.error) reject(new Error(msg.error.message));
      else resolve(msg.result);
    }
  });

  const cdp = (method, params = {}) =>
    new Promise((resolve, reject) => {
      const id = seq++;
      pending.set(id, { resolve, reject });
      ws.send(JSON.stringify({ id, method, params }));
    });

  await cdp("Page.enable");
  await cdp("Emulation.setDeviceMetricsOverride", {
    width: LOGICAL_WIDTH,
    height: LOGICAL_HEIGHT,
    deviceScaleFactor: SCALE,
    mobile: false,
  });

  return {
    cdp,
    async close() {
      ws.close();
      await new Promise((resolve) => {
        proc.once("exit", resolve);
        proc.kill("SIGTERM");
        setTimeout(() => {
          proc.kill("SIGKILL");
          resolve();
        }, 1200);
      });
    },
  };
}

async function capturePage(cdp, url, destPath) {
  await cdp("Page.navigate", { url });
  for (let attempt = 0; attempt < 80; attempt += 1) {
    const res = await cdp("Runtime.evaluate", {
      expression: "Boolean(window.__SHOT_READY__)",
      returnByValue: true,
    });
    if (res?.result?.value === true) break;
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
  await new Promise((resolve) => setTimeout(resolve, 80));

  const { data } = await cdp("Page.captureScreenshot", {
    format: "png",
    fromSurface: true,
  });
  writeFileSync(destPath, Buffer.from(data, "base64"));

  try {
    execFileSync(
      "pngquant",
      ["--force", "--quality=82-98", "--speed=2", "--output", destPath, destPath],
      { stdio: "ignore" },
    );
  } catch {
    // Keep lossless PNG when pngquant is not installed.
  }
}

async function main() {
  mkdirSync(TEMP_DIR, { recursive: true });
  const tuiFramesPath = path.join(TEMP_DIR, "tui-frames.json");
  const chromeProfile = path.join(TEMP_DIR, `chrome-profile-${Date.now()}`);

  console.log("1/4 Building desktop GUI frontend...");
  run("npm", ["run", "build"], { cwd: GUI_UI_DIR });

  console.log("2/4 Exporting real ratatui TUI frames...");
  run(
    "cargo",
    [
      "test",
      "-p",
      "chipacabra-cli",
      "export_tui_screenshot_frames",
      "--",
      "--ignored",
      "--nocapture",
    ],
    {
      cwd: ROOT,
      env: { ...process.env, TUI_SCREENSHOT_OUT: tuiFramesPath },
    },
  );
  const tuiFrames = JSON.parse(readFileSync(tuiFramesPath, "utf8"));
  const mockData = createDemoMockData(TEMP_DIR);

  console.log("3/4 Rendering GUI and TUI screenshots in headless Chrome...");
  const { server, baseUrl } = await startAssetServer(tuiFrames, mockData);
  const browser = await launchChrome(chromeProfile);

  try {
    for (const lang of LOCALES) {
      const langDir = path.join(OUT_ROOT, lang);
      mkdirSync(langDir, { recursive: true });

      for (const shot of GUI_SHOTS) {
        const dest = path.join(langDir, `${shot.name}.png`);
        const url = `${baseUrl}/gui?lang=${lang}&theme=${shot.theme}&view=${shot.view}`;
        await capturePage(browser.cdp, url, dest);
        console.log(`  wrote ${path.relative(ROOT, dest)}`);
      }

      for (const shot of TUI_SHOTS) {
        const dest = path.join(langDir, `${shot.name}.png`);
        const url = `${baseUrl}/tui?lang=${lang}&shot=${shot.name}&theme=${shot.theme}`;
        await capturePage(browser.cdp, url, dest);
        console.log(`  wrote ${path.relative(ROOT, dest)}`);
      }
    }
  } finally {
    await browser.close();
    server.close();
    try {
      rmSync(chromeProfile, { recursive: true, force: true });
    } catch {
      // Ignore transient lock files in the temporary Chrome profile.
    }
  }

  console.log("4/4 Done.");
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
