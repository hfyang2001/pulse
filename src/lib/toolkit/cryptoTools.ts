// 密码学与身份认证纯函数（纯 TS 同步实现，不依赖 crypto.subtle，兼容所有 WebView2 环境）
// 包含：MD5 / SHA-1 / SHA-256 / SHA-384 / SHA-512 / HMAC / AES(ECB·CBC·GCM + PKCS7) / JWT 解析与 HS 验签 / UUID 与随机密码

// ===================== 基础字节转换 =====================

const enc = new TextEncoder();
const M64 = 0xffffffffffffffffn;

function u8ToHex(u8: Uint8Array, upper = false): string {
  const s = Array.from(u8, (b) => b.toString(16).padStart(2, "0")).join("");
  return upper ? s.toUpperCase() : s;
}

function u8ToB64(u8: Uint8Array, urlSafe = false): string {
  let bin = "";
  for (let i = 0; i < u8.length; i += 0x8000) bin += String.fromCharCode(...u8.subarray(i, i + 0x8000));
  const b64 = btoa(bin);
  return urlSafe ? b64.replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "") : b64;
}

function b64ToU8(raw: string): Uint8Array {
  let s = raw.replace(/\s+/g, "").replace(/-/g, "+").replace(/_/g, "/");
  const rem = s.length % 4;
  if (rem === 1) throw new Error("Base64 长度不合法");
  if (rem) s += "=".repeat(4 - rem);
  const bin = atob(s);
  const u8 = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) u8[i] = bin.charCodeAt(i);
  return u8;
}

function concatBytes(...arrs: Uint8Array[]): Uint8Array {
  let total = 0;
  for (const a of arrs) total += a.length;
  const out = new Uint8Array(total);
  let off = 0;
  for (const a of arrs) { out.set(a, off); off += a.length; }
  return out;
}

// ===================== 通用哈希（MD5 / SHA-1 / SHA-256 / SHA-512 / SHA-384） =====================

export type HashAlg = "MD5" | "SHA-1" | "SHA-256" | "SHA-384" | "SHA-512";

function padBytes(msg: Uint8Array, blockBytes: number, lenFieldBytes: number, littleEndianLen: boolean): Uint8Array {
  const bitLenHi = Math.floor((msg.length * 8) / 0x100000000);
  const bitLenLo = (msg.length * 8) >>> 0;
  const paddedLen = (((msg.length + 1 + lenFieldBytes + blockBytes - 1) / blockBytes) | 0) * blockBytes;
  const out = new Uint8Array(paddedLen);
  out.set(msg);
  out[msg.length] = 0x80;
  if (littleEndianLen) {
    out[paddedLen - 8] = bitLenLo & 0xff;
    out[paddedLen - 7] = (bitLenLo >>> 8) & 0xff;
    out[paddedLen - 6] = (bitLenLo >>> 16) & 0xff;
    out[paddedLen - 5] = (bitLenLo >>> 24) & 0xff;
    out[paddedLen - 4] = bitLenHi & 0xff;
    out[paddedLen - 3] = (bitLenHi >>> 8) & 0xff;
  } else {
    const dv = new DataView(out.buffer);
    dv.setUint32(paddedLen - 8, bitLenHi >>> 0, false);
    dv.setUint32(paddedLen - 4, bitLenLo >>> 0, false);
  }
  return out;
}

function rotl32(x: number, n: number): number {
  return ((x << n) | (x >>> (32 - n))) | 0;
}

const MD5_S = [
  7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
  5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
  4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
  6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
];
const MD5_K = Array.from({ length: 64 }, (_, i) => Math.floor(Math.abs(Math.sin(i + 1)) * 4294967296) | 0);

function md5Bytes(msg: Uint8Array): Uint8Array {
  const data = padBytes(msg, 64, 8, true);
  let a0 = 0x67452301 | 0, b0 = 0xefcdab89 | 0, c0 = 0x98badcfe | 0, d0 = 0x10325476 | 0;
  const M = new Int32Array(16);
  const dv = new DataView(data.buffer);
  for (let off = 0; off < data.length; off += 64) {
    for (let j = 0; j < 16; j++) M[j] = dv.getInt32(off + j * 4, true);
    let A = a0, B = b0, C = c0, D = d0;
    for (let i = 0; i < 64; i++) {
      let F: number, g: number;
      if (i < 16) { F = (B & C) | (~B & D); g = i; }
      else if (i < 32) { F = (D & B) | (~D & C); g = (5 * i + 1) % 16; }
      else if (i < 48) { F = B ^ C ^ D; g = (3 * i + 5) % 16; }
      else { F = C ^ (B | ~D); g = (7 * i) % 16; }
      const tmp = D;
      D = C;
      C = B;
      B = (B + rotl32((A + F + MD5_K[i] + M[g]) | 0, MD5_S[i])) | 0;
      A = tmp;
    }
    a0 = (a0 + A) | 0; b0 = (b0 + B) | 0; c0 = (c0 + C) | 0; d0 = (d0 + D) | 0;
  }
  const out = new Uint8Array(16);
  const odv = new DataView(out.buffer);
  odv.setInt32(0, a0, true); odv.setInt32(4, b0, true); odv.setInt32(8, c0, true); odv.setInt32(12, d0, true);
  return out;
}

