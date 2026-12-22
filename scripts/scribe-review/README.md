# Site Review CLI (`scripts/scribe-review`)

Capture any multi-page website into Kindle Scribe-proportioned (`1488x1984`, 3:4 portrait) e-ink markup sheets and a bookmarked write-on PDF, publish the packet to the Notebook bridge (`/review`), and pull returned crimson redlines back into your workspace.

## Prerequisites (for capture)

Python 3.10+ with `playwright` (Chromium), `Pillow`, and `pymupdf`:

```bash
pip install playwright pillow pymupdf
playwright install chromium
```

## Capture & Publish a Website

```bash
node scripts/scribe-review/send-site-to-scribe.mjs \
  --url https://example.com \
  --source ./my-website-repo \
  --title "My Website"
```

What this does:

1. Reads `sitemap.xml` (or explicit `--urls`) and maps each route to its local source file under `--source`.
2. Renders every page in headless Chromium at 2x DPI with reduced motion enabled so scroll-revealed sections appear cleanly.
3. Splits tall routes along inter-section whitespace gaps into framed e-ink sheets with route/file headers and a bottom dot-grid **Edit Notes** pad, plus a Sheet 1 **Cover & Route Checklist**.
4. Compiles a bookmarked 3:4 Kindle Scribe PDF and publishes the entire deck to `http://127.0.0.1:8791/api/review/packets` using your local `live-page-write.token`.
5. If `KINDLE_SSH_HOST` is set and reachable, optionally copies the offline PDF to `/mnt/us/documents/`.

## Mark Up & Send Edits Back

Open `/review` (or `/remote/<key>/review`, or tap **Review** from Live Page) on your Kindle Scribe:

- Flip page-by-page or jump directly via the **Sheets** index drawer.
- Draw circles, cross-outs, arrows, and handwritten instructions; strokes auto-save per sheet.
- Tap **Send Edits** -> **Send All Edits Back** to composite crimson redlines (`annotated/sheet-NNN-redline.png`), run optional vision OCR, and mirror `EDITS.md` + `edits.json` into both the bridge data directory and your project's `scribe-reviews/returns/latest/`.

## Pull Returned Edits

```bash
node scripts/scribe-review/pull-scribe-edits.mjs --dir ./my-website-repo/scribe-reviews
```
