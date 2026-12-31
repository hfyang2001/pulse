/** XML 工具：格式化、压缩、XML↔JSON 转换与转义（使用 WebView2 内置 DOMParser，零依赖）。 */
import { parseLenientJson } from "./jsonFix";

export interface ToolTextResult {
  ok: boolean;
  result: string;
  note: string;
  error: string;
}

function parseXmlDoc(xml: string): { doc: Document | null; error: string; wrapped: boolean } {
  const trimmed = xml.trim();
  if (!trimmed) return { doc: null, error: "请输入 XML 内容", wrapped: false };
  const parser = new DOMParser();
  let doc = parser.parseFromString(trimmed, "application/xml");
  if (doc.getElementsByTagName("parsererror").length === 0) {
    return { doc, error: "", wrapped: false };
  }
  // 尝试去除 XML 声明后多根片段自动包一层 <root>
  const noDecl = trimmed.replace(/^<\?xml[\s\S]*?\?>\s*/, "");
  if (!/^<\?xml/.test(trimmed.slice(0, 20)) || noDecl.length > 0) {
    const wrappedDoc = parser.parseFromString(`<root>${noDecl}</root>`, "application/xml");
    if (wrappedDoc.getElementsByTagName("parsererror").length === 0) {
      return { doc: wrappedDoc, error: "", wrapped: true };
    }
  }
  const errText = doc.getElementsByTagName("parsererror")[0]?.textContent?.split("\n").slice(0, 3).join(" ") || "XML 语法错误";
  return { doc: null, error: "XML 解析失败：" + errText.trim(), wrapped: false };
}

function serializeElement(el: Element, indent: string, pretty: boolean): string {
  const attrs: string[] = [];
  for (let i = 0; i < el.attributes.length; i++) {
    const a = el.attributes[i];
    attrs.push(` ${a.name}="${escapeXml(a.value)}"`);
  }
  const children = Array.from(el.childNodes);
  const meaningful = children.filter((n) => {
    if (n.nodeType === Node.TEXT_NODE) return (n.textContent ?? "").trim() !== "";
    return n.nodeType === Node.ELEMENT_NODE || n.nodeType === Node.CDATA_SECTION_NODE || n.nodeType === Node.COMMENT_NODE;
  });

  if (meaningful.length === 0) {
    return `<${el.tagName}${attrs.join("")}/>`;
  }
  if (meaningful.length === 1 && meaningful[0].nodeType === Node.TEXT_NODE) {
    return `<${el.tagName}${attrs.join("")}>${escapeXml((meaningful[0].textContent ?? "").trim())}</${el.tagName}>`;
  }
  if (meaningful.length === 1 && meaningful[0].nodeType === Node.CDATA_SECTION_NODE) {
    return `<${el.tagName}${attrs.join("")}><![CDATA[${meaningful[0].textContent ?? ""}]]></${el.tagName}>`;
  }

  const inner: string[] = [];
  for (const n of meaningful) {
    if (n.nodeType === Node.ELEMENT_NODE) {
      const sub = serializeElement(n as Element, indent, pretty);
      inner.push(pretty ? indent + sub : sub);
    } else if (n.nodeType === Node.CDATA_SECTION_NODE) {
      const sub = `<![CDATA[${n.textContent ?? ""}]]>`;
      inner.push(pretty ? indent + sub : sub);
    } else if (n.nodeType === Node.COMMENT_NODE) {
      const sub = `<!--${n.textContent ?? ""}-->`;
      inner.push(pretty ? indent + sub : sub);
    } else if (n.nodeType === Node.TEXT_NODE) {
      const t = (n.textContent ?? "").trim();
      if (t) inner.push(pretty ? indent + escapeXml(t) : escapeXml(t));
    }
  }
  const nl = pretty ? "\n" : "";
  return `<${el.tagName}${attrs.join("")}>${nl}${inner.join(nl)}${nl}</${el.tagName}>`;
}

