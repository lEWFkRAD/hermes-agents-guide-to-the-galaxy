import crypto from "node:crypto";
import { execFile } from "node:child_process";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);
const EXCEL_EXTS = new Set([".xlsx", ".xlsm", ".csv"]);
const SKIP_SCAN_DIRS = new Set([
  "node_modules", ".git", "venv", ".venv", "target", "__pycache__",
  "AppData", ".cache", ".cargo", ".rustup", "$RECYCLE.BIN", "System Volume Information"
]);

function getAllowedExcelRoots(dataDir) {
  const home = os.homedir();
  const extra = String(process.env.DIARY_EXCEL_DIRS || "")
    .split(/[;,]/)
    .map(s => s.trim())
    .filter(Boolean);
  const defaults = [
    ...extra,
    path.join(home, "Desktop"),
    path.join(home, "Documents"),
    path.join(home, "Downloads"),
    path.join(home, "Documents", "BeardenVault"),
    home,
    path.join(dataDir, "sheets")
  ];
  if (process.platform === "win32") {
    defaults.push("D:\\Filecabinet", "D:\\ExcelData");
  }
  const seen = new Set();
  const roots = [];
  for (const r of defaults) {
    const abs = path.resolve(r);
    const key = process.platform === "win32" ? abs.toLowerCase() : abs;
    if (!seen.has(key)) {
      seen.add(key);
      roots.push(abs);
    }
  }
  return roots;
}

function isPathInsideRoot(candidate, root) {
  const rel = path.relative(root, candidate);
  return rel === "" || (!rel.startsWith("..") && !path.isAbsolute(rel));
}

function friendlyFolderLabel(filePath) {
  const home = os.homedir();
  const dir = path.dirname(filePath);
  if (dir === home) return "Home";
  if (isPathInsideRoot(dir, home)) {
    const rel = path.relative(home, dir).replace(/\\/g, "/");
    return rel.length > 32 ? `${rel.slice(0, 29)}...` : rel;
  }
  const parts = dir.replace(/\\/g, "/").split("/").filter(Boolean);
  return parts.slice(-2).join("/") || "Local";
}

function makeBookId() {
  return "wb-" + Date.now().toString(36) + "-" + crypto.randomBytes(3).toString("hex");
}

function isValidBookId(id) {
  return typeof id === "string" && /^wb-[a-z0-9-]+$/i.test(id) && id.length <= 64;
}

export function normalizeCellRef(ref) {
  const m = String(ref || "").trim().toUpperCase().match(/^([A-Z]{1,2})([1-9][0-9]{0,3})$/);
  return m ? `${m[1]}${m[2]}` : "";
}

export function colLettersToIndex(letters) {
  let idx = 0;
  for (const ch of String(letters || "").toUpperCase()) {
    idx = idx * 26 + (ch.charCodeAt(0) - 64);
  }
  return idx - 1;
}

export function indexToColLetters(index) {
  let n = Number(index) + 1;
  let out = "";
  while (n > 0) {
    const rem = (n - 1) % 26;
    out = String.fromCharCode(65 + rem) + out;
    n = Math.floor((n - 1) / 26);
  }
  return out || "A";
}

function expandRange(startRef, endRef) {
  const m1 = startRef.match(/^([A-Z]+)([0-9]+)$/);
  const m2 = endRef.match(/^([A-Z]+)([0-9]+)$/);
  if (!m1 || !m2) return [];
  const c1 = colLettersToIndex(m1[1]);
  const c2 = colLettersToIndex(m2[1]);
  const r1 = Number(m1[2]);
  const r2 = Number(m2[2]);
  const out = [];
  for (let r = Math.min(r1, r2); r <= Math.max(r1, r2); r += 1) {
    for (let c = Math.min(c1, c2); c <= Math.max(c1, c2); c += 1) {
      out.push(`${indexToColLetters(c)}${r}`);
      if (out.length > 500) return out;
    }
  }
  return out;
}

function formatComputedNumber(num) {
  if (!Number.isFinite(num)) return "#ERR";
  if (Math.abs(num - Math.round(num)) < 1e-9) return String(Math.round(num));
  return String(Number(num.toFixed(4)));
}

function parseNum(val) {
  if (typeof val === "number") return Number.isFinite(val) ? val : 0;
  const cleaned = String(val ?? "").replace(/[$,%\s,]/g, "");
  if (!cleaned) return 0;
  const n = Number(cleaned);
  return Number.isFinite(n) ? n : 0;
}

