// JSON Schema 字段树（可视化数据结构编辑）纯函数工具：字段树 ↔ JSON Schema、示例 JSON 反推 Schema（纯 TS，Node 可直接单测）

import { parseLenientJson } from "./jsonFix";
import { hasMockTokens } from "./mockData";

export type SchemaType = "string" | "integer" | "number" | "boolean" | "object" | "array";
export type PlainType = Exclude<SchemaType, "array">;

/** 内部路径标记：表示父数组节点的 items（不会与常规业务字段名冲突的不可见路径段） */
const ITEMS_SEG = "\u0000items";

export interface SchemaNodeVM {
  path: string[];
  key: string;
  nameEditable: boolean;
  depth: number;
  type: SchemaType;
  /** 仅数组行有效：元素类型（items.type） */
  itemType: PlainType;
  required: boolean;
  /** 父级是否允许必填勾选（数组元素节点或根节点为 false） */
  requiredEditable: boolean;
  example: string;
  /** JSON Schema 的 title（中文名） */
  title: string;
  description: string;
  childCount: number;
  canAddChild: boolean;
  collapsed: boolean;
}

export type JsonObj = Record<string, unknown>;

function isObj(v: unknown): v is JsonObj {
  return typeof v === "object" && v !== null && !Array.isArray(v);
}

export function typeOfSchema(s: JsonObj): SchemaType {
  const t = s.type;
  if (typeof t === "string" && ["string", "integer", "number", "boolean", "object", "array"].includes(t)) return t as SchemaType;
  if (Array.isArray(t)) {
    const first = t.find((x) => x !== "null");
    if (typeof first === "string" && ["string", "integer", "number", "boolean", "object", "array"].includes(first)) return first as SchemaType;
  }
  if (isObj(s.properties) || Array.isArray(s.required)) return "object";
  if (isObj(s.items)) return "array";
  if (s.enum && Array.isArray(s.enum) && s.enum.length > 0) return inferValueType(s.enum[0]);
  return "string";
}

function inferValueType(v: unknown): SchemaType {
  if (typeof v === "boolean") return "boolean";
  if (typeof v === "number") return Number.isInteger(v) ? "integer" : "number";
  if (isObj(v)) return "object";
  if (Array.isArray(v)) return "array";
  return "string";
}

function defaultValueForType(t: SchemaType): unknown {
  switch (t) {
    case "integer":
      return 1;
    case "number":
      return 1.5;
    case "boolean":
      return true;
    case "object":
      return {};
    case "array":
      return [];
    default:
      return "";
  }
}

function normalizeType(t: string): SchemaType {
  return ["string", "integer", "number", "boolean", "object", "array"].includes(t) ? (t as SchemaType) : "string";
}

function defaultSchemaForType(t: SchemaType): JsonObj {
  const type = normalizeType(t);
  if (type === "object") return { type: "object", properties: {} };
  if (type === "array") return { type: "array", items: { type: "string" } };
  return { type };
}

/** 由示例 JSON 字符串推断 JSON Schema（解析失败自动使用容错 JSON 解析，返回格式化 Schema 文本或错误信息） */
export function schemaFromSampleJson(sampleText: string): { schema: string; error?: string } {
  const text = (sampleText ?? "").trim();
  if (!text) return { schema: "", error: "示例 JSON 为空" };
  let val: unknown;
  try {
    val = JSON.parse(text);
  } catch {
    const r = parseLenientJson(text);
    val = r.value;
  }
  if (!isObj(val) && !Array.isArray(val)) {
    return { schema: "", error: "示例不是 JSON 对象或数组，无法推断字段结构" };
  }
  return { schema: JSON.stringify(inferSchema(val), null, 2) };
}

