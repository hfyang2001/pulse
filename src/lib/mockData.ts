/**
 * 本地 Mock / 动态值生成器（纯 TS，无网络依赖）。
 *
 * 与 Rust 端 `vars::builtin_var` / `mock::faker_value` 共用同一套 `{{$xxx}}` 动态变量 token：
 * 数据模型 Mock 单元格、接口设计示例值、接口运行 Body 插入动态值、数据模型/接口示例预览均使用这里解析。
 */

export interface MockTypeDef {
  /** 生成器类型（去掉 $ 前缀，如 uuid / randomInt / email） */
  key: string;
  label: string;
  /** 插入到字段 / 请求体中的动态变量 token */
  token: string;
  hint: string;
}

export interface MockGroup {
  label: string;
  items: MockTypeDef[];
}

export const MOCK_GROUPS: MockGroup[] = [
  {
    label: "标识与随机",
    items: [
      { key: "uuid", label: "UUID", token: "{{$uuid}}", hint: "随机 UUID v4" },
      { key: "randomString", label: "随机字符串", token: "{{$randomString}}", hint: "8 位随机字母数字" },
      { key: "randomInt", label: "整数", token: "{{$randomInt}}", hint: "0–100000 随机整数" },
      { key: "randomFloat", label: "小数", token: "{{$randomFloat}}", hint: "0–1 两位小数" },
      { key: "randomBool", label: "布尔值", token: "{{$randomBool}}", hint: "true / false" },
      { key: "randomColor", label: "颜色", token: "{{$randomColor}}", hint: "随机十六进制颜色" },
      { key: "timestamp", label: "时间戳（秒）", token: "{{$timestamp}}", hint: "当前 Unix 秒级时间戳" },
      { key: "timestampMs", label: "时间戳（毫秒）", token: "{{$timestampMs}}", hint: "当前 Unix 毫秒时间戳" },
    ],
  },
  {
    label: "人物与联系方式",
    items: [
      { key: "name", label: "姓名", token: "{{$name}}", hint: "随机中文姓名" },
      { key: "phone", label: "手机号", token: "{{$phone}}", hint: "11 位手机号" },
      { key: "email", label: "邮箱", token: "{{$email}}", hint: "随机邮箱地址" },
      { key: "idCard", label: "身份证号", token: "{{$idCard}}", hint: "18 位身份证号" },
    ],
  },
  {
    label: "地址与组织",
    items: [
      { key: "address", label: "地址", token: "{{$address}}", hint: "中文街道地址" },
      { key: "city", label: "城市", token: "{{$city}}", hint: "中文城市名" },
      { key: "company", label: "公司", token: "{{$company}}", hint: "中文公司名称" },
    ],
  },
  {
    label: "网络",
    items: [
      { key: "url", label: "URL", token: "{{$url}}", hint: "随机 https 链接" },
      { key: "ip", label: "IP 地址", token: "{{$ip}}", hint: "IPv4 地址" },
      { key: "domain", label: "域名", token: "{{$domain}}", hint: "示例域名" },
    ],
  },
  {
    label: "日期与文本",
    items: [
      { key: "date", label: "日期", token: "{{$date}}", hint: "YYYY-MM-DD" },
      { key: "datetime", label: "日期时间", token: "{{$datetime}}", hint: "YYYY-MM-DD HH:mm:ss" },
      { key: "time", label: "时间", token: "{{$time}}", hint: "HH:mm:ss" },
      { key: "isoDate", label: "ISO 时间", token: "{{$isoDate}}", hint: "ISO 8601 UTC 时间" },
      { key: "word", label: "单词", token: "{{$word}}", hint: "随机英文单词" },
      { key: "sentence", label: "短句", token: "{{$sentence}}", hint: "随机英文短语" },
    ],
  },
];

export const MOCK_TYPES: MockTypeDef[] = MOCK_GROUPS.flatMap((g) => g.items);

const MOCK_TYPE_MAP = new Map(MOCK_TYPES.map((t) => [normalizeKey(t.key), t]));

/** 规范化 token 名称：去掉前导 `$`，忽略大小写与分隔符。 */
export function normalizeKey(name: string): string {
  return name.trim().replace(/^\$/, "").toLowerCase().replace(/[-_\s]/g, "");
}

