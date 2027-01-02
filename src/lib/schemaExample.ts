/**
 * 由 JSON Schema（常用子集）生成示例 / Mock 数据。
 *
 * 支持四种生成模式（对齐 Apifox「自动生成设置」）：
 * - example：优先使用字段示例值（含 `{{$uuid}}` 等动态变量则展开生成随机值），否则按 Mock 规则随机生成；
 * - default：优先使用字段默认值（`default`），否则按 Mock 规则随机生成；
 * - mock：忽略固定示例 / 默认值，仅使用 Mock 规则（示例列中的动态变量或按字段名/类型随机生成）；
 * - keys：仅生成字段名结构，叶子值置空（字符串 ""、数值 0、布尔 false）。
 *
 * 同时支持本地 `$ref`、`allOf`（浅合并对象）、`anyOf` / `oneOf`（取第一个分支）；循环引用或过深嵌套返回 null。
 */
import { coerceMockText, hasMockTokens, mockValueFor, mockValueForFormat, resolveMockTokens } from "./mockData";

const MAX_DEPTH = 12;

type Obj = Record<string, unknown>;

export type SchemaGenerateMode = "example" | "default" | "mock" | "keys";

export interface SchemaGenModeDef {
  id: SchemaGenerateMode;
  /** 设置弹窗中的完整策略名称 */
  label: string;
  /** 工具栏「当前：」与提示语使用的短名称 */
  short: string;
  desc: string;
}

/** 四种生成策略定义（自动生成设置弹窗与 Body 工具栏下拉共用，避免文案漂移） */
export const SCHEMA_GEN_MODES: SchemaGenModeDef[] = [
  {
    id: "example",
    label: "优先使用字段示例值",
    short: "优先示例值",
    desc: "字段配置了示例值（含 {{$uuid}} 等动态变量）时按示例生成；否则按 Mock 规则随机生成值。",
  },
  {
    id: "default",
    label: "优先使用字段默认值",
    short: "优先默认值",
    desc: "字段配置了 default 默认值时使用默认值；否则按 Mock 规则随机生成值。",
  },
  {
    id: "mock",
    label: "使用 Mock 生成值",
    short: "Mock 随机值",
    desc: "忽略固定示例值与默认值：含动态变量的字段随机生成，其余按字段名 / 类型随机生成。",
  },
  {
    id: "keys",
    label: "仅生成字段名",
    short: "仅生成字段名",
    desc: "只保留字段结构，叶子值置空（字符串为空、数值为 0、布尔为 false）。",
  },
];

const SCHEMA_GEN_MODE_STORAGE_KEY = "pulse.schemaGenMode.v1";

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

function schemaTypeOf(s: Obj): string | undefined {
  if (typeof s.type === "string") return s.type;
  if (Array.isArray(s.type)) {
    const t = s.type.find((x) => typeof x === "string" && x !== "null") as string | undefined;
    if (t) return t;
  }
  if (isObj(s.properties)) return "object";
  if (s.items !== undefined) return "array";
  return undefined;
}

/** 字段名启发式匹配 Mock 类型（用于没有显式 Mock 规则时「使用 Mock 生成值」更贴近语义）。 */
function mockKeyByFieldName(keyHint: string | undefined): string | null {
  if (!keyHint) return null;
  const k = keyHint.trim().toLowerCase();
  if (!k) return null;
  if (/emails?|mail/.test(k)) return "email";
  if (/phone|mobile|tel|contact/.test(k)) return "phone";
  if (/idcard|identity|身份证/.test(k)) return "idCard";
  if (/address|addr|street|地址/.test(k)) return "address";
  if (/company|org|corp|公司/.test(k)) return "company";
  if (/city|城市/.test(k)) return "city";
  if (/url|link|href/.test(k)) return "url";
  if (/website|domain/.test(k)) return "domain";
  if (/\bip\b|ipaddr|ipaddress/.test(k)) return "ip";
  if (/uuid|guid/.test(k)) return "uuid";
  if (/name|姓名|nick/.test(k)) return "name";
  if (/date|birthday/.test(k)) return "date";
  if (/datetime|createdat|updatedat|time/.test(k)) return "datetime";
  if (/color|colour/.test(k)) return "randomColor";
  if (/desc|remark|note|content|message|title/.test(k)) return "sentence";
  if (/word|keyword|tag/.test(k)) return "word";
  return null;
}

function emptyLeaf(type: string | undefined): unknown {
  switch (type) {
    case "integer":
    case "number":
      return 0;
    case "boolean":
      return false;
    case "object":
      return {};
    case "array":
      return [];
    case "null":
      return null;
    default:
      return "";
  }
}

function mockPrimitive(type: string | undefined, s: Obj, keyHint: string | undefined): unknown {
  if (type === "integer" || type === "number") {
    const v = mockValueFor(type === "number" ? "randomFloat" : "randomInt");
    return coerceMockText(v, type);
  }
  if (type === "boolean") return mockValueFor("randomBool") === "true";
  if (type === "null") return null;
  // string
  const byFormat = mockValueForFormat(typeof s.format === "string" ? s.format : undefined);
  if (byFormat !== null) return byFormat;
  const byKey = mockKeyByFieldName(keyHint);
  if (byKey) return mockValueFor(byKey);
  return mockValueFor("word");
}

/** 解析示例/默认值：字符串中的 `{{$...}}` 动态变量会展开为随机值并按类型转换，对象/数组递归处理。 */
function resolveLiteral(val: unknown, type: string | undefined): unknown {
  if (typeof val === "string") {
    if (!hasMockTokens(val)) return val;
    return coerceMockText(resolveMockTokens(val), type);
  }
  if (Array.isArray(val)) return val.map((item) => resolveLiteral(item, undefined));
  if (isObj(val)) {
    const out: Obj = {};
    for (const [k, v] of Object.entries(val)) out[k] = resolveLiteral(v, undefined);
    return out;
  }
  return val;
}

