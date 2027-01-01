// 文本处理、配置互转与网络计算纯函数（纯 TS，零外部依赖）

// ===================== 文本 / JSON 行级 Diff（Myers 算法） =====================

export type DiffRowType = "same" | "add" | "del";

export interface DiffRow {
  type: DiffRowType;
  aLine: number | null;
  bLine: number | null;
  text: string;
}

export interface DiffResult {
  ok: boolean;
  error: string;
  rows: DiffRow[];
  added: number;
  removed: number;
  unchanged: number;
}

function splitLines(s: string): string[] {
  if (s === "") return [];
  const norm = s.replace(/\r\n/g, "\n");
  // 末尾换行不多算一个空白幻影行
  const lines = norm.split("\n");
  if (lines.length > 1 && lines[lines.length - 1] === "") lines.pop();
  return lines;
}

export function diffText(aText: string, bText: string): DiffResult {
  const a = splitLines(aText);
  const b = splitLines(bText);
  // 先剥离公共前缀/后缀提升性能
  let start = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start++;
  let endA = a.length, endB = b.length;
  while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) { endA--; endB--; }

  const head: DiffRow[] = [];
  for (let i = 0; i < start; i++) head.push({ type: "same", aLine: i + 1, bLine: i + 1, text: a[i] });
  const tail: DiffRow[] = [];
  for (let i = endA; i < a.length; i++) tail.push({ type: "same", aLine: i + 1, bLine: endB + (i - endA) + 1, text: a[i] });

  const midA = a.slice(start, endA);
  const midB = b.slice(start, endB);
  const midOps = myersOps(midA, midB);

  const midRows: DiffRow[] = [];
  let ai = start, bi = start;
  for (const op of midOps) {
    if (op.type === "same") { midRows.push({ type: "same", aLine: ai + 1, bLine: bi + 1, text: op.text }); ai++; bi++; }
    else if (op.type === "del") { midRows.push({ type: "del", aLine: ai + 1, bLine: null, text: op.text }); ai++; }
    else { midRows.push({ type: "add", aLine: null, bLine: bi + 1, text: op.text }); bi++; }
  }

  const rows = [...head, ...midRows, ...tail];
  return {
    ok: true, error: "", rows,
    added: rows.filter((r) => r.type === "add").length,
    removed: rows.filter((r) => r.type === "del").length,
    unchanged: rows.filter((r) => r.type === "same").length,
  };
}

function myersOps(a: string[], b: string[]): { type: DiffRowType; text: string }[] {
  const n = a.length, m = b.length;
  if (n === 0 && m === 0) return [];
  const max = n + m;
  // 规模保护：编辑距离过大时直接给出块级替换，避免 trace 内存膨胀
  const maxD = Math.min(max, 2000);
  const trace: Int32Array[] = [];
  const v = new Int32Array(2 * max + 3);
  let foundD = -1;

  outer: for (let d = 0; d <= maxD; d++) {
    trace.push(v.slice());
    for (let k = -d; k <= d; k += 2) {
      const idx = k + max + 1;
      let x: number;
      if (k === -d || (k !== d && v[idx - 1] < v[idx + 1])) x = v[idx + 1];
      else x = v[idx - 1] + 1;
      let y = x - k;
      while (x < n && y < m && a[x] === b[y]) { x++; y++; }
      v[idx] = x;
      if (x >= n && y >= m) { foundD = d; break outer; }
    }
  }

  if (foundD < 0) {
    return [...a.map((t) => ({ type: "del" as const, text: t })), ...b.map((t) => ({ type: "add" as const, text: t }))];
  }

  // 回溯路径
  const reversed: { type: DiffRowType; text: string }[] = [];
  let x = n, y = m;
  for (let d = foundD; d > 0; d--) {
    const prevV = trace[d];
    const k = x - y;
    const idx = k + max + 1;
    let prevK: number;
    if (k === -d || (k !== d && prevV[idx - 1] < prevV[idx + 1])) prevK = k + 1;
    else prevK = k - 1;
    const prevX = prevV[prevK + max + 1];
    const prevY = prevX - prevK;
    while (x > prevX && y > prevY) {
      reversed.push({ type: "same", text: a[x - 1] });
      x--; y--;
    }
    if (x === prevX) {
      reversed.push({ type: "add", text: b[y - 1] });
      y--;
    } else {
      reversed.push({ type: "del", text: a[x - 1] });
      x--;
    }
  }
  while (x > 0 && y > 0) { reversed.push({ type: "same", text: a[x - 1] }); x--; y--; }
  while (x > 0) { reversed.push({ type: "del", text: a[x - 1] }); x--; }
  while (y > 0) { reversed.push({ type: "add", text: b[y - 1] }); y--; }
  return reversed.reverse();
}

