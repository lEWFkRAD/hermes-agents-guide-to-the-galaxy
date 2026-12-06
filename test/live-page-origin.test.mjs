import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";
import { LivePageStore } from "../lib/live-page.mjs";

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

test("LivePageStore persists origin metadata and preserves it when requested", async () => {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), "hermes-live-origin-"));
  try {
    const store = new LivePageStore(root);
    await store.init();
    const first = await store.replace({
      html: "<!doctype html><html><head><title>Pot Roast</title></head><body><h1>Step 1</h1></body></html>",
      source: "modesty",
      sessionId: "sess-abc-123",
      sessionTitle: "Dinner Plan"
    });
    assert.deepEqual(first.origin, {
      source: "modesty",
      sessionId: "sess-abc-123",
      sessionTitle: "Dinner Plan"
    });

    const evolved = await store.commitPrepared(
      store.prepare(
        { html: "<!doctype html><html><head><title>Pot Roast</title></head><body><h1>Step 2</h1></body></html>" },
        { preserveOrigin: true }
      )
    );
    assert.deepEqual(evolved.origin, first.origin);
    assert.notEqual(evolved.revision, first.revision);

    const reopened = new LivePageStore(root);
    await reopened.init();
    assert.deepEqual(reopened.metadata().origin, first.origin);

    const cleared = await reopened.replace({
      html: "<!doctype html><html><head><title>Fresh</title></head><body><p>New</p></body></html>"
    });
    assert.equal(cleared.origin, undefined);
  } finally {
    await fs.rm(root, { recursive: true, force: true });
  }
});

test("POST /api/send routes marked-up Live Page back to originating fleet host and raw sessionId", async () => {
  const root = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), "hermes-origin-e2e-")));
  const hermesHome = path.join(root, "hermes-home");
  const dataDir = path.join(hermesHome, "notebook", "data");
  await fs.mkdir(dataDir, { recursive: true });
  const fleetFile = path.join(hermesHome, "notebook-fleet.json");
  const captured = [];

  const mockModesty = http.createServer(async (req, res) => {
    const chunks = [];
    for await (const c of req) chunks.push(c);
    const body = JSON.parse(Buffer.concat(chunks).toString("utf8"));
    captured.push({
      url: req.url,
      headers: req.headers,
      body
    });
    res.writeHead(200, { "content-type": "application/json" });
    res.end(JSON.stringify({
      id: "chatcmpl-test",
      object: "chat.completion",
      choices: [{
        index: 0,
        message: {
          role: "assistant",
          content: "Got your markup on the pot roast page!\n```html\n<!doctype html><html><head><title>Pot Roast v2</title></head><body><h1>Updated</h1></body></html>\n```"
        },
        finish_reason: "stop"
      }]
    }));
  });

  let bridge = null;
  try {
    const modestyPort = await listen(mockModesty);
    await fs.writeFile(fleetFile, JSON.stringify({
      hosts: [{
        id: "modesty",
        label: "Modesty",
        machine: "Test",
        baseUrl: `http://127.0.0.1:${modestyPort}`,
        model: "inkling2-mini",
        token: "local",
        isLocal: false
      }]
    }));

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
      DIARY_REMOTE_KEY: "remote-secret",
      HERMES_DIRECT_API: "1",
      HERMES_ENDPOINT: "http://127.0.0.1:1/unused"
    });

    const writeToken = (await fs.readFile(path.join(dataDir, "live-page-write.token"), "utf8")).trim();
    const base = `http://127.0.0.1:${bridge.port}`;
    const pubRes = await fetch(`${base}/api/live-page`, {
      method: "PUT",
      headers: {
        "content-type": "application/json",
        "x-diary-live-write": writeToken
      },
      body: JSON.stringify({
        html: "<!doctype html><html><head><title>Pot Roast</title></head><body><h1>Original</h1></body></html>",
        source: "modesty",
        sessionId: "modesty-real-uuid-42",
        sessionTitle: "Pot Roast Notes"
      })
    });
    assert.equal(pubRes.status, 200);
    const pubJson = await pubRes.json();
    assert.deepEqual(pubJson.page.origin, {
      source: "modesty",
      sessionId: "modesty-real-uuid-42",
      sessionTitle: "Pot Roast Notes"
    });

    const tinyPng = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    const sendRes = await fetch(`${base}/api/send`, {
      method: "POST",
      headers: {
        "content-type": "application/json",
        "x-diary-remote-key": "remote-secret"
      },
      body: JSON.stringify({
        source: "live-page",
        intent: "page-reply",
        livePageRevision: pubJson.page.revision,
        text: "Add garlic to step 2",
        imageDataUrl: tinyPng
      })
    });
    assert.equal(sendRes.status, 200);
    const sendJson = await sendRes.json();
    assert.equal(sendJson.ok, true);
    assert.equal(sendJson.agentHost, "modesty");
    assert.equal(sendJson.pageChanged, true);
    assert.deepEqual(sendJson.routedOrigin, {
      source: "modesty",
      sessionId: "modesty-real-uuid-42",
      sessionTitle: "Pot Roast Notes"
    });

    assert.equal(captured.length, 1);
    assert.equal(captured[0].headers["x-modesty-session-id"], "modesty-real-uuid-42");
    assert.equal(captured[0].headers["x-hermes-session-key"], "modesty-real-uuid-42");
    const lastUser = captured[0].body.messages.at(-1);
    assert.ok(Array.isArray(lastUser.content));
    assert.ok(lastUser.content.some(p => p.type === "image_url" && p.image_url?.url === tinyPng));

    const metaRes = await fetch(`${base}/api/live-page`, {
      headers: { "x-diary-remote-key": "remote-secret" }
    });
    const metaJson = await metaRes.json();
    assert.equal(metaJson.page.title, "Pot Roast v2");
    assert.deepEqual(metaJson.page.origin, {
      source: "modesty",
      sessionId: "modesty-real-uuid-42",
      sessionTitle: "Pot Roast Notes"
    });
  } finally {
    if (bridge) await bridge.stop();
    await closeServer(mockModesty);
    await fs.rm(root, { recursive: true, force: true });
  }
});