function sha1Bytes(msg: Uint8Array): Uint8Array {
  const data = padBytes(msg, 64, 8, false);
  let h0 = 0x67452301 | 0, h1 = 0xefcdab89 | 0, h2 = 0x98badcfe | 0, h3 = 0x10325476 | 0, h4 = 0xc3d2e1f0 | 0;
  const w = new Int32Array(80);
  const dv = new DataView(data.buffer);
  for (let off = 0; off < data.length; off += 64) {
    for (let i = 0; i < 16; i++) w[i] = dv.getInt32(off + i * 4, false);
    for (let i = 16; i < 80; i++) w[i] = rotl32(w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16], 1);
    let a = h0, b = h1, c = h2, d = h3, e = h4;
    for (let i = 0; i < 80; i++) {
      let f: number, k: number;
      if (i < 20) { f = (b & c) | (~b & d); k = 0x5a827999; }
      else if (i < 40) { f = b ^ c ^ d; k = 0x6ed9eba1; }
      else if (i < 60) { f = (b & c) | (b & d) | (c & d); k = 0x8f1bbcdc; }
      else { f = b ^ c ^ d; k = 0xca62c1d6; }
      const temp = (rotl32(a, 5) + f + e + k + w[i]) | 0;
      e = d; d = c; c = rotl32(b, 30); b = a; a = temp;
    }
    h0 = (h0 + a) | 0; h1 = (h1 + b) | 0; h2 = (h2 + c) | 0; h3 = (h3 + d) | 0; h4 = (h4 + e) | 0;
  }
  const out = new Uint8Array(20);
  const odv = new DataView(out.buffer);
  [h0, h1, h2, h3, h4].forEach((v, i) => odv.setInt32(i * 4, v, false));
  return out;
}

const SHA256_K = new Uint32Array([
  0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
  0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
  0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
  0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
  0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
  0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
  0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
  0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
]);

function rotr32(x: number, n: number): number { return ((x >>> n) | (x << (32 - n))) | 0; }

function sha256Bytes(msg: Uint8Array): Uint8Array {
  const data = padBytes(msg, 64, 8, false);
  const h = new Uint32Array([0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19]);
  const w = new Uint32Array(64);
  const dv = new DataView(data.buffer);
  for (let off = 0; off < data.length; off += 64) {
    for (let i = 0; i < 16; i++) w[i] = dv.getUint32(off + i * 4, false);
    for (let i = 16; i < 64; i++) {
      const s0 = rotr32(w[i - 15], 7) ^ rotr32(w[i - 15], 18) ^ (w[i - 15] >>> 3);
      const s1 = rotr32(w[i - 2], 17) ^ rotr32(w[i - 2], 19) ^ (w[i - 2] >>> 10);
      w[i] = (w[i - 16] + s0 + w[i - 7] + s1) >>> 0;
    }
    let [a, b, c, d, e, f, g, hh] = h;
    for (let i = 0; i < 64; i++) {
      const S1 = rotr32(e, 6) ^ rotr32(e, 11) ^ rotr32(e, 25);
      const ch = (e & f) ^ (~e & g);
      const t1 = (hh + S1 + ch + SHA256_K[i] + w[i]) >>> 0;
      const S0 = rotr32(a, 2) ^ rotr32(a, 13) ^ rotr32(a, 22);
      const maj = (a & b) ^ (a & c) ^ (b & c);
      const t2 = (S0 + maj) >>> 0;
      hh = g; g = f; f = e; e = (d + t1) >>> 0; d = c; c = b; b = a; a = (t1 + t2) >>> 0;
    }
    h[0] = (h[0] + a) >>> 0; h[1] = (h[1] + b) >>> 0; h[2] = (h[2] + c) >>> 0; h[3] = (h[3] + d) >>> 0;
    h[4] = (h[4] + e) >>> 0; h[5] = (h[5] + f) >>> 0; h[6] = (h[6] + g) >>> 0; h[7] = (h[7] + hh) >>> 0;
  }
  const out = new Uint8Array(32);
  const odv = new DataView(out.buffer);
  for (let i = 0; i < 8; i++) odv.setUint32(i * 4, h[i], false);
  return out;
}

const SHA512_K = [
  0x428a2f98d728ae22n, 0x7137449123ef65cdn, 0xb5c0fbcfec4d3b2fn, 0xe9b5dba58189dbbcn,
  0x3956c25bf348b538n, 0x59f111f1b605d019n, 0x923f82a4af194f9bn, 0xab1c5ed5da6d8118n,
  0xd807aa98a3030242n, 0x12835b0145706fben, 0x243185be4ee4b28cn, 0x550c7dc3d5ffb4e2n,
  0x72be5d74f27b896fn, 0x80deb1fe3b1696b1n, 0x9bdc06a725c71235n, 0xc19bf174cf692694n,
  0xe49b69c19ef14ad2n, 0xefbe4786384f25e3n, 0x0fc19dc68b8cd5b5n, 0x240ca1cc77ac9c65n,
  0x2de92c6f592b0275n, 0x4a7484aa6ea6e483n, 0x5cb0a9dcbd41fbd4n, 0x76f988da831153b5n,
  0x983e5152ee66dfabn, 0xa831c66d2db43210n, 0xb00327c898fb213fn, 0xbf597fc7beef0ee4n,
  0xc6e00bf33da88fc2n, 0xd5a79147930aa725n, 0x06ca6351e003826fn, 0x142929670a0e6e70n,
  0x27b70a8546d22ffcn, 0x2e1b21385c26c926n, 0x4d2c6dfc5ac42aedn, 0x53380d139d95b3dfn,
  0x650a73548baf63den, 0x766a0abb3c77b2a8n, 0x81c2c92e47edaee6n, 0x92722c851482353bn,
  0xa2bfe8a14cf10364n, 0xa81a664bbc423001n, 0xc24b8b70d0f89791n, 0xc76c51a30654be30n,
  0xd192e819d6ef5218n, 0xd69906245565a910n, 0xf40e35855771202an, 0x106aa07032bbd1b8n,
  0x19a4c116b8d2d0c8n, 0x1e376c085141ab53n, 0x2748774cdf8eeb99n, 0x34b0bcb5e19b48a8n,
  0x391c0cb3c5c95a63n, 0x4ed8aa4ae3418acbn, 0x5b9cca4f7763e373n, 0x682e6ff3d6b2b8a3n,
  0x748f82ee5defb2fcn, 0x78a5636f43172f60n, 0x84c87814a1f0ab72n, 0x8cc702081a6439ecn,
  0x90befffa23631e28n, 0xa4506cebde82bde9n, 0xbef9a3f7b2c67915n, 0xc67178f2e372532bn,
  0xca273eceea26619cn, 0xd186b8c721c0c207n, 0xeada7dd6cde0eb1en, 0xf57d4f7fee6ed178n,
  0x06f067aa72176fban, 0x0a637dc5a2c898a6n, 0x113f9804bef90daen, 0x1b710b35131c471bn,
  0x28db77f523047d84n, 0x32caab7b40c72493n, 0x3c9ebe0a15c9bebcn, 0x431d67c49c100d4cn,
  0x4cc5d4becb3e42b6n, 0x597f299cfc657e2an, 0x5fcb6fab3ad6faecn, 0x6c44198c4a475817n,
];

