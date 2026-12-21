import assert from "node:assert/strict";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { createBuilderPagesStore } from "../lib/builder-pages.mjs";
import {
  createFleetHostRegistry,
  parseFleetFromConfigYaml,
  resolveDefaultHermesHome
} from "../lib/fleet-hosts.mjs";
import { createNewspaperStore, renderBroadsheetHtml } from "../lib/newspaper.mjs";
import { createSheetsStore, evaluateSheetFormulas } from "../lib/sheets-store.mjs";

test("parseFleetFromConfigYaml discovers agent MCPs and bot_peers without leaking keys", async () => {
  const sampleYaml = `
mcp_servers:
  agent-mini:
    command: python
    args:
      - hermes-fleet-bridge.py
      - mini
      - '8642'
      - FLEET_KEY_MINI
    env:
      FLEET_HOST_MINI: 100.64.0.21
      FLEET_KEY_MINI: secret-mini-token
  agent-worker:
    command: python
    args:
      - hermes-fleet-bridge.py
      - worker
      - '8643'
    env:
      FLEET_KEY_WORKER: secret-worker-token
bot_peers:
  omarchy:
    url: http://100.64.0.30:8642
`;
  const parsed = parseFleetFromConfigYaml(sampleYaml, "127.0.0.1");
  assert.equal(parsed.length, 3);
  assert.equal(parsed[0].id, "mini");
  assert.equal(parsed[0].endpoint, "http://100.64.0.21:8642/v1/chat/completions");
  assert.equal(parsed[0].token, "secret-mini-token");
  assert.equal(parsed[1].id, "worker");
  assert.equal(parsed[1].endpoint, "http://127.0.0.1:8643/v1/chat/completions");
  assert.equal(parsed[2].id, "omarchy");

  const tmp = await fs.mkdtemp(path.join(os.tmpdir(), "hermes-fleet-test-"));
  try {
    await fs.writeFile(path.join(tmp, "config.yaml"), sampleYaml, "utf8");
    const reg = createFleetHostRegistry({
      hermesHome: tmp,
      localId: "primary",
      localLabel: "Primary Host",
      localEndpoint: "http://127.0.0.1:8642/v1/chat/completions",
      localToken: "local-secret"
    });
    const pub = reg.listPublicHosts();
    assert.ok(pub.length >= 4);
    assert.equal(pub[0].id, "primary");
    for (const h of pub) {
      assert.equal("token" in h, false);
      assert.equal("baseUrl" in h, false);
      assert.equal("endpoint" in h, false);
      assert.equal(/\d{1,3}(?:\.\d{1,3}){3}/.test(JSON.stringify(h)), false, `host entry leaked IP: ${JSON.stringify(h)}`);
    }
    const resolved = reg.resolveHost("mini");
    assert.equal(resolved.token, "secret-mini-token");
  } finally {
    await fs.rm(tmp, { recursive: true, force: true });
  }
});

test("resolveDefaultHermesHome supports HERMES_HOME, Windows LOCALAPPDATA, and POSIX defaults", () => {
  assert.equal(
    resolveDefaultHermesHome({
      environ: { LOCALAPPDATA: "D:\\CustomLocal" },
      platform: "win32",
      homedir: "C:\\Users\\Alice"
    }),
    "D:\\CustomLocal\\hermes"
  );
  assert.equal(
    resolveDefaultHermesHome({
      environ: { LOCALAPPDATA: "D:\\CustomLocal", HERMES_DATA_DIR_SUFFIX: "-dev" },
      platform: "win32",
      homedir: "C:\\Users\\Alice"
    }),
    "D:\\CustomLocal\\hermes-dev"
  );
  assert.equal(
    resolveDefaultHermesHome({
      environ: { HERMES_HOME: "~/profiles/work" },
      platform: "linux",
      homedir: "/home/alice"
    }),
    "/home/alice/profiles/work"
  );
  assert.equal(
    resolveDefaultHermesHome({
      environ: {},
      platform: "linux",
      homedir: "/home/alice"
    }),
    "/home/alice/.hermes"
  );
});

