import type { KV } from "./types";

export function uid(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  return "xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx".replace(/[xy]/g, (c) => {
    const r = (Math.random() * 16) | 0;
    const v = c === "x" ? r : (r & 0x3) | 0x8;
    return v.toString(16);
  });
}

export function fmtBytes(n: number): string {
  if (!Number.isFinite(n)) return "-";
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / 1024 / 1024).toFixed(2)} MB`;
}

export function fmtMs(ms: number): string {
  if (!Number.isFinite(ms)) return "-";
  if (ms < 1000) return `${ms < 10 ? ms.toFixed(1) : ms.toFixed(0)} ms`;
  return `${(ms / 1000).toFixed(2)} s`;
}

export function pad2(n: number): string {
  return n < 10 ? "0" + n : "" + n;
}

export function fmtClock(ts: number): string {
  const d = new Date(ts);
  return `${pad2(d.getHours())}:${pad2(d.getMinutes())}:${pad2(d.getSeconds())}`;
}

export function fmtDateTime(ts: number): string {
  const d = new Date(ts);
  return `${d.getMonth() + 1}/${d.getDate()} ${fmtClock(ts)}`;
}

export function timeAgo(ts: number): string {
  const diff = Date.now() - ts;
  if (diff < 60_000) return "刚刚";
  if (diff < 3_600_000) return `${Math.floor(diff / 60_000)} 分钟前`;
  if (diff < 86_400_000) return `${Math.floor(diff / 3_600_000)} 小时前`;
  return `${Math.floor(diff / 86_400_000)} 天前`;
}

export function methodSlug(method: string): string {
  return "m-" + method.trim().toLowerCase();
}

export function statusTone(status: number | null | undefined): "ok" | "redirect" | "client" | "server" | "idle" {
  if (status == null) return "idle";
  if (status >= 200 && status < 300) return "ok";
  if (status >= 300 && status < 400) return "redirect";
  if (status >= 400 && status < 500) return "client";
  if (status >= 500) return "server";
  return "idle";
}

export function splitUrl(url: string): { base: string; query: string; hash: string } {
  let rest = url;
  let hash = "";
  const hashIdx = url.indexOf("#");
  if (hashIdx >= 0) {
    hash = url.slice(hashIdx);
    rest = url.slice(0, hashIdx);
  }
  const qIdx = rest.indexOf("?");
  if (qIdx >= 0) {
    return { base: rest.slice(0, qIdx), query: rest.slice(qIdx + 1), hash };
  }
  return { base: rest, query: "", hash };
}

function safeDecode(s: string): string {
  try {
    return decodeURIComponent(s.replace(/\+/g, " "));
  } catch {
    return s;
  }
}

/** Parse the query string of a URL into editable key-value rows. */
export function paramsFromUrl(url: string): KV[] {
  const { query } = splitUrl(url);
  if (!query) return [];
  return query
    .split("&")
    .filter((p) => p.length > 0)
    .map((pair) => {
      const eq = pair.indexOf("=");
      const k = eq >= 0 ? pair.slice(0, eq) : pair;
      const v = eq >= 0 ? pair.slice(eq + 1) : "";
      return { key: safeDecode(k), value: safeDecode(v), enabled: true };
    });
}

/** Rebuild the URL query string from enabled, non-empty params. */
export function applyParamsToUrl(url: string, params: KV[]): string {
  const { base, hash } = splitUrl(url);
  const parts = params
    .filter((p) => p.enabled && p.key.trim() !== "")
    .map((p) => `${encodeURIComponent(p.key.trim())}=${encodeURIComponent(p.value)}`);
  return base + (parts.length ? "?" + parts.join("&") : "") + hash;
}

export function shortUrl(url: string, max = 64): string {
  if (url.length <= max) return url;
  return url.slice(0, max - 1) + "…";
}

export async function copyText(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    /* fall back to execCommand below */
  }
  try {
    const ta = document.createElement("textarea");
    ta.value = text;
    ta.setAttribute("readonly", "");
    ta.style.position = "fixed";
    ta.style.top = "-1000px";
    ta.style.left = "0";
    ta.style.opacity = "0";
    document.body.appendChild(ta);
    ta.focus();
    ta.select();
    ta.setSelectionRange(0, text.length);
    const ok = document.execCommand("copy");
    document.body.removeChild(ta);
    return ok;
  } catch {
    return false;
  }
}

/** Pretty-print XML text; throws on malformed XML. */
export function formatXml(text: string): string {
  const src = text.trim();
  if (!src) return "";
  const doc = new DOMParser().parseFromString(src, "application/xml");
  const err = doc.getElementsByTagName("parsererror")[0];
  if (err) throw new Error("XML 解析失败：" + (err.textContent || "").trim().split("\n")[0]);
  const lines: string[] = [];
  const decl = src.match(/^<\?xml[^>]*\?>/);
  if (decl) lines.push(decl[0]);
  const walk = (node: Node, depth: number) => {
    const pad = "  ".repeat(depth);
    if (node.nodeType === 3) {
      const t = (node.textContent || "").trim();
      if (t) lines.push(pad + t);
      return;
    }
    if (node.nodeType === 8) {
      lines.push(pad + "<!--" + (node.textContent || "") + "-->");
      return;
    }
    if (node.nodeType !== 1) return;
    const el = node as Element;
    const tag = el.tagName;
    if (tag === "parsererror") return;
    const attrs = Array.from(el.attributes)
      .map((a) => ` ${a.name}="${a.value}"`)
      .join("");
    const children = Array.from(el.childNodes).filter(
      (n) => n.nodeType === 1 || (n.nodeType === 3 && (n.textContent || "").trim() !== "") || n.nodeType === 8,
    );
    if (children.length === 0) {
      lines.push(`${pad}<${tag}${attrs}/>`);
      return;
    }
    if (children.length === 1 && children[0].nodeType === 3) {
      lines.push(`${pad}<${tag}${attrs}>${(children[0].textContent || "").trim()}</${tag}>`);
      return;
    }
    lines.push(`${pad}<${tag}${attrs}>`);
    for (const c of children) walk(c, depth + 1);
    lines.push(`${pad}</${tag}>`);
  };
  const root = doc.documentElement;
  if (root) walk(root, 0);
  return lines.join("\n");
}

export function isProbablyXml(text: string): boolean {
  const t = text.trimStart().slice(0, 64).toLowerCase();
  return t.startsWith("<?xml") || (t.startsWith("<") && !t.startsWith("<!doctype html") && !t.startsWith("<html"));
}

export function escapeHtml(s: string): string {
  return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

function highlightXmlTag(raw: string): string {
  if (raw.startsWith("<?") || raw.startsWith("<!")) {
    return '<span class="x-punc">' + escapeHtml(raw) + "</span>";
  }
  const m = raw.match(/^<(\/?)([^\s/>]+)([\s\S]*?)(\/?)>$/);
  if (!m) return escapeHtml(raw);
  const slash = m[1] ?? "";
  const name = m[2] ?? "";
  const rest = m[3] ?? "";
  const selfClose = m[4] ?? "";
  let out = '<span class="x-punc">&lt;' + slash + "</span>";
  out += '<span class="x-tag">' + escapeHtml(name) + "</span>";
  const attrRe = /(\s+)([^\s=/>]+)(?:(\s*=\s*)("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|[^\s>]+))?/g;
  let last = 0;
  let am: RegExpExecArray | null;
  while ((am = attrRe.exec(rest)) !== null) {
    if (am.index > last) out += escapeHtml(rest.slice(last, am.index));
    out += escapeHtml(am[1] ?? "");
    out += '<span class="x-attr">' + escapeHtml(am[2]) + "</span>";
    if (am[3] && am[4]) {
      out += '<span class="x-punc">' + escapeHtml(am[3]) + "</span>";
      out += '<span class="x-str">' + escapeHtml(am[4]) + "</span>";
    }
    last = am.index + am[0].length;
  }
  if (last < rest.length) out += escapeHtml(rest.slice(last));
  out += '<span class="x-punc">' + (selfClose ? "/&gt;" : "&gt;") + "</span>";
  return out;
}

/** Escape and syntax-highlight XML/HTML markup into safe HTML. */
export function highlightXml(text: string): string {
  let out = "";
  let i = 0;
  const n = text.length;
  while (i < n) {
    if (text.startsWith("<!--", i)) {
      const end = text.indexOf("-->", i + 4);
      const stop = end < 0 ? n : end + 3;
      out += '<span class="x-com">' + escapeHtml(text.slice(i, stop)) + "</span>";
      i = stop;
      continue;
    }
    if (text[i] === "<") {
      const end = text.indexOf(">", i + 1);
      const stop = end < 0 ? n : end + 1;
      out += highlightXmlTag(text.slice(i, stop));
      i = stop;
      continue;
    }
    const next = text.indexOf("<", i);
    const stop = next < 0 ? n : next;
    out += escapeHtml(text.slice(i, stop));
    i = stop;
  }
  return out;
}

export const INTERFACE_STATUSES: Array<{ value: string; label: string }> = [
  { value: "", label: "未设置" },
  { value: "design", label: "设计中" },
  { value: "developing", label: "开发中" },
  { value: "testing", label: "测试中" },
  { value: "released", label: "已发布" },
  { value: "deprecated", label: "已废弃" },
];

export function interfaceStatusLabel(value: string): string {
  return INTERFACE_STATUSES.find((s) => s.value === value)?.label ?? (value || "未设置");
}

/** 展开字符串中的 {{变量}}（支持嵌套引用，最多 10 层），返回展开结果与未定义的变量名列表（$ 内置动态变量保留原样且不报缺失）。 */
export function expandUrlVars(input: string, vars: Map<string, string>): { result: string; missing: string[] } {
  let cur = input;
  const re = /\{\{\s*([^{}]+?)\s*\}\}/g;
  for (let depth = 0; depth < 10 && cur.includes("{{"); depth++) {
    let changed = false;
    const next = cur.replace(re, (raw, nameRaw: string) => {
      const name = String(nameRaw).trim();
      if (vars.has(name)) {
        changed = true;
        return vars.get(name) ?? "";
      }
      return raw;
    });
    cur = next;
    if (!changed) break;
  }
  const missing: string[] = [];
  let m: RegExpExecArray | null;
  const re2 = /\{\{\s*([^{}]+?)\s*\}\}/g;
  while ((m = re2.exec(cur)) !== null) {
    const name = m[1].trim();
    if (!name.startsWith("$") && !missing.includes(name)) missing.push(name);
  }
  return { result: cur, missing };
}