export function evaluateSheetFormulas(cells) {
  const cache = new Map();
  const visiting = new Set();

  function evalCell(ref) {
    const key = normalizeCellRef(ref);
    if (!key) return "";
    if (cache.has(key)) return cache.get(key);
    const cell = cells[key];
    if (!cell) return "";
    const raw = String(cell.raw ?? "");
    if (!raw.startsWith("=")) {
      cache.set(key, raw);
      return raw;
    }
    if (visiting.has(key)) return "#CYCLE";
    visiting.add(key);
    let result = "#ERR";
    try {
      let expr = raw.slice(1).trim();

      // Replace aggregate functions: SUM, AVERAGE/AVG, MIN, MAX, COUNT
      expr = expr.replace(/\b(SUM|AVERAGE|AVG|MIN|MAX|COUNT)\s*\(([^()]+)\)/gi, (_, fnRaw, argsStr) => {
        const fn = fnRaw.toUpperCase();
        const vals = [];
        for (const part of argsStr.split(",")) {
          const p = part.trim();
          const rangeMatch = p.match(/^([A-Z]{1,2}[0-9]+)\s*:\s*([A-Z]{1,2}[0-9]+)$/i);
          if (rangeMatch) {
            for (const r of expandRange(rangeMatch[1].toUpperCase(), rangeMatch[2].toUpperCase())) {
              const v = evalCell(r);
              if (String(v).trim() !== "") vals.push(parseNum(v));
            }
          } else {
            const cellRef = normalizeCellRef(p);
            if (cellRef) {
              const v = evalCell(cellRef);
              if (String(v).trim() !== "") vals.push(parseNum(v));
            } else if (p !== "") {
              vals.push(parseNum(p));
            }
          }
        }
        if (fn === "COUNT") return String(vals.length);
        if (vals.length === 0) return "0";
        if (fn === "SUM") return String(vals.reduce((a, b) => a + b, 0));
        if (fn === "AVERAGE" || fn === "AVG") return String(vals.reduce((a, b) => a + b, 0) / vals.length);
        if (fn === "MIN") return String(Math.min(...vals));
        if (fn === "MAX") return String(Math.max(...vals));
        return "0";
      });

      // Replace individual cell references with their numeric value
      expr = expr.replace(/\b([A-Z]{1,2}[1-9][0-9]{0,3})\b/g, (_, refTok) => {
        return String(parseNum(evalCell(refTok)));
      });

      // Safe arithmetic evaluator: only digits, whitespace, parens, dot, + - * /
      if (/^[0-9+\-*/().\s]+$/.test(expr)) {
        const val = Function(`"use strict"; return (${expr});`)();
        result = formatComputedNumber(Number(val));
      } else {
        result = "#ERR";
      }
    } catch {
      result = "#ERR";
    } finally {
      visiting.delete(key);
    }
    cache.set(key, result);
    return result;
  }

  for (const key of Object.keys(cells)) {
    cells[key].value = evalCell(key);
  }
  return cells;
}

async function writeAtomic(filePath, data) {
  const tmp = `${filePath}.${crypto.randomBytes(4).toString("hex")}.tmp`;
  await fs.writeFile(tmp, data, "utf8");
  await fs.rename(tmp, filePath);
}

function starterWorkbook(id) {
  const now = new Date().toISOString();
  const cells = {
    A1: { raw: "Line Item", value: "Line Item" },
    B1: { raw: "Q3 Actual", value: "Q3 Actual" },
    C1: { raw: "Q4 Forecast", value: "Q4 Forecast" },
    D1: { raw: "Variance", value: "Variance" },
    A2: { raw: "Advisory Retainers", value: "Advisory Retainers" },
    B2: {
      raw: "84000",
      value: "84000",
      citation: {
        source: "Q3 Firm Trial Balance p.4",
        url: "",
        note: "Recurring monthly client retainers",
        verifiedBy: "Hermes",
        updatedAt: now
      }
    },
    C2: { raw: "92000", value: "92000" },
    D2: { raw: "=C2-B2", value: "" },
    A3: { raw: "Tax & Compliance", value: "Tax & Compliance" },
    B3: {
      raw: "61500",
      value: "61500",
      citation: {
        source: "Sage50 Billing Ledger #2026-Q3",
        url: "",
        note: "Includes extension filings",
        verifiedBy: "Hermes",
        updatedAt: now
      }
    },
    C3: { raw: "68000", value: "68000" },
    D3: { raw: "=C3-B3", value: "" },
    A4: { raw: "Operating Expenses", value: "Operating Expenses" },
    B4: { raw: "-48200", value: "-48200" },
    C4: { raw: "-51000", value: "-51000" },
    D4: { raw: "=C4-B4", value: "" },
    A5: { raw: "Net Margin", value: "Net Margin" },
    B5: { raw: "=SUM(B2:B4)", value: "" },
    C5: { raw: "=SUM(C2:C4)", value: "" },
    D5: { raw: "=C5-B5", value: "" }
  };
  evaluateSheetFormulas(cells);
  return {
    id,
    title: "Executive Firm Forecast",
    sessionId: `sheet-${id}`,
    activeSheet: 0,
    createdAt: now,
    updatedAt: now,
    sheets: [
      {
        name: "Forecast",
        cols: 6,
        rows: 16,
        cells
      }
    ]
  };
}

