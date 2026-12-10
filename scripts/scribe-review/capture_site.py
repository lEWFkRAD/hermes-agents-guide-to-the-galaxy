#!/usr/bin/env python3
"""
capture_site.py — Capture an entire website into Kindle Scribe-optimized
3:4 portrait markup sheets + bookmarked multi-page PDF + structured manifest.

Usage:
  python capture_site.py --url https://example.com --source ./my-site --out ./scribe-reviews/packet
"""

import argparse
import hashlib
import io
import json
import os
import re
import sys
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
from datetime import datetime, timezone
from pathlib import Path

import pymupdf
from PIL import Image, ImageDraw, ImageEnhance, ImageFilter, ImageFont
from playwright.sync_api import sync_playwright

SHEET_W = 1488
SHEET_H = 1984
MARGIN_X = 40
HEADER_H = 96
FOOTER_H = 44
NOTES_MIN_H = 380
FRAME_TOP = HEADER_H + 16
FRAME_W = SHEET_W - (MARGIN_X * 2)
MAX_CONTENT_H = SHEET_H - FRAME_TOP - NOTES_MIN_H - FOOTER_H - 20


def load_font(candidates, size):
    for candidate in candidates:
        if os.path.exists(candidate):
            try:
                return ImageFont.truetype(candidate, size)
            except Exception:
                pass
    return ImageFont.load_default()


FONT_SANS_BOLD = lambda sz: load_font([
    r"C:\Windows\Fonts\segoeuib.ttf",
    r"C:\Windows\Fonts\arialbd.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
], sz)

FONT_SANS = lambda sz: load_font([
    r"C:\Windows\Fonts\segoeui.ttf",
    r"C:\Windows\Fonts\arial.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
], sz)

FONT_MONO_BOLD = lambda sz: load_font([
    r"C:\Windows\Fonts\consolab.ttf",
    r"C:\Windows\Fonts\courbd.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf",
], sz)

FONT_MONO = lambda sz: load_font([
    r"C:\Windows\Fonts\consola.ttf",
    r"C:\Windows\Fonts\cour.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
], sz)


def normalize_route(url):
    parsed = urllib.parse.urlparse(url)
    route = parsed.path or "/"
    if not route.startswith("/"):
        route = "/" + route
    if route != "/" and not route.endswith("/") and "." not in route.rsplit("/", 1)[-1]:
        route += "/"
    return route


def discover_urls(base_url, sitemap_url=None, explicit_urls=None):
    if explicit_urls:
        return [u.strip() for u in explicit_urls if u.strip()]

    base = base_url.rstrip("/")
    sm_url = sitemap_url or f"{base}/sitemap.xml"
    urls = []
    try:
        req = urllib.request.Request(sm_url, headers={"User-Agent": "ScribeReviewCapture/1.0"})
        with urllib.request.urlopen(req, timeout=20) as resp:
            xml_bytes = resp.read()
        root = ET.fromstring(xml_bytes)
        for elem in root.iter():
            if elem.tag.endswith("loc") and elem.text:
                loc = elem.text.strip()
                if loc and loc not in urls:
                    urls.append(loc)
    except Exception as exc:
        print(f"[warn] Could not read sitemap {sm_url}: {exc}", file=sys.stderr)

    if not urls:
        urls = [base + "/"]
    return urls


def map_source_file(route, source_dir):
    if not source_dir:
        return ""
    src = Path(source_dir)
    if not src.exists():
        return ""

    slug = route.strip("/")
    candidates = []
    if not slug:
        candidates = [
            src / "app" / "page.tsx",
            src / "app" / "page.jsx",
            src / "src" / "app" / "page.tsx",
            src / "pages" / "index.tsx",
            src / "public" / "index.html",
            src / "index.html",
        ]
    else:
        parts = Path(*slug.split("/"))
        candidates = [
            src / "app" / parts / "page.tsx",
            src / "app" / parts / "page.jsx",
            src / "src" / "app" / parts / "page.tsx",
            src / "pages" / f"{slug}.tsx",
            src / "public" / parts / "index.html",
            src / "public" / f"{slug}.html",
            src / parts / "index.html",
        ]

    for candidate in candidates:
        if candidate.is_file():
            try:
                return str(candidate.relative_to(src)).replace("\\", "/")
            except ValueError:
                return str(candidate)
    return ""


