// 数据模型引用绑定（$ref）纯函数工具：绑定标记读写、本地快照保留合并、引用 URI 生成（Node 可直接单测）

type DataModelLike = { id: string; name: string; schemaJson: string };
type JsonObj = Record<string, unknown>;

export const MODEL_REF_KEY = "x-pulse-model-ref";
export const MODEL_REF_NAME_KEY = "x-pulse-model-name";

function isObj(v: unknown): v is JsonObj {
  return typeof v === "object" && v !== null && !Array.isArray(v);
}

/** 生成 OpenAPI 风格引用 URI（JSON Pointer 转义 ~ 与 /） */
export function modelRefUri(modelName: string): string {
  const esc = (modelName || "模型").trim().replace(/~/g, "~0").replace(/\//g, "~1") || "模型";
  return `#/components/schemas/${esc}`;
}

/** 读取 Schema 文本绑定的数据模型 id（未绑定返回 ""） */
export function modelIdFromSchema(schemaJson?: string | null): string {
  if (!schemaJson || !schemaJson.trim()) return "";
  try {
    const v = JSON.parse(schemaJson) as unknown;
    if (!isObj(v)) return "";
    const raw = v[MODEL_REF_KEY];
    return typeof raw === "string" ? raw.trim() : "";
  } catch {
    return "";
  }
}

function mergeBoundNode(local: unknown, incoming: unknown, depth: number): JsonObj {
  const out: JsonObj = isObj(incoming) ? clone(incoming) : {};
  if (depth > 32) return out;
  if (isObj(local)) {
    const hasDesc = typeof out.description === "string" && out.description.trim() !== "";
    if (!hasDesc && typeof local.description === "string" && local.description.trim()) out.description = local.description;
    if (!("title" in out) && "title" in local) out.title = local.title;
    if (!("example" in out) && "example" in local) out.example = local.example;
  }
  if (isObj(out.properties)) {
    const localProps = isObj(local) && isObj(local.properties) ? local.properties : {};
    for (const k of Object.keys(out.properties)) {
      out.properties[k] = mergeBoundNode(localProps[k], out.properties[k], depth + 1);
    }
  }
  if ("items" in out) {
    const localItems = isObj(local) && "items" in local ? local.items : undefined;
    out.items = mergeBoundNode(localItems, out.items, depth + 1);
  }
  return out;
}

/** 以模型 Schema 为结构来源生成本地绑定快照（保留同名且模型未写的本地说明/示例），写入 x-pulse-model-ref */
function clone<T>(v: T): T {
  return JSON.parse(JSON.stringify(v)) as T;
}

function parseSchemaObj(text: string): JsonObj {
  try {
    const v = JSON.parse(text) as unknown;
    if (isObj(v)) {
      const c = clone(v);
      if (!c.type) c.type = "object";
      return c;
    }
  } catch {
    /* ignore */
  }
  return { type: "object", properties: {} };
}

export function bindSchemaToModel(model: DataModelLike, existingSchemaJson = ""): string {
  const incoming = parseSchemaObj(model.schemaJson);
  const local = existingSchemaJson.trim() ? parseSchemaObj(existingSchemaJson) : undefined;
  const merged = mergeBoundNode(local, incoming, 0);
  merged[MODEL_REF_KEY] = model.id;
  merged[MODEL_REF_NAME_KEY] = model.name;
  return JSON.stringify(merged, null, 2);
}

/** 解除引用（去除 x-pulse-model-ref 标记），完整保留当前字段结构为本地快照 */
export function unbindSchemaFromModel(schemaJson: string): string {
  try {
    const v = JSON.parse(schemaJson) as unknown;
    if (!isObj(v)) return schemaJson;
    delete v[MODEL_REF_KEY];
    delete v[MODEL_REF_NAME_KEY];
    return JSON.stringify(v, null, 2);
  } catch {
    return schemaJson;
  }
}