export function createSheetsStore(dataDir) {
  const dir = path.join(dataDir, "sheets");
  const indexFile = path.join(dir, "index.json");
  let state = { activeId: null, workbooks: [] };
  let ready = false;

  function bookFile(id) {
    return path.join(dir, `${id}.json`);
  }

  function bookXlsxFile(id) {
    return path.join(dir, `${id}.xlsx`);
  }

  async function init() {
    await fs.mkdir(dir, { recursive: true });
    try {
      const parsed = JSON.parse(await fs.readFile(indexFile, "utf8"));
      if (parsed && Array.isArray(parsed.workbooks)) {
        state = {
          activeId: typeof parsed.activeId === "string" ? parsed.activeId : null,
          workbooks: parsed.workbooks.filter(w => w && isValidBookId(w.id))
        };
      }
    } catch {
      state = { activeId: null, workbooks: [] };
    }
    if (state.workbooks.length === 0) {
      const id = makeBookId();
      const wb = starterWorkbook(id);
      await saveWorkbookObject(wb);
    }
    ready = true;
    return listSnapshot();
  }

  async function ensureReady() {
    if (!ready) await init();
  }

  async function persistIndex() {
    await writeAtomic(indexFile, JSON.stringify(state, null, 2));
  }

  function listSnapshot() {
    return {
      activeId: state.activeId,
      workbooks: state.workbooks.map(w => ({ ...w }))
    };
  }

  async function saveWorkbookObject(wb) {
    for (const s of wb.sheets) {
      evaluateSheetFormulas(s.cells);
    }
    wb.updatedAt = new Date().toISOString();
    await writeAtomic(bookFile(wb.id), JSON.stringify(wb, null, 2));
    const citationCount = wb.sheets.reduce(
      (acc, s) => acc + Object.values(s.cells).filter(c => c.citation && c.citation.source).length,
      0
    );
    const summary = {
      id: wb.id,
      title: wb.title,
      sessionId: wb.sessionId || `sheet-${wb.id}`,
      sheetCount: wb.sheets.length,
      citationCount,
      updatedAt: wb.updatedAt
    };
    state.workbooks = [summary, ...state.workbooks.filter(w => w.id !== wb.id)];
    state.activeId = wb.id;
    await persistIndex();
    return wb;
  }

  async function getWorkbook(id = "") {
    await ensureReady();
    const targetId = isValidBookId(id) ? id : (state.activeId || state.workbooks[0]?.id);
    if (!targetId) throw Object.assign(new Error("No workbook found"), { status: 404 });
    const raw = await fs.readFile(bookFile(targetId), "utf8");
    const wb = JSON.parse(raw);
    for (const s of wb.sheets) evaluateSheetFormulas(s.cells);
    state.activeId = wb.id;
    await persistIndex();
    return wb;
  }

  async function createWorkbook({ title = "Untitled Workbook" } = {}) {
    await ensureReady();
    const id = makeBookId();
    const now = new Date().toISOString();
    const wb = {
      id,
      title: String(title || "Untitled Workbook").trim().slice(0, 80) || "Untitled Workbook",
      sessionId: `sheet-${id}`,
      activeSheet: 0,
      createdAt: now,
      updatedAt: now,
      sheets: [{ name: "Sheet1", cols: 6, rows: 16, cells: {} }]
    };
    return saveWorkbookObject(wb);
  }

  async function updateCell(id, { cellRef = "", raw = "", sheetIndex = 0, citation = undefined } = {}) {
    const wb = await getWorkbook(id);
    const ref = normalizeCellRef(cellRef);
    if (!ref) throw Object.assign(new Error("Invalid cell reference"), { status: 400 });
    const sheet = wb.sheets[sheetIndex] || wb.sheets[0];
    if (!sheet.cells[ref]) sheet.cells[ref] = { raw: "", value: "" };
    if (raw !== undefined && raw !== null) {
      const sRaw = String(raw);
      if (sRaw === "" && citation === undefined && !sheet.cells[ref].citation) {
        delete sheet.cells[ref];
      } else {
        sheet.cells[ref].raw = sRaw;
      }
    }
    if (citation !== undefined) {
      if (citation === null || !String(citation.source || "").trim()) {
        if (sheet.cells[ref]) delete sheet.cells[ref].citation;
      } else {
        if (!sheet.cells[ref]) sheet.cells[ref] = { raw: "", value: "" };
        sheet.cells[ref].citation = {
          source: String(citation.source || "").trim().slice(0, 180),
          url: String(citation.url || "").trim().slice(0, 300),
          note: String(citation.note || "").trim().slice(0, 300),
          verifiedBy: String(citation.verifiedBy || "User").trim().slice(0, 60),
          updatedAt: new Date().toISOString()
        };
      }
    }
    return saveWorkbookObject(wb);
  }

  async function applyOperations(id, ops = [], sheetIndex = 0) {
    const wb = await getWorkbook(id);
    const sheet = wb.sheets[sheetIndex] || wb.sheets[0];
    let applied = 0;
    for (const op of (Array.isArray(ops) ? ops : [])) {
      if (!op || typeof op !== "object") continue;
      if (op.title && typeof op.title === "string") {
        wb.title = op.title.trim().slice(0, 80);
      }
      const ref = normalizeCellRef(op.cell || op.ref || op.cellRef);
      if (!ref) continue;
      if (!sheet.cells[ref]) sheet.cells[ref] = { raw: "", value: "" };
      if (op.raw !== undefined) {
        sheet.cells[ref].raw = String(op.raw);
        applied += 1;
      } else if (op.formula !== undefined) {
        const f = String(op.formula);
        sheet.cells[ref].raw = f.startsWith("=") ? f : `=${f}`;
        applied += 1;
      } else if (op.value !== undefined) {
        sheet.cells[ref].raw = String(op.value);
        applied += 1;
      }
      if (op.citation && typeof op.citation === "object" && op.citation.source) {
        sheet.cells[ref].citation = {
          source: String(op.citation.source).trim().slice(0, 180),
          url: String(op.citation.url || "").trim().slice(0, 300),
          note: String(op.citation.note || "").trim().slice(0, 300),
          verifiedBy: String(op.citation.verifiedBy || "Hermes").trim().slice(0, 60),
          updatedAt: new Date().toISOString()
        };
        applied += 1;
      }
    }
    const saved = await saveWorkbookObject(wb);
    return { workbook: saved, applied };
  }

  async function selectSheet(id, sheetIndex = 0) {
    const wb = await getWorkbook(id);
    const idx = Math.max(0, Math.min(wb.sheets.length - 1, Math.floor(Number(sheetIndex) || 0)));
    wb.activeSheet = idx;
    return saveWorkbookObject(wb);
  }

  async function listLocalExcelFiles({ query = "", limit = 40 } = {}) {
    const roots = getAllowedExcelRoots(dataDir);
    const home = path.resolve(os.homedir());
    const q = String(query || "").trim().toLowerCase();
    const seenFiles = new Set();
    const found = [];

    async function walk(dirPath, depth, maxDepth) {
      if (depth > maxDepth || found.length >= 200) return;
      let entries;
      try {
        entries = await fs.readdir(dirPath, { withFileTypes: true });
      } catch {
        return;
      }
      for (const ent of entries) {
        if (found.length >= 200) break;
        const name = ent.name;
        if (!name || name.startsWith("~$")) continue;
        const full = path.join(dirPath, name);
        if (ent.isDirectory()) {
          if (SKIP_SCAN_DIRS.has(name) || name.startsWith(".")) continue;
          if (depth < maxDepth) await walk(full, depth + 1, maxDepth);
        } else if (ent.isFile()) {
          const ext = path.extname(name).toLowerCase();
          if (!EXCEL_EXTS.has(ext)) continue;
          if (q && !name.toLowerCase().includes(q) && !full.toLowerCase().includes(q)) continue;
          const key = process.platform === "win32" ? full.toLowerCase() : full;
          if (seenFiles.has(key)) continue;
          seenFiles.add(key);
          try {
            const st = await fs.stat(full);
            found.push({
              name,
              folder: friendlyFolderLabel(full),
              path: full,
              size: st.size,
              ext: ext.slice(1),
              updatedAt: st.mtime.toISOString()
            });
          } catch {
            /* skip unreadable */
          }
        }
      }
    }

    for (const root of roots) {
      const maxDepth = root === home ? 0 : 2;
      await walk(root, 0, maxDepth);
    }
    found.sort((a, b) => (b.updatedAt || "").localeCompare(a.updatedAt || ""));
    return found.slice(0, Math.max(1, Math.min(80, Number(limit) || 40)));
  }

  async function openLocalExcelFile(filePath) {
    await ensureReady();
    const rawPath = String(filePath || "").trim();
    if (!rawPath) throw Object.assign(new Error("filePath is required"), { status: 400 });
    const resolved = path.resolve(rawPath);
    const roots = getAllowedExcelRoots(dataDir);
    if (!roots.some(r => isPathInsideRoot(resolved, r))) {
      throw Object.assign(new Error("File is outside allowed workbook folders"), { status: 403 });
    }
    const ext = path.extname(resolved).toLowerCase();
    if (!EXCEL_EXTS.has(ext)) {
      throw Object.assign(new Error("Only .xlsx, .xlsm, and .csv files are supported"), { status: 400 });
    }
    await fs.access(resolved);

    let sheets = [];
    if (ext === ".csv") {
      const text = await fs.readFile(resolved, "utf8");
      const lines = text.split(/\r?\n/).filter(l => l.trim().length > 0).slice(0, 150);
      const cells = {};
      let maxCol = 5;
      lines.forEach((line, rIdx) => {
        const cols = line.split(",").slice(0, 20);
        maxCol = Math.max(maxCol, cols.length);
        cols.forEach((val, cIdx) => {
          const clean = val.trim().replace(/^"|"$/g, "");
          if (clean !== "") {
            const ref = `${indexToColLetters(cIdx)}${rIdx + 1}`;
            cells[ref] = { raw: clean, value: clean };
          }
        });
      });
      sheets = [{ name: "Sheet1", cols: Math.max(6, maxCol), rows: Math.max(16, lines.length + 4), cells }];
    } else {
      const py = process.platform === "win32" ? "python" : "python3";
      const pyScript = `
import sys, json, re, zipfile
import xml.etree.ElementTree as ET
fp = sys.argv[1]
out_sheets = []
try:
    import openpyxl
    wb_f = openpyxl.load_workbook(fp, data_only=False)
    wb_v = openpyxl.load_workbook(fp, data_only=True)
    for name in wb_f.sheetnames[:10]:
        ws_f = wb_f[name]
        ws_v = wb_v[name]
        cells = {}
        max_r = min(max(ws_f.max_row or 16, 16), 160)
        max_c = min(max(ws_f.max_column or 6, 6), 22)
        for r in range(1, max_r + 1):
            for c in range(1, max_c + 1):
                cf = ws_f.cell(row=r, column=c)
                cv = ws_v.cell(row=r, column=c)
                if cf.value is None and cf.comment is None:
                    continue
                ref = cf.coordinate
                raw = "" if cf.value is None else str(cf.value)
                val = raw if cv.value is None else str(cv.value)
                entry = {"raw": raw, "value": val}
                if cf.comment and getattr(cf.comment, "text", None):
                    txt = str(cf.comment.text).strip()
                    if txt:
                        entry["citation"] = {
                            "source": txt.splitlines()[0][:180],
                            "note": "\\n".join(txt.splitlines()[1:])[:300],
                            "url": "",
                            "verifiedBy": str(getattr(cf.comment, "author", "") or "Excel")[:60],
                            "updatedAt": ""
                        }
                cells[ref] = entry
        out_sheets.append({"name": name[:31], "cols": max_c, "rows": max_r, "cells": cells})
except ImportError:
    with zipfile.ZipFile(fp, "r") as zf:
        ss = []
        if "xl/sharedStrings.xml" in zf.namelist():
            root = ET.fromstring(zf.read("xl/sharedStrings.xml"))
            for si in root:
                ss.append("".join(si.itertext()))
        names = [n for n in zf.namelist() if re.match(r"^xl/worksheets/sheet\\d+\\.xml$", n)]
        for idx, sname in enumerate(sorted(names)[:8]):
            root = ET.fromstring(zf.read(sname))
            cells = {}
            max_r, max_c = 16, 6
            for c_el in root.iter():
                if not c_el.tag.endswith("}c") and c_el.tag != "c":
                    continue
                ref = c_el.attrib.get("r", "")
                m = re.match(r"^([A-Z]+)([0-9]+)$", ref)
                if not m:
                    continue
                rnum = int(m.group(2))
                if rnum > 160:
                    continue
                max_r = max(max_r, rnum)
                ctype = c_el.attrib.get("t", "")
                raw, val = "", ""
                for ch in c_el:
                    if ch.tag.endswith("}f") or ch.tag == "f":
                        raw = "=" + (ch.text or "")
                    elif ch.tag.endswith("}v") or ch.tag == "v":
                        v = ch.text or ""
                        if ctype == "s" and v.isdigit() and int(v) < len(ss):
                            v = ss[int(v)]
                        val = v
                        if not raw:
                            raw = v
                    elif ch.tag.endswith("}is") or ch.tag == "is":
                        v = "".join(ch.itertext())
                        val = v
                        if not raw:
                            raw = v
                if raw or val:
                    cells[ref] = {"raw": raw, "value": val or raw}
            out_sheets.append({"name": f"Sheet{idx+1}", "cols": max_c, "rows": max_r, "cells": cells})
print(json.dumps({"sheets": out_sheets}))
`;
      const { stdout } = await execFileAsync(py, ["-c", pyScript, resolved], {
        timeout: 25000,
        maxBuffer: 16 * 1024 * 1024,
        windowsHide: true
      });
      const parsed = JSON.parse(String(stdout || "{}").trim());
      sheets = Array.isArray(parsed.sheets) && parsed.sheets.length
        ? parsed.sheets
        : [{ name: "Sheet1", cols: 6, rows: 16, cells: {} }];
    }

    const baseTitle = path.basename(resolved, ext).slice(0, 72) || "Excel Workbook";
    let existingId = "";
    for (const item of state.workbooks) {
      try {
        const w = JSON.parse(await fs.readFile(bookFile(item.id), "utf8"));
        if (w.sourcePath && w.sourcePath.toLowerCase() === resolved.toLowerCase()) {
          existingId = w.id;
          break;
        }
      } catch {
        /* ignore */
      }
    }
    const id = existingId || makeBookId();
    const now = new Date().toISOString();
    const wb = {
      id,
      title: baseTitle,
      sourcePath: resolved,
      sessionId: `sheet-${id}`,
      activeSheet: 0,
      createdAt: now,
      updatedAt: now,
      sheets
    };
    return saveWorkbookObject(wb);
  }

  async function exportXlsx(id, { saveNearSource = false } = {}) {
    const wb = await getWorkbook(id);
    let outPath = bookXlsxFile(wb.id);
    if (saveNearSource && wb.sourcePath) {
      const ext = path.extname(wb.sourcePath);
      const dirName = path.dirname(wb.sourcePath);
      const stem = path.basename(wb.sourcePath, ext);
      outPath = path.join(dirName, `${stem}_scribe.xlsx`);
    }
    const py = process.platform === "win32" ? "python" : "python3";
    const pyScript = `
import sys, json, re, zipfile
from xml.sax.saxutils import escape
wb_data = json.loads(sys.argv[1])
out_path = sys.argv[2]
try:
    import openpyxl
    from openpyxl.comments import Comment
    book = openpyxl.Workbook()
    book.remove(book.active)
    citations_rows = []
    for sh in wb_data.get("sheets", []):
        ws = book.create_sheet(title=str(sh.get("name", "Sheet1"))[:31])
        for ref, cell in (sh.get("cells") or {}).items():
            raw = str(cell.get("raw", ""))
            if raw.startswith("="):
                ws[ref] = raw
            else:
                try:
                    ws[ref] = float(raw) if "." in raw else int(raw)
                except Exception:
                    ws[ref] = raw
            cite = cell.get("citation")
            if cite and cite.get("source"):
                note_txt = cite.get("source", "")
                if cite.get("note"):
                    note_txt += "\\n" + cite.get("note", "")
                if cite.get("url"):
                    note_txt += "\\n" + cite.get("url", "")
                ws[ref].comment = Comment(note_txt, cite.get("verifiedBy") or "Hermes Scribe")
                citations_rows.append([sh.get("name", "Sheet1"), ref, cite.get("source", ""), cite.get("note", ""), cite.get("url", ""), cite.get("verifiedBy", ""), cite.get("updatedAt", "")])
    if citations_rows:
        cw = book.create_sheet(title="Citations")
        cw.append(["Sheet", "Cell", "Source", "Note", "URL", "Verified By", "Updated At"])
        for row in citations_rows:
            cw.append(row)
    book.save(out_path)
except ImportError:
    sheets = wb_data.get("sheets", []) or [{"name": "Sheet1", "cells": {}}]
    sheet_xmls = []
    for sh in sheets:
        rows = {}
        for ref, cell in (sh.get("cells") or {}).items():
            m = re.match(r"^([A-Z]+)([0-9]+)$", str(ref).upper())
            if not m:
                continue
            rnum = int(m.group(2))
            raw = str(cell.get("raw", ""))
            rows.setdefault(rnum, []).append((ref.upper(), raw))
        row_tags = []
        for rnum in sorted(rows):
            c_tags = []
            for ref, raw in sorted(rows[rnum]):
                if raw.startswith("="):
                    c_tags.append(f'<c r="{ref}"><f>{escape(raw[1:])}</f></c>')
                else:
                    try:
                        float(raw)
                        c_tags.append(f'<c r="{ref}"><v>{escape(raw)}</v></c>')
                    except Exception:
                        c_tags.append(f'<c r="{ref}" t="inlineStr"><is><t>{escape(raw)}</t></is></c>')
            row_tags.append(f'<row r="{rnum}">' + "".join(c_tags) + "</row>")
        sheet_xmls.append((str(sh.get("name", "Sheet1"))[:31], '<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>' + "".join(row_tags) + "</sheetData></worksheet>"))
    with zipfile.ZipFile(out_path, "w", zipfile.ZIP_DEFLATED) as zf:
        ct_sheets = "".join(f'<Override PartName="/xl/worksheets/sheet{i+1}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>' for i in range(len(sheet_xmls)))
        zf.writestr("[Content_Types].xml", f'<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>{ct_sheets}</Types>')
        zf.writestr("_rels/.rels", '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>')
        wb_sheets = "".join(f'<sheet name="{escape(name)}" sheetId="{i+1}" r:id="rId{i+1}"/>' for i, (name, _) in enumerate(sheet_xmls))
        zf.writestr("xl/workbook.xml", f'<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>{wb_sheets}</sheets></workbook>')
        wb_rels = "".join(f'<Relationship Id="rId{i+1}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{i+1}.xml"/>' for i in range(len(sheet_xmls)))
        zf.writestr("xl/_rels/workbook.xml.rels", f'<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{wb_rels}</Relationships>')
        for i, (_, xml_body) in enumerate(sheet_xmls):
            zf.writestr(f"xl/worksheets/sheet{i+1}.xml", xml_body)
`;
    await execFileAsync(py, ["-c", pyScript, JSON.stringify(wb), outPath], { timeout: 20000 });
    return { path: outPath, workbook: wb };
  }

  function toMarkdownSummary(wb, selectedCell = "") {
    const sheet = wb.sheets[wb.activeSheet || 0] || wb.sheets[0];
    const lines = [`Workbook: ${wb.title} (Sheet: ${sheet.name})`];
    if (selectedCell) lines.push(`Selected cell: ${selectedCell}`);
    const entries = Object.entries(sheet.cells).sort();
    for (const [ref, cell] of entries.slice(0, 80)) {
      const cite = cell.citation?.source ? ` [Cite: ${cell.citation.source}${cell.citation.note ? " — " + cell.citation.note : ""}]` : "";
      const f = cell.raw && cell.raw !== cell.value ? ` (formula: ${cell.raw})` : "";
      lines.push(`- ${ref}: ${cell.value}${f}${cite}`);
    }
    return lines.join("\n");
  }

  return {
    init,
    listSnapshot,
    getWorkbook,
    createWorkbook,
    selectSheet,
    listLocalExcelFiles,
    openLocalExcelFile,
    updateCell,
    applyOperations,
    exportXlsx,
    toMarkdownSummary
  };
}
