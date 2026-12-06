import os from "node:os";
import { execFile } from "node:child_process";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);

async function readGpuSummary() {
  try {
    const { stdout } = await execFileAsync(
      "nvidia-smi",
      [
        "--query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu",
        "--format=csv,noheader,nounits"
      ],
      { timeout: 1500, maxBuffer: 64 * 1024 }
    );
    const lines = String(stdout || "").trim().split(/\r?\n/).filter(Boolean);
    return lines.map(line => {
      const parts = line.split(",").map(s => s.trim());
      return {
        name: parts[0] || "GPU",
        utilPct: Number(parts[1]) || 0,
        memUsedMb: Number(parts[2]) || 0,
        memTotalMb: Number(parts[3]) || 0,
        tempC: Number(parts[4]) || 0
      };
    });
  } catch {
    return [];
  }
}

async function readDiskSummary() {
  if (process.platform === "win32") return null;
  try {
    const { stdout } = await execFileAsync("df", ["-k", "/"], { timeout: 1500 });
    const lines = String(stdout || "").trim().split(/\r?\n/);
    if (lines.length < 2) return null;
    const cols = lines[lines.length - 1].trim().split(/\s+/);
    const totalKb = Number(cols[1]) || 0;
    const usedKb = Number(cols[2]) || 0;
    const availKb = Number(cols[3]) || 0;
    if (!totalKb) return null;
    return {
      totalGb: Math.round((totalKb / (1024 * 1024)) * 10) / 10,
      usedGb: Math.round((usedKb / (1024 * 1024)) * 10) / 10,
      availGb: Math.round((availKb / (1024 * 1024)) * 10) / 10,
      usedPct: Math.round((usedKb / totalKb) * 100)
    };
  } catch {
    return null;
  }
}

export async function collectLocalVitals() {
  const totalMemBytes = os.totalmem();
  const freeMemBytes = os.freemem();
  const usedMemBytes = Math.max(0, totalMemBytes - freeMemBytes);
  const cpus = os.cpus() || [];
  const load = os.loadavg ? os.loadavg() : [0, 0, 0];
  const [gpus, disk] = await Promise.all([readGpuSummary(), readDiskSummary()]);

  return {
    hostname: os.hostname(),
    platform: `${os.platform()} ${os.arch()}`,
    cpuCount: cpus.length || 1,
    load1: Math.round((load[0] || 0) * 100) / 100,
    load5: Math.round((load[1] || 0) * 100) / 100,
    memUsedGb: Math.round((usedMemBytes / (1024 ** 3)) * 10) / 10,
    memTotalGb: Math.round((totalMemBytes / (1024 ** 3)) * 10) / 10,
    memPct: totalMemBytes ? Math.round((usedMemBytes / totalMemBytes) * 100) : 0,
    uptimeSec: Math.round(os.uptime()),
    disk,
    gpus
  };
}

export async function buildFleetOpsSnapshot({
  fleetRegistry,
  sessions = [],
  bridgeStartedAt = Date.now()
} = {}) {
  const fullHosts = fleetRegistry ? fleetRegistry.loadAll() : [];
  const [vitals, hosts] = await Promise.all([
    collectLocalVitals(),
    Promise.all(
      fullHosts.map(async h => {
        const started = Date.now();
        const status = fleetRegistry ? await fleetRegistry.probeHost(h, 2200) : { ok: false, status: "unknown" };
        const latencyMs = Math.max(1, Date.now() - started);
        return {
          id: h.id,
          label: h.label,
          machine: h.isLocal ? os.hostname() : (h.machine || "Hermes Fleet"),
          isLocal: Boolean(h.isLocal),
          hasKey: Boolean(h.token),
          reachable: Boolean(status.ok),
          status: status.status || (status.ok ? "online" : "offline"),
          latencyMs
        };
      })
    )
  ]);

  const recentSessions = (Array.isArray(sessions) ? sessions : []).slice(0, 6).map(s => ({
    id: String(s.id || ""),
    title: String(s.title || "Hermes Thread").slice(0, 64),
    messageCount: Array.isArray(s.messages) ? s.messages.length : 0,
    updatedAt: String(s.updatedAt || "")
  }));

  return {
    ok: true,
    localId: fleetRegistry?.localId || "local",
    bridgeUptimeSec: Math.max(1, Math.round((Date.now() - bridgeStartedAt) / 1000)),
    sessionCount: Array.isArray(sessions) ? sessions.length : 0,
    onlineCount: hosts.filter(h => h.reachable).length,
    totalCount: hosts.length,
    vitals,
    hosts,
    recentSessions
  };
}
