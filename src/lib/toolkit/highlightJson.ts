// 轻量 JSON 语法分词（输出 token 数组供组件安全渲染，不拼接 HTML，防 XSS）

export interface JsonToken {
  text: string;
  kind: "key" | "str" | "num" | "bool" | "null" | "plain";
}

export function tokenizeJson(text: string): JsonToken[] {
  if (!text) return [];
  const re = /("(?:\\.|[^"\\])*")(\s*:)?|\b(true|false)\b|\b(null)\b|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?/g;
  const out: JsonToken[] = [];
  let last = 0;
  let m: RegExpExecArray | null;
  while ((m = re.exec(text)) !== null) {
    if (m.index > last) out.push({ text: text.slice(last, m.index), kind: "plain" });
    if (m[1] !== undefined) {
      if (m[2]) {
        out.push({ text: m[1], kind: "key" });
        out.push({ text: m[2], kind: "plain" });
      } else {
        out.push({ text: m[1], kind: "str" });
      }
    } else if (m[3]) {
      out.push({ text: m[3], kind: "bool" });
    } else if (m[4]) {
      out.push({ text: m[4], kind: "null" });
    } else {
      out.push({ text: m[0], kind: "num" });
    }
    last = m.index + m[0].length;
  }
  if (last < text.length) out.push({ text: text.slice(last), kind: "plain" });
  return out;
}
