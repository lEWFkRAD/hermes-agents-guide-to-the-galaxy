import { execFile } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import fsp from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);

const ALLOWED_KEYS = new Map([
  ["return", { x11: "Return", win: "{ENTER}", mac: "return" }],
  ["enter", { x11: "Return", win: "{ENTER}", mac: "return" }],
  ["escape", { x11: "Escape", win: "{ESC}", mac: "escape" }],
  ["esc", { x11: "Escape", win: "{ESC}", mac: "escape" }],
  ["tab", { x11: "Tab", win: "{TAB}", mac: "tab" }],
  ["backspace", { x11: "BackSpace", win: "{BACKSPACE}", mac: "delete" }],
  ["delete", { x11: "Delete", win: "{DELETE}", mac: "forward delete" }],
  ["space", { x11: "space", win: " ", mac: "space" }],
  ["up", { x11: "Up", win: "{UP}", mac: "up arrow" }],
  ["down", { x11: "Down", win: "{DOWN}", mac: "down arrow" }],
  ["left", { x11: "Left", win: "{LEFT}", mac: "left arrow" }],
  ["right", { x11: "Right", win: "{RIGHT}", mac: "right arrow" }],
  ["home", { x11: "Home", win: "{HOME}", mac: "home" }],
  ["end", { x11: "End", win: "{END}", mac: "end" }],
  ["page_up", { x11: "Page_Up", win: "{PGUP}", mac: "page up" }],
  ["page_down", { x11: "Page_Down", win: "{PGDN}", mac: "page down" }],
  ["ctrl+c", { x11: "ctrl+c", win: "^c", mac: "cmd+c" }],
  ["ctrl+v", { x11: "ctrl+v", win: "^v", mac: "cmd+v" }],
  ["ctrl+x", { x11: "ctrl+x", win: "^x", mac: "cmd+x" }],
  ["ctrl+z", { x11: "ctrl+z", win: "^z", mac: "cmd+z" }],
  ["ctrl+a", { x11: "ctrl+a", win: "^a", mac: "cmd+a" }],
  ["ctrl+s", { x11: "ctrl+s", win: "^s", mac: "cmd+s" }],
  ["ctrl+w", { x11: "ctrl+w", win: "^w", mac: "cmd+w" }],
  ["ctrl+t", { x11: "ctrl+t", win: "^t", mac: "cmd+t" }],
  ["ctrl+l", { x11: "ctrl+l", win: "^l", mac: "cmd+l" }],
  ["alt+tab", { x11: "alt+Tab", win: "%{TAB}", mac: "cmd+tab" }],
  ["alt+f4", { x11: "alt+F4", win: "%{F4}", mac: "cmd+q" }],
  ["super", { x11: "Super_L", win: "^{ESC}", mac: "cmd+space" }]
]);

function clampInt(val, fallback, min, max) {
  const n = Number(val);
  if (!Number.isFinite(n)) return fallback;
  return Math.max(min, Math.min(max, Math.round(n)));
}

function clampNorm(val) {
  const n = Number(val);
  if (!Number.isFinite(n)) return null;
  return Math.max(0, Math.min(1, n));
}

function detectX11Env() {
  const env = { ...process.env };
  if (!env.DISPLAY) {
    try {
      const entries = fs.readdirSync("/tmp/.X11-unix")
        .filter(n => /^X\d+$/.test(n))
        .map(n => Number(n.slice(1)))
        .sort((a, b) => a - b);
      if (entries.length > 0) env.DISPLAY = `:${entries[0]}`;
    } catch {
      /* fallback below */
    }
    if (!env.DISPLAY) env.DISPLAY = ":0";
  }
  if (!env.XAUTHORITY) {
    const uid = typeof process.getuid === "function" ? process.getuid() : 1000;
    const candidates = [
      `/run/user/${uid}/gdm/Xauthority`,
      path.join(os.homedir(), ".Xauthority")
    ];
    for (const c of candidates) {
      if (fs.existsSync(c)) {
        env.XAUTHORITY = c;
        break;
      }
    }
  }
  return env;
}

export function normalizeDesktopKey(rawKey) {
  const k = String(rawKey || "").trim().toLowerCase();
  return ALLOWED_KEYS.get(k) || null;
}