function inferSchema(v: unknown, depth = 0): JsonObj {
  if (depth > 15) return { type: "string" };
  if (v === null || v === undefined) return { type: "string", nullable: true };
  if (typeof v === "string") return { type: "string", example: v };
  if (typeof v === "boolean") return { type: "boolean", example: v };
  if (typeof v === "number") return { type: Number.isInteger(v) ? "integer" : "number", example: v };
  if (Array.isArray(v)) {
    if (v.length === 0) return { type: "array", items: { type: "object", properties: {} } };
    const objs = v.filter(isObj);
    if (objs.length === v.length) {
      // 合并多个对象的字段：任一元素出现的字段都保留，所有元素都出现的标 example 不变
      const mergedProps: JsonObj = {};
      for (const item of objs) {
        for (const k of Object.keys(item)) {
          if (!(k in mergedProps)) mergedProps[k] = inferSchema(item[k], depth + 1);
        }
      }
      return { type: "array", items: { type: "object", properties: mergedProps } };
    }
    return { type: "array", items: inferSchema(v[0], depth + 1) };
  }
  if (isObj(v)) {
    const props: JsonObj = {};
    for (const k of Object.keys(v)) {
      if (v[k] !== undefined) props[k] = inferSchema(v[k], depth + 1);
    }
    return { type: "object", properties: props };
  }
  return { type: "string" };
}

/** 解析 Schema 文本为根对象；无效时回退为空 object schema */
export function parseRootSchema(text: string): JsonObj {
  if (!text || !text.trim()) return { type: "object", properties: {} };
  try {
    const v = JSON.parse(text);
    if (isObj(v)) {
      const c = clone(v);
      if (!c.type) c.type = isObj(c.properties) ? "object" : "object";
      if (c.type === "object" && !isObj(c.properties)) c.properties = {};
      return c;
    }
  } catch {
    /* ignore */
  }
  return { type: "object", properties: {} };
}

export function clone<T>(v: T): T {
  return JSON.parse(JSON.stringify(v)) as T;
}

function isItemsSeg(seg: string): boolean {
  return seg === ITEMS_SEG;
}

/** 根据内部路径解析目标 schema 节点及其父容器信息 */
export function locateNode(
  root: JsonObj,
  path: string[],
): { node: JsonObj; parent: JsonObj | null; key: string | null } | null {
  if (path.length === 0) return { node: root, parent: null, key: null };
  let cur: JsonObj = root;
  let parent: JsonObj | null = null;
  let lastKey: string | null = null;
  for (let i = 0; i < path.length; i++) {
    const seg = path[i];
    if (isItemsSeg(seg)) {
      if (!isObj(cur.items)) cur.items = { type: "string" };
      parent = cur;
      lastKey = null;
      cur = cur.items as JsonObj;
    } else {
      if (!isObj(cur.properties)) cur.properties = {};
      const props = cur.properties as JsonObj;
      if (!isObj(props[seg])) props[seg] = { type: "string" };
      parent = cur;
      lastKey = seg;
      cur = props[seg] as JsonObj;
    }
  }
  return { node: cur, parent, key: lastKey };
}

function childSchemaOf(node: JsonObj): JsonObj {
  // 对象返回自身；数组返回其 items（若 items 为 object）；其余返回空 properties 容器
  if (typeOfSchema(node) === "object") {
    if (!isObj(node.properties)) node.properties = {};
    return node;
  }
  if (typeOfSchema(node) === "array") {
    if (!isObj(node.items)) node.items = { type: "object", properties: {} };
    const it = node.items as JsonObj;
    if (typeOfSchema(it) === "object") {
      if (!isObj(it.properties)) it.properties = {};
      return it;
    }
  }
  return node;
}

function nextUniqueKey(props: JsonObj, base: string): string {
  const clean = base.trim().replace(/[^\w\u4e00-\u9fa5_$]/g, "_") || "field";
  if (!(clean in props)) return clean;
  let n = 2;
  while (`${clean}${n}` in props) n++;
  return `${clean}${n}`;
}