export function formatXmlText(xml: string, minify = false): ToolTextResult {
  const { doc, error, wrapped } = parseXmlDoc(xml);
  if (!doc) return { ok: false, result: "", note: "", error };
  const indent = minify ? "" : "  ";
  const parts: string[] = [];
  if (!minify) {
    for (const n of Array.from(doc.childNodes)) {
      if (n.nodeType === Node.PROCESSING_INSTRUCTION_NODE || n.nodeName === "?xml") {
        parts.push(`<?xml version="1.0" encoding="UTF-8"?>`);
        break;
      }
      break;
    }
  }
  for (const child of Array.from(doc.childNodes)) {
    if (child.nodeType === Node.ELEMENT_NODE) {
      parts.push(serializeElement(child as Element, indent, !minify));
    } else if (child.nodeType === Node.COMMENT_NODE) {
      parts.push(`<!--${child.textContent ?? ""}-->`);
    }
  }
  const sep = minify ? "" : "\n";
  return {
    ok: true,
    result: parts.join(sep),
    note: wrapped ? "检测到 XML 片段含多个根节点，已自动包裹在 <root> 根节点中处理" : "",
    error: "",
  };
}

function xmlElementToValue(el: Element): unknown {
  const attrs: Record<string, string> = {};
  for (let i = 0; i < el.attributes.length; i++) {
    const a = el.attributes[i];
    attrs["@" + a.name] = a.value;
  }
  const obj: Record<string, unknown> = { ...attrs };
  let textContent = "";
  let elementChildren = 0;
  for (const child of Array.from(el.childNodes)) {
    if (child.nodeType === Node.ELEMENT_NODE) {
      elementChildren++;
      const sub = child as Element;
      const key = sub.tagName;
      const val = xmlElementToValue(sub);
      if (key in obj) {
        const prev = obj[key];
        if (Array.isArray(prev)) prev.push(val);
        else obj[key] = [prev, val];
      } else {
        obj[key] = val;
      }
    } else if (child.nodeType === Node.TEXT_NODE || child.nodeType === Node.CDATA_SECTION_NODE) {
      textContent += child.textContent ?? "";
    }
  }
  const trimmedText = textContent.trim();
  if (elementChildren === 0) {
    if (Object.keys(attrs).length === 0) {
      return coerceScalar(trimmedText);
    }
    if (trimmedText) obj["#text"] = coerceScalar(trimmedText);
    return obj;
  }
  if (trimmedText) obj["#text"] = trimmedText;
  return obj;
}

function coerceScalar(s: string): unknown {
  if (s === "") return "";
  if (s === "true") return true;
  if (s === "false") return false;
  if (/^-?\d+$/.test(s)) return Number(s);
  if (/^-?\d+\.\d+$/.test(s)) return Number(s);
  return s;
}

export function xmlToJsonText(xml: string): ToolTextResult {
  const { doc, error } = parseXmlDoc(xml);
  if (!doc || !doc.documentElement) return { ok: false, result: "", note: "", error: error || "未找到根节点" };
  const rootName = doc.documentElement.tagName;
  const out = { [rootName]: xmlElementToValue(doc.documentElement) };
  return {
    ok: true,
    result: JSON.stringify(out, null, 2),
    note: "转换约定：标签属性写作 @属性名，混合文本写作 #text，同名子节点自动合并为数组",
    error: "",
  };
}

function sanitizeTagName(key: string): string {
  let k = key.trim().replace(/[^\w.-一-龥]/g, "_");
  if (!k) k = "item";
  if (!/^[A-Za-z_一-龥]/.test(k)) k = "n_" + k;
  return k;
}

