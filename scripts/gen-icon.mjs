import { deflateSync } from "node:zlib";
import { writeFileSync, mkdirSync } from "node:fs";
import { dirname, resolve } from "node:path";

const S = 1024;
const px = new Float32Array(S * S * 4);

const lerp = (a, b, t) => a + (b - a) * t;
const clamp01 = (v) => Math.max(0, Math.min(1, v));
const smooth = (e0, e1, x) => { const t = clamp01((x - e0) / (e1 - e0)); return t * t * (3 - 2 * t); };
const hex = (h) => [parseInt(h.slice(1, 3), 16), parseInt(h.slice(3, 5), 16), parseInt(h.slice(5, 7), 16)];
const mix = (a, b, t) => [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)];
const over = (dst, i, rgb, a) => {
  if (a <= 0) return;
  const da = dst[i + 3];
  const outA = a + da * (1 - a);
  if (outA <= 0) return;
  dst[i] = (rgb[0] * a + dst[i] * da * (1 - a)) / outA;
  dst[i + 1] = (rgb[1] * a + dst[i + 1] * da * (1 - a)) / outA;
  dst[i + 2] = (rgb[2] * a + dst[i + 2] * da * (1 - a)) / outA;
  dst[i + 3] = outA;
};

// rounded square mask
function rrectSd(x, y, cx, cy, hw, hh, r) {
  const qx = Math.abs(x - cx) - hw + r;
  const qy = Math.abs(y - cy) - hh + r;
  return Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) + Math.min(Math.max(qx, qy), 0) - r;
}

const pts = [[96, 540], [318, 540], [410, 392], [516, 712], [608, 466], [668, 540], [928, 540]];
function distSeg(px_, py_, ax, ay, bx, by) {
  const dx = bx - ax, dy = by - ay;
  const t = clamp01(((px_ - ax) * dx + (py_ - ay) * dy) / (dx * dx + dy * dy));
  return Math.hypot(px_ - (ax + dx * t), py_ - (ay + dy * t));
}
function distPolyline(x, y) {
  let d = Infinity;
  for (let i = 0; i < pts.length - 1; i++) {
    d = Math.min(d, distSeg(x, y, pts[i][0], pts[i][1], pts[i + 1][0], pts[i + 1][1]));
  }
  return d;
}

const navy0 = hex("#0a1022"), navy1 = hex("#16224a");
const cyan = hex("#22d3ee"), violet = hex("#7c5cff"), pink = hex("#f472b6");
const white = [235, 244, 255];

for (let y = 0; y < S; y++) {
  for (let x = 0; x < S; x++) {
    const i = (y * S + x) * 4;
    const sd = rrectSd(x + 0.5, y + 0.5, 512, 512, 468, 468, 214);
    const mask = 1 - smooth(-1, 1, sd);
    if (mask <= 0) continue;
    // base vertical gradient
    let col = mix(navy0, navy1, y / S);
    // soft glows
    const g1 = Math.exp(-((x - 250) ** 2 + (y - 190) ** 2) / (2 * 300 ** 2));
    const g2 = Math.exp(-((x - 800) ** 2 + (y - 850) ** 2) / (2 * 320 ** 2));
    col = mix(col, violet, g1 * 0.42);
    col = mix(col, cyan, g2 * 0.32);
    // inner top highlight
    const rim = smooth(6, 0, Math.abs(sd + 5)) * smooth(0, 1, (x + y) / S * 1.4 - 0.25);
    col = mix(col, white, rim * 0.28);
    let a = mask;

    // ring
    const r = Math.hypot(x - 512, y - 512);
    const ring = (1 - smooth(-1.2, 1.2, Math.abs(r - 372) - 9));
    const ringFade = 0.22 * (0.55 + 0.45 * Math.cos(Math.atan2(y - 512, x - 512) - 0.8));
    // pulse wave stroke
    const d = distPolyline(x, y);
    const stroke = (1 - smooth(0, 2.2, d - 27));
    const glowWide = Math.exp(-(d * d) / (2 * 78 ** 2));
    const tx = clamp01((x - 96) / (928 - 96));
    let waveCol = tx < 0.5 ? mix(cyan, violet, tx / 0.5) : mix(violet, pink, (tx - 0.5) / 0.5);

    col = mix(col, waveCol, glowWide * 0.34);
    col = mix(col, waveCol, stroke);
    col = mix(col, white, stroke * 0.22 * smooth(0, 1, 1 - Math.abs(d - 9) / 12));

    over(px, i, col, a * (1 - ring * 0.0));
    over(px, i, waveCol, 0); // no-op
    // apply ring on top
    over(px, i, mix(cyan, violet, 0.5), ring * ringFade);
  }
}

// encode PNG
function crc32(buf) {
  let c, crc = 0xffffffff;
  for (let n = 0; n < buf.length; n++) {
    c = (crc ^ buf[n]) & 0xff;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    crc = (crc >>> 8) ^ c;
  }
  return (crc ^ 0xffffffff) >>> 0;
}
function chunk(type, data) {
  const len = Buffer.alloc(4); len.writeUInt32BE(data.length);
  const td = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const crc = Buffer.alloc(4); crc.writeUInt32BE(crc32(td));
  return Buffer.concat([len, td, crc]);
}
const raw = Buffer.alloc((S * 4 + 1) * S);
for (let y = 0; y < S; y++) {
  raw[y * (S * 4 + 1)] = 0;
  for (let x = 0; x < S; x++) {
    const i = (y * S + x) * 4, o = y * (S * 4 + 1) + 1 + x * 4;
    raw[o] = Math.round(clamp01(px[i] / 255) * 255);
    raw[o + 1] = Math.round(clamp01(px[i + 1] / 255) * 255);
    raw[o + 2] = Math.round(clamp01(px[i + 2] / 255) * 255);
    raw[o + 3] = Math.round(clamp01(px[i + 3]) * 255);
  }
}
const ihdr = Buffer.alloc(13);
ihdr.writeUInt32BE(S, 0); ihdr.writeUInt32BE(S, 4); ihdr[8] = 8; ihdr[9] = 6;
const png = Buffer.concat([
  Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
  chunk("IHDR", ihdr),
  chunk("IDAT", deflateSync(raw, { level: 9 })),
  chunk("IEND", Buffer.alloc(0)),
]);
const out = resolve("scripts/app-icon.png");
mkdirSync(dirname(out), { recursive: true });
writeFileSync(out, png);
console.log("icon written", out, png.length);
