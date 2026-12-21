#!/usr/bin/env python3
"""
composite_review_page.py — Render vector Scribe ink strokes cleanly onto a
captured site review sheet (high-contrast crimson redline + white halo) AND
produce an isolated black-on-white handwriting crop for vision OCR.

Input JSON via --spec <path> or stdin:
  {
    "baseImage": "abs/path/sheet-002.png",
    "strokes": [{"id": "...", "points": [{"x": 0.1, "y": 0.2}, ...]}],
    "redlineOut": "abs/path/sheet-002-redline.png",
    "inkCropOut": "abs/path/sheet-002-ink.png"
  }
"""

import json
import math
import sys
from pathlib import Path
from PIL import Image, ImageDraw


def draw_polyline(draw, pts, color, width):
    if not pts:
        return
    if len(pts) == 1:
        x, y = pts[0]
        r = max(2, width / 2.0)
        draw.ellipse([x - r, y - r, x + r, y + r], fill=color)
        return
    draw.line(pts, fill=color, width=width, joint="curve")
    # Rounded caps at vertices for crisp stylus feel
    r = max(1.5, width / 2.0)
    for x, y in (pts[0], pts[-1]):
        draw.ellipse([x - r, y - r, x + r, y + r], fill=color)


def main():
    if len(sys.argv) >= 2:
        spec = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
    else:
        spec = json.loads(sys.stdin.read())

    base_path = Path(spec["baseImage"])
    redline_out = Path(spec["redlineOut"])
    ink_crop_out = Path(spec["inkCropOut"])
    strokes = spec.get("strokes") or []

    base = Image.open(base_path).convert("RGBA")
    w, h = base.size

    overlay = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    ov_draw = ImageDraw.Draw(overlay)

    # Also track bounding box of all strokes for tight OCR handwriting crop
    min_x, min_y = w, h
    max_x, max_y = 0, 0
    pixel_strokes = []

    stroke_w = max(5, int(round(w * 0.0042)))
    halo_w = stroke_w + 5

    for stroke in strokes:
        raw_pts = stroke.get("points") or []
        pts = []
        for p in raw_pts:
            try:
                x = float(p["x"]) * w
                y = float(p["y"]) * h
            except Exception:
                continue
            if not (math.isfinite(x) and math.isfinite(y)):
                continue
            x = max(0.0, min(float(w - 1), x))
            y = max(0.0, min(float(h - 1), y))
            pts.append((x, y))
            if x < min_x:
                min_x = x
            if y < min_y:
                min_y = y
            if x > max_x:
                max_x = x
            if y > max_y:
                max_y = y
        if pts:
            pixel_strokes.append(pts)

    # Pass 1: Soft white halo so crimson redlines pop over dark 35mm photos
    for pts in pixel_strokes:
        draw_polyline(ov_draw, pts, (255, 255, 255, 210), halo_w)
    # Pass 2: Bold high-contrast editorial redline crimson
    for pts in pixel_strokes:
        draw_polyline(ov_draw, pts, (198, 29, 35, 255), stroke_w)

    composited = Image.alpha_composite(base, overlay).convert("RGB")
    redline_out.parent.mkdir(parents=True, exist_ok=True)
    composited.save(str(redline_out), format="PNG", optimize=True)

    # Build isolated high-contrast black-on-white crop of the handwriting/markups
    ink_crop_out.parent.mkdir(parents=True, exist_ok=True)
    if pixel_strokes and max_x >= min_x and max_y >= min_y:
        pad = max(36, int(round(max(max_x - min_x, max_y - min_y) * 0.08)))
        cx0 = max(0, int(math.floor(min_x)) - pad)
        cy0 = max(0, int(math.floor(min_y)) - pad)
        cx1 = min(w, int(math.ceil(max_x)) + pad)
        cy1 = min(h, int(math.ceil(max_y)) + pad)
        cw = max(64, cx1 - cx0)
        ch = max(64, cy1 - cy0)
        crop_img = Image.new("RGB", (cw, ch), (255, 255, 255))
        crop_draw = ImageDraw.Draw(crop_img)
        for pts in pixel_strokes:
            shifted = [(x - cx0, y - cy0) for (x, y) in pts]
            draw_polyline(crop_draw, shifted, (17, 17, 17), max(4, stroke_w))
        crop_img.save(str(ink_crop_out), format="PNG", optimize=True)
    else:
        Image.new("RGB", (64, 64), (255, 255, 255)).save(str(ink_crop_out), format="PNG")

    print(json.dumps({
        "ok": True,
        "width": w,
        "height": h,
        "strokeCount": len(pixel_strokes),
        "redlineOut": str(redline_out),
        "inkCropOut": str(ink_crop_out),
    }))


if __name__ == "__main__":
    main()
