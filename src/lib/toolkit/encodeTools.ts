// 编码与解码纯函数（Base64 / URL / Hex / Unicode / HTML 实体 / Gzip）
// 零外部依赖，浏览器与 Node 通用。

export interface CodecResult {
  ok: boolean;
  output: string;
  note: string;
  error: string;
  /** 当解码结果是二进制（如图片）时的附加信息 */
  hexPreview?: string;
  byteLength?: number;
  rounds?: number;
}

function okOut(output: string, note = "", extra: Partial<CodecResult> = {}): CodecResult {
  return { ok: true, output, note, error: "", ...extra };
}
function errOut(error: string): CodecResult {
  return { ok: false, output: "", note: "", error };
}

const enc = new TextEncoder();
const dec = new TextDecoder("utf-8", { fatal: true });

export function utf8Encode(str: string): Uint8Array {
  return enc.encode(str);
}

export function utf8Decode(bytes: Uint8Array): string | null {
  try {
    return dec.decode(bytes);
  } catch {
    return null;
  }
}

export function bytesToBase64(bytes: Uint8Array): string {
  let bin = "";
  const CHUNK = 0x8000;
  for (let i = 0; i < bytes.length; i += CHUNK) {
    bin += String.fromCharCode(...bytes.subarray(i, i + CHUNK));
  }
  return btoa(bin);
}

