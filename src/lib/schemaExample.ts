/**
 * 由 JSON Schema（常用子集）生成一份示例 JSON。
 *
 * 规则：优先使用 `example` / `default` / `const` / `enum[0]`；否则按 `type`（或 `properties` / `items`
 * 推断）填充占位值；支持本地 `$ref`、`allOf`（浅合并对象）、`anyOf` / `oneOf`（取第一个分支）。
 * 遇到循环引用或过深嵌套时返回 null 占位，避免无限递归。
 */

const MAX_DEPTH = 12;

type Obj = Record<string, unknown>;

function isObj(v: unknown): v is Obj {
  return typeof v === "object" && v !== null && !Array.isArray(v);
}

function resolve(root: unknown, schema: unknown, depth: number): unknown {
  if (!isObj(schema) || depth > MAX_DEPTH) return schema;
  const ref = schema.$ref;
  if (typeof ref === "string") {
    if (ref === "#") return root;
    if (ref.startsWith("#/")) {
      let cur: unknown = root;
      for (const raw of ref.slice(2).split("/")) {
        const key = raw.replace(/~1/g, "/").replace(/~0/g, "~");
        if (!isObj(cur) || !(key in cur)) return {};
        cur = cur[key];
      }
      return resolve(root, cur, depth + 1);
    }
    return {};
  }
  return schema;
}

function formatSample(format: string): unknown {
  switch (format) {
    case "date-time":
      return "2026-01-01T00:00:00Z";
    case "date":
      return "2026-01-01";
    case "time":
      return "00:00:00";
    case "email":
      return "user@example.com";
    case "uuid":
      return "00000000-0000-4000-8000-000000000000";
    case "uri":
    case "url":
      return "https://example.com";
    case "ipv4":
      return "127.0.0.1";
    default:
      return "string";
  }
}

function primitive(type: string, schema: Obj): unknown {
  switch (type) {
    case "string":
      return typeof schema.format === "string" ? formatSample(schema.format) : "string";
    case "integer":
    case "number":
      return typeof schema.minimum === "number" ? schema.minimum : 0;
    case "boolean":
      return true;
    case "null":
      return null;
    default:
      return null;
  }
}

/** 生成示例值；无法推断时返回 null。 */
export function exampleFromSchema(schema: unknown, root: unknown = schema, depth = 0): unknown {
  if (depth > MAX_DEPTH) return null;
  const s = resolve(root, schema, depth);
  if (typeof s === "boolean") return s ? null : null;
  if (!isObj(s)) return null;

  if ("example" in s) return s.example;
  if ("default" in s) return s.default;
  if ("const" in s) return s.const;
  if (Array.isArray(s.enum) && s.enum.length > 0) return s.enum[0];

  if (Array.isArray(s.allOf)) {
    const merged: Obj = {};
    let any = false;
    for (const sub of s.allOf) {
      const v = exampleFromSchema(sub, root, depth + 1);
      if (isObj(v)) {
        Object.assign(merged, v);
        any = true;
      }
    }
    if (any) return merged;
  }
  if (Array.isArray(s.anyOf) && s.anyOf.length > 0) return exampleFromSchema(s.anyOf[0], root, depth + 1);
  if (Array.isArray(s.oneOf) && s.oneOf.length > 0) return exampleFromSchema(s.oneOf[0], root, depth + 1);

  let type: string | undefined;
  if (typeof s.type === "string") type = s.type;
  else if (Array.isArray(s.type)) type = s.type.find((t: unknown) => typeof t === "string" && t !== "null") as string | undefined;
  if (!type) {
    if (isObj(s.properties)) type = "object";
    else if (s.items !== undefined) type = "array";
  }

  if (type === "object") {
    const out: Obj = {};
    if (isObj(s.properties)) {
      for (const [key, sub] of Object.entries(s.properties)) {
        out[key] = exampleFromSchema(sub, root, depth + 1);
      }
    }
    return out;
  }
  if (type === "array") {
    const items = s.items;
    if (Array.isArray(items)) return items.map((sub) => exampleFromSchema(sub, root, depth + 1));
    if (items !== undefined) return [exampleFromSchema(items, root, depth + 1)];
    return [];
  }
  if (type) return primitive(type, s);
  return null;
}

/** 解析 Schema 文本并返回格式化后的示例 JSON；Schema 非法时抛出异常。 */
export function exampleJson(schemaText: string): string {
  const parsed: unknown = JSON.parse(schemaText);
  return JSON.stringify(exampleFromSchema(parsed), null, 2);
}