function generate(schema: unknown, root: unknown, depth: number, mode: SchemaGenerateMode, keyHint?: string): unknown {
  if (depth > MAX_DEPTH) return null;
  const s = resolve(root, schema, depth);
  if (typeof s === "boolean") return null;
  if (!isObj(s)) return null;
  const type = schemaTypeOf(s);

  if (mode === "keys") {
    // 仅生成字段名：保留对象/数组层级，叶子值置空
    if (Array.isArray(s.allOf)) {
      const merged: Obj = {};
      let any = false;
      for (const sub of s.allOf) {
        const v = generate(sub, root, depth + 1, mode, keyHint);
        if (isObj(v)) {
          Object.assign(merged, v);
          any = true;
        }
      }
      if (any) return merged;
    }
    if (Array.isArray(s.anyOf) && s.anyOf.length > 0) return generate(s.anyOf[0], root, depth + 1, mode, keyHint);
    if (Array.isArray(s.oneOf) && s.oneOf.length > 0) return generate(s.oneOf[0], root, depth + 1, mode, keyHint);
    if (type === "object") {
      const out: Obj = {};
      if (isObj(s.properties)) {
        for (const [key, sub] of Object.entries(s.properties)) out[key] = generate(sub, root, depth + 1, mode, key);
      }
      return out;
    }
    if (type === "array") {
      const items = s.items;
      if (Array.isArray(items)) return items.map((sub) => generate(sub, root, depth + 1, mode, keyHint));
      if (items !== undefined) return [generate(items, root, depth + 1, mode, keyHint)];
      return [];
    }
    return emptyLeaf(type);
  }

  // 1) 明确固定值：const / enum（const 始终生效；enum 取第一个）
  if ("const" in s) return resolveLiteral(s.const, type);
  if (Array.isArray(s.enum) && s.enum.length > 0) return resolveLiteral(s.enum[0], type);

  // 2) 根据模式优先取示例值 / 默认值
  if (mode === "default" && "default" in s) return resolveLiteral(s.default, type);
  if (mode === "example" && "example" in s) return resolveLiteral(s.example, type);
  if (mode === "example" && "default" in s) return resolveLiteral(s.default, type);
  // default / mock 模式：示例列中若是动态变量（Mock 规则）仍参与生成；固定示例值与默认值在 mock 模式下忽略
  if ((mode === "default" || mode === "mock") && typeof s.example === "string" && hasMockTokens(s.example)) {
    return resolveLiteral(s.example, type);
  }

  // 3) 组合关键字
  if (Array.isArray(s.allOf)) {
    const merged: Obj = {};
    let any = false;
    for (const sub of s.allOf) {
      const v = generate(sub, root, depth + 1, mode, keyHint);
      if (isObj(v)) {
        Object.assign(merged, v);
        any = true;
      }
    }
    if (any) return merged;
  }
  if (Array.isArray(s.anyOf) && s.anyOf.length > 0) return generate(s.anyOf[0], root, depth + 1, mode, keyHint);
  if (Array.isArray(s.oneOf) && s.oneOf.length > 0) return generate(s.oneOf[0], root, depth + 1, mode, keyHint);

  // 4) 对象 / 数组递归
  if (type === "object") {
    const out: Obj = {};
    if (isObj(s.properties)) {
      for (const [key, sub] of Object.entries(s.properties)) {
        out[key] = generate(sub, root, depth + 1, mode, key);
      }
    }
    return out;
  }
  if (type === "array") {
    const items = s.items;
    if (Array.isArray(items)) return items.map((sub) => generate(sub, root, depth + 1, mode, keyHint));
    if (items !== undefined) return [generate(items, root, depth + 1, mode, keyHint)];
    return [];
  }

  // 5) 叶子节点：按字段名 / format / 类型生成 Mock 值
  return mockPrimitive(type, s, keyHint);
}

/** 生成示例值；无法推断时返回 null。 */
export function exampleFromSchema(
  schema: unknown,
  root: unknown = schema,
  depth = 0,
  mode: SchemaGenerateMode = "example",
): unknown {
  return generate(schema, root, depth, mode);
}

/** 解析 Schema 文本并返回格式化后的示例 / Mock JSON；Schema 非法时抛出异常。 */
export function exampleJson(schemaText: string, mode: SchemaGenerateMode = "example"): string {
  const parsed: unknown = JSON.parse(schemaText);
  return JSON.stringify(exampleFromSchema(parsed, parsed, 0, mode), null, 2);
}

/** 读取上次保存的自动生成策略（本地存储不可用或值非法时回退「优先示例值」）。 */
export function loadSchemaGenMode(): SchemaGenerateMode {
  try {
    const raw = localStorage.getItem(SCHEMA_GEN_MODE_STORAGE_KEY);
    if (raw && SCHEMA_GEN_MODES.some((m) => m.id === raw)) return raw as SchemaGenerateMode;
  } catch {
    /* 本地存储不可用，使用默认策略 */
  }
  return "example";
}

/** 持久化当前自动生成策略。 */
export function saveSchemaGenMode(mode: SchemaGenerateMode): void {
  try {
    localStorage.setItem(SCHEMA_GEN_MODE_STORAGE_KEY, mode);
  } catch {
    /* ignore */
  }
}

/** 按 id 取生成策略定义。 */
export function schemaGenModeDef(mode: SchemaGenerateMode): SchemaGenModeDef {
  return SCHEMA_GEN_MODES.find((m) => m.id === mode) ?? SCHEMA_GEN_MODES[0];
}
