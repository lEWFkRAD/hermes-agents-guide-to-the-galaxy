import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";
import { createRemoteDesktopController, normalizeDesktopKey } from "../lib/remote-desktop.mjs";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "..");

function listen(server) {
  return new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => resolve(server.address().port));
  });
}

function closeServer(server) {
  return new Promise(resolve => server.close(() => resolve()));
}

async function startBridge(env) {
  const child = spawn(process.execPath, [path.join(repoRoot, "server.mjs")], {
    cwd: repoRoot,
    env: { ...process.env, ...env },
    stdio: ["ignore", "pipe", "pipe"]
  });
  let output = "";
  const ready = new Promise((resolve, reject) => {
    const onData = chunk => {
      output += chunk.toString();
      const match = output.match(/http:\/\/127\.0\.0\.1:(\d+)/);
      if (match) resolve(Number(match[1]));
    };
    child.stdout.on("data", onData);
    child.stderr.on("data", onData);
    child.once("exit", code => reject(new Error(`server exited (${code}): ${output}`)));
  });
  const port = await ready;
  return {
    port,
    async stop() {
      if (child.exitCode !== null) return;
      child.kill("SIGTERM");
      await new Promise(resolve => child.once("exit", resolve));
    }
  };
}

test("normalizeDesktopKey allows safe keys and rejects arbitrary shell strings", () => {
  assert.equal(normalizeDesktopKey("Return")?.x11, "Return");
  assert.equal(normalizeDesktopKey("ctrl+c")?.x11, "ctrl+c");
  assert.equal(normalizeDesktopKey("alt+tab")?.win, "%{TAB}");
  assert.equal(normalizeDesktopKey("rm -rf /"), null);
  assert.equal(normalizeDesktopKey(""), null);
});

test("createRemoteDesktopController discovers configured PCs and proxies remote frame + input", async () => {
  const root = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), "hermes-rdp-test-")));
  const hermesHome = path.join(root, "hermes");
  const dataDir = path.join(root, "data");
  await fs.mkdir(hermesHome, { recursive: true });
  await fs.mkdir(dataDir, { recursive: true });

  const fakePng = Buffer.from(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==",
    "base64"
  );
  const receivedInputs = [];
  const mockRemotePc = http.createServer(async (req, res) => {
    assert.equal(req.headers["x-diary-remote-key"], "pc-secret-key");
    if (req.url.startsWith("/api/desktop/frame")) {
      res.writeHead(200, {
        "content-type": "image/png",
        "x-desktop-width": "2560",
        "x-desktop-height": "1440"
      });
      res.end(fakePng);
      return;
    }
    if (req.url === "/api/desktop/input") {
      const chunks = [];
      for await (const c of req) chunks.push(c);
      receivedInputs.push(JSON.parse(Buffer.concat(chunks).toString("utf8")));
      res.writeHead(200, { "content-type": "application/json" });
      res.end(JSON.stringify({ ok: true, action: "click", px: 1280, py: 720 }));
      return;
    }
    res.writeHead(404).end();
  });

  try {
    const port = await listen(mockRemotePc);
    await fs.writeFile(
      path.join(hermesHome, "notebook-desktop-hosts.json"),
      JSON.stringify({
        hosts: [{
          id: "workstation",
          label: "Windows Workstation",
          platform: "win32",
          baseUrl: `http://127.0.0.1:${port}`,
          remoteKey: "pc-secret-key"
        }]
      })
    );

    const ctrl = createRemoteDesktopController({ dataDir, hermesHome, localLabel: "Linux Host" });
    const hosts = ctrl.listHosts();
    assert.equal(hosts.length, 2);
    assert.equal(hosts[0].id, "local");
    assert.equal(hosts[1].id, "workstation");
    assert.equal(hosts[1].label, "Windows Workstation");

    const frame = await ctrl.captureFrame({ host: "workstation", width: 1200, height: 1400 });
    assert.equal(frame.screenWidth, 2560);
    assert.equal(frame.screenHeight, 1440);
    assert.deepEqual(frame.buffer, fakePng);

    const inputRes = await ctrl.sendInput({ host: "workstation", action: "click", x: 0.5, y: 0.5 });
    assert.equal(inputRes.ok, true);
    assert.equal(inputRes.host, "workstation");
    assert.equal(receivedInputs.length, 1);
    assert.equal(receivedInputs[0].action, "click");
    assert.equal(receivedInputs[0].x, 0.5);
  } finally {
    await closeServer(mockRemotePc);
    await fs.rm(root, { recursive: true, force: true });
  }
});

