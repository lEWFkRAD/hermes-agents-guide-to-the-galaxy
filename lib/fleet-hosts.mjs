import fs from "node:fs";
import os from "node:os";
import path from "node:path";

function normalizeBaseUrl(rawHost, rawPort) {
  const host = String(rawHost || "").trim();
  if (!host) return "";
  if (/^https?:\/\//i.test(host)) {
    const clean = host.replace(/\/+$/, "");
    try {
      const u = new URL(clean);
      if (!u.port && rawPort && String(rawPort).trim()) {
        u.port = String(rawPort).trim();
      }
      return u.toString().replace(/\/+$/, "");
    } catch {
      return clean;
    }
  }
  const port = String(rawPort || "8642").trim();
  return `http://${host}:${port}`;
}

function sanitizePublicMachine(rawMachine, isLocal) {
  const s = String(rawMachine || "").trim();
  const looksSensitive =
    !s
    || /^https?:\/\//i.test(s)
    || s.includes(".")
    || s.includes(":")
    || s.includes("/")
    || /^localhost$/i.test(s);
  if (looksSensitive) {
    return isLocal ? "Local Workstation" : "Hermes Fleet";
  }
  return s;
}

function titleCase(id) {
  return String(id || "")
    .split(/[-_]+/)
    .filter(Boolean)
    .map(w => w[0].toUpperCase() + w.slice(1))
    .join(" ");
}