export function flattenSchema(root: JsonObj, collapsedPaths: string[] = []): SchemaNodeVM[] {
  const out: SchemaNodeVM[] = [];
  const collapsedSet = new Set(collapsedPaths);

  const pushNode = (path: string[], key: string, node: JsonObj, requiredList: string[], depth: number, requiredEditable: boolean) => {
    const type = typeOfSchema(node);
    const props = isObj(node.properties) ? (node.properties as JsonObj) : {};
    let itemType: PlainType = "string";
    let childCount = 0;
    if (type === "object") {
      childCount = Object.keys(props).length;
    } else if (type === "array") {
      const it = isObj(node.items) ? (node.items as JsonObj) : {};
      itemType = normalizePlain(typeOfSchema(it));
      const itProps = isObj(it.properties) ? (it.properties as JsonObj) : {};
      childCount = itemType === "object" ? Object.keys(itProps).length : 0;
    }
    const collapsed = collapsedSet.has(JSON.stringify(path));
    const exampleRaw = node.example !== undefined ? node.example : node.default;
    const example =
      exampleRaw === undefined || exampleRaw === null
        ? ""
        : typeof exampleRaw === "object"
          ? JSON.stringify(exampleRaw)
          : String(exampleRaw);

    out.push({
      path,
      key,
      nameEditable: requiredEditable,
      depth,
      type,
      itemType,
      required: requiredEditable && requiredList.includes(key),
      requiredEditable,
      example,
      title: typeof node.title === "string" ? node.title : "",
      description: typeof node.description === "string" ? node.description : "",
      childCount,
      canAddChild: type === "object" || type === "array",
      collapsed,
    });

    if (collapsed) return;
    if (type === "object") {
      const req = Array.isArray(node.required) ? (node.required as string[]) : [];
      for (const ck of Object.keys(props)) {
        const cn = isObj(props[ck]) ? (props[ck] as JsonObj) : {};
        pushNode([...path, ck], ck, cn, req, depth + 1, true);
      }
    } else if (type === "array" && itemType === "object" && isObj(node.items)) {
      const it = node.items as JsonObj;
      const itProps = isObj(it.properties) ? (it.properties as JsonObj) : {};
      const itReq = Array.isArray(it.required) ? (it.required as string[]) : [];
      for (const ck of Object.keys(itProps)) {
        const cn = isObj(itProps[ck]) ? (itProps[ck] as JsonObj) : {};
        pushNode([...path, ITEMS_SEG, ck], ck, cn, itReq, depth + 1, true);
      }
    }
  };

  const rootType = typeOfSchema(root);
  if (rootType === "array") {
    const it = isObj(root.items) ? (root.items as JsonObj) : {};
    const itProps = isObj(it.properties) ? (it.properties as JsonObj) : {};
    const itReq = Array.isArray(it.required) ? (it.required as string[]) : [];
    for (const ck of Object.keys(itProps)) {
      const cn = isObj(itProps[ck]) ? (itProps[ck] as JsonObj) : {};
      pushNode([ITEMS_SEG, ck], ck, cn, itReq, 0, true);
    }
  } else {
    const rootProps = isObj(root.properties) ? (root.properties as JsonObj) : {};
    const reqArr = Array.isArray(root.required) ? (root.required as string[]) : [];
    for (const ck of Object.keys(rootProps)) {
      const cn = isObj(rootProps[ck]) ? (rootProps[ck] as JsonObj) : {};
      pushNode([ck], ck, cn, reqArr, 0, true);
    }
  }
  return out;
}

function normalizePlain(t: SchemaType): PlainType {
  return t === "array" ? "string" : (t as PlainType);
}

export function addChildField(rootInput: JsonObj, parentPath: string[], type: SchemaType = "string"): JsonObj {
  const root = clone(rootInput);
  const loc = locateNode(root, parentPath);
  if (!loc) return root;
  const container = childSchemaOf(loc.node);
  const props = (isObj(container.properties) ? container.properties : {}) as JsonObj;
  container.properties = props;
  const key = nextUniqueKey(props, "newField");
  props[key] = defaultSchemaForType(type);
  return root;
}