function rotr64(x: bigint, n: bigint): bigint { return ((x >> n) | (x << (64n - n))) & M64; }

function sha512Family(msg: Uint8Array, is384: boolean): Uint8Array {
  // 128 字节块、16 字节长度字段
  const paddedLen = Math.ceil((msg.length + 1 + 16) / 128) * 128;
  const data = new Uint8Array(paddedLen);
  data.set(msg);
  data[msg.length] = 0x80;
  const bitLen = BigInt(msg.length) * 8n;
  const dv = new DataView(data.buffer);
  dv.setBigUint64(paddedLen - 16, bitLen >> 64n, false);
  dv.setBigUint64(paddedLen - 8, bitLen & M64, false);

  const H = is384
    ? [0xcbbb9d5dc1059ed8n, 0x629a292a367cd507n, 0x9159015a3070dd17n, 0x152fecd8f70e5939n, 0x67332667ffc00b31n, 0x8eb44a8768581511n, 0xdb0c2e0d64f98fa7n, 0x47b5481dbefa4fa4n]
    : [0x6a09e667f3bcc908n, 0xbb67ae8584caa73bn, 0x3c6ef372fe94f82bn, 0xa54ff53a5f1d36f1n, 0x510e527fade682d1n, 0x9b05688c2b3e6c1fn, 0x1f83d9abfb41bd6bn, 0x5be0cd19137e2179n];

  const W: bigint[] = new Array(80);
  for (let off = 0; off < data.length; off += 128) {
    for (let i = 0; i < 16; i++) W[i] = dv.getBigUint64(off + i * 8, false);
    for (let i = 16; i < 80; i++) {
      const x = W[i - 15], y = W[i - 2];
      const s0 = rotr64(x, 1n) ^ rotr64(x, 8n) ^ (x >> 7n);
      const s1 = rotr64(y, 19n) ^ rotr64(y, 61n) ^ (y >> 6n);
      W[i] = (W[i - 16] + s0 + W[i - 7] + s1) & M64;
    }
    let [a, b, c, d, e, f, g, h] = H;
    for (let i = 0; i < 80; i++) {
      const S1 = rotr64(e, 14n) ^ rotr64(e, 18n) ^ rotr64(e, 41n);
      const ch = (e & f) ^ (~e & g);
      const t1 = (h + S1 + ch + SHA512_K[i] + W[i]) & M64;
      const S0 = rotr64(a, 28n) ^ rotr64(a, 34n) ^ rotr64(a, 39n);
      const maj = (a & b) ^ (a & c) ^ (b & c);
      const t2 = (S0 + maj) & M64;
      h = g; g = f; f = e; e = (d + t1) & M64; d = c; c = b; b = a; a = (t1 + t2) & M64;
    }
    H[0] = (H[0] + a) & M64; H[1] = (H[1] + b) & M64; H[2] = (H[2] + c) & M64; H[3] = (H[3] + d) & M64;
    H[4] = (H[4] + e) & M64; H[5] = (H[5] + f) & M64; H[6] = (H[6] + g) & M64; H[7] = (H[7] + h) & M64;
  }
  const outLen = is384 ? 48 : 64;
  const out = new Uint8Array(outLen);
  const odv = new DataView(out.buffer);
  for (let i = 0; i < outLen / 8; i++) odv.setBigUint64(i * 8, H[i], false);
  return out;
}

export function hashBytes(alg: HashAlg, data: Uint8Array): Uint8Array {
  switch (alg) {
    case "MD5": return md5Bytes(data);
    case "SHA-1": return sha1Bytes(data);
    case "SHA-256": return sha256Bytes(data);
    case "SHA-384": return sha512Family(data, true);
    case "SHA-512": return sha512Family(data, false);
  }
}

export function computeHash(alg: HashAlg, text: string, fmt: "hex" | "base64" = "hex", upper = false): string {
  const d = hashBytes(alg, enc.encode(text));
  return fmt === "base64" ? u8ToB64(d) : u8ToHex(d, upper);
}

export function computeHmac(alg: HashAlg, secret: string, text: string, fmt: "hex" | "base64" = "hex", upper = false): string {
  const sig = hmacBytes(alg, enc.encode(secret), enc.encode(text));
  return fmt === "base64" ? u8ToB64(sig) : u8ToHex(sig, upper);
}

export function hmacBytes(alg: HashAlg, key: Uint8Array, msg: Uint8Array): Uint8Array {
  const blockSize = alg === "SHA-384" || alg === "SHA-512" ? 128 : 64;
  let k = key;
  if (k.length > blockSize) k = hashBytes(alg, k);
  const kPadded = new Uint8Array(blockSize);
  kPadded.set(k);
  const ipad = new Uint8Array(blockSize);
  const opad = new Uint8Array(blockSize);
  for (let i = 0; i < blockSize; i++) {
    ipad[i] = kPadded[i] ^ 0x36;
    opad[i] = kPadded[i] ^ 0x5c;
  }
  return hashBytes(alg, concatBytes(opad, hashBytes(alg, concatBytes(ipad, msg))));
}