function valueToXml(tag: string, val: unknown, depth: number): string {
  const pad = "  ".repeat(depth);
  const nextPad = "  ".repeat(depth + 1);
  if (val === null || val === undefined) return `${pad}<${tag}/>`;
  if (Array.isArray(val)) {
    return val.map((v) => valueToXml(tag, v, depth)).join("\n");
  }
  if (typeof val !== "object") {
    return `${pad}<${tag}>${escapeXml(String(val))}</${tag}>`;
  }
  const rec = val as Record<string, unknown>;
  const attrParts: string[] = [];
  const bodyKeys: string[] = [];
  for (const k of Object.keys(rec)) {
    if (k.startsWith("@")) attrParts.push(` ${sanitizeTagName(k.slice(1))}="${escapeXml(String(rec[k] ?? ""))}"`);
    else if (k !== "#text") bodyKeys.push(k);
  }
  const textVal = "#text" in rec && rec["#text"] !== null && rec["#text"] !== undefined ? escapeXml(String(rec["#text"])) : "";
  if (bodyKeys.length === 0) {
    return textVal
      ? `${pad}<${tag}${attrParts.join("")}>${textVal}</${tag}>`
      : `${pad}<${tag}${attrParts.join("")}/>`;
  }
  const bodyLines: string[] = [];
  for (const k of bodyKeys) {
    const sub = rec[k];
    if (Array.isArray(sub)) {
      for (const item of sub) bodyLines.push(valueToXml(sanitizeTagName(k), item, depth + 1));
    } else {
      bodyLines.push(valueToXml(sanitizeTagName(k), sub, depth + 1));
    }
  }
  const open = `${pad}<${tag}${attrParts.join("")}>`;
  const close = `</${tag}>`;
  return `${open}\n${textVal ? nextPad + textVal + "\n" : ""}${bodyLines.join("\n")}\n${close}`;
}

export function jsonToXmlText(text: string, rootName = "root"): ToolTextResult {
  const { value, notes } = parseLenientJson(text);
  if (value === null || value === undefined || (typeof value !== "object" && typeof value !== "string" && typeof value !== "number" && typeof value !== "boolean")) {
    return { ok: false, result: "", note: "", error: "请输入可解析的 JSON（对象或数组）" };
  }
  const cleanRoot = sanitizeTagName(rootName || "root");
  let inner: string;
  if (Array.isArray(value)) {
    const itemTag = cleanRoot === "root" ? "item" : cleanRoot;
    inner = value.map((v) => valueToXml(itemTag, v, 1)).join("\n");
    inner = `<?xml version="1.0" encoding="UTF-8"?>\n<${cleanRoot}>\n${inner}\n</${cleanRoot}>`;
    if (cleanRoot !== "root" && rootName === "root") inner = `<?xml version="1.0" encoding="UTF-8"?>\n<root>\n${inner.split("\n").slice(1, -1).join("\n")}\n</root>`;
  } else if (value !== null && typeof value === "object") {
    const keys = Object.keys(value as Record<string, unknown>);
    // 若只有 1 个顶层 key 且看起来像根名，直接作为根节点包装
    const body = keys.length === 1 && keys[0] === cleanRoot
      ? valueToXml(cleanRoot, (value as Record<string, unknown>)[cleanRoot], 0)
      : valueToXml(cleanRoot, value, 0);
    inner = `<?xml version="1.0" encoding="UTF-8"?>\n${body}`;
  } else {
    inner = `<?xml version="1.0" encoding="UTF-8"?>\n<${cleanRoot}>${escapeXml(String(value))}</${cleanRoot}>`;
  }
  return { ok: true, result: inner, note: notes.length ? "已容错解析非严格 JSON：" + notes.join("；") : "", error: "" };
}

export function escapeXml(s: string): string {
  return s
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&apos;");
}

export function unescapeXml(s: string): string {
  return s
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&#(\d+);/g, (_, n) => String.fromCodePoint(Number(n)))
    .replace(/&#x([0-9a-fA-F]+);/g, (_, h) => String.fromCodePoint(parseInt(h, 16)))
    .replace(/&amp;/g, "&");
}
