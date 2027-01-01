// 时间戳与 Cron 表达式纯函数（纯 TS，无外部依赖）

export interface TimeConvertResult {
  ok: boolean;
  error: string;
  inputKind: string;
  timestampMs: number;
  timestampSec: number;
  local: string;
  localWithMs: string;
  beijing: string;
  isoUtc: string;
  rfc2822: string;
  weekday: string;
  timezoneOffset: string;
  relative: string;
}

const WEEKDAYS_CN = ["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"];

export function pad2(n: number): string { return String(n).padStart(2, "0"); }

export function fmtDateLocal(ms: number): string {
  const d = new Date(ms);
  return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())} ${pad2(d.getHours())}:${pad2(d.getMinutes())}:${pad2(d.getSeconds())}`;
}

function fmtDateLocalMs(ms: number): string {
  return `${fmtDateLocal(ms)}.${String(ms % 1000).padStart(3, "0")}`;
}

export function fmtBeijing(ms: number): string {
  // 用固定 UTC+8 换算，不受系统时区设置影响
  const bj = new Date(ms + 8 * 3600_000);
  return `${bj.getUTCFullYear()}-${pad2(bj.getUTCMonth() + 1)}-${pad2(bj.getUTCDate())} ${pad2(bj.getUTCHours())}:${pad2(bj.getUTCMinutes())}:${pad2(bj.getUTCSeconds())}`;
}

export function formatRelative(targetMs: number, nowMs: number): string {
  const diff = targetMs - nowMs;
  const abs = Math.abs(diff);
  if (abs < 1000) return diff >= 0 ? "此刻" : "刚刚";
  const human = (div: number, unit: string) => {
    const v = abs / div;
    return (v >= 10 || Number.isInteger(v) ? Math.round(v) : v.toFixed(1)) + unit;
  };
  let s: string;
  if (abs < 60_000) s = human(1000, " 秒");
  else if (abs < 3600_000) s = human(60_000, " 分钟");
  else if (abs < 86400_000) s = human(3600_000, " 小时");
  else s = human(86400_000, " 天");
  return diff < 0 ? `${s}前` : `${s}后`;
}

export function timezoneOffsetText(ms: number): string {
  const offMin = -new Date(ms).getTimezoneOffset();
  const sign = offMin >= 0 ? "+" : "-";
  const abs = Math.abs(offMin);
  return `UTC${sign}${pad2(Math.floor(abs / 60))}:${pad2(abs % 60)}`;
}

export function parseTimeInput(input: string, nowMs = Date.now()): TimeConvertResult {
  const raw = input.trim();
  let ms = nowMs;
  let kind = "当前实时时间（输入时间戳或日期字符串自动识别）";

  if (raw) {
    const numMatch = raw.match(/^(-?\d{1,18})(?:\.(\d{1,6}))?$/);
    if (numMatch) {
      const digits = numMatch[1].replace(/^-/, "");
      const big = BigInt(numMatch[1]);
      if (digits.length <= 11) {
        ms = Number(big) * 1000 + (numMatch[2] ? Math.round(Number("0." + numMatch[2]) * 1000) : 0);
        kind = `Unix 时间戳（秒级，10 位精度自动识别）`;
      } else if (digits.length <= 14) {
        ms = Number(big);
        kind = `Unix 时间戳（毫秒级，${digits.length} 位）`;
      } else {
        ms = Number(big / 1000n);
        kind = `Unix 时间戳（微秒级，${digits.length} 位，已转毫秒）`;
      }
    } else {
      let parsed = Date.parse(raw);
      if (Number.isNaN(parsed)) {
        // 常见 "YYYY-MM-DD HH:mm:ss" 按本地时间精确解析（避免浏览器时区解析差异）
        const m = raw.match(/^(\d{4})[-/](\d{1,2})[-/](\d{1,2})(?:[ T](\d{1,2}):(\d{1,2})(?::(\d{1,2})(?:\.(\d{1,3}))?)?)?$/);
        if (m) {
          const msPart = m[7] ? Number(m[7].padEnd(3, "0")) : 0;
          const d = new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3]), Number(m[4] || 0), Number(m[5] || 0), Number(m[6] || 0), msPart);
          if (d.getMonth() === Number(m[2]) - 1 && d.getDate() === Number(m[3])) parsed = d.getTime();
        }
      }
      if (Number.isNaN(parsed)) {
        return {
          ok: false, error: "无法识别该时间格式。支持 Unix 秒/毫秒时间戳（如 1798002500）、YYYY-MM-DD HH:mm:ss、ISO 8601（带 Z 或 +08:00）等。",
          inputKind: "", timestampMs: 0, timestampSec: 0, local: "", localWithMs: "", beijing: "", isoUtc: "", rfc2822: "", weekday: "", timezoneOffset: "", relative: "",
        };
      }
      ms = parsed;
      kind = "日期时间字符串";
    }
  }

  return {
    ok: true, error: "", inputKind: kind,
    timestampMs: ms,
    timestampSec: Math.floor(ms / 1000),
    local: fmtDateLocal(ms),
    localWithMs: fmtDateLocalMs(ms),
    beijing: fmtBeijing(ms),
    isoUtc: new Date(ms).toISOString(),
    rfc2822: new Date(ms).toUTCString(),
    weekday: WEEKDAYS_CN[new Date(ms).getDay()],
    timezoneOffset: timezoneOffsetText(ms),
    relative: formatRelative(ms, nowMs),
  };
}

// ===================== Cron 解析 =====================

interface CronField {
  values: Set<number>;
  wildcard: boolean;
  raw: string;
  last?: boolean;
}

const MONTH_NAMES: Record<string, number> = { JAN: 1, FEB: 2, MAR: 3, APR: 4, MAY: 5, JUN: 6, JUL: 7, AUG: 8, SEP: 9, OCT: 10, NOV: 11, DEC: 12 };
const DOW_NAMES: Record<string, number> = { SUN: 0, MON: 1, TUE: 2, WED: 3, THU: 4, FRI: 5, SAT: 6 };

function parseField(rawInput: string, min: number, max: number, nameMap?: Record<string, number>, isDow = false, isDom = false): CronField {
  const raw = rawInput.trim().toUpperCase();
  if (!raw) throw new Error("存在空的字段");
  const values = new Set<number>();
  let wildcard = false;
  let last = false;

  const replaceNames = (token: string): string => {
    if (!nameMap) return token;
    let out = token;
    for (const [k, v] of Object.entries(nameMap)) {
      out = out.replace(new RegExp(k, "g"), String(v));
    }
    return out;
  };

  for (const part of raw.split(",")) {
    let p = part.trim();
    if (!p) throw new Error(`字段「${raw}」中存在空的逗号项`);
    if (p === "L" && isDom) { last = true; continue; }
    if (p === "?" || p === "*") {
      wildcard = true;
      for (let v = min; v <= max; v++) values.add(v);
      continue;
    }
    // 处理 */n 或 a-b/n 或 a/n
    let step = 1;
    if (p.includes("/")) {
      const [base, stepStr] = p.split("/");
      step = Number(stepStr);
      if (!Number.isInteger(step) || step < 1 || step > (max - min + 1)) throw new Error(`字段「${nameMap ? rawInput : raw}」步长 ${stepStr} 不合法`);
      if (base === "*" || base === "?") p = "*";
      else if (/^\d+$/.test(replaceNames(base))) p = `${replaceNames(base)}-${max}`;
      else p = base;
    }
    p = replaceNames(p);
    let start: number, end: number;
    if (p === "*") {
      start = min; end = max;
      wildcard = true;
    } else if (p.includes("-")) {
      const [a, b] = p.split("-").map(Number);
      start = a; end = b;
    } else {
      start = Number(p);
      end = step > 1 ? max : start;
    }
    if (!Number.isInteger(start) || !Number.isInteger(end)) throw new Error(`字段「${rawInput}」包含无法识别的值「${part}」`);
    if (start < min || end > max || start > end) {
      throw new Error(`字段「${rawInput}」取值 ${start}-${end} 超出范围（应在 ${min}–${max} 之间）`);
    }
    for (let v = start; v <= end; v += step) {
      if (isDow) {
        // 统一内部 0=周日：输入 7 映射为 0，其余 0-6 不变
        values.add(v === 7 ? 0 : v);
      } else {
        values.add(v);
      }
    }
  }
  if (values.size === 0 && !last) throw new Error(`字段「${rawInput}」没有解析出任何有效值`);
  return { values, wildcard, raw, last };
}

export interface CronParseResult {
  ok: boolean;
  error: string;
  fieldsCount: number;
  fieldExplanations: { label: string; raw: string; text: string }[];
  summary: string;
  nextRuns: string[];
  nextRunsIso: string[];
}

function cronFieldText(f: CronField, unit: string, maxShortList = 6): string {
  if (f.raw === "*" || f.raw === "?") return `每${unit}`;
  if (/^\*\/\d+$/.test(f.raw)) return `每 ${f.raw.slice(2)} ${unit}`;
  const vals = Array.from(f.values).sort((a, b) => a - b);
  const prefix = f.last ? "月末、" : "";
  const shown = vals.slice(0, maxShortList).join("、") + (vals.length > maxShortList ? ` 等 ${vals.length} 个` : "");
  return `${prefix}${shown || "指定"}${unit}`;
}

export function parseCron(expr: string, fromMs = Date.now(), count = 5): CronParseResult {
  const fail = (error: string): CronParseResult => ({ ok: false, error, fieldsCount: 0, fieldExplanations: [], summary: "", nextRuns: [], nextRunsIso: [] });
  const trimmed = expr.trim().replace(/\s+/g, " ");
  if (!trimmed) return fail("");
  const parts = trimmed.split(" ");
  if (parts.length !== 5 && parts.length !== 6 && parts.length !== 7) {
    return fail(`Cron 表达式应为 5 段（Linux 分 时 日 月 周）、6 段（Spring 秒 分 时 日 月 周）或 7 段（Quartz 含年），当前为 ${parts.length} 段`);
  }

  try {
    const hasSec = parts.length >= 6;
    const secIdx = hasSec ? 0 : -1;
    const minIdx = hasSec ? 1 : 0;
    const hourIdx = hasSec ? 2 : 1;
    const domIdx = hasSec ? 3 : 2;
    const monIdx = hasSec ? 4 : 3;
    const dowIdx = hasSec ? 5 : 4;
    const yearIdx = parts.length === 7 ? 6 : -1;

    // 检查不支持的 Quartz 特殊字符，给出友好提示
    if (parts.some((p) => /[W#]/.test(p.toUpperCase()) || (p.toUpperCase().includes("L") && p.toUpperCase() !== "L"))) {
      return fail("暂支持 *、?、,、-、/、月末 L 及英文月份星期（如 MON-FRI、JAN），暂不计算复杂的 W 最近工作日或 # 第几个星期组合");
    }

    const secF = hasSec ? parseField(parts[secIdx], 0, 59) : parseField("0", 0, 59);
    const minF = parseField(parts[minIdx], 0, 59);
    const hourF = parseField(parts[hourIdx], 0, 23);
    const domF = parseField(parts[domIdx], 1, 31, undefined, false, true);
    const monF = parseField(parts[monIdx], 1, 12, MONTH_NAMES);
    const dowRaw = parts[dowIdx].toUpperCase();
    // 支持 7 作为周日的同时避免 0 与 7 混淆：min=0, max=7 并在内部归一化 7→0
    const dowF = parseField(dowRaw.replace(/\b7\b/g, "0"), 0, 7, DOW_NAMES, true);
    const yearF = yearIdx >= 0 ? parseField(parts[yearIdx], 1970, 2099) : null;

    // 字段说明
    const fieldExplanations = [
      ...(hasSec ? [{ label: "秒", raw: parts[secIdx], text: cronFieldText(secF, "秒") }] : []),
      { label: "分钟", raw: parts[minIdx], text: cronFieldText(minF, "分钟") },
      { label: "小时", raw: parts[hourIdx], text: cronFieldText(hourF, "点") },
      { label: "日期", raw: parts[domIdx], text: domF.wildcard && !domF.last ? "不限日期（每天）" : domF.raw === "L" ? "每月最后一天" : `每月 ${cronFieldText(domF, "日")}` },
      { label: "月份", raw: parts[monIdx], text: monF.wildcard ? "不限月份（每月）" : cronFieldText(monF, "月") },
      { label: "星期", raw: parts[dowIdx], text: describeDow(dowRaw, dowF) },
    ];

    // 一句话摘要
    const summary = buildSummary(minF, hourF, domF, monF, dowF, secF, hasSec);

    // 跳步计算未来 count 次触发时间
    const runs: number[] = [];
    let t = Math.floor(fromMs / 1000) * 1000 + 1000;
    // 若秒字段仅含 0（常见于 5 段或整分任务），对齐到下一分钟起点快速起步
    if (secF.values.size === 1 && secF.values.has(0) && new Date(t).getSeconds() !== 0) {
      t = Math.ceil(t / 60000) * 60000;
    }
    const limit = fromMs + 5 * 366 * 86400_000; // 最多往后找 5 年
    let iter = 0;
    while (runs.length < count && t <= limit && iter < 600000) {
      iter++;
      const d = new Date(t);
      const y = d.getFullYear();
      if (yearF && !yearF.values.has(y)) {
        const ys = Array.from(yearF.values).filter((yy) => yy > y).sort((a, b) => a - b);
        if (!ys.length) break;
        t = new Date(ys[0], 0, 1, 0, 0, 0, 0).getTime();
        continue;
      }
      const mon = d.getMonth() + 1;
      if (!monF.values.has(mon)) {
        const mNext = nextInSet(monF.values, mon);
        if (mNext === null) {
          t = new Date(y + 1, Math.min(...monF.values) - 1, 1, 0, 0, 0, 0).getTime();
        } else {
          t = new Date(y, mNext - 1, 1, 0, 0, 0, 0).getTime();
        }
        continue;
      }
      if (!matchDay(d, domF, dowF)) {
        t = new Date(y, d.getMonth(), d.getDate() + 1, 0, 0, 0, 0).getTime();
        continue;
      }
      if (!hourF.values.has(d.getHours())) {
        const hn = nextInSet(hourF.values, d.getHours());
        t = hn === null ? new Date(y, d.getMonth(), d.getDate() + 1, 0, 0, 0, 0).getTime() : new Date(y, d.getMonth(), d.getDate(), hn, 0, 0, 0).getTime();
        continue;
      }
      if (!minF.values.has(d.getMinutes())) {
        const mn = nextInSet(minF.values, d.getMinutes());
        t = mn === null ? new Date(y, d.getMonth(), d.getDate(), d.getHours() + 1, 0, 0, 0).getTime() : new Date(y, d.getMonth(), d.getDate(), d.getHours(), mn, 0, 0).getTime();
        continue;
      }
      if (!secF.values.has(d.getSeconds())) {
        const sn = nextInSet(secF.values, d.getSeconds());
        t = sn === null ? new Date(y, d.getMonth(), d.getDate(), d.getHours(), d.getMinutes() + 1, 0, 0).getTime() : new Date(y, d.getMonth(), d.getDate(), d.getHours(), d.getMinutes(), sn, 0).getTime();
        continue;
      }
      runs.push(t);
      t += 1000;
    }

    return {
      ok: true, error: "", fieldsCount: parts.length, fieldExplanations, summary,
      nextRuns: runs.map((ms) => `${fmtDateLocal(ms)}（${WEEKDAYS_CN[new Date(ms).getDay()].replace("星期", "周")}）`),
      nextRunsIso: runs.map((ms) => fmtDateLocal(ms)),
    };
  } catch (e) {
    return fail(e instanceof Error ? e.message : String(e));
  }
}

function nextInSet(s: Set<number>, cur: number): number | null {
  let best: number | null = null;
  for (const v of s) {
    if (v > cur && (best === null || v < best)) best = v;
  }
  return best;
}

function matchDay(d: Date, domF: CronField, dowF: CronField): boolean {
  const domWild = domF.wildcard && !domF.last;
  const dowWild = dowF.wildcard;
  const lastDay = new Date(d.getFullYear(), d.getMonth() + 1, 0).getDate();
  const domLast = !!domF.last;
  const domOk = domLast && domF.values.size === 0 ? d.getDate() === lastDay : domF.values.has(d.getDate()) || (domLast && d.getDate() === lastDay);
  const dowOk = dowF.values.has(d.getDay());
  if (domWild && dowWild) return true;
  if (domWild) return dowOk;
  if (dowWild) return domOk;
  // 两者都指定了非通配值时按传统 crontab「或」语义
  return domOk || dowOk;
}

function describeDow(raw: string, dowF: CronField): string {
  if (dowF.wildcard) return "不限星期（每天）";
  if (/^(?:1-5|MON-FRI|MON-5)$/i.test(raw)) return "周一至周五（工作日）";
  if (/^(?:6,0|0,6|SAT,SUN|6,7)$/i.test(raw)) return "周六、周日（周末）";
  const names = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];
  const vals = Array.from(new Set(Array.from(dowF.values).map((v) => (v === 7 ? 0 : v)))).sort((a, b) => a - b);
  return vals.map((v) => names[v]).join("、");
}

function fmtHm(h: number, m: number, s: number, hasSec: boolean): string {
  const base = `${pad2(h)}:${pad2(m)}`;
  return hasSec && s !== 0 ? `${base}:${pad2(s)}` : base;
}

function buildSummary(minF: CronField, hourF: CronField, domF: CronField, monF: CronField, dowF: CronField, secF: CronField, hasSec: boolean): string {
  // 每秒/每分高频判断
  if (hourF.wildcard && domF.wildcard && dowF.wildcard && monF.wildcard && minF.wildcard && secF.raw === "*" && hasSec) return "每秒执行一次";
  if (hasSec && secF.raw.startsWith("*/") && minF.wildcard && hourF.wildcard) return `每 ${secF.raw.slice(2)} 秒执行一次`;
  if (!hasSec && minF.raw.startsWith("*/") && hourF.wildcard) return `每 ${minF.raw.slice(2)} 分钟执行一次`;

  const whenDay = monF.wildcard ? "" : monF.values.size === 12 ? "" : cronFieldText(monF, "月");

  if (domF.wildcard && dowF.wildcard) {
    if (minF.values.size === 1 && hourF.values.size === 1 && secF.values.size === 1) {
      return `每天 ${fmtHm(Array.from(hourF.values)[0], Array.from(minF.values)[0], Array.from(secF.values)[0], hasSec)} 执行`;
    }
    if (hourF.wildcard && minF.values.size === 1) return `每小时的第 ${Array.from(minF.values)[0]} 分执行`;
    return `每天执行（分钟：${cronFieldText(minF, "分")}，小时：${cronFieldText(hourF, "时")}）`;
  }

  const dowDesc = dowF.wildcard ? "" : describeDow(dowF.raw, dowF);
  const domDesc = domF.wildcard ? "" : `每月 ${domF.raw === "L" ? "最后一天" : cronFieldText(domF, "日")}`;
  const dayPart = dowDesc && domDesc ? `${domDesc} 或 ${dowDesc}` : dowDesc || domDesc || "每天";
  const timePart = hourF.wildcard || minF.wildcard
    ? `${cronFieldText(hourF, "时")} ${cronFieldText(minF, "分")}`
    : hourF.values.size <= 6 && minF.values.size === 1
      ? Array.from(hourF.values).sort((a, b) => a - b).map((h) => fmtHm(h, Array.from(minF.values)[0], Array.from(secF.values)[0], hasSec)).join("、")
      : `${cronFieldText(hourF, "点")} ${cronFieldText(minF, "分")}`;
  return `${whenDay}${dayPart}的 ${timePart} 执行`;
}

export const CRON_PRESETS: { label: string; expr: string }[] = [
  { label: "每分钟执行", expr: "0 * * * * ?" },
  { label: "每 5 分钟", expr: "0 */5 * * * ?" },
  { label: "每 30 秒", expr: "*/30 * * * * ?" },
  { label: "每天凌晨 2 点", expr: "0 0 2 * * ?" },
  { label: "工作日上午 9:30", expr: "0 30 9 ? * MON-FRI" },
  { label: "每天 12:00 和 18:00", expr: "0 0 12,18 * * ?" },
  { label: "每小时整点", expr: "0 0 * * * ?" },
  { label: "每周一 08:00", expr: "0 0 8 ? * MON" },
  { label: "每月 1 号零点", expr: "0 0 0 1 * ?" },
  { label: "Linux 每天 03:30", expr: "30 3 * * *" },
];