// ===================== AES（128 / 192 / 256，ECB / CBC / GCM，PKCS7） =====================

const SBOX: Uint8Array = new Uint8Array(256);
const INV_SBOX: Uint8Array = new Uint8Array(256);
(function initSbox() {
  const gfMul = (a: number, b: number): number => {
    let p = 0;
    for (let i = 0; i < 8; i++) {
      if (b & 1) p ^= a;
      const hi = a & 0x80;
      a = (a << 1) & 0xff;
      if (hi) a ^= 0x1b;
      b >>= 1;
    }
    return p;
  };
  const gfPow = (a: number, n: number): number => {
    let r = 1;
    while (n > 0) {
      if (n & 1) r = gfMul(r, a);
      a = gfMul(a, a);
      n >>= 1;
    }
    return r;
  };
  const rotl8 = (x: number, n: number) => ((x << n) | (x >> (8 - n))) & 0xff;
  for (let x = 0; x < 256; x++) {
    const inv = x === 0 ? 0 : gfPow(x, 254);
    const s = inv ^ rotl8(inv, 1) ^ rotl8(inv, 2) ^ rotl8(inv, 3) ^ rotl8(inv, 4) ^ 0x63;
    SBOX[x] = s & 0xff;
    INV_SBOX[s & 0xff] = x;
  }
})();

const gfMul8 = (a: number, b: number): number => {
  let p = 0;
  for (let i = 0; i < 8; i++) {
    if (b & 1) p ^= a;
    const hi = a & 0x80;
    a = (a << 1) & 0xff;
    if (hi) a ^= 0x1b;
    b >>= 1;
  }
  return p;
};

function expandAesKey(key: Uint8Array): { rk: Uint8Array; nr: number } {
  const nk = key.length >> 2;
  if (nk !== 4 && nk !== 6 && nk !== 8) {
    throw new Error(`AES 密钥字节长度须为 16、24 或 32 字节（当前 ${key.length} 字节），对应 AES-128 / AES-192 / AES-256`);
  }
  const nr = nk + 6;
  const words = 4 * (nr + 1);
  const w: Uint32Array = new Uint32Array(words);
  for (let i = 0; i < nk; i++) {
    w[i] = ((key[4 * i] << 24) | (key[4 * i + 1] << 16) | (key[4 * i + 2] << 8) | key[4 * i + 3]) >>> 0;
  }
  let rcon = 1;
  for (let i = nk; i < words; i++) {
    let temp = w[i - 1];
    if (i % nk === 0) {
      // RotWord + SubWord + Rcon
      const rot = ((temp << 8) | (temp >>> 24)) >>> 0;
      const sub = ((SBOX[(rot >>> 24) & 0xff] << 24) | (SBOX[(rot >>> 16) & 0xff] << 16) | (SBOX[(rot >>> 8) & 0xff] << 8) | SBOX[rot & 0xff]) >>> 0;
      temp = (sub ^ ((rcon << 24) >>> 0)) >>> 0;
      rcon = gfMul8(rcon, 2);
    } else if (nk > 6 && i % nk === 4) {
      temp = ((SBOX[(temp >>> 24) & 0xff] << 24) | (SBOX[(temp >>> 16) & 0xff] << 16) | (SBOX[(temp >>> 8) & 0xff] << 8) | SBOX[temp & 0xff]) >>> 0;
    }
    w[i] = (w[i - nk] ^ temp) >>> 0;
  }
  const rk = new Uint8Array(words * 4);
  for (let i = 0; i < words; i++) {
    rk[4 * i] = (w[i] >>> 24) & 0xff;
    rk[4 * i + 1] = (w[i] >>> 16) & 0xff;
    rk[4 * i + 2] = (w[i] >>> 8) & 0xff;
    rk[4 * i + 3] = w[i] & 0xff;
  }
  return { rk, nr };
}

function aesEncryptBlock(input: Uint8Array, rk: Uint8Array, nr: number): Uint8Array {
  const s = new Uint8Array(16);
  for (let i = 0; i < 16; i++) s[i] = input[i] ^ rk[i];
  for (let round = 1; round <= nr; round++) {
    // SubBytes
    for (let i = 0; i < 16; i++) s[i] = SBOX[s[i]];
    // ShiftRows（状态列优先 s[col*4+row]）
    const t = new Uint8Array(s);
    for (let row = 1; row < 4; row++) {
      for (let col = 0; col < 4; col++) s[col * 4 + row] = t[((col + row) % 4) * 4 + row];
    }
    // MixColumns（最后一轮跳过）
    if (round < nr) {
      for (let col = 0; col < 4; col++) {
        const o = col * 4;
        const a0 = s[o], a1 = s[o + 1], a2 = s[o + 2], a3 = s[o + 3];
        s[o] = gfMul8(a0, 2) ^ gfMul8(a1, 3) ^ a2 ^ a3;
        s[o + 1] = a0 ^ gfMul8(a1, 2) ^ gfMul8(a2, 3) ^ a3;
        s[o + 2] = a0 ^ a1 ^ gfMul8(a2, 2) ^ gfMul8(a3, 3);
        s[o + 3] = gfMul8(a0, 3) ^ a1 ^ a2 ^ gfMul8(a3, 2);
      }
    }
    const off = round * 16;
    for (let i = 0; i < 16; i++) s[i] ^= rk[off + i];
  }
  return s;
}