export function addSiblingField(rootInput: JsonObj, path: string[]): JsonObj {
  if (path.length === 0 || isItemsSeg(path[path.length - 1])) return rootInput;
  const root = clone(rootInput);
  const parentPath = path.slice(0, -1);
  const loc = locateNode(root, parentPath);
  if (!loc) return root;
  const container = childSchemaOf(loc.node);
  const props = (isObj(container.properties) ? container.properties : {}) as JsonObj;
  container.properties = props;
  const key = nextUniqueKey(props, path[path.length - 1] || "field");
  // 保持插入顺序：把新字段插在被复制字段后面
  const ordered: JsonObj = {};
  for (const k of Object.keys(props)) {
    ordered[k] = props[k];
    if (k === path[path.length - 1]) ordered[key] = clone(props[k]);
  }
  container.properties = ordered;
  return root;
}

export function removeField(rootInput: JsonObj, path: string[]): JsonObj {
  if (path.length === 0) return rootInput;
  const root = clone(rootInput);
  const last = path[path.length - 1];
  if (isItemsSeg(last)) return root;
  const parentPath = path.slice(0, -1);
  const loc = locateNode(root, parentPath);
  if (!loc) return root;
  const container = childSchemaOf(loc.node);
  if (isObj(container.properties)) {
    const next: JsonObj = {};
    for (const k of Object.keys(container.properties)) {
      if (k !== last) next[k] = (container.properties as JsonObj)[k];
    }
    container.properties = next;
  }
  if (Array.isArray(container.required)) {
    const req = (container.required as string[]).filter((r) => r !== last);
    if (req.length > 0) container.required = req;
    else delete container.required;
  }
  return root;
}

export interface FieldPatch {
  name?: string;
  type?: string;
  itemType?: string;
  required?: boolean;
  example?: string;
  title?: string;
  description?: string;
}

export function updateField(rootInput: JsonObj, path: string[], patch: FieldPatch): JsonObj {
  if (path.length === 0) return rootInput;
  const root = clone(rootInput);
  const loc = locateNode(root, path);
  if (!loc || !loc.parent) return root;

  let resolvedPath = path.slice();
  if (patch.name !== undefined) {
    const nextName = patch.name.trim();
    if (nextName && nextName !== loc.key && loc.key !== null && !isItemsSeg(loc.key)) {
      const container = childSchemaOf(loc.parent);
      const props = (isObj(container.properties) ? container.properties : {}) as JsonObj;
      if (!(nextName in props)) {
        const ordered: JsonObj = {};
        for (const k of Object.keys(props)) ordered[k === loc.key ? nextName : k] = props[k];
        container.properties = ordered;
        if (Array.isArray(container.required)) {
          container.required = (container.required as string[]).map((r) => (r === loc.key ? nextName : r));
        }
        resolvedPath[resolvedPath.length - 1] = nextName;
      }
    }
  }

  const node = loc.node;
  const container = childSchemaOf(loc.parent);

  if (patch.itemType !== undefined && typeOfSchema(node) === "array") {
    const itType = normalizePlain(patch.itemType as SchemaType);
    const oldDesc = isObj(node.items) && typeof (node.items as JsonObj).description === "string" ? (node.items as JsonObj).description : "";
    node.items = { ...defaultSchemaForType(itType), ...(oldDesc ? { description: oldDesc } : {}) };
  }

  if (patch.type !== undefined) {
    const nt = normalizeType(patch.type);
    const old = typeOfSchema(node);
    if (nt !== old) {
      const fresh = defaultSchemaForType(nt);
      if (typeof node.description === "string") fresh.description = node.description;
      if (typeof node.title === "string") fresh.title = node.title;
      if (fresh.type !== "object" && fresh.type !== "array" && node.example !== undefined) {
        fresh.example = convertExample(String(node.example), fresh.type as SchemaType);
      }
      if (loc.key !== null) {
        const props = container.properties as JsonObj;
        props[loc.key] = fresh;
      }
      return applyRemainingAfterReplace(root, resolvedPath, patch);
    }
  }

  return applyRemainingAfterReplace(root, resolvedPath, patch);
}