def find_smart_slice_breaks(img, max_slice_h, min_slice_h=480):
    """
    Choose clean vertical split Y coordinates that avoid cutting across
    text lines or dense graphics by scanning for low-variance horizontal
    whitespace/solid bands near each target cut.
    """
    w, h = img.size
    if h <= max_slice_h:
        return [(0, h)]

    gray = img.convert("L")
    # Downsample width slightly for fast row energy analysis
    probe_w = min(w, 360)
    probe = gray.resize((probe_w, h), Image.Resampling.BILINEAR)
    px = probe.load()

    def row_energy(y):
        # Low energy = uniform/blank row (white or solid dark band).
        # Also penalize rows that differ sharply from their neighbor above.
        total_diff = 0
        non_white = 0
        prev = px[0, y]
        for x in range(1, probe_w):
            v = px[x, y]
            total_diff += abs(v - prev)
            if v < 245:
                non_white += 1
            prev = v
        # Prefer pure whitespace/solid uniform horizontal bands
        return total_diff + (non_white * 0.45)

    slices = []
    y = 0
    while y < h:
        remaining = h - y
        if remaining <= max_slice_h:
            slices.append((y, h))
            break

        target = y + max_slice_h
        search_lo = max(y + 420, target - 560)
        search_hi = min(h - 100, target)

        best_y = target
        best_score = float("inf")
        if search_hi > search_lo:
            for cand in range(search_lo, search_hi, 2):
                # Measure a 16px band around cand so we strongly prefer genuine
                # inter-section whitespace gaps over cutting inside photos/text.
                band = 0.0
                for dy in (-8, -4, 0, 4, 8):
                    yy = max(0, min(h - 1, cand + dy))
                    band += row_energy(yy)
                dist_penalty = abs(target - cand) * 0.12
                score = band + dist_penalty
                if score < best_score:
                    best_score = score
                    best_y = cand

        slices.append((y, best_y))
        y = best_y

    return slices


def tune_for_eink(img):
    """
    Convert captured webpage frame to crisp e-ink-tuned grayscale RGB:
    boosts contrast slightly and sharpens fine typography so hairlines
    stay razor-clear at 300 PPI e-ink, while keeping RGB mode for redline compositing.
    """
    gray = img.convert("L")
    gray = ImageEnhance.Contrast(gray).enhance(1.12)
    gray = gray.filter(ImageFilter.UnsharpMask(radius=0.8, percent=70, threshold=3))
    return gray.convert("RGB")


def draw_dot_grid(draw, x0, y0, x1, y1, step=36):
    dot_color = (196, 196, 196)
    y = y0 + 28
    while y < y1 - 8:
        x = x0 + 22
        while x < x1 - 12:
            draw.rectangle([x, y, x + 2, y + 2], fill=dot_color)
            x += step
        y += step


