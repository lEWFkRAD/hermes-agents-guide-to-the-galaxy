import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";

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

test("POST /api/send with stream=ndjson streams real upstream SSE deltas and strips You wrote echo", async () => {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), "hermes-paper-stream-"));
  const hermesHome = path.join(root, "hermes");
  await fs.mkdir(hermesHome, { recursive: true });
  let upstreamReq = null;
  const mockUpstream = http.createServer(async (req, res) => {
    let raw = "";
    for await (const c of req) raw += c;
    upstreamReq = JSON.parse(raw || "{}");
    res.writeHead(200, { "content-type": "text/event-stream; charset=utf-8" });
    const sendSse = (obj, eventName = "") => {
      if (eventName) res.write(`event: ${eventName}\n`);
      res.write(`data: ${typeof obj === "string" ? obj : JSON.stringify(obj)}\n\n`);
    };
    sendSse({ choices: [{ delta: { reasoning_content: "Thinking..." } }] });
    sendSse({ tool: "web_search", status: "running" }, "hermes.tool.progress");
    sendSse({ choices: [{ delta: { content: "You wrote: \"hang man\"\n" } }] });
    sendSse({ choices: [{ delta: { content: "Hangman. " } }] });
    sendSse({ choices: [{ delta: { content: "First guess: **A**." } }] });
    sendSse("[DONE]");
    res.end();
  });

  let bridge = null;
  try {
    const upstreamPort = await listen(mockUpstream);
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
      DIARY_REMOTE_KEY: "test-stream-key",
      DIARY_USE_DIRECT_HERMES: "1",
      HERMES_DIRECT_API: "1",
      HERMES_ENDPOINT: `http://127.0.0.1:${upstreamPort}/v1/chat/completions`,
      DIARY_TEXT_MODEL: "test-model",
      DIARY_DIRECT_OCR_ENDPOINT: "",
      DIARY_TESSERACT_OCR_URL: ""
    });

    const resp = await fetch(`http://127.0.0.1:${bridge.port}/api/send`, {
      method: "POST",
      headers: {
        "content-type": "application/json",
        "x-diary-remote-key": "test-stream-key"
      },
      body: JSON.stringify({
        source: "paper",
        stream: "ndjson",
        text: "hang man"
      })
    });
    assert.equal(resp.status, 200);
    assert.match(resp.headers.get("content-type") || "", /application\/x-ndjson/i);

    const lines = (await resp.text())
      .split("\n")
      .map(s => s.trim())
      .filter(Boolean)
      .map(s => JSON.parse(s));

    assert.equal(upstreamReq?.stream, true);

    assert.equal(lines[0].type, "meta");
    assert.ok(lines.some(e => e.type === "status" && /web_search/i.test(e.text)));
    const deltas = lines.filter(e => e.type === "delta").map(e => e.text);
    assert.ok(deltas.length >= 2, `expected multiple live deltas, got ${deltas.length}`);
    const joined = deltas.join("");
    assert.equal(joined, "Hangman. First guess: **A**.");
    assert.ok(!joined.toLowerCase().includes("you wrote"));

    const done = lines.find(e => e.type === "done");
    assert.ok(done?.ok);
    assert.equal(done.text, "Hangman. First guess: **A**.");
  } finally {
    if (bridge) await bridge.stop();
    await closeServer(mockUpstream);
    await fs.rm(root, { recursive: true, force: true });
  }
});