// ===================== 正则表达式测试 =====================

export interface RegexMatchItem {
  index: number;
  length: number;
  text: string;
  groups: string[];
}

export interface RegexHighlightSeg {
  text: string;
  match: boolean;
  idx?: number;
}

export interface RegexTestResult {
  ok: boolean;
  error: string;
  count: number;
  truncated: boolean;
  groupsCount: number;
  matches: RegexMatchItem[];
  segments: RegexHighlightSeg[];
  replacedText: string;
}

export function testRegex(pattern: string, flags: string, text: string, replacement = "", limit = 2000): RegexTestResult {
  const base: RegexTestResult = { ok: true, error: "", count: 0, truncated: false, groupsCount: 0, matches: [], segments: [{ text, match: false }], replacedText: text };
  if (!pattern) return base;
  try {
    const cleanFlags = flags.replace(/g/g, "");
    const re = new RegExp(pattern, cleanFlags + "g");
    const matches: RegexMatchItem[] = [];
    const segments: RegexHighlightSeg[] = [];
    let cursor = 0;
    let matchCount = 0;
    let truncated = false;
    let maxGroups = 0;
    let m: RegExpExecArray | null;

    while ((m = re.exec(text)) !== null) {
      if (matchCount >= limit) { truncated = true; break; }
      const start = m.index;
      const end = m.index + m[0].length;
      if (start > cursor) segments.push({ text: text.slice(cursor, start), match: false });
      segments.push({ text: m[0], match: true, idx: matchCount + 1 });
      const groups = m.slice(1).map((g) => (g === undefined ? "（未匹配）" : g));
      maxGroups = Math.max(maxGroups, groups.length);
      matches.push({ index: m.index, length: m[0].length, text: m[0], groups });
      matchCount++;
      cursor = end;
      if (m[0].length === 0) re.lastIndex++; // 防零宽匹配死循环
    }
    if (cursor < text.length) segments.push({ text: text.slice(cursor), match: false });
    if (segments.length === 0) segments.push({ text: "", match: false });

    // 替换预览尊重用户是否勾选 g
    const repFlags = flags.includes("g") ? flags : flags.replace(/g/g, "");
    const repRe = new RegExp(pattern, repFlags);
    const replacedText = text.replace(repRe, replacement);

    return { ok: true, error: "", count: matchCount, truncated, groupsCount: maxGroups, matches, segments, replacedText };
  } catch (e) {
    return { ...base, ok: false, error: e instanceof Error ? e.message : String(e) };
  }
}

export const REGEX_PRESETS: { label: string; pattern: string; sample?: string }[] = [
  { label: "IPv4 地址", pattern: "\\b(?:(?:25[0-5]|2[0-4]\\d|1?\\d?\\d)\\.){3}(?:25[0-5]|2[0-4]\\d|1?\\d?\\d)\\b" },
  { label: "手机号", pattern: "(?<![\\d])1[3-9]\\d{9}(?![\\d])" },
  { label: "邮箱", pattern: "[\\w.-]+@[\\w-]+(?:\\.[\\w-]+)+" },
  { label: "URL 链接", pattern: "https?://[\\w.-]+(?::\\d+)?(?:/[\\w./?%&=+#-]*)?" },
  { label: "UUID", pattern: "[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}" },
  { label: "提取日志 traceId", pattern: "(?:traceId|trace_id)[=:\"\\s]+([0-9a-f-]{8,})", sample: "2027-01-01 15:30:01.123 [http-nio-8080-exec-1] INFO  orderId=SO1001 traceId=9f8a7c6d5b4e3210\n2027-01-01 15:30:02.001 [http-nio-8080-exec-2] WARN  trace_id: a1b2c3d4e5f60708 cost=42ms" },
  { label: "提取日志时间戳", pattern: "\\d{4}-\\d{2}-\\d{2}[ T]\\d{2}:\\d{2}:\\d{2}(?:\\.\\d{3})?", sample: "2027-01-01 10:00:01.002 INFO start\n2027-01-01T10:00:05.991 WARN timeout after 3000ms" },
];

// ===================== Query 与 Header 互转 =====================