test("POST /api/send pins personal scope and journal persona headers for mental-health journal entries", async () => {
  const root = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), "hermes-journal-e2e-")));
  const hermesHome = path.join(root, "hermes-home");
  const dataDir = path.join(hermesHome, "notebook", "data");
  await fs.mkdir(dataDir, { recursive: true });
  const captured = [];

  const mockModesty = http.createServer(async (req, res) => {
    const chunks = [];
    for await (const c of req) chunks.push(c);
    const body = JSON.parse(Buffer.concat(chunks).toString("utf8"));
    captured.push({ headers: req.headers, body });
    res.writeHead(200, { "content-type": "application/json" });
    res.end(JSON.stringify({
      id: "chatcmpl-journal-1",
      object: "chat.completion",
      choices: [{
        index: 0,
        message: { role: "assistant", content: "That sounds like a heavy afternoon. What felt most draining?" },
        finish_reason: "stop"
      }]
    }));
  });

  let bridge = null;
  try {
    const modestyPort = await listen(mockModesty);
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
      DIARY_REMOTE_KEY: "remote-secret",
      DIARY_USE_DIRECT_HERMES: "1",
      HERMES_ENDPOINT: `http://127.0.0.1:${modestyPort}/v1/chat/completions`
    });

    const base = `http://127.0.0.1:${bridge.port}`;
    const send1 = await fetch(`${base}/api/send`, {
      method: "POST",
      headers: {
        "content-type": "application/json",
        "x-diary-remote-key": "remote-secret"
      },
      body: JSON.stringify({
        text: "#journal Felt stretched thin today, mood 2/5, slept 5h."
      })
    });
    assert.equal(send1.status, 200);
    const json1 = await send1.json();
    assert.equal(json1.ok, true);
    assert.equal(captured.length, 1);
    assert.equal(captured[0].headers["x-modesty-scope"], "personal");
    assert.equal(captured[0].headers["x-modesty-persona"], "journal");
    assert.match(captured[0].headers["x-hermes-session-key"], /^kindle-journal-/);

    // Follow-up turn on the same session stays sticky in journal mode even without #journal tag
    const send2 = await fetch(`${base}/api/send`, {
      method: "POST",
      headers: {
        "content-type": "application/json",
        "x-diary-remote-key": "remote-secret"
      },
      body: JSON.stringify({
        sessionId: json1.sessionId,
        text: "Mostly back-to-back calls with no break."
      })
    });
    assert.equal(send2.status, 200);
    assert.equal(captured.length, 2);
    assert.equal(captured[1].headers["x-modesty-scope"], "personal");
    assert.equal(captured[1].headers["x-modesty-persona"], "journal");
    assert.equal(captured[1].headers["x-hermes-session-key"], captured[0].headers["x-hermes-session-key"]);
  } finally {
    if (bridge) await bridge.stop();
    await closeServer(mockModesty);
    await fs.rm(root, { recursive: true, force: true });
  }
});