function aesDecryptBlock(input: Uint8Array, rk: Uint8Array, nr: number): Uint8Array {
  const s = new Uint8Array(16);
  const off0 = nr * 16;
  for (let i = 0; i < 16; i++) s[i] = input[i] ^ rk[off0 + i];
  for (let round = nr - 1; round >= 0; round--) {
    // InvShiftRows
    const t = new Uint8Array(s);
    for (let row = 1; row < 4; row++) {
      for (let col = 0; col < 4; col++) s[col * 4 + row] = t[((col - row + 4) % 4) * 4 + row];
    }
    // InvSubBytes
    for (let i = 0; i < 16; i++) s[i] = INV_SBOX[s[i]];
    // AddRoundKey
    const off = round * 16;
    for (let i = 0; i < 16; i++) s[i] ^= rk[off + i];
    // InvMixColumns
    if (round > 0) {
      for (let col = 0; col < 4; col++) {
        const o = col * 4;
        const a0 = s[o], a1 = s[o + 1], a2 = s[o + 2], a3 = s[o + 3];
        s[o] = gfMul8(a0, 14) ^ gfMul8(a1, 11) ^ gfMul8(a2, 13) ^ gfMul8(a3, 9);
        s[o + 1] = gfMul8(a0, 9) ^ gfMul8(a1, 14) ^ gfMul8(a2, 11) ^ gfMul8(a3, 13);
        s[o + 2] = gfMul8(a0, 13) ^ gfMul8(a1, 9) ^ gfMul8(a2, 14) ^ gfMul8(a3, 11);
        s[o + 3] = gfMul8(a0, 11) ^ gfMul8(a1, 13) ^ gfMul8(a2, 9) ^ gfMul8(a3, 14);
      }
    }
  }
  return s;
}

function pkcs7Pad(data: Uint8Array): Uint8Array {
  const pad = 16 - (data.length % 16);
  const out = new Uint8Array(data.length + pad);
  out.set(data);
  out.fill(pad, data.length);
  return out;
}

function pkcs7Unpad(data: Uint8Array): Uint8Array {
  if (!data.length || data.length % 16 !== 0) throw new Error("密文长度不是 16 的整数倍");
  const pad = data[data.length - 1];
  if (pad < 1 || pad > 16 || pad > data.length) throw new Error("PKCS7 填充长度异常，请检查密钥、IV 或加密模式是否匹配");
  for (let i = data.length - pad; i < data.length; i++) {
    if (data[i] !== pad) throw new Error("PKCS7 填充校验失败，密钥或模式可能不正确");
  }
  return data.subarray(0, data.length - pad);
}

function galoisMul128(x: bigint, y: bigint): bigint {
  const R = 0xe1000000000000000000000000000000n;
  let z = 0n;
  let v = y;
  for (let i = 0; i < 128; i++) {
    if ((x & (1n << BigInt(127 - i))) !== 0n) z ^= v;
    if ((v & 1n) === 0n) v >>= 1n;
    else v = (v >> 1n) ^ R;
  }
  return z;
}

function aesGcmCore(input: Uint8Array, rk: Uint8Array, nr: number, iv: Uint8Array, tagLen: number, encrypt: boolean, tagIn?: Uint8Array): Uint8Array {
  const zeroBlock = new Uint8Array(16);
  const H = aesEncryptBlock(zeroBlock, rk, nr);
  const hInt = new DataView(H.buffer, H.byteOffset, 16).getBigUint64(0, false) << 64n | BigInt(new DataView(H.buffer, H.byteOffset, 16).getBigUint64(8, false));

  let j0: bigint;
  if (iv.length === 12) {
    j0 = 0n;
    for (const b of iv) j0 = (j0 << 8n) | BigInt(b);
    j0 <<= 32n;
    j0 |= 1n;
  } else {
    // 非 12 字节 IV：按规范 GHASH(IV || pad || len)
    let g = 0n;
    const padded = new Uint8Array(Math.ceil((iv.length + 16) / 16) * 16);
    padded.set(iv);
    new DataView(padded.buffer).setBigUint64(padded.length - 8, BigInt(iv.length) * 8n, false);
    for (let off = 0; off < padded.length; off += 16) {
      let blk = 0n;
      for (let i = 0; i < 16; i++) blk = (blk << 8n) | BigInt(padded[off + i]);
      g = galoisMul128(g ^ blk, hInt);
    }
    j0 = g;
  }

  const inc32 = (x: bigint): bigint => (x & 0xffffffffffffffffffffffff00000000n) | (((x + 1n) & 0xffffffffn));

  const ctr = (data: Uint8Array): Uint8Array => {
    const out = new Uint8Array(data.length);
    let counter = j0;
    const cb = new Uint8Array(16);
    const cdv = new DataView(cb.buffer);
    for (let off = 0; off < data.length; off += 16) {
      counter = inc32(counter);
      cdv.setBigUint64(0, counter >> 64n, false);
      cdv.setBigUint64(8, counter & M64, false);
      const ks = aesEncryptBlock(cb, rk, nr);
      const n = Math.min(16, data.length - off);
      for (let i = 0; i < n; i++) out[off + i] = data[off + i] ^ ks[i];
    }
    return out;
  };

  const ghash = (c: Uint8Array): bigint => {
    let y = 0n;
    for (let off = 0; off < c.length; off += 16) {
      let blk = 0n;
      for (let i = 0; i < 16; i++) blk = (blk << 8n) | BigInt(c[off + i] || 0);
      y = galoisMul128(y ^ blk, hInt);
    }
    const yBlock = new Uint8Array(16);
    const ydv = new DataView(yBlock.buffer);
    ydv.setBigUint64(0, y >> 64n, false);
    ydv.setBigUint64(8, y & M64, false);
    return y;
  };

  const computeTag = (ciphertext: Uint8Array): Uint8Array => {
    const paddedLen = Math.ceil(ciphertext.length / 16) * 16 + 16;
    const buf = new Uint8Array(paddedLen);
    buf.set(ciphertext);
    new DataView(buf.buffer).setBigUint64(buf.length - 8, BigInt(ciphertext.length) * 8n, false);
    const s = ghash(buf);
    const sb = new Uint8Array(16);
    const sdv = new DataView(sb.buffer);
    sdv.setBigUint64(0, s >> 64n, false);
    sdv.setBigUint64(8, s & M64, false);
    const ekJ0 = aesEncryptBlock(new Uint8Array(cdvArr(j0)), rk, nr);
    const t = new Uint8Array(16);
    for (let i = 0; i < 16; i++) t[i] = ekJ0[i] ^ sb[i];
    return t.subarray(0, tagLen);
  };

  if (encrypt) {
    const c = ctr(input);
    const tag = computeTag(c);
    return concatBytes(c, tag);
  } else {
    if (input.length < tagLen) throw new Error("GCM 密文长度不足（至少需包含 16 字节 Tag）");
    const c = input.subarray(0, input.length - tagLen);
    const givenTag = tagIn || input.subarray(input.length - tagLen);
    const expectedTag = computeTag(c);
    let diff = 0;
    for (let i = 0; i < tagLen; i++) diff |= expectedTag[i] ^ givenTag[i];
    if (diff !== 0) throw new Error("GCM Tag 完整性校验失败：密钥、IV 错误或密文已被篡改");
    return ctr(c);
  }
}

