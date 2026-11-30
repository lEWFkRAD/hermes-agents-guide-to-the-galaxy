import crypto from "node:crypto";
import { execFile } from "node:child_process";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);

const SUPPORTED_FORMATS = new Set(["html", "pdf", "image", "docx", "xlsx"]);

export function detectArtifactFormat(filename = "", explicitFormat = "") {
  const exp = String(explicitFormat || "").trim().toLowerCase();
  if (SUPPORTED_FORMATS.has(exp)) return exp;
  const ext = path.extname(String(filename || "")).toLowerCase();
  if (ext === ".html" || ext === ".htm") return "html";
  if (ext === ".pdf") return "pdf";
  if (ext === ".docx" || ext === ".doc") return "docx";
  if (ext === ".xlsx" || ext === ".xls" || ext === ".csv") return "xlsx";
  if (ext === ".png" || ext === ".jpg" || ext === ".jpeg" || ext === ".webp" || ext === ".bmp") return "image";
  return "html";
}

function escapeHtml(text) {
  return String(text || "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

async function runPython(script, args = [], timeout = 25000) {
  const py = process.platform === "win32" ? "python" : "python3";
  const { stdout } = await execFileAsync(py, ["-c", script, ...args], {
    timeout,
    maxBuffer: 16 * 1024 * 1024
  });
  return stdout;
}

export async function renderPdfPageToPng(pdfPath, page = 1, width = 1860) {
  const pageNum = Math.max(1, Math.floor(Number(page) || 1));
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), "hermes-pdf-"));
  const outPrefix = path.join(tmpDir, "page");
  try {
    try {
      await execFileAsync(
        "pdftoppm",
        ["-png", "-f", String(pageNum), "-l", String(pageNum), "-scale-to-x", String(width), "-scale-to-y", "-1", pdfPath, outPrefix],
        { timeout: 25000 }
      );
      const files = (await fs.readdir(tmpDir)).filter(f => f.endsWith(".png")).sort();
      if (files.length > 0) {
        const buffer = await fs.readFile(path.join(tmpDir, files[0]));
        return { buffer, page: pageNum };
      }
    } catch {
      /* fallback to PyMuPDF below */
    }
    const outPng = path.join(tmpDir, "fitz.png");
    const pyScript = `
import sys, fitz
doc = fitz.open(sys.argv[1])
p = max(0, min(len(doc) - 1, int(sys.argv[2]) - 1))
page = doc[p]
scale = float(sys.argv[4]) / max(1.0, page.rect.width)
pix = page.get_pixmap(matrix=fitz.Matrix(scale, scale), colorspace=fitz.csGRAY)
pix.save(sys.argv[3])
print(len(doc))
`;
    const out = await runPython(pyScript, [pdfPath, String(pageNum), outPng, String(width)]);
    const buffer = await fs.readFile(outPng);
    return { buffer, page: pageNum, pageCount: Math.max(1, Number(out.trim()) || 1) };
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true }).catch(() => {});
  }
}

export async function inspectPdfInfo(pdfPath) {
  try {
    const pyScript = `
import sys, json, fitz
doc = fitz.open(sys.argv[1])
text = "\\n\\n".join(doc[i].get_text("text")[:1500] for i in range(min(5, len(doc))))
print(json.dumps({"pageCount": len(doc), "previewText": text[:4000]}))
`;
    const out = await runPython(pyScript, [pdfPath], 15000);
    return JSON.parse(out.trim());
  } catch {
    return { pageCount: 1, previewText: "" };
  }
}

export async function convertDocxToPdf(docxPath, outDir) {
  const soffice = process.platform === "win32" ? "soffice" : "libreoffice";
  await execFileAsync(soffice, ["--headless", "--convert-to", "pdf", "--outdir", outDir, docxPath], {
    timeout: 45000
  });
  const base = path.basename(docxPath, path.extname(docxPath));
  return path.join(outDir, `${base}.pdf`);
}

export async function renderSpreadsheetPreviewHtml(filePath, title = "Spreadsheet") {
  const ext = path.extname(filePath).toLowerCase();
  if (ext === ".csv") {
    const raw = await fs.readFile(filePath, "utf8");
    const rows = raw.split(/\r?\n/).filter(Boolean).slice(0, 60).map(r => r.split(","));
    const body = rows.map((row, rIdx) => {
      const tag = rIdx === 0 ? "th" : "td";
      return `<tr>${row.slice(0, 12).map(c => `<${tag}>${escapeHtml(c.trim())}</${tag}>`).join("")}</tr>`;
    }).join("");
    return `<!doctype html><html><head><meta charset="utf-8"><title>${escapeHtml(title)}</title><style>
body{font-family:Georgia,serif;margin:28px;color:#111;background:#fff}
h1{font-size:26px;border-bottom:3px solid #111;padding-bottom:8px}
table{width:100%;border-collapse:collapse;font-size:15px}
th,td{border:1px solid #333;padding:7px 9px;text-align:left}
th{background:#eee;font-weight:700}
</style></head><body><h1>${escapeHtml(title)}</h1><table>${body}</table></body></html>`;
  }
  const pyScript = `
import sys, json, openpyxl
wb = openpyxl.load_workbook(sys.argv[1], data_only=True)
ws = wb.active
rows = []
for r in ws.iter_rows(min_row=1, max_row=60, max_col=12, values_only=True):
    if any(v is not None for v in r):
        rows.append(["" if v is None else str(v) for v in r])
print(json.dumps({"sheet": ws.title, "rows": rows}))
`;
  const out = await runPython(pyScript, [filePath], 20000);
  const parsed = JSON.parse(out.trim());
  const body = (parsed.rows || []).map((row, rIdx) => {
    const tag = rIdx === 0 ? "th" : "td";
    return `<tr>${row.map(c => `<${tag}>${escapeHtml(c)}</${tag}>`).join("")}</tr>`;
  }).join("");
  return `<!doctype html><html><head><meta charset="utf-8"><title>${escapeHtml(title)}</title><style>
body{font-family:Georgia,serif;margin:28px;color:#111;background:#fff}
h1{font-size:26px;border-bottom:3px solid #111;padding-bottom:8px;margin-bottom:6px}
.sub{font-size:13px;color:#444;margin-bottom:14px}
table{width:100%;border-collapse:collapse;font-size:15px}
th,td{border:1px solid #333;padding:7px 9px;text-align:left}
th{background:#eee;font-weight:700}
</style></head><body><h1>${escapeHtml(title)}</h1><div class="sub">Sheet: ${escapeHtml(parsed.sheet || "Sheet1")} · Open in Sheets app to edit formulas &amp; citations</div><table>${body}</table></body></html>`;
}

export async function normalizeImageToPng(filePath) {
  const ext = path.extname(filePath).toLowerCase();
  if (ext === ".png") return fs.readFile(filePath);
  const tmpPng = path.join(os.tmpdir(), `hermes-img-${crypto.randomBytes(4).toString("hex")}.png`);
  try {
    const pyScript = `
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert("L")
im.save(sys.argv[2], "PNG")
`;
    await runPython(pyScript, [filePath, tmpPng], 15000);
    return await fs.readFile(tmpPng);
  } finally {
    await fs.unlink(tmpPng).catch(() => {});
  }
}

export function buildDeployBannerHtml(title, deployUrl) {
  return `<!doctype html><html><head><meta charset="utf-8"><title>${escapeHtml(title)}</title></head><body><h1>${escapeHtml(title)}</h1><p>Deployed live at ${escapeHtml(deployUrl)}</p></body></html>`;
}