function parseFleetFromConfigYaml(yamlText, localMachineIp = "127.0.0.1") {
  const hosts = [];
  const lines = String(yamlText || "").split(/\r?\n/);

  // 1. Parse mcp_servers -> agent-* blocks (hermes-fleet-bridge.py pattern)
  let inMcp = false;
  let currentAgent = null;
  let inArgs = false;
  let inEnv = false;

  const flushAgent = () => {
    if (!currentAgent) return;
    const peer = currentAgent.peer || currentAgent.id;
    const rawHost = currentAgent.host || localMachineIp;
    const port = currentAgent.port || "8642";
    const baseUrl = normalizeBaseUrl(rawHost, port);
    if (baseUrl) {
      hosts.push({
        id: peer.toLowerCase(),
        label: titleCase(peer),
        machine: rawHost.replace(/^https?:\/\//i, ""),
        endpoint: `${baseUrl}/v1/chat/completions`,
        baseUrl,
        token: currentAgent.key || "",
        model: peer,
        isLocal: false
      });
    }
    currentAgent = null;
    inArgs = false;
    inEnv = false;
  };

  for (const rawLine of lines) {
    const line = rawLine.replace(/\r$/, "");
    if (/^[a-zA-Z0-9_-]+:/.test(line)) {
      flushAgent();
      inMcp = /^mcp_servers\s*:/.test(line);
      continue;
    }
    if (!inMcp) continue;

    const svcMatch = line.match(/^  (agent-[a-zA-Z0-9_-]+)\s*:/);
    if (svcMatch) {
      flushAgent();
      const id = svcMatch[1].replace(/^agent-/, "");
      currentAgent = { id, peer: id, host: "", port: "8642", key: "", args: [] };
      inArgs = false;
      inEnv = false;
      continue;
    }
    if (/^  [a-zA-Z0-9_-]+\s*:/.test(line)) {
      flushAgent();
      continue;
    }
    if (!currentAgent) continue;

    if (/^    args\s*:/.test(line)) {
      inArgs = true;
      inEnv = false;
      continue;
    }
    if (/^    env\s*:/.test(line)) {
      inEnv = true;
      inArgs = false;
      continue;
    }
    if (/^    [a-zA-Z0-9_-]+\s*:/.test(line)) {
      inArgs = false;
      inEnv = false;
      continue;
    }

    if (inArgs) {
      const argMatch = line.match(/^      -\s+['"]?([^'"]+)['"]?\s*$/);
      if (argMatch) {
        currentAgent.args.push(argMatch[1].trim());
        if (currentAgent.args.length === 2) currentAgent.peer = currentAgent.args[1];
        if (currentAgent.args.length === 3 && /^\d+$/.test(currentAgent.args[2])) {
          currentAgent.port = currentAgent.args[2];
        }
      }
    } else if (inEnv) {
      const envMatch = line.match(/^      ([A-Z0-9_]+)\s*:\s*['"]?([^'"]*)['"]?\s*$/);
      if (envMatch) {
        const [, k, v] = envMatch;
        if (k.startsWith("FLEET_HOST_") && v) currentAgent.host = v.trim();
        if (k.startsWith("FLEET_KEY_") && v) currentAgent.key = v.trim();
      }
    }
  }
  flushAgent();

  // 2. Parse bot_peers -> <name>: { url: ... }
  let inPeers = false;
  let peerName = "";
  for (const rawLine of lines) {
    const line = rawLine.replace(/\r$/, "");
    if (/^[a-zA-Z0-9_-]+:/.test(line)) {
      inPeers = /^bot_peers\s*:/.test(line);
      peerName = "";
      continue;
    }
    if (!inPeers) continue;
    const pMatch = line.match(/^  ([a-zA-Z0-9_-]+)\s*:/);
    if (pMatch) {
      peerName = pMatch[1].toLowerCase();
      continue;
    }
    const urlMatch = line.match(/^    url\s*:\s*['"]?([^'"]+)['"]?\s*$/);
    if (peerName && urlMatch) {
      const baseUrl = urlMatch[1].trim().replace(/\/+$/, "");
      if (!hosts.some(h => h.id === peerName)) {
        hosts.push({
          id: peerName,
          label: titleCase(peerName),
          machine: baseUrl.replace(/^https?:\/\//i, "").split(":")[0],
          endpoint: `${baseUrl}/v1/chat/completions`,
          baseUrl,
          token: "",
          model: peerName,
          isLocal: false
        });
      }
    }
  }

  return hosts;
}

export function resolveDefaultHermesHome({
  hermesHome = "",
  environ = process.env,
  platform = process.platform,
  homedir = os.homedir()
} = {}) {
  const pathImpl = platform === "win32" ? path.win32 : path.posix;
  const raw = String(hermesHome || environ?.HERMES_HOME || "").trim();
  if (raw) {
    if (raw === "~") return homedir;
    if (raw.startsWith("~/") || raw.startsWith("~\\")) {
      return pathImpl.join(homedir, raw.slice(2));
    }
    return raw;
  }
  const suffix = String(environ?.HERMES_DATA_DIR_SUFFIX || "");
  if (platform === "win32") {
    const localAppData = String(environ?.LOCALAPPDATA || "").trim();
    const base = localAppData || pathImpl.join(homedir, "AppData", "Local");
    return pathImpl.join(base, `hermes${suffix}`);
  }
  return pathImpl.join(homedir, `.hermes${suffix}`);
}

export function createFleetHostRegistry({
  hermesHome = "",
  localId = "",
  localLabel = "",
  localEndpoint = "",
  localToken = "",
  localModel = "hermes-agent",
  extraFleetFile = ""
} = {}) {
  const defaultLocalId = localId || String(process.env.DIARY_FLEET_LOCAL_ID || "").trim() || "primary";
  const defaultLocalLabel = localLabel || String(process.env.DIARY_FLEET_LOCAL_LABEL || "").trim() || "Primary Host";

  function loadAll() {
    const map = new Map();
    const resolvedHermesHome = resolveDefaultHermesHome({ hermesHome });

    // Always put the local host first
    map.set(defaultLocalId, {
      id: defaultLocalId,
      label: defaultLocalLabel,
      machine: os.hostname(),
      endpoint: localEndpoint,
      baseUrl: localEndpoint.replace(/\/v1\/chat\/completions$/i, ""),
      token: localToken,
      model: localModel,
      isLocal: true
    });

    // 1. Discover from HERMES_HOME/config.yaml
    if (resolvedHermesHome) {
      const cfgPath = path.join(resolvedHermesHome, "config.yaml");
      try {
        const text = fs.readFileSync(cfgPath, "utf8");
        const parsed = parseFleetFromConfigYaml(text, "127.0.0.1");
        for (const h of parsed) {
          if (!h.id || map.has(h.id)) continue;
          map.set(h.id, h);
        }
      } catch {
        /* config.yaml optional */
      }
    }

    // 2. Merge optional private fleet override file (<HERMES_HOME>/notebook-fleet.json)
    const fleetFile = extraFleetFile || (resolvedHermesHome ? path.join(resolvedHermesHome, "notebook-fleet.json") : "");
    if (fleetFile) {
      try {
        const parsed = JSON.parse(fs.readFileSync(fleetFile, "utf8"));
        const entries = Array.isArray(parsed) ? parsed : (Array.isArray(parsed?.hosts) ? parsed.hosts : []);
        for (const item of entries) {
          if (!item || typeof item.id !== "string") continue;
          const id = item.id.trim().toLowerCase();
          if (!id) continue;
          const baseUrl = normalizeBaseUrl(item.baseUrl || item.url || item.host, item.port || "");
          if (!baseUrl && !item.isLocal) continue;
          const existing = map.get(id);
          map.set(id, {
            id,
            label: String(item.label || existing?.label || titleCase(id)),
            machine: String(item.machine || existing?.machine || baseUrl.replace(/^https?:\/\//i, "").split(":")[0]),
            endpoint: item.endpoint || (baseUrl ? `${baseUrl}/v1/chat/completions` : existing?.endpoint || ""),
            baseUrl: baseUrl || existing?.baseUrl || "",
            token: item.token || existing?.token || "",
            model: String(item.model || existing?.model || id),
            isLocal: Boolean(item.isLocal || id === defaultLocalId)
          });
        }
      } catch {
        /* optional fleet file */
      }
    }

    return [...map.values()];
  }

  function listPublicHosts() {
    return loadAll().map(h => ({
      id: h.id,
      label: h.label,
      machine: sanitizePublicMachine(h.machine, Boolean(h.isLocal)),
      hasKey: Boolean(h.token),
      isLocal: Boolean(h.isLocal)
    }));
  }

  function resolveHost(agentId) {
    const clean = String(agentId || "").trim().toLowerCase();
    const all = loadAll();
    if (!clean || clean === "local" || clean === defaultLocalId) {
      return all.find(h => h.isLocal) || all[0];
    }
    return all.find(h => h.id === clean) || null;
  }

  async function probeHost(host, timeoutMs = 2500) {
    if (!host) return { ok: false, status: "unknown" };
    if (host.isLocal) return { ok: true, status: "online" };
    if (!host.baseUrl) return { ok: false, status: "unconfigured" };
    const ctl = new AbortController();
    const timer = setTimeout(() => ctl.abort(), timeoutMs);
    try {
      const headers = {};
      if (host.token) headers.authorization = `Bearer ${host.token}`;
      const r = await fetch(`${host.baseUrl}/v1/models`, { method: "GET", headers, signal: ctl.signal });
      return { ok: r.ok || r.status === 401 || r.status === 404, status: r.ok ? "online" : `http-${r.status}` };
    } catch {
      return { ok: false, status: "offline" };
    } finally {
      clearTimeout(timer);
    }
  }

  return {
    localId: defaultLocalId,
    loadAll,
    listPublicHosts,
    resolveHost,
    probeHost
  };
}

export { parseFleetFromConfigYaml };