function cdvArr(x: bigint): Uint8Array {
  const b = new Uint8Array(16);
  const dv = new DataView(b.buffer);
  dv.setBigUint64(0, x >> 64n, false);
  dv.setBigUint64(8, x & M64, false);
  return b;
}

export type AesMode = "CBC" | "ECB" | "GCM";
export type TextEncoding = "utf8" | "hex" | "base64";

function parseByEncoding(text: string, encoding: TextEncoding): Uint8Array {
  if (encoding === "utf8") return enc.encode(text);
  if (encoding === "hex") {
    const clean = text.trim().replace(/0x|0X/g, "").replace(/\s+/g, "");
    if (!/^[0-9a-fA-F]*$/.test(clean) || clean.length % 2 !== 0) throw new Error("Hex 格式不正确（须为偶数位 0-9a-f）");
    const u8 = new Uint8Array(clean.length / 2);
    for (let i = 0; i < u8.length; i++) u8[i] = parseInt(clean.slice(i * 2, i * 2 + 2), 16);
    return u8;
  }
  return b64ToU8(text);
}

export interface AesOptions {
  mode: AesMode;
  key: string;
  keyEnc: TextEncoding;
  iv: string;
  ivEnc: TextEncoding;
  /** 密文编码（加密输出格式 / 解密输入格式） */
  cipherEnc: "base64" | "hex";
  upperHex?: boolean;
}

export interface AesResult {
  ok: boolean;
  output: string;
  note: string;
  error: string;
}

export function aesConvert(input: string, opts: AesOptions, encrypt: boolean): AesResult {
  try {
    if (!input.trim()) return { ok: true, output: "", note: "", error: "" };
    const key = parseByEncoding(opts.key, opts.keyEnc);
    const { rk, nr } = expandAesKey(key);

    if (opts.mode === "GCM") {
      let iv: Uint8Array;
      if (opts.iv.trim()) iv = parseByEncoding(opts.iv, opts.ivEnc);
      else if (encrypt) {
        iv = randomBytes(12);
      } else {
        throw new Error("GCM 解密必须填写 IV（或 nonce）");
      }
      if (iv.length === 0) throw new Error("GCM IV 不能为空");
      const bytes = encrypt
        ? aesGcmCore(enc.encode(input), rk, nr, iv, 16, true)
        : aesGcmCore(parseCipher(input, opts.cipherEnc), rk, nr, iv, 16, false);
      if (encrypt) {
        const out = opts.cipherEnc === "base64" ? u8ToB64(bytes) : u8ToHex(bytes, opts.upperHex);
        return { ok: true, output: out, note: `AES-${key.length * 8} GCM 加密成功 · 随机/指定 IV（${bytesToHexText(iv)}）请随密文保存 · 输出含末尾 16 字节 Tag`, error: "" };
      }
      const text = utf8Safe(bytes);
      if (text === null) return { ok: true, output: u8ToHex(bytes, true), note: "解密成功，结果为二进制数据，已显示 Hex", error: "" };
      return { ok: true, output: text, note: `AES-${key.length * 8} GCM 解密并校验 Tag 通过`, error: "" };
    }

    let iv: Uint8Array = new Uint8Array(0);
    if (opts.mode === "CBC") {
      iv = parseByEncoding(opts.iv, opts.ivEnc);
      if (iv.length !== 16) throw new Error(`CBC 模式 IV 必须为 16 字节（当前 ${iv.length} 字节），可填 16 字符文本或 32 位 Hex`);
    }

    if (encrypt) {
      const padded = pkcs7Pad(enc.encode(input));
      const out = new Uint8Array(padded.length);
      let prev: Uint8Array = iv;
      for (let off = 0; off < padded.length; off += 16) {
        const block = new Uint8Array(16);
        for (let i = 0; i < 16; i++) block[i] = opts.mode === "CBC" ? padded[off + i] ^ prev[i] : padded[off + i];
        const eb = aesEncryptBlock(block, rk, nr);
        out.set(eb, off);
        prev = eb;
      }
      const outStr = opts.cipherEnc === "base64" ? u8ToB64(out) : u8ToHex(out, opts.upperHex);
      return { ok: true, output: outStr, note: `AES-${key.length * 8} ${opts.mode} (PKCS7) 加密成功：${enc.encode(input).length} B → ${out.length} B 密文`, error: "" };
    } else {
      const rawCipher = parseCipher(input, opts.cipherEnc);
      if (!rawCipher.length || rawCipher.length % 16 !== 0) throw new Error(`密文字节长度（${rawCipher.length}）必须为 16 的整数倍`);
      const plain = new Uint8Array(rawCipher.length);
      let prev: Uint8Array = iv;
      for (let off = 0; off < rawCipher.length; off += 16) {
        const db = aesDecryptBlock(rawCipher.subarray(off, off + 16), rk, nr);
        for (let i = 0; i < 16; i++) plain[off + i] = opts.mode === "CBC" ? db[i] ^ prev[i] : db[i];
        prev = rawCipher.subarray(off, off + 16);
      }
      const unpadded = pkcs7Unpad(plain);
      const text = utf8Safe(unpadded);
      if (text === null) return { ok: true, output: u8ToHex(unpadded, true), note: "解密成功，结果为二进制数据，已显示 Hex", error: "" };
      return { ok: true, output: text, note: `AES-${key.length * 8} ${opts.mode} (PKCS7) 解密成功`, error: "" };
    }
  } catch (e) {
    return { ok: false, output: "", note: "", error: e instanceof Error ? e.message : String(e) };
  }
}