function applyRemainingAfterReplace(root: JsonObj, path: string[], patch: FieldPatch): JsonObj {
  const loc = locateNode(root, path);
  if (!loc) return root;
  const node = loc.node;
  const container = childSchemaOf(loc.parent!);

  if (patch.required !== undefined && !isItemsSeg(path[path.length - 1] ?? "")) {
    const lastKey = path[path.length - 1];
    if (loc.key !== null && !isItemsSeg(loc.key)) {
      const curReq = Array.isArray(container.required) ? [...(container.required as string[])] : [];
      const filtered = curReq.filter((r) => r !== lastKey);
      if (patch.required) filtered.push(lastKey);
      if (filtered.length > 0) container.required = filtered;
      else delete container.required;
    }
  }

  if (patch.description !== undefined) {
    const d = patch.description;
    if (d.trim()) node.description = d;
    else delete node.description;
  }

  if (patch.title !== undefined) {
    const t = patch.title.trim();
    if (t) node.title = t;
    else delete node.title;
  }

  if (patch.example !== undefined) {
    const raw = patch.example;
    if (raw.trim() === "") {
      delete node.example;
    } else {
      node.example = convertExample(raw, typeOfSchema(node));
    }
  }
  return root;
}

function convertExample(raw: string, type: SchemaType): unknown {
  const v = raw.trim();
  // 含 {{$uuid}} 等动态变量时保留原始 token 文本，生成示例 / 发送请求时再按字段类型解析
  if (hasMockTokens(raw)) return raw;
  if (type === "integer") {
    const n = Number(v);
    return Number.isFinite(n) ? Math.round(n) : 1;
  }
  if (type === "number") {
    const n = Number(v);
    return Number.isFinite(n) ? n : 1;
  }
  if (type === "boolean") {
    return !(v === "false" || v === "0" || v === "否");
  }
  return raw;
}

export function schemaTypeOptions(): Array<{ value: SchemaType; label: string }> {
  return [
    { value: "string", label: "string" },
    { value: "integer", label: "integer" },
    { value: "number", label: "number" },
    { value: "boolean", label: "boolean" },
    { value: "object", label: "object" },
    { value: "array", label: "array" },
  ];
}

/** 以 incoming 的新结构为准生成字段树，同时保留 existing 中同名字段的 title/description/example 备注与已勾选的 required（智能合并模式）。 */
export function mergeSchemaWithExistingMeta(existing: JsonObj, incoming: JsonObj): JsonObj {
  const out: JsonObj = clone(incoming);
  if (!isObj(out.properties)) return out;
  const exProps = isObj(existing.properties) ? existing.properties : {};
  const props = out.properties as JsonObj;
  for (const k of Object.keys(props)) {
    const inNode = isObj(props[k]) ? props[k] : {};
    props[k] = inNode;
    const exNode = isObj(exProps[k]) ? exProps[k] : null;
    if (exNode) {
      if (typeof exNode.title === "string" && exNode.title) inNode.title = exNode.title;
      if (typeof exNode.description === "string" && exNode.description) inNode.description = exNode.description;
      if (exNode.example !== undefined) inNode.example = exNode.example;
      props[k] = mergeSchemaWithExistingMeta(exNode, inNode);
      if (isObj(out.properties)) {
        const restored = props[k] as JsonObj;
        if (exNode.example !== undefined && restored.type !== "object" && restored.type !== "array") restored.example = exNode.example;
      }
    }
  }
  const oldReq = Array.isArray(existing.required) ? existing.required.filter((x): x is string => typeof x === "string") : [];
  const newReq = Array.isArray(out.required) ? out.required.filter((x): x is string => typeof x === "string") : [];
  const mergedReq = Array.from(new Set([...newReq, ...oldReq])).filter((k) => k in props);
  if (mergedReq.length) out.required = mergedReq;
  else delete out.required;
  return out;
}