export function createRemoteDesktopController({ dataDir, hermesHome = "", localLabel = "" } = {}) {
  const cacheDir = path.join(dataDir, "desktop-cache");
  let cachedGeom = { width: 1920, height: 1080, at: 0 };

  function defaultLocalLabel() {
    if (localLabel && localLabel.trim()) return localLabel.trim();
    if (process.env.DIARY_DESKTOP_LABEL && process.env.DIARY_DESKTOP_LABEL.trim()) {
      return process.env.DIARY_DESKTOP_LABEL.trim();
    }
    return os.hostname() || "This PC";
  }

  function loadConfiguredHosts() {
    const hosts = [
      {
        id: "local",
        label: defaultLocalLabel(),
        platform: process.platform,
        isLocal: true,
        baseUrl: "",
        remoteKey: ""
      }
    ];
    const seen = new Set(["local"]);
    const candidateFiles = [];
    if (hermesHome) {
      candidateFiles.push(path.join(hermesHome, "notebook-desktop-hosts.json"));
      candidateFiles.push(path.join(hermesHome, "notebook-fleet.json"));
    }
    candidateFiles.push(path.join(dataDir, "desktop-hosts.json"));

    for (const filePath of candidateFiles) {
      if (!filePath || !fs.existsSync(filePath)) continue;
      try {
        const parsed = JSON.parse(fs.readFileSync(filePath, "utf8"));
        const list = Array.isArray(parsed) ? parsed : (Array.isArray(parsed?.hosts) ? parsed.hosts : []);
        for (const item of list) {
          if (!item || typeof item !== "object") continue;
          const id = String(item.id || "").trim().toLowerCase().replace(/[^a-z0-9._-]/g, "");
          const baseUrl = String(item.desktopUrl || item.baseUrl || "").trim().replace(/\/+$/, "");
          // Skip notebook-fleet.json entries that don't explicitly define desktopUrl
          if (filePath.endsWith("notebook-fleet.json") && !item.desktopUrl) continue;
          if (!id || seen.has(id) || !baseUrl) continue;
          seen.add(id);
          hosts.push({
            id,
            label: String(item.label || id).trim().slice(0, 60),
            platform: String(item.platform || "remote").trim(),
            isLocal: false,
            baseUrl,
            remoteKey: String(item.desktopKey || item.remoteKey || item.key || "").trim()
          });
        }
      } catch {
        /* ignore malformed optional desktop host file */
      }
    }
    return hosts;
  }

  function listHosts() {
    return loadConfiguredHosts().map(({ id, label, platform, isLocal }) => ({
      id,
      label,
      platform,
      isLocal
    }));
  }

  function resolveHost(hostId) {
    const clean = String(hostId || "local").trim().toLowerCase();
    const hosts = loadConfiguredHosts();
    return hosts.find(h => h.id === clean) || hosts[0];
  }

  async function detectLinuxScreenGeometry(env) {
    if (Date.now() - cachedGeom.at < 10_000) return cachedGeom;
    try {
      const { stdout } = await execFileAsync("xrandr", ["--current"], { env, timeout: 4000 });
      const current = stdout.match(/current\s+(\d+)\s*x\s*(\d+)/i);
      if (current) {
        cachedGeom = { width: Number(current[1]) || 1920, height: Number(current[2]) || 1080, at: Date.now() };
        return cachedGeom;
      }
      const primary = stdout.match(/(\d{3,4})x(\d{3,4})\+\d+\+\d+/);
      if (primary) {
        cachedGeom = { width: Number(primary[1]) || 1920, height: Number(primary[2]) || 1080, at: Date.now() };
        return cachedGeom;
      }
    } catch {
      /* keep default geometry */
    }
    return cachedGeom;
  }

  async function captureLocalLinux({ width, height }) {
    const env = detectX11Env();
    const geom = await detectLinuxScreenGeometry(env);
    await fsp.mkdir(cacheDir, { recursive: true });
    const id = `${Date.now()}-${crypto.randomBytes(4).toString("hex")}`;
    const rawPng = path.join(cacheDir, `raw-${id}.png`);
    const outPng = path.join(cacheDir, `out-${id}.png`);
    try {
      let captured = false;
      try {
        await execFileAsync("scrot", ["-o", rawPng], { env, timeout: 8000 });
        captured = true;
      } catch {
        /* fallback to ffmpeg x11grab */
      }
      if (!captured) {
        await execFileAsync(
          "ffmpeg",
          [
            "-y", "-loglevel", "error",
            "-f", "x11grab",
            "-video_size", `${geom.width}x${geom.height}`,
            "-i", env.DISPLAY,
            "-frames:v", "1",
            rawPng
          ],
          { env, timeout: 10_000 }
        );
      }

      let buffer;
      try {
        await execFileAsync(
          "ffmpeg",
          [
            "-y", "-loglevel", "error",
            "-i", rawPng,
            "-vf", `scale='min(${width},iw)':'min(${height},ih)':force_original_aspect_ratio=decrease,format=gray,eq=contrast=1.18`,
            outPng
          ],
          { timeout: 10_000 }
        );
        buffer = await fsp.readFile(outPng);
      } catch {
        buffer = await fsp.readFile(rawPng);
      }
      if (!buffer || buffer.length < 32) throw new Error("Empty desktop capture");
      return { buffer, screenWidth: geom.width, screenHeight: geom.height };
    } finally {
      await fsp.rm(rawPng, { force: true }).catch(() => {});
      await fsp.rm(outPng, { force: true }).catch(() => {});
    }
  }

  async function captureLocalWindows({ width, height }) {
    await fsp.mkdir(cacheDir, { recursive: true });
    const id = `${Date.now()}-${crypto.randomBytes(4).toString("hex")}`;
    const outPng = path.join(cacheDir, `win-${id}.png`);
    const ps = [
      "Add-Type -AssemblyName System.Windows.Forms,System.Drawing;",
      "$b = [System.Windows.Forms.SystemInformation]::VirtualScreen;",
      "$bmp = New-Object System.Drawing.Bitmap($b.Width, $b.Height);",
      "$g = [System.Drawing.Graphics]::FromImage($bmp);",
      "$g.CopyFromScreen($b.Left, $b.Top, 0, 0, $bmp.Size);",
      `$scale = [Math]::Min(1.0, [Math]::Min(${width}/$b.Width, ${height}/$b.Height));`,
      "$nw = [Math]::Max(320, [int]($b.Width * $scale));",
      "$nh = [Math]::Max(240, [int]($b.Height * $scale));",
      "$out = New-Object System.Drawing.Bitmap($nw, $nh);",
      "$g2 = [System.Drawing.Graphics]::FromImage($out);",
      "$g2.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic;",
      "$g2.DrawImage($bmp, 0, 0, $nw, $nh);",
      `$out.Save('${outPng.replace(/'/g, "''")}', [System.Drawing.Imaging.ImageFormat]::Png);`,
      "Write-Output \"$($b.Width)x$($b.Height)\";"
    ].join(" ");
    try {
      const { stdout } = await execFileAsync("powershell", ["-NoProfile", "-Command", ps], { timeout: 15_000, windowsHide: true });
      const m = stdout.match(/(\d+)x(\d+)/);
      const sw = m ? Number(m[1]) : 1920;
      const sh = m ? Number(m[2]) : 1080;
      cachedGeom = { width: sw, height: sh, at: Date.now() };
      const buffer = await fsp.readFile(outPng);
      return { buffer, screenWidth: sw, screenHeight: sh };
    } finally {
      await fsp.rm(outPng, { force: true }).catch(() => {});
    }
  }

  async function captureLocalMac({ width }) {
    await fsp.mkdir(cacheDir, { recursive: true });
    const id = `${Date.now()}-${crypto.randomBytes(4).toString("hex")}`;
    const outPng = path.join(cacheDir, `mac-${id}.png`);
    try {
      await execFileAsync("screencapture", ["-x", outPng], { timeout: 10_000 });
      try {
        await execFileAsync("sips", ["-Z", String(width), outPng], { timeout: 8000 });
      } catch {
        /* keep native size */
      }
      const buffer = await fsp.readFile(outPng);
      return { buffer, screenWidth: cachedGeom.width, screenHeight: cachedGeom.height };
    } finally {
      await fsp.rm(outPng, { force: true }).catch(() => {});
    }
  }

  async function captureFrame({ host = "local", width = 1760, height = 1920 } = {}) {
    const resolved = resolveHost(host);
    const w = clampInt(width, 1760, 400, 2400);
    const h = clampInt(height, 1920, 400, 2400);

    if (!resolved.isLocal && resolved.baseUrl) {
      const headers = { accept: "image/png" };
      if (resolved.remoteKey) headers["x-diary-remote-key"] = resolved.remoteKey;
      const resp = await fetch(`${resolved.baseUrl}/api/desktop/frame?w=${w}&h=${h}`, {
        headers,
        signal: AbortSignal.timeout(15_000)
      });
      if (!resp.ok) {
        const msg = (await resp.text().catch(() => "")).slice(0, 200);
        const err = new Error(`${resolved.label}: desktop capture failed (${resp.status})${msg ? `: ${msg}` : ""}`);
        err.status = 502;
        throw err;
      }
      const buffer = Buffer.from(await resp.arrayBuffer());
      return {
        buffer,
        screenWidth: Number(resp.headers.get("x-desktop-width")) || 1920,
        screenHeight: Number(resp.headers.get("x-desktop-height")) || 1080,
        hostId: resolved.id,
        label: resolved.label
      };
    }

    let result;
    if (process.platform === "linux") {
      result = await captureLocalLinux({ width: w, height: h });
    } else if (process.platform === "win32") {
      result = await captureLocalWindows({ width: w, height: h });
    } else if (process.platform === "darwin") {
      result = await captureLocalMac({ width: w, height: h });
    } else {
      const err = new Error(`Unsupported platform for remote desktop: ${process.platform}`);
      err.status = 501;
      throw err;
    }
    return {
      ...result,
      hostId: resolved.id,
      label: resolved.label
    };
  }

  async function sendLocalLinuxInput({ action, x, y, text, key, delta }) {
    const env = detectX11Env();
    const geom = await detectLinuxScreenGeometry(env);
    const nx = clampNorm(x);
    const ny = clampNorm(y);
    const px = nx !== null ? Math.round(nx * (geom.width - 1)) : null;
    const py = ny !== null ? Math.round(ny * (geom.height - 1)) : null;

    if (action === "click" || action === "double_click" || action === "right_click" || action === "move") {
      if (px === null || py === null) {
        const err = new Error("x and y normalized coordinates (0..1) are required");
        err.status = 400;
        throw err;
      }
      const args = ["mousemove", "--sync", String(px), String(py)];
      if (action === "click") args.push("click", "1");
      else if (action === "double_click") args.push("click", "--repeat", "2", "--delay", "80", "1");
      else if (action === "right_click") args.push("click", "3");
      await execFileAsync("xdotool", args, { env, timeout: 6000 });
      return { ok: true, action, px, py };
    }

    if (action === "scroll_up" || action === "scroll_down") {
      const steps = clampInt(delta, 4, 1, 20);
      const btn = action === "scroll_up" ? "4" : "5";
      const args = [];
      if (px !== null && py !== null) args.push("mousemove", "--sync", String(px), String(py));
      args.push("click", "--repeat", String(steps), "--delay", "25", btn);
      await execFileAsync("xdotool", args, { env, timeout: 6000 });
      return { ok: true, action, steps };
    }

    if (action === "type") {
      const clean = String(text || "").slice(0, 500);
      if (!clean) {
        const err = new Error("text is required for type action");
        err.status = 400;
        throw err;
      }
      await execFileAsync("xdotool", ["type", "--clearmodifiers", "--delay", "12", "--", clean], { env, timeout: 12_000 });
      return { ok: true, action, chars: clean.length };
    }

    if (action === "key") {
      const mapped = normalizeDesktopKey(key);
      if (!mapped) {
        const err = new Error(`Unsupported key: ${String(key || "")}`);
        err.status = 400;
        throw err;
      }
      await execFileAsync("xdotool", ["key", "--clearmodifiers", mapped.x11], { env, timeout: 6000 });
      return { ok: true, action, key: mapped.x11 };
    }

    const err = new Error(`Unsupported desktop action: ${action}`);
    err.status = 400;
    throw err;
  }

  async function sendLocalWindowsInput({ action, x, y, text, key, delta }) {
    const nx = clampNorm(x);
    const ny = clampNorm(y);
    const sw = cachedGeom.width || 1920;
    const sh = cachedGeom.height || 1080;
    const px = nx !== null ? Math.round(nx * (sw - 1)) : null;
    const py = ny !== null ? Math.round(ny * (sh - 1)) : null;

    const u32 = `Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y); [DllImport("user32.dll")] public static extern void mouse_event(int f, int dx, int dy, int d, int i);' -Name U32 -Namespace W;`;
    if (action === "click" || action === "double_click" || action === "right_click" || action === "move") {
      if (px === null || py === null) {
        const err = new Error("x and y normalized coordinates (0..1) are required");
        err.status = 400;
        throw err;
      }
      let op = "";
      if (action === "click") op = "[W.U32]::mouse_event(2,0,0,0,0); [W.U32]::mouse_event(4,0,0,0,0);";
      else if (action === "double_click") op = "[W.U32]::mouse_event(2,0,0,0,0); [W.U32]::mouse_event(4,0,0,0,0); Start-Sleep -Milliseconds 70; [W.U32]::mouse_event(2,0,0,0,0); [W.U32]::mouse_event(4,0,0,0,0);";
      else if (action === "right_click") op = "[W.U32]::mouse_event(8,0,0,0,0); [W.U32]::mouse_event(16,0,0,0,0);";
      const ps = `${u32} [W.U32]::SetCursorPos(${px}, ${py}); ${op}`;
      await execFileAsync("powershell", ["-NoProfile", "-Command", ps], { timeout: 8000, windowsHide: true });
      return { ok: true, action, px, py };
    }
    if (action === "scroll_up" || action === "scroll_down") {
      const amt = clampInt(delta, 4, 1, 20) * 120 * (action === "scroll_up" ? 1 : -1);
      const ps = `${u32} [W.U32]::mouse_event(2048,0,0,${amt},0);`;
      await execFileAsync("powershell", ["-NoProfile", "-Command", ps], { timeout: 8000, windowsHide: true });
      return { ok: true, action };
    }
    if (action === "type") {
      const clean = String(text || "").slice(0, 500).replace(/([+^%~(){}\[\]])/g, "{$1}");
      const ps = `Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.SendKeys]::SendWait('${clean.replace(/'/g, "''")}');`;
      await execFileAsync("powershell", ["-NoProfile", "-Command", ps], { timeout: 8000, windowsHide: true });
      return { ok: true, action, chars: String(text || "").length };
    }
    if (action === "key") {
      const mapped = normalizeDesktopKey(key);
      if (!mapped) {
        const err = new Error(`Unsupported key: ${String(key || "")}`);
        err.status = 400;
        throw err;
      }
      const ps = `Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.SendKeys]::SendWait('${mapped.win.replace(/'/g, "''")}');`;
      await execFileAsync("powershell", ["-NoProfile", "-Command", ps], { timeout: 8000, windowsHide: true });
      return { ok: true, action, key: mapped.win };
    }
    const err = new Error(`Unsupported desktop action: ${action}`);
    err.status = 400;
    throw err;
  }

  async function sendInput(payload = {}) {
    const resolved = resolveHost(payload.host);
    const action = String(payload.action || "").trim().toLowerCase();
    if (!action) {
      const err = new Error("action is required");
      err.status = 400;
      throw err;
    }

    if (!resolved.isLocal && resolved.baseUrl) {
      const headers = { "content-type": "application/json", accept: "application/json" };
      if (resolved.remoteKey) headers["x-diary-remote-key"] = resolved.remoteKey;
      const resp = await fetch(`${resolved.baseUrl}/api/desktop/input`, {
        method: "POST",
        headers,
        body: JSON.stringify({ ...payload, host: "local" }),
        signal: AbortSignal.timeout(12_000)
      });
      const json = await resp.json().catch(() => ({ ok: false, error: `HTTP ${resp.status}` }));
      if (!resp.ok || !json.ok) {
        const err = new Error(json.error || `${resolved.label}: input failed (${resp.status})`);
        err.status = 502;
        throw err;
      }
      return { ...json, host: resolved.id, label: resolved.label };
    }

    let out;
    if (process.platform === "linux") {
      out = await sendLocalLinuxInput({ ...payload, action });
    } else if (process.platform === "win32") {
      out = await sendLocalWindowsInput({ ...payload, action });
    } else {
      const err = new Error(`Desktop input not yet supported on ${process.platform}`);
      err.status = 501;
      throw err;
    }
    return { ...out, host: resolved.id, label: resolved.label };
  }

  return { listHosts, resolveHost, captureFrame, sendInput };
}
