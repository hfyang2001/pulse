/**
 * 容错 JSON 解析与格式化（纯 TS，无外部依赖）。
 * 支持：缺右引号/括号/逗号/冒号、单引号/未引号 key 与裸字符串值、尾逗号/多余逗号、JS 注释、
 * 全角标点与弯引号、Python True/False/None、字符串里夹杂的混杂 URL/中文日志文本自动提取最外层 JSON。
 */

export interface JsonFixResult {
  ok: boolean;
  value: unknown;
  formatted: string;
  minified: string;
  notes: string[];
  candidates: string[];
  candidateIndex: number;
  error: string;
}

/** 只规范化弯引号为直引号；全角逗号/冒号保留原文，交由解析器在「字符串外」按结构符识别，避免字符串内中文标点被误改。 */
export function normalizeFullWidthPunct(src: string): string {
  let out = "";
  let quote: string | null = null;
  let escaped = false;
  for (let i = 0; i < src.length; i++) {
    const ch = src[i];
    if (quote) {
      if (escaped) { out += ch; escaped = false; continue; }
      if (ch === "\\") { out += ch; escaped = true; continue; }
      if (ch === quote) { quote = null; out += ch; continue; }
      if ((ch === "”" || ch === "“") && quote === '"') {
        const after = src.slice(i + 1).match(/^\s*([,，}\]：:]|$)/);
        if (after) { quote = null; out += '"'; continue; }
      }
      if (ch === "’" && quote === "'") {
        const after = src.slice(i + 1).match(/^\s*([,，}\]：:]|$)/);
        if (after) { quote = null; out += "'"; continue; }
      }
      out += ch;
      continue;
    }
    if (ch === '"' || ch === "“" || ch === "”") { quote = '"'; out += '"'; continue; }
    if (ch === "'" || ch === "‘" || ch === "’") { quote = "'"; out += "'"; continue; }
    out += ch;
  }
  return out;
}