function parseCipher(text: string, fmt: "base64" | "hex"): Uint8Array {
  return parseByEncoding(text.trim(), fmt);
}

function utf8Safe(b: Uint8Array): string | null {
  try { return new TextDecoder("utf-8", { fatal: true }).decode(b); } catch { return null; }
}

function bytesToHexText(b: Uint8Array): string { return u8ToHex(b); }

// ===================== JWT =====================

export interface JwtTimeClaim {
  name: string;
  label: string;
  raw: number;
  ms: number;
  localText: string;
  relative: string;
  state: "expired" | "active" | "not-yet" | "neutral";
}

export interface JwtParseResult {
  ok: boolean;
  error: string;
  strippedPrefix: boolean;
  header: Record<string, unknown>;
  payload: Record<string, unknown>;
  headerPretty: string;
  payloadPretty: string;
  signaturePart: string;
  alg: string;
  timeClaims: JwtTimeClaim[];
  expStateText: string;
  expStateKind: "valid" | "expired" | "none";
}

function fmtLocal(d: Date): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}

export function relativeTimeText(targetMs: number, nowMs: number): string {
  const diffSec = Math.round((targetMs - nowMs) / 1000);
  const abs = Math.abs(diffSec);
  let human: string;
  if (abs < 60) human = `${abs} 秒`;
  else if (abs < 3600) human = `${Math.floor(abs / 60)} 分钟`;
  else if (abs < 86400) human = `${(abs / 3600).toFixed(abs % 3600 === 0 ? 0 : 1)} 小时`;
  else human = `${(abs / 86400).toFixed(abs % 86400 === 0 ? 0 : 1)} 天`;
  return diffSec < 0 ? `${human}前` : diffSec > 0 ? `${human}后` : "现在";
}

export function parseJwtToken(rawInput: string, nowMs = Date.now()): JwtParseResult {
  const empty: JwtParseResult = {
    ok: false, error: "", strippedPrefix: false, header: {}, payload: {}, headerPretty: "", payloadPretty: "",
    signaturePart: "", alg: "", timeClaims: [], expStateText: "", expStateKind: "none",
  };
  const raw = rawInput.trim();
  if (!raw) return { ...empty };
  const stripped = /^bearer\s+/i.test(raw);
  const token = (stripped ? raw.replace(/^bearer\s+/i, "") : raw).trim();
  const parts = token.split(".");
  if (parts.length === 5) {
    return { ...empty, error: "这是一个 5 段的 JWE 加密 JWT（Payload 已加密），不是普通的签名 JWT，无法直接查看明文内容" };
  }
  if (parts.length !== 3) {
    return { ...empty, strippedPrefix: stripped, error: `JWT 格式不正确：通常由 3 段（Header.Payload.Signature）组成，当前检测到 ${parts.length} 段` };
  }
  try {
    const headerBytes = b64ToU8(parts[0]);
    const payloadBytes = b64ToU8(parts[1]);
    const header = JSON.parse(new TextDecoder().decode(headerBytes)) as Record<string, unknown>;
    const payload = JSON.parse(new TextDecoder().decode(payloadBytes)) as Record<string, unknown>;
    const alg = typeof header.alg === "string" ? header.alg : "";
    const timeClaims: JwtTimeClaim[] = [];
    const labels: Record<string, string> = { exp: "过期时间", iat: "签发时间", nbf: "生效时间", auth_time: "认证时间" };
    for (const k of ["exp", "iat", "nbf", "auth_time"]) {
      const v = payload[k];
      if (typeof v !== "number" || !isFinite(v)) continue;
      const ms = v < 1e11 ? v * 1000 : v;
      const d = new Date(ms);
      const rel = relativeTimeText(ms, nowMs);
      let state: JwtTimeClaim["state"] = "neutral";
      if (k === "exp") state = ms <= nowMs ? "expired" : "active";
      else if (k === "nbf") state = ms > nowMs ? "not-yet" : "active";
      else if (k === "iat") state = ms > nowMs ? "not-yet" : "neutral";
      timeClaims.push({ name: k, label: labels[k], raw: v, ms, localText: fmtLocal(d), relative: rel, state });
    }
    const expClaim = timeClaims.find((t) => t.name === "exp");
    let expStateText = "未设置 exp 过期时间声明";
    let expStateKind: JwtParseResult["expStateKind"] = "none";
    if (expClaim) {
      if (expClaim.state === "expired") {
        expStateText = `已过期（于 ${expClaim.localText}，${relativeTimeText(expClaim.ms, nowMs)}）`;
        expStateKind = "expired";
      } else {
        expStateText = `Token 在有效期内（${expClaim.relative}过期，${expClaim.localText}）`;
        expStateKind = "valid";
      }
    }
    return {
      ok: true, error: "", strippedPrefix: stripped, header, payload,
      headerPretty: JSON.stringify(header, null, 2), payloadPretty: JSON.stringify(payload, null, 2),
      signaturePart: parts[2], alg, timeClaims, expStateText, expStateKind,
    };
  } catch (e) {
    return { ...empty, strippedPrefix: stripped, error: "JWT 解码失败：" + (e instanceof Error ? e.message : String(e)) };
  }
}