export function isKnownMockToken(name: string): boolean {
  return MOCK_TYPE_MAP.has(normalizeKey(name));
}

const MOCK_TOKEN_RE = /\{\{\s*\$([A-Za-z][A-Za-z0-9_]*)\s*\}\}/g;

/** 文本中是否包含 Mock 动态变量 token（如 `{{$uuid}}`）。 */
export function hasMockTokens(text: string): boolean {
  return /\{\{\s*\$[A-Za-z][A-Za-z0-9_]*\s*\}\}/.test(text ?? "");
}

// ===================== 随机与假数据 =====================

function randomInt(min: number, max: number): number {
  const range = max - min + 1;
  if (range <= 1) return min;
  try {
    if (typeof crypto !== "undefined" && typeof crypto.getRandomValues === "function") {
      const buf = new Uint32Array(1);
      crypto.getRandomValues(buf);
      return min + (buf[0] % range);
    }
  } catch {
    /* 回退 Math.random */
  }
  return min + Math.floor(Math.random() * range);
}

function pick<T>(list: readonly T[]): T {
  return list[randomInt(0, list.length - 1)];
}

function pad2(n: number): string {
  return String(n).padStart(2, "0");
}

function uuid(): string {
  try {
    if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") return crypto.randomUUID();
  } catch {
    /* 回退手动生成 */
  }
  return "xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx".replace(/[xy]/g, (c) => {
    const r = randomInt(0, 15);
    const v = c === "x" ? r : (r & 0x3) | 0x8;
    return v.toString(16);
  });
}

const SURNAMES = ["张", "王", "李", "赵", "刘", "陈", "杨", "黄", "周", "吴", "徐", "孙", "马", "朱", "胡", "郭", "何", "林"];
const GIVEN_NAMES = ["伟", "芳", "娜", "敏", "静", "强", "磊", "军", "洋", "勇", "艳", "杰", "涛", "明", "超", "秀英", "晓明", "思远", "雨桐", "子涵", "浩然", "嘉怡"];
const CITIES = ["北京", "上海", "广州", "深圳", "杭州", "成都", "南京", "武汉", "西安", "苏州", "重庆", "天津", "长沙", "郑州", "青岛"];
const COMPANY_PREFIX = ["华宇", "星河", "云帆", "智联", "恒通", "博远", "盛达", "嘉禾", "中科", "启明", "远航", "微光"];
const COMPANY_SUFFIX = ["科技有限公司", "信息技术有限公司", "网络科技有限公司", "数据服务有限公司", "供应链管理有限公司"];
const STREETS = ["人民路", "建设大道", "中山路", "解放街", "科技路", "滨江大道", "学院路", "工业园一路"];
const WORDS = ["order", "stock", "user", "payment", "channel", "goods", "coupon", "member", "logistics"];
const DOMAINS = ["example.com", "demo.local", "pulse.dev", "test.io"];
const PHONE_PREFIX = ["138", "139", "150", "158", "159", "186", "188", "177", "133", "199"];
const ALNUM = "abcdefghijklmnopqrstuvwxyz0123456789";

function dateParts(offsetDays = 0, offsetSeconds = 0): Date {
  const now = new Date(Date.now() - offsetDays * 86_400_000 - offsetSeconds * 1000);
  return now;
}

function formatDate(d: Date): string {
  return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;
}

function formatDateTime(d: Date): string {
  return `${formatDate(d)} ${pad2(d.getHours())}:${pad2(d.getMinutes())}:${pad2(d.getSeconds())}`;
}