export function base64ToBytes(raw: string): Uint8Array {
  let s = raw.replace(/\s+/g, "").replace(/-/g, "+").replace(/_/g, "/");
  if (!s) return new Uint8Array(0);
  if (!/^[A-Za-z0-9+/]*={0,2}$/.test(s) || s.includes("=") && s.indexOf("=") < s.length - 2) {
    throw new Error("包含非 Base64 字符，请检查输入是否完整");
  }
  const rem = s.length % 4;
  if (rem === 1) throw new Error("Base64 长度不合法（有效字符数不能为 4n+1），可能缺少片段");
  if (rem !== 0) s += "=".repeat(4 - rem);
  let bin: string;
  try {
    bin = atob(s);
  } catch {
    throw new Error("Base64 解码失败，字符串格式不正确");
  }
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

export function bytesToHex(bytes: Uint8Array, sep = "", upper = false): string {
  const s = Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join(sep);
  return upper ? s.toUpperCase() : s;
}

export function hexToBytes(raw: string): Uint8Array {
  let clean = raw.trim().replace(/0x|0X/g, "").replace(/[\s,;:-]+/g, "");
  if (!clean) return new Uint8Array(0);
  if (!/^[0-9a-fA-F]+$/.test(clean)) throw new Error("包含非十六进制字符（只允许 0-9、a-f、A-F 及分隔空格）");
  if (clean.length % 2 !== 0) throw new Error(`十六进制字符数为奇数（${clean.length}），每个字节需要 2 位`);
  const out = new Uint8Array(clean.length / 2);
  for (let i = 0; i < out.length; i++) out[i] = parseInt(clean.slice(i * 2, i * 2 + 2), 16);
  return out;
}

// ===================== Base64 =====================

export type Base64Mode = "encode" | "decode";

export function convertBase64(input: string, mode: Base64Mode, urlSafe = false, stripPadding = false): CodecResult {
  if (!input.trim()) return okOut("", "");
  if (mode === "encode") {
    // 若输入看起来像 DataURL 前缀也直接按原文编码，用户粘贴原文即可
    const bytes = utf8Encode(input);
    let b64 = bytesToBase64(bytes);
    if (urlSafe) b64 = b64.replace(/\+/g, "-").replace(/\//g, "_");
    if (stripPadding) b64 = b64.replace(/=+$/, "");
    return okOut(b64, `UTF-8 字节 ${bytes.length} B${urlSafe ? " · URL-safe 格式" : " · 标准格式"}`);
  }
  try {
    const bytes = base64ToBytes(input);
    if (bytes.length === 0) return okOut("", "空字节序列");
    const text = utf8Decode(bytes);
    const magic = sniffMagic(bytes);
    const b64Prefix = bytesToBase64(bytes);
    // 图片或明显二进制时不把乱码塞进主文本框
    if (text !== null && !isMostlyPrintable(text)) {
      const hex = bytesToHex(bytes.slice(0, 64), " ", true) + (bytes.length > 64 ? " …" : "");
      return okOut(hex, `解码得到二进制数据（${bytes.length} B），非纯文本，已用 Hex 显示`, { hexPreview: hex, byteLength: bytes.length });
    }
    if (text !== null) {
      const note = `成功解码 ${bytes.length} 字节 UTF-8 文本${magic ? ` · 检测到 ${magic} 文件头（非文本请用预览）` : ""}`;
      return okOut(text, note, { byteLength: bytes.length });
    }
    const hex = bytesToHex(bytes.slice(0, 128), " ", true) + (bytes.length > 128 ? " …" : "");
    const isImg = bytes.length > 10 && isImageBytes(bytes);
    if (isImg) {
      return okOut(`[二进制图片数据 · ${bytes.length} 字节 · 可在下方查看图片预览]`, `检测到图片二进制（${bytes.length} B），Hex 前 16 字节：${bytesToHex(bytes.slice(0, 16), " ", true)}`, {
        byteLength: bytes.length, hexPreview: hex,
      });
    }
    return okOut(hex, `非 UTF-8 二进制数据（${bytes.length} B），已转为 Hex 显示`, { hexPreview: hex, byteLength: bytes.length });
  } catch (e) {
    return errOut(e instanceof Error ? e.message : String(e));
  }
}

function isMostlyPrintable(s: string): boolean {
  if (!s) return true;
  const sample = s.slice(0, 200);
  let ctrl = 0;
  for (let i = 0; i < sample.length; i++) {
    const c = sample.charCodeAt(i);
    if (c < 32 && c !== 9 && c !== 10 && c !== 13) ctrl++;
  }
  return ctrl / sample.length < 0.15;
}

function sniffMagic(bytes: Uint8Array): string {
  if (bytes.length >= 8 && bytes[0] === 0x89 && bytes[1] === 0x50 && bytes[2] === 0x4e && bytes[3] === 0x47) return "PNG 图片";
  if (bytes.length >= 3 && bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff) return "JPEG 图片";
  if (bytes.length >= 4 && bytes[0] === 0x47 && bytes[1] === 0x49 && bytes[2] === 0x46) return "GIF 图片";
  if (bytes.length >= 2 && bytes[0] === 0x25 && bytes[1] === 0x50) return "PDF 文档";
  if (bytes.length >= 2 && bytes[0] === 0x1f && bytes[1] === 0x8b) return "Gzip 压缩包";
  if (bytes.length >= 2 && bytes[0] === 0x50 && bytes[1] === 0x4b) return "ZIP 压缩包";
  return "";
}

/** 从输入（纯 Base64 或 data:image/...;base64,... DataURL）提取可在 <img> 中预览的 DataURL */
export function extractImageDataUrl(input: string): string {
  const t = input.trim().replace(/\s+/g, "");
  if (!t) return "";
  if (/^data:image\/(png|jpeg|jpg|gif|webp|bmp|svg\+xml);base64,/i.test(t)) return t;
  try {
    const clean = t.replace(/^data:[^,]+,/, "").replace(/-/g, "+").replace(/_/g, "/");
    const norm = clean + "=".repeat((4 - (clean.length % 4)) % 4);
    const raw = atob(norm);
    const bytes = new Uint8Array(raw.length);
    for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
    let mime = "";
    if (bytes[0] === 0x89 && bytes[1] === 0x50 && bytes[2] === 0x4e && bytes[3] === 0x47) mime = "image/png";
    else if (bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff) mime = "image/jpeg";
    else if (bytes[0] === 0x47 && bytes[1] === 0x49 && bytes[2] === 0x46) mime = "image/gif";
    else if (bytes.length > 12 && bytes[0] === 0x52 && bytes[1] === 0x49 && bytes[8] === 0x57 && bytes[9] === 0x45) mime = "image/webp";
    if (!mime) return "";
    return `data:${mime};base64,${bytesToBase64(bytes)}`;
  } catch {
    return "";
  }
}

function isImageBytes(bytes: Uint8Array): boolean {
  return !!(bytes.length > 10 && ((bytes[0] === 0x89 && bytes[1] === 0x50) || (bytes[0] === 0xff && bytes[1] === 0xd8) || (bytes[0] === 0x47 && bytes[1] === 0x49)));
}

// ===================== URL 编解码 =====================

export type UrlMode = "encodeUriComp" | "encodeUri" | "form" | "decode" | "decodeForm" | "autoDecodeLoop";

export function convertUrl(input: string, mode: UrlMode): CodecResult {
  if (!input) return okOut("", "");
  try {
    if (mode === "encodeUriComp") {
      const out = encodeURIComponent(input);
      return okOut(out, `编码 ${input.length} 字符（所有保留字符与中文均转义）`);
    }
    if (mode === "encodeUri") {
      const out = encodeURI(input);
      return okOut(out, "encodeURI 模式：保留 :/?&=# 等 URL 结构字符");
    }
    if (mode === "form") {
      const out = encodeURIComponent(input).replace(/%20/g, "+");
      return okOut(out, "application/x-www-form-urlencoded：空格编码为 +");
    }
    if (mode === "decode") {
      return okOut(decodeURIComponentSafe(input), "URL 解码完成");
    }
    if (mode === "decodeForm") {
      return okOut(decodeURIComponentSafe(input.replace(/\+/g, " ")), "表单解码完成（+ 已还原为空格）");
    }
    // 循环自动解码
    let cur = input;
    let rounds = 0;
    const trail: string[] = [];
    while (rounds < 10) {
      const next = decodeURIComponentSafe(cur.replace(/\+/g, " "));
      if (next === cur) break;
      rounds++;
      cur = next;
      trail.push(`第 ${rounds} 层 → ${cur.length > 80 ? cur.slice(0, 80) + "…" : cur}`);
    }
    const note = rounds === 0 ? "未检测到 % 编码内容" : `自动循环解码了 ${rounds} 层（直到无新变化为止）`;
    return okOut(cur, note + (trail.length > 1 ? "：" + trail.slice(0, -1).join("；") : ""), { rounds });
  } catch (e) {
    return errOut("URL 解码失败：" + (e instanceof Error ? e.message : String(e)));
  }
}

function decodeURIComponentSafe(s: string): string {
  try {
    return decodeURIComponent(s);
  } catch {
    // 遇到个别不完整的 % 序列时逐段容错解码
    return s.replace(/(?:%[0-9A-Fa-f]{2})+/g, (m) => {
      try { return decodeURIComponent(m); } catch { return m; }
    });
  }
}

// ===================== Hex =====================

export function convertHex(input: string, toHex: boolean, sep = "", upper = false): CodecResult {
  if (!input.trim()) return okOut("", "");
  try {
    if (toHex) {
      const bytes = utf8Encode(input);
      const out = bytesToHex(bytes, sep, upper);
      return okOut(out, `${bytes.length} 字节 → ${out.length} 个字符（${sep ? "空格分隔" : "连续"}，${upper ? "大写" : "小写"}）`);
    }
    const bytes = hexToBytes(input);
    const text = utf8Decode(bytes);
    if (text === null) {
      return okOut(bytesToHex(bytes, " ", true), `非 UTF-8 文本（${bytes.length} B 二进制），已按标准 Hex 输出`, { byteLength: bytes.length });
    }
    return okOut(text, `成功解析 ${bytes.length} 个字节为 UTF-8 文本`, { byteLength: bytes.length });
  } catch (e) {
    return errOut(e instanceof Error ? e.message : String(e));
  }
}

// ===================== Unicode 转义 =====================

export function convertUnicode(input: string, toEscaped: boolean, scope: "nonAscii" | "all" = "nonAscii"): CodecResult {
  if (!input) return okOut("", "");
  if (toEscaped) {
    let out = "";
    let count = 0;
    for (let i = 0; i < input.length; i++) {
      const code = input.charCodeAt(i);
      const ch = input[i];
      const shouldEscape = scope === "all" ? true : code > 127;
      if (shouldEscape) {
        if (code > 0xffff) {
          out += "\\u{" + code.toString(16) + "}";
        } else {
          out += "\\u" + code.toString(16).padStart(4, "0");
        }
        count++;
      } else {
        out += ch;
      }
    }
    return okOut(out, `已转义 ${count} 个字符${scope === "all" ? "（含 ASCII）" : "（非 ASCII 字符，中文与 Emoji 等）"}`);
  }
  // 解码：保护双反斜杠（\\u），支持 \u{...} 与 \uXXXX
  let count = 0;
  const PLACEHOLDER = "__PULSE_ESC_DBL_U__";
  let out = input.replace(/\\\\u/g, PLACEHOLDER);
  out = out.replace(/\\u\{([0-9a-fA-F]{1,6})\}|\\u([0-9a-fA-F]{4})/g, (_m, hex1, hex2) => {
    const cp = parseInt(hex1 || hex2, 16);
    count++;
    return String.fromCodePoint(cp);
  });
  out = out.split(PLACEHOLDER).join("\\u");
  return okOut(out, `还原了 ${count} 个 Unicode 转义序列（代理对自动合并显示 Emoji）`);
}

// ===================== HTML 实体 =====================

const NAMED_ENTITIES: Record<string, string> = {
  amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: "\u00a0",
  copy: "©", reg: "®", trade: "™", hellip: "…", mdash: "—", ndash: "–",
  middot: "·", laquo: "«", raquo: "»", lsquo: "‘", rsquo: "’", ldquo: "“", rdquo: "”",
  times: "×", divide: "÷", plusmn: "±", deg: "°", micro: "µ", sect: "§", para: "¶",
  yen: "¥", euro: "€", pound: "£", cent: "¢", not: "¬", bull: "•", permil: "‰",
  larr: "←", rarr: "→", uarr: "↑", darr: "↓", harr: "↔", spades: "♠", clubs: "♣", hearts: "♥", diams: "♦",
};

export function convertHtmlEntity(input: string, toEscaped: boolean, fullNonAscii = false): CodecResult {
  if (!input) return okOut("", "");
  if (toEscaped) {
    const basicMap: Record<string, string> = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };
    let out = input.replace(/[&<>"']/g, (ch) => basicMap[ch]);
    if (fullNonAscii) {
      out = out.replace(/[^\x20-\x7E]/g, (ch) => `&#x${ch.codePointAt(0)!.toString(16).toUpperCase()};`);
    }
    return okOut(out, `已转义特殊字符${fullNonAscii ? "及非 ASCII 字符" : ""}`);
  }
  let count = 0;
  const out = input
    .replace(/&#x([0-9a-fA-F]+);?/g, (_m, hex) => {
      const cp = parseInt(hex, 16);
      if (isNaN(cp) || cp < 0 || cp > 0x10ffff) return _m;
      count++;
      return String.fromCodePoint(cp);
    })
    .replace(/&#(\d+);?/g, (_m, decS) => {
      const cp = parseInt(decS, 10);
      if (isNaN(cp) || cp < 0 || cp > 0x10ffff) return _m;
      count++;
      return String.fromCodePoint(cp);
    })
    .replace(/&([a-zA-Z]+);/g, (m, name: string) => {
      if (Object.prototype.hasOwnProperty.call(NAMED_ENTITIES, name)) {
        count++;
        return NAMED_ENTITIES[name];
      }
      return m;
    });
  return okOut(out, `还原了 ${count} 处 HTML 实体`);
}

// ===================== Gzip =====================

function toArrayBuffer(u8: Uint8Array): ArrayBuffer {
  const buf = new ArrayBuffer(u8.byteLength);
  new Uint8Array(buf).set(u8);
  return buf;
}

export async function gzipConvert(input: string, mode: "compress" | "decompress", format: "gzip" | "deflate" = "gzip"): Promise<CodecResult> {
  if (!input.trim()) return okOut("", "");
  const CS = (globalThis as unknown as { CompressionStream?: new (fmt: string) => ReadableWritablePair<Uint8Array, Uint8Array> }).CompressionStream;
  const DS = (globalThis as unknown as { DecompressionStream?: new (fmt: string) => ReadableWritablePair<Uint8Array, Uint8Array> }).DecompressionStream;
  try {
    if (mode === "compress") {
      if (!CS) return errOut("当前环境不支持 CompressionStream 原生压缩流");
      const raw = utf8Encode(input);
      const cs = new CS(format);
      const writer = cs.writable.getWriter();
      const writeP = (async () => { await writer.write(raw); await writer.close(); })();
      const buf = await new Response(cs.readable).arrayBuffer();
      await writeP;
      const b64 = bytesToBase64(new Uint8Array(buf));
      const ratio = raw.length > 0 ? Math.max(0, (1 - buf.byteLength / raw.length) * 100).toFixed(1) : "0";
      return okOut(b64, `原始 ${raw.length} B → ${format.toUpperCase()} 后 ${buf.byteLength} B（体积减少 ${ratio}%），输出为 Base64`);
    } else {
      if (!DS) return errOut("当前环境不支持 DecompressionStream 原生解压流");
      const bytes = base64ToBytes(input.trim());
      if (!bytes.length) return errOut("请输入 Gzip 压缩后的 Base64 字符串");
      const ds = new DS(format);
      const writer = ds.writable.getWriter();
      const writeP = (async () => { await writer.write(bytes); await writer.close(); })();
      const buf = await new Response(ds.readable).arrayBuffer();
      await writeP;
      const outBytes = new Uint8Array(buf);
      const text = utf8Decode(outBytes);
      if (text === null) {
        return okOut(bytesToHex(outBytes.slice(0, 256), " ", true), `解压成功（${bytes.length} B → ${outBytes.length} B），内容为非 UTF-8 二进制，显示 Hex 预览`, { byteLength: outBytes.length });
      }
      return okOut(text, `解压成功：Base64 字节 ${bytes.length} B → 解压后 ${outBytes.length} B（${text.split("\n").length} 行）`, { byteLength: outBytes.length });
    }
  } catch (e) {
    return errOut(`${mode === "compress" ? "Gzip 压缩" : "解压"}失败：输入可能不是有效的 ${format.toUpperCase()} 压缩数据（${e instanceof Error ? e.message : String(e)}）`);
  }
}
0