export function queryToJson(input: string): { ok: boolean; output: string; note: string; error: string } {
  try {
    let raw = input.trim();
    if (!raw) return { ok: true, output: "", note: "", error: "" };
    if (/^[a-zA-Z][\w+.-]*:\/\//.test(raw)) {
      try {
        const u = new URL(raw);
        raw = u.search.startsWith("?") ? u.search.slice(1) : u.search;
      } catch {
        const qi = raw.indexOf("?");
        raw = qi >= 0 ? raw.slice(qi + 1).split("#")[0] : raw;
      }
    }
    raw = raw.replace(/^\?/, "").split("#")[0];
    if (!raw) return { ok: true, output: "{}", note: "URL 中未包含查询参数", error: "" };
    const sp = new URLSearchParams(raw);
    const out: Record<string, string | string[]> = {};
    let count = 0;
    for (const [k, v] of sp.entries()) {
      count++;
      if (k in out) {
        if (Array.isArray(out[k])) (out[k] as string[]).push(v);
        else out[k] = [out[k] as string, v];
      } else {
        out[k] = v;
      }
    }
    const arrKeys = Object.keys(out).filter((k) => Array.isArray(out[k])).length;
    return { ok: true, output: JSON.stringify(out, null, 2), note: `共解析 ${count} 个参数（${Object.keys(out).length} 个不同键名${arrKeys ? `，${arrKeys} 个同名键已合并为数组` : ""}）`, error: "" };
  } catch (e) {
    return { ok: false, output: "", note: "", error: "Query 解析失败：" + (e instanceof Error ? e.message : String(e)) };
  }
}

export function jsonToQuery(jsonText: string, encode = true): { ok: boolean; output: string; note: string; error: string } {
  try {
    const trimmed = jsonText.trim();
    if (!trimmed) return { ok: true, output: "", note: "", error: "" };
    const obj = JSON.parse(trimmed) as unknown;
    const pairs: string[] = [];
    const encOrRaw = (s: string) => (encode ? encodeURIComponent(s) : s);

    const walk = (key: string, val: unknown) => {
      if (val === null || val === undefined) { pairs.push(`${encOrRaw(key)}=`); return; }
      if (Array.isArray(val)) {
        for (const item of val) walk(key, item);
        return;
      }
      if (typeof val === "object") {
        for (const [k, v] of Object.entries(val as Record<string, unknown>)) {
          walk(key ? `${key}.${k}` : k, v);
        }
        return;
      }
      pairs.push(`${encOrRaw(key)}=${encOrRaw(String(val))}`);
    };

    if (typeof obj !== "object" || obj === null || Array.isArray(obj)) throw new Error("请输入 JSON 对象（如 {\"id\": 1, \"name\": \"张三\"}）");
    for (const [k, v] of Object.entries(obj as Record<string, unknown>)) walk(k, v);
    const out = pairs.join("&");
    return { ok: true, output: out, note: `生成 ${pairs.length} 个参数对（嵌套对象已按点路径展开，数组展开为同名参数）`, error: "" };
  } catch (e) {
    return { ok: false, output: "", note: "", error: "JSON 转 Query 失败：" + (e instanceof Error ? e.message : String(e)) };
  }
}

export interface ParsedHeader { key: string; value: string }