/** 扫描文本中所有平衡（或到末尾未闭合）的顶层 {...} / [...] 片段：结合「引号感知」与「纯括号平衡」两种扫描，兼容缺引号导致引号奇偶错位的文本。 */
export function extractJsonCandidates(text: string): string[] {
  const norm = normalizeFullWidthPunct(text);
  const found: string[] = [];

  function scan(source: string, respectQuotes: boolean) {
    const stack: string[] = [];
    let start = -1;
    let quote: string | null = null;
    let escaped = false;
    for (let i = 0; i < source.length; i++) {
      const ch = source[i];
      if (respectQuotes && quote) {
        if (escaped) { escaped = false; continue; }
        if (ch === "\\") { escaped = true; continue; }
        if (ch === quote) quote = null;
        continue;
      }
      if (stack.length > 0) {
        if (respectQuotes && (ch === '"' || ch === "'")) { quote = ch; continue; }
        if (ch === "{") stack.push("}");
        else if (ch === "[") stack.push("]");
        else if (ch === "}" || ch === "]") {
          if (stack[stack.length - 1] === ch) stack.pop();
          else {
            const idx = stack.lastIndexOf(ch);
            if (idx >= 0) stack.length = idx;
          }
          if (stack.length === 0 && start >= 0) {
            found.push(source.slice(start, i + 1));
            start = -1;
          }
        }
        continue;
      }
      if (ch === "{" || ch === "[") {
        start = i;
        stack.push(ch === "{" ? "}" : "]");
      }
    }
    if (start >= 0) found.push(source.slice(start));
  }

  scan(norm, true);
  // 漏引号时引号奇偶会错位，纯括号平衡扫描能稳定拿到外层完整 { ... }
  scan(norm, false);
  // 对最大的纯括号片段，如果是从混杂文本切出的，尝试以它为首选
  const trimmed = text.trim();
  if (found.length === 0 && trimmed) {
    found.push(normalizeFullWidthPunct(trimmed));
  }

  const all = Array.from(new Set(found.map((s) => s.trim()).filter(Boolean))).sort((a, b) => b.length - a.length);
  const uniq: string[] = [];
  for (const item of all) {
    // 过滤日志中类似 [http-nio-exec-1] / [线程名] 的非 JSON 单标签方括号（非数字、无逗号、无引号与花括号）
    if (item.startsWith("[")) {
      const inner = item.slice(1, -1).trim();
      const isSingleNum = /^[-+]?\d+(\.\d+)?$/.test(inner);
      const isTagLike = !inner.includes(",") && !inner.includes("{") && !inner.includes('"') && !inner.includes("'");
      if (isTagLike && !isSingleNum && inner.length > 0) continue;
    }
    if (uniq.some((kept) => kept.includes(item))) continue;
    uniq.push(item);
  }
  const scored = uniq.map((raw) => {
    let score = raw.startsWith("{") ? 500 : 200;
    try {
      const v = JSON.parse(raw);
      score += typeof v === "object" && v !== null ? 10000 : 1000;
    } catch {
      // ignore
    }
    // 顶层片段里若含「键:」结构加分（排除非 JSON 的方括号如 [时间]）
    if (raw.startsWith("{") && /\s*[\w"']\s*:/.test(raw.slice(0, 400))) score += 300;
    score += Math.min(raw.length, 100000) * 0.05;
    return { raw, score };
  });
  scored.sort((a, b) => b.score - a.score);
  return scored.slice(0, 12).map((x) => x.raw);
}

class LenientParser {
  private src: string;
  private pos = 0;
  private counts = new Map<string, number>();

  constructor(src: string) {
    this.src = normalizeFullWidthPunct(src);
  }

  private note(msg: string) {
    this.counts.set(msg, (this.counts.get(msg) ?? 0) + 1);
  }

  summaryNotes(): string[] {
    const out: string[] = [];
    for (const [msg, n] of this.counts) {
      out.push(n > 1 ? `${msg}（共 ${n} 处）` : msg);
    }
    return out;
  }

  private peek(): string {
    return this.pos < this.src.length ? this.src[this.pos] : "";
  }

  private skipWs() {
    while (this.pos < this.src.length) {
      const ch = this.src[this.pos];
      if (/\s/.test(ch)) {
        this.pos++;
        continue;
      }
      if (ch === "/" && this.src[this.pos + 1] === "/") {
        this.pos += 2;
        while (this.pos < this.src.length && this.src[this.pos] !== "\n") this.pos++;
        this.note("已去除 JS 单行注释 //");
        continue;
      }
      if (ch === "/" && this.src[this.pos + 1] === "*") {
        const end = this.src.indexOf("*/", this.pos + 2);
        this.pos = end >= 0 ? end + 2 : this.src.length;
        this.note("已去除块注释 /* */");
        continue;
      }
      break;
    }
  }

  private parseString(q: string): string {
    this.pos++; // 跳过左引号
    let out = "";
    while (this.pos < this.src.length) {
      const ch = this.src[this.pos];
      if (ch === "\\" && this.pos + 1 < this.src.length) {
        const n = this.src[this.pos + 1];
        if (n === "n") out += "\n";
        else if (n === "t") out += "\t";
        else if (n === "r") out += "\r";
        else if (n === "u") {
          const hex = this.src.slice(this.pos + 2, this.pos + 6);
          if (/^[0-9a-fA-F]{4}$/.test(hex)) {
            out += String.fromCharCode(parseInt(hex, 16));
            this.pos += 6;
            continue;
          }
          out += "u";
        } else out += n;
        this.pos += 2;
        continue;
      }
      if (ch === q) {
        this.pos++;
        return out;
      }
      // 缺右引号启发：遇到逗号后面紧跟 key: 或遇到 } ] 闭合括号时自动闭合字符串
      if (ch === "," || ch === "，" || ch === "}" || ch === "]") {
        const rest = this.src.slice(this.pos + 1);
        if (ch === "，") {
          const looksKeyFw = rest.match(/^\s*(?:"[^"\n]{1,80}"|'[^'\n]{1,80}'|[A-Za-z_$\u4e00-\u9fa5][\w$.-]{0,60})\s*[:：]/);
          if (looksKeyFw) { this.note("已补全缺失的字符串右引号"); return out; }
        }
        if (ch === ",") {
          const looksKey = rest.match(/^\s*(?:"[^"\n]{1,80}"|'[^'\n]{1,80}'|[A-Za-z_$\u4e00-\u9fa5][\w$.-]{0,60})\s*[:：]/);
          if (looksKey) {
            this.note("已补全缺失的字符串右引号");
            return out;
          }
        } else {
          const afterBrace = rest.match(/^\s*([,}\]]|$)/);
          if (afterBrace) {
            this.note("已补全缺失的字符串右引号");
            return out;
          }
        }
      }
      if (ch === "\n" || ch === "\r") {
        const next = this.src.slice(this.pos + 1).match(/^\s*([,}\]]|(?:"[\w$]+"|'[\w$]+'|[A-Za-z_$一-龥][\w$]*)\s*:)/);
        if (next) {
          this.note("已补全缺失的字符串右引号");
          return out;
        }
      }
      out += ch;
      this.pos++;
    }
    this.note("已补全缺失的字符串右引号（末尾未闭合）");
    return out;
  }

  private parseBareKey(): string {
    const start = this.pos;
    while (this.pos < this.src.length) {
      const ch = this.src[this.pos];
      if (ch === ":" || ch === "：" || ch === "," || ch === "，" || ch === "}" || ch === "{" || ch === "[") break;
      if (ch === "\n" || ch === "\r") {
        // 裸 key 后换行再接 : 的情况允许跨换行找冒号
        const afterNl = this.src.slice(this.pos + 1).match(/^\s*:/);
        if (afterNl) {
          this.pos++;
          continue;
        }
        break;
      }
      if (ch === '"' || ch === "'") break;
      this.pos++;
    }
    let k = this.src.slice(start, this.pos).trim();
    if (k.includes(" ") && k.includes(":")) k = k.split(":").pop()?.trim() ?? k;
    return k;
  }

  private parseBareValue(): unknown {
    const start = this.pos;
    while (this.pos < this.src.length) {
      const ch = this.src[this.pos];
      if (ch === "," || ch === "，" || ch === "}" || ch === "]") break;
      if (/\s/.test(ch)) {
        const rest = this.src.slice(this.pos + 1);
        if (/^\s*(?:"|'|\{|\[|[A-Za-z_$\u4e00-\u9fa5][\w$.-]*\s*:)/.test(rest)) break;
      }
      this.pos++;
    }
    const raw = this.src.slice(start, this.pos).trim();
    if (raw === "") return null;
    if (raw === "true" || raw === "True") return true;
    if (raw === "false" || raw === "False") return false;
    if (raw === "null" || raw === "NULL" || raw === "None") return null;
    if (raw === "undefined" || raw === "NaN" || raw === "Infinity" || raw === "-Infinity") {
      this.note("非标准字面量（undefined/NaN 等）已转换为 null");
      return null;
    }
    if (/^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/.test(raw)) {
      return Number(raw);
    }
    const stripped = raw.replace(/^["']+|["']+$/g, "");
    this.note("未加引号的字符串值已自动转为字符串");
    return stripped;
  }

  private parseValue(depth = 0): unknown {
    if (depth > 200) return null;
    this.skipWs();
    const ch = this.peek();
    if (!ch) return null;
    if (ch === "{") return this.parseObject(depth + 1);
    if (ch === "[") return this.parseArray(depth + 1);
    if (ch === '"' || ch === "'") return this.parseString(ch);
    return this.parseBareValue();
  }

  private parseObject(depth: number): Record<string, unknown> {
    this.pos++; // {
    const obj: Record<string, unknown> = {};
    let closed = false;
    let guard = 0;
    while (this.pos < this.src.length && guard++ < 200000) {
      this.skipWs();
      if (this.pos >= this.src.length) break;
      const ch = this.peek();
      if (ch === "}") { this.pos++; closed = true; break; }
      if (ch === "," || ch === "，") { this.note("已去除多余或尾部的逗号"); this.pos++; continue; }
      if (ch === "]") { this.note("已跳过异常的右方括号 ]"); this.pos++; continue; }

      let key = "";
      if (ch === '"' || ch === "'") key = this.parseString(ch);
      else {
        key = this.parseBareKey();
        if (!key) { this.pos++; continue; }
        this.note("未加引号的属性名 key 已自动补引号");
      }

      this.skipWs();
      if (this.peek() === ":" || this.peek() === "：") this.pos++;
      else this.note("已补全缺失的冒号 :");

      this.skipWs();
      let val: unknown;
      const pv = this.peek();
      if (!pv || pv === "," || pv === "，" || pv === "}") {
        val = null;
        this.note("缺失的属性值已置为 null");
      } else {
        val = this.parseValue(depth);
      }
      obj[key] = val;

      this.skipWs();
      const after = this.peek();
      if (after === "," || after === "，") { this.pos++; continue; }
      if (after === "}") { this.pos++; closed = true; break; }
      if (!after) break;
      this.note("已补全缺失的逗号 ,");
    }
    if (!closed) this.note("已补全缺失的右花括号 }");
    return obj;
  }

  private parseArray(depth: number): unknown[] {
    this.pos++; // [
    const arr: unknown[] = [];
    let closed = false;
    let guard = 0;
    while (this.pos < this.src.length && guard++ < 200000) {
      this.skipWs();
      if (this.pos >= this.src.length) break;
      const ch = this.peek();
      if (ch === "]") { this.pos++; closed = true; break; }
      if (ch === "," || ch === "，") { this.note("已去除多余或尾部的逗号"); this.pos++; continue; }
      if (ch === "}") { this.note("已跳过异常的右花括号 }"); this.pos++; break; }

      arr.push(this.parseValue(depth));

      this.skipWs();
      const after = this.peek();
      if (after === "," || after === "，") { this.pos++; continue; }
      if (after === "]") { this.pos++; closed = true; break; }
      if (!after) break;
      this.note("已补全缺失的逗号 ,");
    }
    if (!closed) this.note("已补全缺失的右方括号 ]");
    return arr;
  }

  parse(): unknown {
    this.skipWs();
    const v = this.parseValue();
    this.skipWs();
    if (this.pos < this.src.length && this.src.slice(this.pos).trim()) {
      this.note("已忽略末尾非 JSON 内容");
    }
    return v;
  }
}

/** 容错解析任意文本，返回解析出的 JS 值与修复说明。 */
/**
 * 移除 JSONC 文本中的注释（单行双斜杠与块注释），保留字符串字面量与换行。
 * 与 Rust 端 `http::strip_json_comments` 行为一致，供「设置 → 支持带注释的 JSON」格式化前清理。
 */
export function stripJsonComments(text: string): string {
  if (!text || !text.includes("/")) return text;
  let out = "";
  let i = 0;
  let inString = false;
  let escaped = false;
  while (i < text.length) {
    const c = text[i];
    if (inString) {
      out += c;
      if (escaped) escaped = false;
      else if (c === "\\") escaped = true;
      else if (c === '"') inString = false;
      i += 1;
      continue;
    }
    if (c === '"') {
      inString = true;
      out += c;
      i += 1;
      continue;
    }
    if (c === "/" && text[i + 1] === "/") {
      i += 2;
      while (i < text.length && text[i] !== "\n") i += 1;
      if (i < text.length) {
        out += "\n";
        i += 1;
      }
      continue;
    }
    if (c === "/" && text[i + 1] === "*") {
      i += 2;
      let prev = "";
      while (i < text.length) {
        const ch = text[i];
        if (ch === "\n") out += "\n";
        if (prev === "*" && ch === "/") {
          i += 1;
          break;
        }
        prev = ch;
        i += 1;
      }
      continue;
    }
    out += c;
    i += 1;
  }
  return out;
}

/** 容错解析任意文本，返回解析出的 JS 值与修复说明。 */
export function parseLenientJson(text: string): { value: unknown; notes: string[] } {
  const p = new LenientParser(text);
  const value = p.parse();
  return { value, notes: p.summaryNotes() };
}

/** 主入口：从混杂文本提取 JSON 候选并容错修复 + 格式化。 */
export function fixAndFormatJson(text: string, candidateIndex = 0): JsonFixResult {
  if (!text || !text.trim()) {
    return { ok: false, value: null, formatted: "", minified: "", notes: [], candidates: [], candidateIndex: 0, error: "请输入 JSON 文本或包含 JSON 的日志内容" };
  }
  try {
    const candidates = extractJsonCandidates(text);
    if (candidates.length === 0) {
      return { ok: false, value: null, formatted: "", minified: "", notes: [], candidates: [], candidateIndex: 0, error: "未在文本中识别到 JSON 结构（未找到 { 或 [）" };
    }
    const idx = Math.max(0, Math.min(candidateIndex, candidates.length - 1));
    const chosen = candidates[idx];
    const p = new LenientParser(chosen);
    const value = p.parse();
    const notes = p.summaryNotes();
    if (text.trim() !== chosen) {
      notes.unshift(
        candidates.length > 1
          ? `已从混杂文本中提取 JSON 片段（共识别 ${candidates.length} 段，当前展示第 ${idx + 1} 段）`
          : "已从混杂文本（日志 / URL 等）中提取出 JSON 片段",
      );
    }
    return {
      ok: true,
      value,
      formatted: JSON.stringify(value, null, 2) ?? "",
      minified: JSON.stringify(value) ?? "",
      notes,
      candidates,
      candidateIndex: idx,
      error: "",
    };
  } catch (e) {
    return {
      ok: false,
      value: null,
      formatted: "",
      minified: "",
      notes: [],
      candidates: [],
      candidateIndex: 0,
      error: "JSON 修复失败：" + (e instanceof Error ? e.message : String(e)),
    };
  }
}

export function escapeJsonString(text: string): string {
  const t = text.trim();
  try {
    const parsed = JSON.parse(t);
    if (typeof parsed === "string") return JSON.stringify(parsed);
    return JSON.stringify(t);
  } catch {
    return JSON.stringify(text).slice(1, -1);
  }
}

export function unescapeJsonString(text: string): string {
  const t = text.trim();
  try {
    const v = JSON.parse(t.startsWith('"') ? t : `"${t.replace(/\r?\n/g, "\\n")}"`);
    return typeof v === "string" ? v : String(v);
  } catch {
    try {
      const parsed = JSON.parse(t);
      return typeof parsed === "string" ? parsed : JSON.stringify(parsed, null, 2);
    } catch {
      return t
        .replace(/\\u([0-9a-fA-F]{4})/g, (_, h) => String.fromCharCode(parseInt(h, 16)))
        .replace(/\\"/g, '"')
        .replace(/\\n/g, "\n")
        .replace(/\\t/g, "\t")
        .replace(/\\\\/g, "\\");
    }
  }
}