test("POST /api/live-page/url captures a live web page with origin metadata", async () => {
  const root = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), "hermes-webpage-e2e-")));
  const hermesHome = path.join(root, "hermes");
  const dataDir = path.join(hermesHome, "notebook", "data");
  await fs.mkdir(dataDir, { recursive: true });

  const mockWebSite = http.createServer((_req, res) => {
    res.writeHead(200, { "content-type": "text/html; charset=utf-8" });
    res.end("<!doctype html><html><head><title>Kindle Web Test</title></head><body><h1>Quarterly Notes</h1><p>Hello from a live web page!</p></body></html>");
  });

  let bridge = null;
  try {
    const webPort = await listen(mockWebSite);
    const targetUrl = `http://127.0.0.1:${webPort}/notes`;
    bridge = await startBridge({
      HERMES_HOME: hermesHome,
      HERMES_PROFILE_NAME: "",
      HERMES_CONFIG: "",
      LOCALAPPDATA: path.join(root, "local-app-data"),
      DIARY_DATA_DIR: "",
      DIARY_BACKUP_DIR: "",
      DIARY_DEV_ALLOW_PROFILE_PATH_OVERRIDE: "",
      DIARY_HOST: "127.0.0.1",
      DIARY_PORT: "0",
      DIARY_AUTH_TOKEN: "local-secret",
      DIARY_REMOTE_KEY: "remote-secret"
    });
    const writeToken = (await fs.readFile(path.join(dataDir, "live-page-write.token"), "utf8")).trim();
    const base = `http://127.0.0.1:${bridge.port}`;

    const res = await fetch(`${base}/api/live-page/url`, {
      method: "POST",
      headers: {
        "content-type": "application/json",
        "x-diary-live-write": writeToken
      },
      body: JSON.stringify({
        url: targetUrl,
        mode: "reader",
        source: "modesty",
        sessionId: "modesty-web-sess-99",
        sessionTitle: "Research Chat"
      })
    });
    assert.equal(res.status, 200);
    const json = await res.json();
    assert.equal(json.ok, true);
    assert.equal(json.mode, "reader");
    assert.equal(json.page.title, "Kindle Web Test");
    assert.equal(json.page.sourceUrl, targetUrl);
    assert.deepEqual(json.page.origin, {
      source: "modesty",
      sessionId: "modesty-web-sess-99",
      sessionTitle: "Research Chat"
    });

    const contentRes = await fetch(`${base}/api/live-page/content`, {
      headers: { "x-diary-remote-key": "remote-secret" }
    });
    const html = await contentRes.text();
    assert.match(html, /Quarterly Notes/);
    assert.match(html, /Hello from a live web page!/);

    // Also verify /api/desktop/hosts works on the bridge
    const hostsRes = await fetch(`${base}/api/desktop/hosts`, {
      headers: { "x-diary-remote-key": "remote-secret" }
    });
    assert.equal(hostsRes.status, 200);
    const hostsJson = await hostsRes.json();
    assert.equal(hostsJson.ok, true);
    assert.ok(hostsJson.hosts.some(h => h.id === "local"));
  } finally {
    if (bridge) await bridge.stop();
    await closeServer(mockWebSite);
    await fs.rm(root, { recursive: true, force: true });
  }
});