test("POST /api/send with stream=ndjson falls back cleanly when upstream returns plain JSON", async () => {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), "hermes-paper-jsonfb-"));
  const hermesHome = path.join(root, "hermes");
  await fs.mkdir(hermesHome, { recursive: true });
  const mockUpstream = http.createServer(async (req, res) => {
    for await (const _ of req) { /* drain */ }
    res.writeHead(200, { "content-type": "application/json" });
    res.end(JSON.stringify({
      choices: [{ message: { content: "Plain **JSON** fallback works." } }]
    }));
  });

  let bridge = null;
  try {
    const upstreamPort = await listen(mockUpstream);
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
      DIARY_REMOTE_KEY: "test-stream-key",
      DIARY_USE_DIRECT_HERMES: "1",
      HERMES_DIRECT_API: "1",
      HERMES_ENDPOINT: `http://127.0.0.1:${upstreamPort}/v1/chat/completions`,
      DIARY_TEXT_MODEL: "test-model",
      DIARY_DIRECT_OCR_ENDPOINT: "",
      DIARY_TESSERACT_OCR_URL: ""
    });

    const resp = await fetch(`http://127.0.0.1:${bridge.port}/api/send`, {
      method: "POST",
      headers: {
        "content-type": "application/json",
        "x-diary-remote-key": "test-stream-key"
      },
      body: JSON.stringify({
        source: "paper",
        stream: "ndjson",
        text: "ping"
      })
    });
    assert.equal(resp.status, 200);
    const lines = (await resp.text())
      .split("\n")
      .map(s => s.trim())
      .filter(Boolean)
      .map(s => JSON.parse(s));
    const done = lines.find(e => e.type === "done");
    assert.ok(done?.ok);
    assert.equal(done.text, "Plain **JSON** fallback works.");
  } finally {
    if (bridge) await bridge.stop();
    await closeServer(mockUpstream);
    await fs.rm(root, { recursive: true, force: true });
  }
});

test("POST /api/send with stream=ndjson hides raw ```html blocks mid-stream and emits HTML status", async () => {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), "hermes-paper-html-"));
  const hermesHome = path.join(root, "hermes");
  await fs.mkdir(hermesHome, { recursive: true });
  const mockUpstream = http.createServer(async (req, res) => {
    for await (const _ of req) { /* drain */ }
    res.writeHead(200, { "content-type": "text/event-stream; charset=utf-8" });
    const sendSse = (obj) => res.write(`data: ${typeof obj === "string" ? obj : JSON.stringify(obj)}\n\n`);
    sendSse({ choices: [{ delta: { content: "Here is your card:\n" } }] });
    sendSse({ choices: [{ delta: { content: "```html\n<!doctype html><html><head><title>Test Card</title></head><body><h1>Hello</h1></body></html>\n```\n" } }] });
    sendSse({ choices: [{ delta: { content: "Circle anything to revise." } }] });
    sendSse("[DONE]");
    res.end();
  });

  let bridge = null;
  try {
    const upstreamPort = await listen(mockUpstream);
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
      DIARY_REMOTE_KEY: "test-stream-key",
      DIARY_USE_DIRECT_HERMES: "1",
      HERMES_DIRECT_API: "1",
      HERMES_ENDPOINT: `http://127.0.0.1:${upstreamPort}/v1/chat/completions`,
      DIARY_TEXT_MODEL: "test-model",
      DIARY_DIRECT_OCR_ENDPOINT: "",
      DIARY_TESSERACT_OCR_URL: ""
    });

    const resp = await fetch(`http://127.0.0.1:${bridge.port}/api/send`, {
      method: "POST",
      headers: {
        "content-type": "application/json",
        "x-diary-remote-key": "test-stream-key"
      },
      body: JSON.stringify({
        source: "paper",
        stream: "ndjson",
        text: "build an html card"
      })
    });
    assert.equal(resp.status, 200);
    const lines = (await resp.text())
      .split("\n")
      .map(s => s.trim())
      .filter(Boolean)
      .map(s => JSON.parse(s));

    const streamed = lines.filter(e => e.type === "delta").map(e => e.text).join("");
    assert.ok(streamed.includes("Here is your card:"));
    assert.ok(streamed.includes("Circle anything to revise."));
    assert.ok(!streamed.includes("<!doctype html"), `raw HTML leaked into live deltas: ${streamed}`);
    assert.ok(lines.some(e => e.type === "status" && /Building HTML visual/i.test(e.text)));
  } finally {
    if (bridge) await bridge.stop();
    await closeServer(mockUpstream);
    await fs.rm(root, { recursive: true, force: true });
  }
});