/** 按类型 key 生成一条随机数据（返回字符串，便于变量替换；数值/布尔由调用方按字段类型转换）。 */
export function mockValueFor(key: string): string {
  const k = normalizeKey(key);
  switch (k) {
    case "uuid":
      return uuid();
    case "randomint":
    case "int":
      return String(randomInt(0, 100_000));
    case "integer":
      return String(randomInt(0, 1000));
    case "randomfloat":
    case "float":
    case "number":
      return (randomInt(0, 100) / 100).toFixed(2);
    case "randombool":
    case "bool":
    case "boolean":
      return randomInt(0, 1) === 0 ? "true" : "false";
    case "randomstring":
      return Array.from({ length: 8 }, () => ALNUM[randomInt(0, ALNUM.length - 1)]).join("");
    case "name":
    case "cname":
      return `${pick(SURNAMES)}${pick(GIVEN_NAMES)}`;
    case "phone":
    case "mobile":
      return `${pick(PHONE_PREFIX)}${String(randomInt(0, 99_999_999)).padStart(8, "0")}`;
    case "email": {
      const name = `${pick(WORDS)}${randomInt(1000, 9999)}`;
      return `${name}@${pick(DOMAINS)}`;
    }
    case "idcard": {
      const region = pick(["110101", "310101", "440301", "330101", "510101", "320101"]);
      const year = 1970 + randomInt(0, 34);
      const month = randomInt(1, 12);
      const day = randomInt(1, 28);
      const seq = randomInt(100, 999);
      const check = "10X98765432"[randomInt(0, 10)];
      return `${region}${year}${pad2(month)}${pad2(day)}${seq}${check}`;
    }
    case "company":
      return `${pick(CITIES)}${pick(COMPANY_PREFIX)}${pick(COMPANY_SUFFIX)}`;
    case "city":
      return pick(CITIES);
    case "address":
      return `${pick(CITIES)}${pick(STREETS)}${randomInt(1, 800)}号`;
    case "word":
      return pick(WORDS);
    case "sentence":
      return `${pick(WORDS)} ${pick(WORDS)} ${pick(WORDS)}`;
    case "url":
      return `https://${pick(DOMAINS)}/${pick(WORDS)}/${randomInt(1000, 9999)}`;
    case "ip":
      return `10.${randomInt(10, 209)}.${randomInt(0, 254)}.${randomInt(1, 254)}`;
    case "domain":
      return pick(DOMAINS);
    case "date":
      return formatDate(dateParts(randomInt(0, 364)));
    case "datetime":
      return formatDateTime(dateParts(randomInt(0, 29), randomInt(0, 86_399)));
    case "time":
      return formatDateTime(dateParts(0, randomInt(0, 86_399))).split(" ")[1];
    case "timestamp":
      return String(Math.floor(Date.now() / 1000));
    case "timestampms":
      return String(Date.now());
    case "isodate":
      return new Date().toISOString().replace(/\.\d{3}Z$/, "Z");
    case "randomcolor":
    case "color":
      return `#${Array.from({ length: 6 }, () => "0123456789abcdef"[randomInt(0, 15)]).join("")}`;
    default:
      return "";
  }
}

/** 替换文本中的 `{{$xxx}}` 动态变量；未知 token 保持原样（保持与后端变量替换一致）。 */
export function resolveMockTokens(text: string): string {
  if (!text || !text.includes("{{")) return text;
  return text.replace(MOCK_TOKEN_RE, (whole, name: string) => {
    if (!isKnownMockToken(name)) return whole;
    return mockValueFor(name);
  });
}

/** 把解析后的动态值按 JSON Schema 字段类型转换成对应 JS 类型。 */
export function coerceMockText(text: string, type?: string): unknown {
  const t = (type ?? "").trim().toLowerCase();
  if (t === "integer") {
    const n = Number(text.trim());
    return Number.isFinite(n) ? Math.round(n) : text;
  }
  if (t === "number") {
    const n = Number(text.trim());
    return Number.isFinite(n) ? n : text;
  }
  if (t === "boolean") {
    const s = text.trim().toLowerCase();
    if (s === "true" || s === "1") return true;
    if (s === "false" || s === "0") return false;
  }
  return text;
}

/** 解析字段示例值：含 `{{$...}}` 时生成随机值并按字段类型转换，否则原样返回。 */
export function resolveMockValue(raw: unknown, type?: string): unknown {
  if (typeof raw !== "string" || !hasMockTokens(raw)) return raw;
  return coerceMockText(resolveMockTokens(raw), type);
}

/** 按 JSON Schema 的 format 生成对应的 Mock 文本（无法识别时返回 null）。 */
export function mockValueForFormat(format: string | undefined): string | null {
  if (!format) return null;
  switch (format.trim().toLowerCase()) {
    case "uuid":
      return mockValueFor("uuid");
    case "email":
      return mockValueFor("email");
    case "date":
      return mockValueFor("date");
    case "date-time":
      return formatDateTime(new Date());
    case "time":
      return mockValueFor("time");
    case "uri":
    case "url":
      return mockValueFor("url");
    case "ipv4":
      return mockValueFor("ip");
    default:
      return null;
  }
}
