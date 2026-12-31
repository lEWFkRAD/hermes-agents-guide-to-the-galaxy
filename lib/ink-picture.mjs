// Turns pen strokes from the tablet into a picture that a vision model can read.
import zlib from "node:zlib";

const MARGIN = 28;
const LONGEST_SIDE = 1400;

const CRC = Uint32Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});

function chunk(type, data) {
  const body = Buffer.concat([Buffer.from(type, "latin1"), data]);
  let crc = 0xffffffff;
  for (const byte of body) crc = CRC[(crc ^ byte) & 255] ^ (crc >>> 8);
  const out = Buffer.alloc(body.length + 8);
  out.writeUInt32BE(data.length, 0);
  body.copy(out, 4);
  out.writeUInt32BE((crc ^ 0xffffffff) >>> 0, body.length + 4);
  return out;
}

export function grayPng(width, height, pixels) {
  const head = Buffer.alloc(13);
  head.writeUInt32BE(width, 0);
  head.writeUInt32BE(height, 4);
  head[8] = 8;
  const rows = Buffer.alloc((width + 1) * height);
  for (let y = 0; y < height; y++) rows.set(pixels.subarray(y * width, (y + 1) * width), y * (width + 1) + 1);
  return Buffer.concat([
    Buffer.from("89504e470d0a1a0a", "hex"),
    chunk("IHDR", head), chunk("IDAT", zlib.deflateSync(rows, { level: 6 })), chunk("IEND", Buffer.alloc(0))
  ]);
}

export function inkBounds(strokes) {
  const box = { left: Infinity, top: Infinity, right: -Infinity, bottom: -Infinity };
  for (const { points } of strokes) {
    for (const [x, y] of points) {
      box.left = Math.min(box.left, x);
      box.right = Math.max(box.right, x);
      box.top = Math.min(box.top, y);
      box.bottom = Math.max(box.bottom, y);
    }
  }
  return box;
}

/** A black on white PNG of the strokes, cropped to them. Points are [x, y, thickness]. */
export function inkPicture(strokes) {
  const box = inkBounds(strokes);
  if (!Number.isFinite(box.left)) throw new Error("There is no ink to draw");
  const scale = Math.min(1, LONGEST_SIDE / (Math.max(box.right - box.left, box.bottom - box.top) + MARGIN * 2));
  const width = Math.max(64, Math.ceil((box.right - box.left + MARGIN * 2) * scale));
  const height = Math.max(64, Math.ceil((box.bottom - box.top + MARGIN * 2) * scale));
  const pixels = new Uint8Array(width * height).fill(255);

  const line = (x0, y0, x1, y1, r) => {
    const dx = x1 - x0, dy = y1 - y0, long = dx * dx + dy * dy;
    const [left, right] = [Math.max(0, Math.floor(Math.min(x0, x1) - r - 1)), Math.min(width - 1, Math.ceil(Math.max(x0, x1) + r + 1))];
    const [top, bottom] = [Math.max(0, Math.floor(Math.min(y0, y1) - r - 1)), Math.min(height - 1, Math.ceil(Math.max(y0, y1) + r + 1))];
    for (let y = top; y <= bottom; y++) {
      for (let x = left; x <= right; x++) {
        const along = long ? Math.min(1, Math.max(0, ((x - x0) * dx + (y - y0) * dy) / long)) : 0;
        const away = Math.hypot(x - x0 - along * dx, y - y0 - along * dy);
        const dark = Math.min(1, Math.max(0, r + 0.5 - away));
        const at = y * width + x;
        pixels[at] = Math.min(pixels[at], Math.round(255 * (1 - dark)));
      }
    }
  };
  for (const { points } of strokes) {
    let before = points[0];
    for (const point of points) {
      const r = Math.max(0.9, ((point[2] || 6) * scale) / 2);
      line((before[0] - box.left + MARGIN) * scale, (before[1] - box.top + MARGIN) * scale,
        (point[0] - box.left + MARGIN) * scale, (point[1] - box.top + MARGIN) * scale, r);
      before = point;
    }
  }
  return grayPng(width, height, pixels);
}