def compose_page_sheet(
    slice_img,
    site_label,
    route,
    title,
    source_file,
    sheet_num,
    total_sheets,
    route_sheet_idx,
    route_sheet_total,
):
    canvas = Image.new("RGB", (SHEET_W, SHEET_H), (255, 255, 255))
    draw = ImageDraw.Draw(canvas)

    f_eyebrow = FONT_MONO_BOLD(18)
    f_route = FONT_SANS_BOLD(28)
    f_meta = FONT_MONO(17)
    f_small = FONT_MONO_BOLD(15)

    # Top Masthead
    top_label = f"{site_label.upper()}  ·  SITE REVIEW"
    draw.text((MARGIN_X, 18), top_label, fill=(75, 75, 75), font=f_eyebrow)

    sheet_badge = f"SHEET {sheet_num:02d} / {total_sheets:02d}"
    badge_bbox = draw.textbbox((0, 0), sheet_badge, font=f_eyebrow)
    badge_w = badge_bbox[2] - badge_bbox[0]
    draw.text((SHEET_W - MARGIN_X - badge_w, 18), sheet_badge, fill=(17, 17, 17), font=f_eyebrow)

    route_display = route
    if route_sheet_total > 1:
        route_display = f"{route}  ({route_sheet_idx} of {route_sheet_total})"
    draw.text((MARGIN_X, 46), route_display, fill=(17, 17, 17), font=f_route)

    right_meta = source_file if source_file else (title[:44] if title else "")
    if right_meta:
        meta_bbox = draw.textbbox((0, 0), right_meta, font=f_meta)
        meta_w = meta_bbox[2] - meta_bbox[0]
        draw.text((SHEET_W - MARGIN_X - meta_w, 55), right_meta, fill=(68, 68, 68), font=f_meta)

    # Heavy e-ink masthead divider
    draw.rectangle([MARGIN_X, HEADER_H - 4, SHEET_W - MARGIN_X, HEADER_H], fill=(17, 17, 17))

    # Paste crisp webpage slice inside framed box
    frame_y = FRAME_TOP
    sw, sh = slice_img.size
    paste_x = MARGIN_X + max(0, (FRAME_W - sw) // 2)
    canvas.paste(slice_img, (paste_x, frame_y))

    # Crisp 2px border around webpage frame
    draw.rectangle(
        [paste_x - 2, frame_y - 2, paste_x + sw + 1, frame_y + sh + 1],
        outline=(17, 17, 17),
        width=2,
    )

    # Continuation markers placed cleanly in the outer margin (never overlapping site text)
    if route_sheet_idx > 1:
        tag = "CONT. FROM PREV SHEET"
        tb = draw.textbbox((0, 0), tag, font=f_small)
        tw = tb[2] - tb[0]
        draw.text((SHEET_W - MARGIN_X - tw, HEADER_H + 1), tag, fill=(75, 75, 75), font=f_small)

    # Dedicated Stylus Notes / Redline Pad below webpage slice
    notes_top = frame_y + sh + 26
    if route_sheet_idx < route_sheet_total:
        tag = "CONTINUES ON NEXT SHEET ->"
        tb = draw.textbbox((0, 0), tag, font=f_small)
        tw = tb[2] - tb[0]
        draw.text((SHEET_W - MARGIN_X - tw, frame_y + sh + 5), tag, fill=(55, 55, 55), font=f_small)
    notes_bottom = SHEET_H - FOOTER_H
    if notes_bottom - notes_top >= 120:
        draw.rectangle([MARGIN_X, notes_top, SHEET_W - MARGIN_X, notes_top + 2], fill=(17, 17, 17))
        draw.text(
            (MARGIN_X, notes_top + 10),
            "EDIT NOTES  ·  MARK UP DIRECTLY ABOVE OR WRITE EDITS BELOW",
            fill=(55, 55, 55),
            font=f_small,
        )
        draw_dot_grid(draw, MARGIN_X, notes_top + 30, SHEET_W - MARGIN_X, notes_bottom - 6, step=36)

    # Clean Footer
    footer_y = SHEET_H - FOOTER_H + 10
    draw.rectangle([MARGIN_X, footer_y - 8, SHEET_W - MARGIN_X, footer_y - 7], fill=(180, 180, 180))
    footer_left = f"{title[:72]}" if title else route
    draw.text((MARGIN_X, footer_y), footer_left, fill=(85, 85, 85), font=f_meta)
    footer_right = f"PAGE {sheet_num} OF {total_sheets}"
    frb = draw.textbbox((0, 0), footer_right, font=f_small)
    draw.text((SHEET_W - MARGIN_X - (frb[2] - frb[0]), footer_y + 2), footer_right, fill=(55, 55, 55), font=f_small)

    return canvas


def compose_cover_sheet(site_title, site_url, captured_at, route_entries, total_sheets):
    canvas = Image.new("RGB", (SHEET_W, SHEET_H), (255, 255, 255))
    draw = ImageDraw.Draw(canvas)

    f_eyebrow = FONT_MONO_BOLD(20)
    f_h1 = FONT_SANS_BOLD(54)
    f_sub = FONT_SANS(24)
    f_sec = FONT_MONO_BOLD(19)
    f_row = FONT_MONO_BOLD(20)
    f_row_meta = FONT_MONO(17)

    # Top Masthead
    draw.text((MARGIN_X, 34), "KINDLE SCRIBE  ·  FULL-SITE MARKUP PACKET", fill=(70, 70, 70), font=f_eyebrow)
    sheet_badge = f"SHEET 01 / {total_sheets:02d}"
    bb = draw.textbbox((0, 0), sheet_badge, font=f_eyebrow)
    draw.text((SHEET_W - MARGIN_X - (bb[2] - bb[0]), 34), sheet_badge, fill=(17, 17, 17), font=f_eyebrow)

    draw.rectangle([MARGIN_X, 72, SHEET_W - MARGIN_X, 78], fill=(17, 17, 17))

    draw.text((MARGIN_X, 102), site_title, fill=(17, 17, 17), font=f_h1)
    draw.text(
        (MARGIN_X, 174),
        f"{site_url}   ·   {len(route_entries)} routes   ·   {total_sheets} sheets   ·   {captured_at[:10]}",
        fill=(65, 65, 65),
        font=f_sub,
    )

    # Instructions callout bar
    box_y = 224
    draw.rectangle([MARGIN_X, box_y, SHEET_W - MARGIN_X, box_y + 92], outline=(17, 17, 17), width=3)
    draw.text((MARGIN_X + 24, box_y + 18), "HOW TO REVIEW:", fill=(17, 17, 17), font=f_sec)
    draw.text(
        (MARGIN_X + 24, box_y + 48),
        "Flip page by page, circle / cross out / handwrite edits on any sheet, then tap SEND EDITS.",
        fill=(34, 34, 34),
        font=f_sub,
    )

    # 2-Column Route Index with Checkboxes
    idx_top = 348
    draw.text((MARGIN_X, idx_top), "SITE ROUTE INDEX", fill=(17, 17, 17), font=f_sec)
    draw.rectangle([MARGIN_X, idx_top + 30, SHEET_W - MARGIN_X, idx_top + 33], fill=(17, 17, 17))

    col_w = (SHEET_W - MARGIN_X * 2 - 36) // 2
    rows_per_col = (len(route_entries) + 1) // 2
    row_h = 44
    start_y = idx_top + 50

    for idx, entry in enumerate(route_entries):
        col = 0 if idx < rows_per_col else 1
        row = idx if col == 0 else idx - rows_per_col
        x = MARGIN_X + col * (col_w + 36)
        y = start_y + row * row_h

        # Checkbox
        draw.rectangle([x, y + 4, x + 22, y + 26], outline=(17, 17, 17), width=2)
        route_txt = entry["route"]
        if len(route_txt) > 31:
            route_txt = route_txt[:29] + ".."
        draw.text((x + 34, y + 2), route_txt, fill=(17, 17, 17), font=f_row)

        if entry["startSheet"] == entry["endSheet"]:
            pg_txt = f"p.{entry['startSheet']:02d}"
        else:
            pg_txt = f"p.{entry['startSheet']:02d}-{entry['endSheet']:02d}"
        pb = draw.textbbox((0, 0), pg_txt, font=f_row_meta)
        draw.text((x + col_w - (pb[2] - pb[0]), y + 5), pg_txt, fill=(65, 65, 65), font=f_row_meta)

        draw.line([(x, y + row_h - 6), (x + col_w, y + row_h - 6)], fill=(215, 215, 215), width=1)

    # Global site notes dot-grid pad
    notes_top = start_y + rows_per_col * row_h + 34
    notes_bottom = SHEET_H - FOOTER_H
    if notes_bottom - notes_top >= 180:
        draw.rectangle([MARGIN_X, notes_top, SHEET_W - MARGIN_X, notes_top + 3], fill=(17, 17, 17))
        draw.text(
            (MARGIN_X, notes_top + 14),
            "GLOBAL SITE NOTES  ·  TONE, LAYOUT, TYPOGRAPHY, NAVIGATION, OVERALL DIRECTION",
            fill=(55, 55, 55),
            font=f_sec,
        )
        draw_dot_grid(draw, MARGIN_X, notes_top + 40, SHEET_W - MARGIN_X, notes_bottom - 6, step=36)

    footer_y = SHEET_H - FOOTER_H + 10
    draw.rectangle([MARGIN_X, footer_y - 8, SHEET_W - MARGIN_X, footer_y - 7], fill=(180, 180, 180))
    draw.text((MARGIN_X, footer_y), f"{site_title} — Complete Site Markup Packet", fill=(85, 85, 85), font=f_row_meta)
    return canvas


def build_pdf(sheet_paths, route_entries, pdf_path, site_title):
    # Exact Kindle Scribe 10.2" 3:4 physical page size (6.2 in x 8.267 in -> 446.4 x 595.2 pt)
    page_w_pt = 446.4
    page_h_pt = 595.2
    doc = pymupdf.open()
    for sheet_path in sheet_paths:
        page = doc.new_page(width=page_w_pt, height=page_h_pt)
        rect = pymupdf.Rect(0, 0, page_w_pt, page_h_pt)
        page.insert_image(rect, filename=str(sheet_path))

    toc = [[1, f"{site_title} — Cover & Index", 1]]
    for entry in route_entries:
        toc.append([1, f"{entry['route']}  ({entry['title'][:42]})", entry["startSheet"]])
    doc.set_toc(toc)
    doc.set_metadata({
        "title": f"{site_title} — Kindle Scribe Markup Packet",
        "author": "Onyx Intelligence Systems / Scribe Review Studio",
        "subject": "Full-site visual review and redline markup packet",
    })
    pdf_path.parent.mkdir(parents=True, exist_ok=True)
    doc.save(str(pdf_path), deflate=True, garbage=3)
    doc.close()


def capture_site(args):
    base_url = args.url.rstrip("/")
    parsed_base = urllib.parse.urlparse(base_url)
    site_host = parsed_base.netloc or base_url
    site_title = args.title or site_host
    captured_at = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

    out_dir = Path(args.out).resolve()
    pages_dir = out_dir / "pages"
    raw_dir = out_dir / "raw"
    pages_dir.mkdir(parents=True, exist_ok=True)
    if args.keep_raw:
        raw_dir.mkdir(parents=True, exist_ok=True)

    urls = discover_urls(base_url, sitemap_url=args.sitemap, explicit_urls=args.urls)
    print(f"[capture] Discovered {len(urls)} route(s) for {base_url}")

    captured_routes = []
    with sync_playwright() as pw:
        browser = pw.chromium.launch(headless=True)
        context = browser.new_context(
            viewport={"width": args.viewport_width, "height": 900},
            device_scale_factor=2,
            reduced_motion="reduce",
        )
        page = context.new_page()

        for idx, url in enumerate(urls, start=1):
            route = normalize_route(url)
            print(f"[capture] ({idx}/{len(urls)}) {route} -> {url}")
            try:
                page.goto(url, wait_until="networkidle", timeout=45000)
            except Exception:
                page.goto(url, wait_until="load", timeout=45000)

            # Ensure web fonts, images, reveals, and any canvases finish rendering
            page.evaluate("""async () => {
                if (document.fonts && document.fonts.ready) {
                    await document.fonts.ready;
                }
                document.querySelectorAll('[data-reveal]').forEach(el => {
                    el.setAttribute('data-revealed', 'true');
                });
                const imgs = Array.from(document.images || []);
                await Promise.all(imgs.map(img => img.complete ? Promise.resolve() : new Promise(res => {
                    img.addEventListener('load', res, { once: true });
                    img.addEventListener('error', res, { once: true });
                    setTimeout(res, 3000);
                })));
                window.scrollTo(0, 0);
            }""")
            page.wait_for_timeout(450)

            title = (page.title() or route).strip()
            png_bytes = page.screenshot(full_page=True, type="png")
            if args.keep_raw:
                safe_name = re.sub(r"[^a-zA-Z0-9_-]+", "_", route.strip("/") or "home")
                (raw_dir / f"{idx:02d}-{safe_name}.png").write_bytes(png_bytes)

            full_img = Image.open(io.BytesIO(png_bytes)).convert("RGB")
            # Downsample smoothly from 2x viewport (2560px) to exact FRAME_W (1408px)
            scale = FRAME_W / float(full_img.width)
            target_h = max(1, int(round(full_img.height * scale)))
            scaled = full_img.resize((FRAME_W, target_h), Image.Resampling.LANCZOS)
            eink_scaled = tune_for_eink(scaled)

            slice_ranges = find_smart_slice_breaks(eink_scaled, MAX_CONTENT_H)
            source_file = map_source_file(route, args.source)

            captured_routes.append({
                "url": url,
                "route": route,
                "title": title,
                "sourceFile": source_file,
                "image": eink_scaled,
                "slices": slice_ranges,
            })

        browser.close()

    # Sheet 1 is Cover & Route Index; subsequent sheets are captured route slices
    total_sheets = 1 + sum(len(r["slices"]) for r in captured_routes)
    route_entries = []
    running_sheet = 2
    for r in captured_routes:
        start_sheet = running_sheet
        end_sheet = running_sheet + len(r["slices"]) - 1
        route_entries.append({
            "route": r["route"],
            "title": r["title"],
            "url": r["url"],
            "sourceFile": r["sourceFile"],
            "startSheet": start_sheet,
            "endSheet": end_sheet,
            "sheetCount": len(r["slices"]),
        })
        running_sheet = end_sheet + 1

    sheet_records = []
    sheet_paths = []

    # 1. Cover sheet
    cover_img = compose_cover_sheet(site_title, base_url, captured_at, route_entries, total_sheets)
    cover_name = "sheet-001.png"
    cover_path = pages_dir / cover_name
    cover_img.save(str(cover_path), format="PNG", optimize=True)
    sheet_paths.append(cover_path)
    sheet_records.append({
        "page": 1,
        "kind": "cover",
        "route": "COVER / INDEX",
        "title": f"{site_title} — Site Index & Global Notes",
        "url": base_url,
        "sourceFile": "",
        "sheetIndex": 1,
        "sheetTotal": 1,
        "imageFile": f"pages/{cover_name}",
        "width": SHEET_W,
        "height": SHEET_H,
    })

    # 2. Route sheets
    sheet_num = 2
    for r in captured_routes:
        total_for_route = len(r["slices"])
        for slice_idx, (y0, y1) in enumerate(r["slices"], start=1):
            crop = r["image"].crop((0, y0, FRAME_W, y1))
            sheet_img = compose_page_sheet(
                slice_img=crop,
                site_label=site_host,
                route=r["route"],
                title=r["title"],
                source_file=r["sourceFile"],
                sheet_num=sheet_num,
                total_sheets=total_sheets,
                route_sheet_idx=slice_idx,
                route_sheet_total=total_for_route,
            )
            fname = f"sheet-{sheet_num:03d}.png"
            fpath = pages_dir / fname
            sheet_img.save(str(fpath), format="PNG", optimize=True)
            sheet_paths.append(fpath)
            sheet_records.append({
                "page": sheet_num,
                "kind": "route",
                "route": r["route"],
                "title": r["title"],
                "url": r["url"],
                "sourceFile": r["sourceFile"],
                "sheetIndex": slice_idx,
                "sheetTotal": total_for_route,
                "imageFile": f"pages/{fname}",
                "width": SHEET_W,
                "height": SHEET_H,
            })
            sheet_num += 1

    # 3. Compile bookmarked Kindle Scribe PDF
    slug_host = re.sub(r"[^a-z0-9]+", "-", site_host.lower()).strip("-") or "site"
    date_tag = datetime.now().strftime("%Y%m%d")
    pdf_filename = f"{slug_host}-scribe-review-{date_tag}.pdf"
    pdf_path = Path(args.pdf).resolve() if args.pdf else (out_dir / pdf_filename)
    build_pdf(sheet_paths, route_entries, pdf_path, site_title)

    # Also keep a copy inside out_dir if custom --pdf was outside out_dir
    packet_pdf_path = out_dir / pdf_filename
    if pdf_path != packet_pdf_path:
        packet_pdf_path.write_bytes(pdf_path.read_bytes())

    packet_id = args.packet_id or f"{slug_host}-{date_tag}"
    manifest_hash = hashlib.sha256(
        f"{packet_id}:{base_url}:{captured_at}:{total_sheets}".encode("utf-8")
    ).hexdigest()[:12]

    manifest = {
        "version": 1,
        "id": packet_id,
        "revision": f"rev-{manifest_hash}",
        "title": site_title,
        "siteUrl": base_url,
        "sourceDir": str(Path(args.source).resolve()) if args.source else "",
        "callbackDir": str(Path(args.callback_dir).resolve()) if args.callback_dir else "",
        "capturedAt": captured_at,
        "routeCount": len(captured_routes),
        "pageCount": total_sheets,
        "pdfFile": pdf_filename,
        "pdfPath": str(pdf_path),
        "routes": route_entries,
        "pages": sheet_records,
    }
    manifest_path = out_dir / "manifest.json"
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")

    print(f"[capture] Done: {len(captured_routes)} routes -> {total_sheets} Scribe sheets")
    print(f"[capture] Manifest: {manifest_path}")
    print(f"[capture] PDF:      {pdf_path} ({pdf_path.stat().st_size / (1024 * 1024):.2f} MB)")


def main():
    parser = argparse.ArgumentParser(description="Capture a website into Kindle Scribe review sheets and PDF.")
    parser.add_argument("--url", required=True, help="Base website URL (e.g. https://example.com)")
    parser.add_argument("--sitemap", default="", help="Optional explicit sitemap.xml URL")
    parser.add_argument("--urls", nargs="*", help="Optional explicit list of URLs to capture")
    parser.add_argument("--source", default="", help="Optional local project source directory for route->file mapping")
    parser.add_argument("--callback-dir", default="", help="Optional local directory where returned edits should also be saved")
    parser.add_argument("--out", required=True, help="Output packet directory")
    parser.add_argument("--pdf", default="", help="Optional output PDF path")
    parser.add_argument("--title", default="", help="Display title for the packet")
    parser.add_argument("--packet-id", default="", help="Stable packet ID (default: <host>-<YYYYMMDD>)")
    parser.add_argument("--viewport-width", type=int, default=1280, help="Browser viewport width (default: 1280)")
    parser.add_argument("--keep-raw", action="store_true", help="Keep raw full-page PNG captures in out/raw")
    args = parser.parse_args()
    capture_site(args)


if __name__ == "__main__":
    main()
