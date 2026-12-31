// Speaks to the story-writing MCP server (Novel-OS) over stdio.
//
// The server is started when it is first needed and stops after a quiet while. Calls go one after
// another down one pipe and are told apart by their number.
import { spawn } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

const SCRIPT = path.join(path.dirname(fileURLToPath(import.meta.url)), "..", "scripts", "story_mcp.py");
const CALL_MS = 20_000;
const QUIET_MS = 15 * 60 * 1000;

function problem(message, cause) {
  return Object.assign(new Error(message, { cause }), { status: 503 });
}

/** What a tool gave back, out of the wrapping MCP puts around it. */
export function toolAnswer(result) {
  const text = (result?.content || []).map(part => part.text || "").join("\n");
  if (result?.isError) throw Object.assign(new Error(text.replace(/^Error executing tool \w+: /, "") || "The story library refused"), { status: 502 });
  const made = result?.structuredContent;
  if (made) return "result" in made && Object.keys(made).length === 1 ? made.result : made;
  return text ? JSON.parse(text) : null;
}

/**
 * `home` is the folder with Novel-OS in it (`Novel-OS/` and `.venv/`). `dataDir` sends it to another
 * library, for tests.
 */
export function createNovelOs({ home, dataDir = "", log = () => {}, start = spawn }) {
  let running = null;
  let quiet = null;

  function stop(reason = "The story library stopped") {
    clearTimeout(quiet);
    const was = running;
    running = null;
    if (!was) return;
    for (const { fail } of was.waiting.values()) fail(problem(reason));
    was.waiting.clear();
    was.child.kill();
  }

  function open() {
    if (!home) throw problem("No story library is set up");
    const child = start(path.join(home, ".venv", "bin", "python"), [SCRIPT], {
      cwd: path.join(home, "Novel-OS"),
      env: { PATH: process.env.PATH, HOME: process.env.HOME, LANG: "C.UTF-8", ...(dataDir ? { NOVEL_OS_DATA_DIR: dataDir } : {}) },
      stdio: ["pipe", "pipe", "pipe"]
    });
    const link = { child, waiting: new Map(), next: 1, last: "" };
    let rest = "";
    child.stdout.setEncoding("utf8");
    child.stdout.on("data", chunk => {
      rest += chunk;
      const lines = rest.split("\n");
      rest = lines.pop();
      for (const line of lines) {
        let message;
        try {
          message = JSON.parse(line);
        } catch {
          continue;
        }
        const call = link.waiting.get(message.id);
        if (!call) continue;
        link.waiting.delete(message.id);
        if (message.error) call.fail(problem(message.error.message));
        else call.done(message.result);
      }
    });
    child.stderr.setEncoding("utf8");
    child.stderr.on("data", chunk => { link.last = (link.last + chunk).slice(-600); });
    child.stdin.on("error", () => {});
    const over = error => {
      if (running !== link) return;
      log({ kind: "story-library-ended", error: String(error?.message || error || "").slice(0, 200), last: link.last.slice(-300) });
      stop("The story library does not answer");
    };
    child.on("error", over);
    child.on("exit", over);
    running = link;
    link.ready = send(link, "initialize", {
      protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "kindle-story-adventure", version: "1" }
    }).then(() => {
      child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", method: "notifications/initialized" })}\n`);
    });
    link.ready.catch(() => {});
    return link;
  }

  function send(link, method, params) {
    const id = link.next++;
    return new Promise((done, fail) => {
      const timer = setTimeout(() => {
        link.waiting.delete(id);
        fail(problem("The story library took too long"));
      }, CALL_MS);
      const end = use => value => { clearTimeout(timer); use(value); };
      link.waiting.set(id, { done: end(done), fail: end(fail) });
      link.child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`);
    });
  }

  /** Calls one tool and gives back its answer. */
  async function call(name, args = {}) {
    clearTimeout(quiet);
    const link = running || open();
    try {
      await link.ready;
      return toolAnswer(await send(link, "tools/call", { name, arguments: args }));
    } finally {
      clearTimeout(quiet);
      quiet = setTimeout(() => stop(), QUIET_MS);
      quiet.unref?.();
    }
  }

  return { call, stop };
}