test("BuilderPagesStore separates Build Artifacts and Deployed Artifacts and supports multi-format imports", async () => {
  const tmp = await fs.mkdtemp(path.join(os.tmpdir(), "hermes-builder-deploy-"));
  try {
    const store = createBuilderPagesStore(tmp);
    await store.init();
    const saved = await store.savePage({
      title: "Client Tax Calculator",
      html: "<!doctype html><html><head><title>Client Tax Calculator</title></head><body><h1>Tax Calc</h1></body></html>",
      sessionId: "sess-tax-1"
    });
    assert.equal(saved.entry.format, "html");
    assert.equal(saved.entry.sessionId, "sess-tax-1");
    assert.equal(saved.deployed.length, 0);

    const dep = await store.deployPage({ id: saved.entry.id });
    assert.equal(dep.deployed.length, 1);
    assert.equal(dep.deployedArtifact.slug, "client-tax-calculator");
    assert.equal(dep.deployedArtifact.deployPath, "/deployed/client-tax-calculator");

    const served = await store.readDeployedBySlug("client-tax-calculator");
    assert.match(served.html, /Tax Calc/);

    const pdfImport = await store.importArtifact({
      title: "Q4 Engagement Letter",
      format: "pdf",
      buffer: Buffer.from("%PDF-1.4 sample"),
      originalExt: ".pdf",
      pageCount: 3
    });
    assert.equal(pdfImport.entry.format, "pdf");
    assert.equal(pdfImport.entry.pageCount, 3);

    const forked = await store.forkDeployedToBuild("client-tax-calculator");
    assert.match(forked.entry.title, /Fork/);

    const unpub = await store.unpublishDeployed("client-tax-calculator");
    assert.equal(unpub.deployed.length, 0);
  } finally {
    await fs.rm(tmp, { recursive: true, force: true });
  }
});

test("NewspaperStore creates starter edition, updates topics, and saves AI-edited broadsheet HTML", async () => {
  const tmp = await fs.mkdtemp(path.join(os.tmpdir(), "hermes-news-test-"));
  try {
    const store = createNewspaperStore(tmp);
    const snap = await store.init();
    assert.ok(snap.edition);
    assert.ok(snap.topics.length >= 3);
    const updatedTopics = await store.setTopics(["CPA Tax Updates", "Local LLMs"]);
    assert.deepEqual(updatedTopics.topics, ["CPA Tax Updates", "Local LLMs"]);

    const customHtml = renderBroadsheetHtml({
      masthead: "THE MORNING HERMES",
      sections: [{ title: "CPA Tax Updates", items: [{ headline: "IRS publishes 2026 inflation adjustments", source: "IRS Wire" }] }]
    });
    const saved = await store.saveEditionHtml({ title: "Custom Edition", html: customHtml, source: "hermes-ai" });
    assert.equal(saved.edition.source, "hermes-ai");
    assert.match(await store.getCurrentHtml(), /IRS publishes 2026/);
  } finally {
    await fs.rm(tmp, { recursive: true, force: true });
  }
});

test("SheetsStore evaluates formulas, persists citations, applies AI ops, and exports xlsx", async () => {
  const cells = {
    A1: { raw: "10", value: "" },
    A2: { raw: "25", value: "" },
    A3: { raw: "=SUM(A1:A2)", value: "" },
    A4: { raw: "=AVERAGE(A1:A2)", value: "" },
    A5: { raw: "=A3*2", value: "" }
  };
  evaluateSheetFormulas(cells);
  assert.equal(cells.A3.value, "35");
  assert.equal(cells.A4.value, "17.5");
  assert.equal(cells.A5.value, "70");

  const tmp = await fs.mkdtemp(path.join(os.tmpdir(), "hermes-sheets-test-"));
  try {
    const store = createSheetsStore(tmp);
    const list = await store.init();
    assert.equal(list.workbooks.length, 1);

    const wb = await store.getWorkbook();
    assert.equal(wb.sheets[0].cells.B5.value, "97300");
    assert.ok(wb.sheets[0].cells.B2.citation.source.includes("Trial Balance"));

    const after = await store.applyOperations(wb.id, [
      {
        cell: "C2",
        raw: "100000",
        citation: { source: "Signed 2026 Retainer Schedule", note: "Updated client fee" }
      }
    ]);
    assert.equal(after.workbook.sheets[0].cells.C2.value, "100000");
    assert.equal(after.workbook.sheets[0].cells.D2.value, "16000");
    assert.equal(after.workbook.sheets[0].cells.C2.citation.source, "Signed 2026 Retainer Schedule");

    const exported = await store.exportXlsx(wb.id);
    const stat = await fs.stat(exported.path);
    assert.ok(stat.size > 500);

    const opened = await store.openLocalExcelFile(exported.path);
    assert.ok(opened.sheets.length >= 1);
    assert.equal(opened.sheets[0].cells.C2.value, "100000");
    assert.equal(opened.sheets[0].cells.D2.raw, "=C2-B2");
  } finally {
    await fs.rm(tmp, { recursive: true, force: true });
  }
});