export interface JwtVerifyResult {
  supported: boolean;
  ok: boolean;
  alg: string;
  computedSig: string;
  message: string;
}

export function verifyJwtHmac(tokenInput: string, secret: string, secretB64 = false): JwtVerifyResult {
  const token = tokenInput.trim().replace(/^bearer\s+/i, "");
  const parts = token.split(".");
  if (parts.length !== 3) return { supported: false, ok: false, alg: "", computedSig: "", message: "请输入完整 3 段 JWT Token" };
  let alg = "";
  try {
    const h = JSON.parse(new TextDecoder().decode(b64ToU8(parts[0]))) as Record<string, unknown>;
    alg = String(h.alg || "");
  } catch {
    return { supported: false, ok: false, alg: "", computedSig: "", message: "Header 解析失败，无法识别 alg 算法" };
  }
  const algMap: Record<string, HashAlg> = { HS256: "SHA-256", HS384: "SHA-384", HS512: "SHA-512" };
  const hashAlg = algMap[alg];
  if (!hashAlg) {
    return { supported: false, ok: false, alg, computedSig: "", message: `当前算法为 ${alg || "未知"}：非对称算法（如 RS256/ES256）需公钥证书，本工具支持 HS256 / HS384 / HS512 密钥验签` };
  }
  try {
    const keyBytes = secretB64 ? b64ToU8(secret.trim()) : enc.encode(secret);
    const sigBytes = hmacBytes(hashAlg, keyBytes, enc.encode(parts[0] + "." + parts[1]));
    const computedSig = u8ToB64(sigBytes, true);
    const ok = computedSig === parts[2];
    return { supported: true, ok, alg, computedSig, message: ok ? `签名验证通过（${alg}）：该 Token 确实由持有此密钥的一方签发且未被篡改` : `签名不匹配（${alg}）：密钥不正确，或 Token 的 Header / Payload 被修改过` };
  } catch (e) {
    return { supported: false, ok: false, alg, computedSig: "", message: "验签过程出错：" + (e instanceof Error ? e.message : String(e)) };
  }
}

// ===================== UUID 与随机密码 =====================

export function randomBytes(n: number): Uint8Array {
  const out = new Uint8Array(n);
  globalThis.crypto.getRandomValues(out);
  return out;
}

export function genUuidV4(): string {
  const b = randomBytes(16);
  b[6] = (b[6] & 0x0f) | 0x40;
  b[7] = (b[7] & 0x3f) | 0x80;
  const h = u8ToHex(b);
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;
}

export function genUuidBatch(count: number, upper = false, noDash = false): string[] {
  const n = Math.max(1, Math.min(200, count));
  const out: string[] = [];
  for (let i = 0; i < n; i++) {
    let u = genUuidV4();
    if (noDash) u = u.replace(/-/g, "");
    if (upper) u = u.toUpperCase();
    out.push(u);
  }
  return out;
}

export interface PwdOptions {
  length: number;
  lower: boolean;
  upper: boolean;
  digits: boolean;
  symbols: boolean;
  excludeAmbiguous: boolean;
}

const LOWER_SET = "abcdefghijklmnopqrstuvwxyz";
const UPPER_SET = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGIT_SET = "0123456789";
const SYM_SET = "!@#$%^&*()-_=+[]{};:,.?~";

export function pwdPool(opts: PwdOptions): { pool: string; groups: string[] } {
  const filt = (s: string) => (opts.excludeAmbiguous ? s.replace(/[0O1lI|`'"]/g, "") : s);
  const groups: string[] = [];
  if (opts.lower) groups.push(filt(LOWER_SET));
  if (opts.upper) groups.push(filt(UPPER_SET));
  if (opts.digits) groups.push(filt(DIGIT_SET));
  if (opts.symbols) groups.push(SYM_SET);
  return { pool: groups.join(""), groups: groups.filter(Boolean) };
}

function secureIndex(maxExclusive: number): number {
  if (maxExclusive <= 1) return 0;
  const limit = Math.floor(256 / maxExclusive) * maxExclusive;
  while (true) {
    const b = randomBytes(1)[0];
    if (b < limit) return b % maxExclusive;
  }
}

export function genPasswordBatch(count: number, opts: PwdOptions): string[] {
  const { pool, groups } = pwdPool(opts);
  if (!pool) return [];
  const len = Math.max(groups.length || 1, Math.min(256, Math.max(1, opts.length)));
  const n = Math.max(1, Math.min(100, count));
  const result: string[] = [];
  for (let k = 0; k < n; k++) {
    const chars: string[] = [];
    // 每个选中的字符集至少包含 1 个
    for (const g of groups) chars.push(g[secureIndex(g.length)]);
    while (chars.length < len) chars.push(pool[secureIndex(pool.length)]);
    // Fisher-Yates 安全洗牌
    for (let i = chars.length - 1; i > 0; i--) {
      const j = secureIndex(i + 1);
      const tmp = chars[i]; chars[i] = chars[j]; chars[j] = tmp;
    }
    result.push(chars.join(""));
  }
  return result;
}

export function passwordStrength(opts: PwdOptions): { bits: number; label: string; tone: "weak" | "medium" | "strong" } {
  const { pool } = pwdPool(opts);
  const bits = pool.length ? opts.length * Math.log2(pool.length) : 0;
  if (bits < 45) return { bits: Math.round(bits), label: "较弱", tone: "weak" };
  if (bits < 80) return { bits: Math.round(bits), label: "中等", tone: "medium" };
  return { bits: Math.round(bits), label: "高强度", tone: "strong" };
}