function parseHeadersText(input: string): { headers: ParsedHeader[]; requestLine: string } {
  const headers: ParsedHeader[] = [];
  let requestLine = "";
  const lines = input.replace(/\r\n/g, "\n").split("\n");

  for (const rawLine of lines) {
    const line = rawLine.trim();
    if (!line) continue;
    // 提取 curl -H 形式（可能多行 -H 写在一条命令里）
    if (/^-H\s+/i.test(line) || /\s-H\s+['"]/.test(line)) {
      const re = /(?:^|\s)-H\s+(?:'([^']+)'|"([^"]+)"|(\S+))/g;
      let m: RegExpExecArray | null;
      while ((m = re.exec(line)) !== null) {
        pushHeaderLine(m[1] ?? m[2] ?? m[3] ?? "");
      }
      continue;
    }
    if (/^[A-Z]{3,10}\s+\S+\s+HTTP\/[\d.]+$/i.test(line)) {
      requestLine = line;
      continue;
    }
    if (/^curl\s+/i.test(line)) continue;
    pushHeaderLine(line);
  }

  function pushHeaderLine(text: string) {
    const t = text.trim().replace(/^['"]|['"]$/g, "");
    if (!t) return;
    const idx = t.startsWith(":") ? t.indexOf(":", 1) : t.indexOf(":");
    if (idx <= 0) return;
    const key = t.slice(0, idx).trim();
    const value = t.slice(idx + 1).trim();
    if (key) headers.push({ key, value });
  }
  return { headers, requestLine };
}

export function convertHeaders(input: string, target: "json" | "curl" | "markdown" | "raw"): { ok: boolean; output: string; note: string; error: string } {
  const { headers, requestLine } = parseHeadersText(input);
  if (!headers.length && !requestLine) {
    return { ok: false, output: "", note: "", error: input.trim() ? "未识别到 Header 行（格式应为 Key: Value，或直接粘贴整条 curl / 原始 HTTP 请求头）" : "" };
  }
  if (target === "json") {
    const obj: Record<string, string | string[]> = {};
    for (const h of headers) {
      if (h.key in obj) {
        if (Array.isArray(obj[h.key])) (obj[h.key] as string[]).push(h.value);
        else obj[h.key] = [obj[h.key] as string, h.value];
      } else obj[h.key] = h.value;
    }
    return { ok: true, output: JSON.stringify(obj, null, 2), note: `解析了 ${headers.length} 个请求头${requestLine ? `（请求行 ${requestLine}）` : ""}`, error: "" };
  }
  if (target === "curl") {
    const parts = headers.map((h) => `-H ${shellQuote(h.key + ": " + h.value)}`);
    return { ok: true, output: parts.join(" \\\n  "), note: `已生成 ${headers.length} 个 cURL -H 参数（可直接接在 curl 命令后）`, error: "" };
  }
  if (target === "markdown") {
    const esc = (s: string) => s.replace(/\|/g, "\\|");
    const rows = headers.map((h) => `| ${esc(h.key)} | ${esc(h.value)} |  |`);
    return { ok: true, output: ["| Header | 示例值 | 说明 |", "| --- | --- | --- |", ...rows].join("\n"), note: `已生成 ${headers.length} 行 Markdown 表格，可直接粘贴到接口文档`, error: "" };
  }
  return { ok: true, output: headers.map((h) => `${h.key}: ${h.value}`).join("\n"), note: `整理为 ${headers.length} 行标准 Key: Value 文本`, error: "" };
}

function shellQuote(s: string): string { return "'" + s.replace(/'/g, "'\\''") + "'"; }

// ===================== Properties ↔ YAML =====================

type JsonObj = Record<string, unknown>;

function parsePropValue(raw: string, inferType: boolean): unknown {
  const v = raw.trim();
  if (!inferType) return v;
  if (v === "true") return true;
  if (v === "false") return false;
  if (v === "null") return null;
  if (/^-?(0|[1-9]\d*)$/.test(v)) {
    const n = Number(v);
    if (Number.isSafeInteger(n)) return n;
  }
  if (/^-?(0|[1-9]\d*)\.\d+$/.test(v)) return Number(v);
  // 去除成对引号
  if ((v.startsWith('"') && v.endsWith('"') && v.length >= 2) || (v.startsWith("'") && v.endsWith("'") && v.length >= 2)) {
    return v.slice(1, -1);
  }
  return v;
}

function yamlScalar(v: unknown): string {
  if (v === null || v === undefined) return "null";
  if (typeof v === "boolean" || typeof v === "number") return String(v);
  const s = String(v);
  // 简单安全字符且不是特殊字面量则裸写，其余用双引号（YAML 1.2 兼容 JSON 双引号）
  const safe = /^[\w\u4e00-\u9fa5][\w\u4e00-\u9fa5./-]*$/.test(s) && !/^(true|false|null|yes|no|on|off)$/i.test(s) && !/^\d+(\.\d+)?$/.test(s);
  return safe ? s : JSON.stringify(s);
}

function toYamlLines(obj: unknown, indent = 0): string[] {
  const pad = " ".repeat(indent);
  if (Array.isArray(obj)) {
    if (!obj.length) return [pad + "[]"];
    const lines: string[] = [];
    for (const item of obj) {
      if (item !== null && typeof item === "object" && Object.keys(item as JsonObj).length > 0 && !Array.isArray(item)) {
        const sub = toYamlLines(item, indent + 2);
        // "- key: val" 紧凑形式首行对齐
        const first = sub[0].slice(indent + 2);
        lines.push(`${pad}- ${first}`);
        for (let i = 1; i < sub.length; i++) lines.push(sub[i]);
      } else {
        lines.push(`${pad}- ${yamlScalar(item)}`);
      }
    }
    return lines;
  }
  if (obj !== null && typeof obj === "object") {
    const entries = Object.entries(obj as JsonObj);
    if (!entries.length) return [pad + "{}"];
    const lines: string[] = [];
    for (const [k, v] of entries) {
      const keyText = /^[A-Za-z0-9_-]+$/.test(k) ? k : JSON.stringify(k);
      if (v !== null && typeof v === "object" && (Array.isArray(v) ? v.length > 0 : Object.keys(v as JsonObj).length > 0)) {
        lines.push(`${pad}${keyText}:`);
        lines.push(...toYamlLines(v, indent + 2));
      } else {
        const valText = Array.isArray(v) ? "[]" : v !== null && typeof v === "object" ? "{}" : yamlScalar(v);
        lines.push(`${pad}${keyText}: ${valText}`);
      }
    }
    return lines;
  }
  return [pad + yamlScalar(obj)];
}

function isIndexSeg(seg: string): boolean { return /^\d+$/.test(seg); }

function setDeepPath(root: JsonObj, segs: string[], value: unknown) {
  let cur: unknown = root;
  for (let i = 0; i < segs.length - 1; i++) {
    const seg = segs[i];
    const nextSeg = segs[i + 1];
    const nextIsArr = isIndexSeg(nextSeg);
    if (Array.isArray(cur)) {
      const idx = Number(seg);
      while (cur.length <= idx) cur.push(null);
      if (cur[idx] === null || cur[idx] === undefined) cur[idx] = nextIsArr ? [] : {};
      cur = cur[idx];
    } else {
      const o = cur as JsonObj;
      if (o[seg] === undefined || o[seg] === null || typeof o[seg] !== "object") o[seg] = nextIsArr ? [] : {};
      cur = o[seg];
    }
  }
  const last = segs[segs.length - 1];
  if (Array.isArray(cur)) {
    const idx = Number(last);
    while (cur.length <= idx) cur.push(null);
    cur[idx] = value;
  } else {
    (cur as JsonObj)[last] = value;
  }
}

export function propsToYaml(input: string, inferType = true): { ok: boolean; output: string; note: string; error: string } {
  try {
    if (!input.trim()) return { ok: true, output: "", note: "", error: "" };
    const root: JsonObj = {};
    let count = 0;
    for (const rawLine of input.replace(/\r\n/g, "\n").split("\n")) {
      const line = rawLine.trim();
      if (!line || line.startsWith("#") || line.startsWith("!")) continue;
      // 找第一个未转义 = 或 :
      let sepIdx = -1;
      for (let i = 0; i < line.length; i++) {
        if (line[i] === "\\") { i++; continue; }
        if (line[i] === "=" || line[i] === ":") { sepIdx = i; break; }
      }
      const key = (sepIdx >= 0 ? line.slice(0, sepIdx) : line).trim();
      const valRaw = sepIdx >= 0 ? line.slice(sepIdx + 1).trim() : "";
      if (!key) continue;
      // 支持 list[0].name 与 list.0.name 两种索引写法
      const normalizedKey = key.replace(/\[(\d+)\]/g, ".$1").replace(/\.$/, "");
      const segs = normalizedKey.split(".").filter(Boolean);
      setDeepPath(root, segs, parsePropValue(valRaw, inferType));
      count++;
    }
    const out = toYamlLines(root, 0).join("\n");
    return { ok: true, output: out, note: `转换了 ${count} 个配置项，已按层级生成 YAML（2 空格缩进）`, error: "" };
  } catch (e) {
    return { ok: false, output: "", note: "", error: "Properties 转 YAML 失败：" + (e instanceof Error ? e.message : String(e)) };
  }
}

interface YamlFrame { indent: number; container: unknown }

function splitYamlKeyLine(s: string): { key: string; val: string } | null {
  let inSingle = false, inDouble = false;
  for (let i = 0; i < s.length; i++) {
    const ch = s[i];
    if (ch === "'" && !inDouble) inSingle = !inSingle;
    else if (ch === '"' && !inSingle && s[i - 1] !== "\\") inDouble = !inDouble;
    else if (ch === ":" && !inSingle && !inDouble && (i + 1 === s.length || /\s/.test(s[i + 1]))) {
      const k = s.slice(0, i).trim().replace(/^['"]|['"]$/g, "");
      const v = stripInlineComment(s.slice(i + 1).trim());
      return { key: k, val: v };
    }
  }
  return null;
}

function stripInlineComment(s: string): string {
  if (s.startsWith('"') || s.startsWith("'")) return s;
  const idx = s.indexOf(" #");
  return (idx >= 0 ? s.slice(0, idx) : s).trim();
}

function unquoteYaml(s: string): string {
  const t = s.trim();
  if (t.startsWith('"') && t.endsWith('"') && t.length >= 2) {
    try { return JSON.parse(t) as string; } catch { return t.slice(1, -1); }
  }
  if (t.startsWith("'") && t.endsWith("'") && t.length >= 2) return t.slice(1, -1).replace(/''/g, "'");
  return t;
}

export function yamlToProps(input: string): { ok: boolean; output: string; note: string; error: string } {
  try {
    if (!input.trim()) return { ok: true, output: "", note: "", error: "" };
    const rawLines = input.replace(/\r\n/g, "\n").split("\n");
    const stack: YamlFrame[] = [{ indent: -1, container: {} }];
    const root = stack[0].container as JsonObj;

    const scalar = (s: string) => parsePropValue(unquoteYaml(s), true);

    for (let li = 0; li < rawLines.length; li++) {
      const orig = rawLines[li];
      if (!orig.trim() || orig.trim().startsWith("#")) continue;
      if (orig.trim() === "---" || orig.trim() === "...") continue;
      if (/\t/.test(orig.slice(0, orig.length - orig.trimStart().length))) {
        return { ok: false, output: "", note: "", error: `第 ${li + 1} 行缩进使用了 Tab 字符，YAML 缩进请统一使用空格` };
      }
      const indent = orig.length - orig.trimStart().length;
      let line = orig.trim();

      // 多行块标量简单支持（| 或 >）：向下收集更深缩进行
      if (/:\s*[|>][+-]?\s*$/.test(line)) {
        const kv = line.slice(0, line.indexOf(":"));
        const isFold = line.includes(">");
        const parts: string[] = [];
        while (li + 1 < rawLines.length) {
          const next = rawLines[li + 1];
          if (next.trim() && next.length - next.trimStart().length <= indent) break;
          li++;
          parts.push(next.trim());
        }
        line = `${kv}: ${JSON.stringify(isFold ? parts.join(" ") : parts.join("\n"))}`;
      }

      while (stack.length > 1 && indent <= stack[stack.length - 1].indent) stack.pop();
      let parent = stack[stack.length - 1].container;

      if (line.startsWith("- ") || line === "-") {
        // 父容器若不是数组，需要在上级父键处挂载数组
        if (!Array.isArray(parent)) {
          // 查找最近一个尚未挂载子容器的父对象：这种情况通常是 "list:\n- a"（同级缩进的列表写法）
          if (stack.length >= 2) {
            stack.pop();
            const ownerFrame = stack[stack.length - 1];
            // 找 ownerFrame 中引用 parent 的键
            const ownerObj = ownerFrame.container as JsonObj;
            for (const [k, v] of Object.entries(ownerObj)) {
              if (v === parent) {
                ownerObj[k] = [];
                parent = ownerObj[k];
                stack.push({ indent: stack[stack.length - 1].indent + 0.1, container: parent });
                break;
              }
            }
            // 同步栈顶为数组帧
            stack.pop();
            stack.push({ indent: ownerFrame.indent, container: parent });
          } else {
            stack[0].container = [];
            parent = stack[0].container;
          }
        }
        const arr = parent as unknown[];
        const itemText = line === "-" ? "" : line.slice(2).trim();
        if (!itemText) {
          const child: JsonObj = {};
          arr.push(child);
          stack.push({ indent, container: child });
        } else if (splitYamlKeyLine(itemText)) {
          const child: JsonObj = {};
          arr.push(child);
          stack.push({ indent, container: child });
          // 将 "- key: val" 作为该子对象的键值处理
          const kv = splitYamlKeyLine(itemText)!;
          if (kv.val !== "") child[kv.key] = scalar(kv.val);
          else {
            const sub: JsonObj = {};
            child[kv.key] = sub;
            stack.push({ indent: indent + 1, container: sub });
          }
        } else {
          arr.push(scalar(itemText));
        }
        continue;
      }

      const kv = splitYamlKeyLine(line);
      if (!kv) return { ok: false, output: "", note: "", error: `第 ${li + 1} 行无法解析（应为 key: value 结构）：${line.slice(0, 40)}` };
      if (Array.isArray(parent)) {
        return { ok: false, output: "", note: "", error: `第 ${li + 1} 行：数组元素请使用 "- key: value" 格式` };
      }
      const obj = parent as JsonObj;
      if (kv.val !== "") {
        if (kv.val === "[]") obj[kv.key] = [];
        else if (kv.val === "{}") obj[kv.key] = {};
        else obj[kv.key] = scalar(kv.val);
      } else {
        // 预看下一行是否列表以决定容器类型
        let nextIsArr = false;
        for (let j = li + 1; j < rawLines.length; j++) {
          const n = rawLines[j];
          if (!n.trim() || n.trim().startsWith("#")) continue;
          const ni = n.length - n.trimStart().length;
          if (ni > indent && n.trim().startsWith("-")) nextIsArr = true;
          break;
        }
        const child: unknown = nextIsArr ? [] : {};
        obj[kv.key] = child;
        stack.push({ indent, container: child });
      }
    }

    // 展开为 properties
    const outLines: string[] = [];
    let count = 0;
    const flatten = (val: unknown, prefix: string) => {
      if (Array.isArray(val)) {
        val.forEach((item, i) => flatten(item, `${prefix}[${i}]`));
        return;
      }
      if (val !== null && typeof val === "object") {
        for (const [k, v] of Object.entries(val as JsonObj)) {
          flatten(v, prefix ? `${prefix}.${k}` : k);
        }
        return;
      }
      outLines.push(`${prefix}=${val === null || val === undefined ? "" : String(val)}`);
      count++;
    };
    flatten(root, "");

    return { ok: true, output: outLines.join("\n"), note: `展开为 ${count} 行 Properties（数组项使用 [下标] 索引）`, error: "" };
  } catch (e) {
    return { ok: false, output: "", note: "", error: "YAML 转 Properties 失败：" + (e instanceof Error ? e.message : String(e)) };
  }
}

// ===================== IPv4 子网计算 =====================

function ipToInt(ip: string): number {
  const parts = ip.trim().split(".");
  if (parts.length !== 4) throw new Error(`IP 地址「${ip}」不是标准的 4 段 IPv4 地址`);
  let n = 0;
  for (const p of parts) {
    if (!/^\d{1,3}$/.test(p)) throw new Error(`IP 段「${p}」不是合法数字`);
    const v = Number(p);
    if (v < 0 || v > 255) throw new Error(`IP 段「${p}」超出 0–255 范围`);
    n = (n << 8) | v;
  }
  return n >>> 0;
}

function intToIp(n: number): string {
  const u = n >>> 0;
  return `${(u >>> 24) & 0xff}.${(u >>> 16) & 0xff}.${(u >>> 8) & 0xff}.${u & 0xff}`;
}

function maskToPrefix(input: string): { prefix: number; isMaskText: boolean } {
  const s = input.trim().replace(/^\//, "");
  if (/^\d{1,2}$/.test(s)) {
    const p = Number(s);
    if (p < 0 || p > 32) throw new Error(`前缀长度 ${p} 超出范围（0–32）`);
    return { prefix: p, isMaskText: false };
  }
  const m = ipToInt(s);
  let prefix = 0;
  let zeroSeen = false;
  for (let i = 31; i >= 0; i--) {
    const bit = (m >>> i) & 1;
    if (bit === 1) {
      if (zeroSeen) throw new Error(`子网掩码「${s}」不连续，不是合法的子网掩码`);
      prefix++;
    } else {
      zeroSeen = true;
    }
  }
  return { prefix, isMaskText: true };
}

export interface SubnetResult {
  ok: boolean;
  error: string;
  rows: { label: string; value: string; mono?: boolean; hint?: string }[];
  binaryIp: string;
  binaryMask: string;
  containsText: string;
  containsTone: "ok" | "err" | "none";
}

export function calcIpv4Subnet(ipInput: string, maskInput: string, checkIpInput = ""): SubnetResult {
  const empty: SubnetResult = { ok: false, error: "", rows: [], binaryIp: "", binaryMask: "", containsText: "", containsTone: "none" };
  if (!ipInput.trim()) return empty;
  try {
    // 若用户在 IP 框里直接填了 192.168.1.10/24 自动拆分
    let ipStr = ipInput.trim();
    let maskStr = maskInput.trim();
    if (ipStr.includes("/")) {
      const [a, b] = ipStr.split("/");
      ipStr = a.trim();
      maskStr = maskStr || b.trim();
    } else if (/^\d+\.\d+\.\d+\.\d+\s+\d+\.\d+/.test(ipStr)) {
      const [a, b] = ipStr.trim().split(/\s+/);
      ipStr = a; maskStr = maskStr || b;
    }
    if (!maskStr) maskStr = "24";
    const ipInt = ipToInt(ipStr);
    const { prefix } = maskToPrefix(maskStr);
    const maskInt = prefix === 0 ? 0 : (0xffffffff << (32 - prefix)) >>> 0;
    const wildInt = (~maskInt) >>> 0;
    const netInt = (ipInt & maskInt) >>> 0;
    const bcastInt = (netInt | wildInt) >>> 0;
    const total = 2 ** (32 - prefix);

    let firstHost = netInt, lastHost = bcastInt, hostsCount = total;
    if (prefix === 31) {
      hostsCount = 2;
    } else if (prefix === 32) {
      hostsCount = 1;
    } else {
      firstHost = (netInt + 1) >>> 0;
      lastHost = (bcastInt - 1) >>> 0;
      hostsCount = Math.max(0, total - 2);
    }

    // 地址属性分类
    const firstOctet = (ipInt >>> 24) & 0xff;
    const secondOctet = (ipInt >>> 16) & 0xff;
    const tags: string[] = [];
    if (firstOctet === 10 || (firstOctet === 172 && secondOctet >= 16 && secondOctet <= 31) || (firstOctet === 192 && secondOctet === 168)) tags.push("RFC1918 私有内网地址");
    else if (firstOctet === 100 && secondOctet >= 64 && secondOctet <= 127) tags.push("CGNAT 运营商级 NAT 共享段 (100.64/10)");
    else if (firstOctet === 127) tags.push("环回地址 (127.0.0.0/8，仅本机)");
    else if (firstOctet === 169 && secondOctet === 254) tags.push("链路本地地址 (169.254/16，DHCP 失败自动分配)");
    else if (firstOctet >= 224 && firstOctet <= 239) tags.push("D 类组播地址");
    else if (firstOctet >= 240) tags.push("E 类保留地址");
    else tags.push("公网可路由地址");

    const cls = firstOctet < 128 ? "A 类" : firstOctet < 192 ? "B 类" : firstOctet < 224 ? "C 类" : firstOctet < 240 ? "D 类（组播）" : "E 类";

    const binary32 = (n: number) => Array.from({ length: 4 }, (_, i) => ((n >>> (24 - i * 8)) & 0xff).toString(2).padStart(8, "0")).join(".");

    const rows: SubnetResult["rows"] = [
      { label: "输入 IP 地址", value: intToIp(ipInt) },
      { label: "网络地址（子网 ID）", value: intToIp(netInt), hint: `${intToIp(netInt)}/${prefix}` },
      { label: "子网掩码", value: intToIp(maskInt), hint: `${prefix} 位前缀` },
      { label: "通配符 / 反掩码", value: intToIp(wildInt), hint: "网络设备 ACL 常用" },
      { label: "广播地址", value: prefix >= 31 ? `${intToIp(bcastInt)}（${prefix === 31 ? "点对点链路无传统广播" : "单机 /32"}）` : intToIp(bcastInt) },
      { label: "可用主机范围", value: firstHost === lastHost ? intToIp(firstHost) : `${intToIp(firstHost)}  –  ${intToIp(lastHost)}` },
      { label: "可用主机数量", value: hostsCount.toLocaleString("en-US"), hint: `地址总数 ${total.toLocaleString("en-US")} 个${prefix < 31 ? "（含 1 网络地址与 1 广播地址）" : ""}` },
      { label: "地址类型", value: tags.join(" · "), hint: `传统分类：${cls}` },
    ];

    let containsText = "";
    let containsTone: SubnetResult["containsTone"] = "none";
    if (checkIpInput.trim()) {
      try {
        const cInt = ipToInt(checkIpInput.trim());
        const hit = ((cInt & maskInt) >>> 0) === netInt;
        containsText = hit
          ? `✓ ${intToIp(cInt)} 属于 ${intToIp(netInt)}/${prefix} 子网内`
          : `✕ ${intToIp(cInt)} 不在 ${intToIp(netInt)}/${prefix} 子网内`;
        containsTone = hit ? "ok" : "err";
      } catch (e) {
        containsText = e instanceof Error ? e.message : String(e);
        containsTone = "err";
      }
    }

    return { ok: true, error: "", rows, binaryIp: binary32(ipInt), binaryMask: binary32(maskInt), containsText, containsTone };
  } catch (e) {
    return { ...empty, error: e instanceof Error ? e.message : String(e) };
  }
}
