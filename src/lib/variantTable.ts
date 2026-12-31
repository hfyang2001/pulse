/**
 * 用例参数组（CaseVariant）表格化批量编辑纯函数工具：
 * 支持 Excel 式 TSV 粘贴、CSV 文本互转、动态变量列矩阵映射。零外部依赖，可直接单测。
 */
import type { CaseVariant, KV } from "./types";

export type VariantColKind = "name" | "channel" | "var" | "note";

export interface VariantColumn {
  key: string;
  kind: VariantColKind;
  label: string;
}

function rowId(): string {
  try {
    if (typeof globalThis.crypto?.randomUUID === "function") return globalThis.crypto.randomUUID();
  } catch {
    /* fallback */
  }
  return "v-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 10);
}

function kvRow(key: string, value: string): KV {
  return { key, value, enabled: true, description: "" };
}

/** 收集全部参数组 vars 中出现过的变量键名（按首次出现顺序，去重去空白）。 */
export function collectVarKeys(variants: CaseVariant[]): string[] {
  const out: string[] = [];
  for (const v of variants ?? []) {
    for (const kv of v.vars ?? []) {
      const k = (kv.key ?? "").trim();
      if (k && !out.includes(k)) out.push(k);
    }
  }
  return out;
}

/** 组装可见列：参数组名、标签/渠道、动态变量列、备注。 */
export function buildColumns(varKeys: string[]): VariantColumn[] {
  const cols: VariantColumn[] = [
    { key: "__name", kind: "name", label: "参数组名" },
    { key: "__channel", kind: "channel", label: "标签/渠道" },
  ];
  for (const k of varKeys) {
    const t = k.trim();
    if (t && !cols.some((c) => c.kind === "var" && c.key === t)) {
      cols.push({ key: t, kind: "var", label: t });
    }
  }
  cols.push({ key: "__note", kind: "note", label: "备注" });
  return cols;
}

export function getVariantCell(v: CaseVariant, col: VariantColumn): string {
  if (col.kind === "name") return v.name ?? "";
  if (col.kind === "channel") return v.channel ?? "";
  if (col.kind === "note") return v.note ?? "";
  return (v.vars ?? []).find((x) => (x.key ?? "").trim() === col.key)?.value ?? "";
}

/** 原地修改（适配 Svelte $state 深层代理）。 */
export function setVariantCell(v: CaseVariant, col: VariantColumn, value: string): void {
  if (col.kind === "name") {
    v.name = value;
    return;
  }
  if (col.kind === "channel") {
    v.channel = value;
    return;
  }
  if (col.kind === "note") {
    v.note = value;
    return;
  }
  v.vars = (v.vars ?? []).filter((kv) => (kv.key ?? "").trim() !== col.key);
  if (value !== "") {
    v.vars.push(kvRow(col.key, value));
  }
}

function cloneVariant(v: CaseVariant): CaseVariant {
  return {
    id: rowId(),
    name: v.name ?? "",
    channel: v.channel ?? "",
    enabled: v.enabled !== false,
    vars: (v.vars ?? []).map((x) => ({ ...x })),
    params: (v.params ?? []).map((x) => ({ ...x })),
    headers: (v.headers ?? []).map((x) => ({ ...x })),
    body: v.body ?? "",
    note: v.note ?? "",
  };
}

/** 创建一个空白参数组（继承给定变量键列，值为空）。 */
export function blankVariant(name: string, varKeys: string[], inheritFrom?: CaseVariant): CaseVariant {
  const v: CaseVariant = {
    id: rowId(),
    name,
    channel: "",
    enabled: true,
    vars: varKeys.map((k) => kvRow(k, "")),
    params: inheritFrom ? (inheritFrom.params ?? []).map((x) => ({ ...x })) : [],
    headers: inheritFrom ? (inheritFrom.headers ?? []).map((x) => ({ ...x })) : [],
    body: inheritFrom ? (inheritFrom.body ?? "") : "",
    note: "",
  };
  return v;
}

/** 从矩阵（TSV/CSV 解析后的二维数组）批量转换成参数组列表。
 * hasHeader 为 true 时按表头识别列：名称/参数组名/name、标签/渠道/channel、备注/note、其余作为变量名；
 * hasHeader 为 false 时第 1 列作为名称，其余列按 fallbackVarKeys（为空则依次命名 var1..varN）映射为变量。
 */
export function matrixToVariants(matrix: string[][], hasHeader: boolean, fallbackVarKeys: string[] = []): CaseVariant[] {
  const rows = (matrix ?? []).filter((r) => Array.isArray(r) && r.some((c) => String(c ?? "").trim() !== ""));
  if (rows.length === 0) return [];

  if (!hasHeader) {
    const first = rows[0];
    // 智能探测：若第一行看起来像表头（含「名称」或「参数组名」或全为英文列名且没有对应值差异），不自动猜，交给 hasHeader 参数
    void first;
    const out: CaseVariant[] = [];
    for (let r = 0; r < rows.length; r++) {
      const row = rows[r];
      const name = String(row[0] ?? "").trim() || `参数组 ${r + 1}`;
      const v = blankVariant(name, [], undefined);
      for (let c = 1; c < row.length; c++) {
        const k = fallbackVarKeys[c - 1] ?? `var${c}`;
        const val = String(row[c] ?? "");
        if (val !== "") v.vars.push(kvRow(k, val));
      }
      out.push(v);
    }
    return out;
  }

  const header = rows[0].map((h) => String(h ?? "").trim().toLowerCase());
  const isName = (h: string) => ["参数组名", "名称", "用例名", "name", "case", "case_name"].includes(h);
  const isChannel = (h: string) => ["标签", "标签/渠道", "渠道", "tag", "tags", "channel"].includes(h);
  const isNote = (h: string) => ["备注", "说明", "note", "remark", "description"].includes(h);

  const out: CaseVariant[] = [];
  for (let r = 1; r < rows.length; r++) {
    const row = rows[r];
    const v = blankVariant("", [], undefined);
    for (let c = 0; c < header.length; c++) {
      const h = header[c];
      const val = String(row[c] ?? "");
      if (isName(h)) {
        v.name = val.trim();
      } else if (isChannel(h)) {
        v.channel = val.trim();
      } else if (isNote(h)) {
        v.note = val;
      } else if (h) {
        v.vars.push(kvRow(String(rows[0][c] ?? "").trim(), val));
      }
    }
    if (!v.name) v.name = v.vars.length > 0 && v.vars[0].value ? v.vars[0].value : `参数组 ${r}`;
    out.push(v);
  }
  return out;
}

/** 在指定单元格位置应用 Excel 粘贴区域（自动扩展行数），返回更新后的数组与新变量键集合。 */
export function applyPaste(
  existing: CaseVariant[],
  startRow: number,
  startCol: number,
  cells: string[][],
  columns: VariantColumn[],
  varKeys: string[],
): { variants: CaseVariant[]; varKeys: string[] } {
  const variants = existing.map(cloneVariant);
  const vk = [...varKeys];
  const fallbackTemplate = variants.length > 0 ? variants[Math.min(startRow, variants.length - 1)] : undefined;
  for (let r = 0; r < cells.length; r++) {
    const targetRow = startRow + r;
    while (variants.length <= targetRow) {
      variants.push(blankVariant(`参数组 ${variants.length + 1}`, vk, fallbackTemplate));
    }
    for (let c = 0; c < cells[r].length; c++) {
      const colIdx = startCol + c;
      if (colIdx >= columns.length) break;
      const col = columns[colIdx];
      const val = String(cells[r][c] ?? "").replace(/\r\n/g, "\n").replace(/\r/g, "\n");
      if (col.kind === "var" && !vk.includes(col.key)) vk.push(col.key);
      setVariantCell(variants[targetRow], col, val);
    }
  }
  return { variants, varKeys: vk };
}

/** 解析分隔文本（\t 为 Excel TSV，逗号为 CSV）；支持双引号包裹的换行/分隔符与 "" 转义。 */
export function parseDelimited(text: string, delimiter = "\t"): string[][] {
  let src = text ?? "";
  if (src.charCodeAt(0) === 0xfeff) src = src.slice(1);
  if (src === "") return [];
  const rows: string[][] = [];
  let row: string[] = [];
  let field = "";
  let inQuotes = false;
  let i = 0;
  const n = src.length;
  while (i < n) {
    const ch = src[i];
    if (inQuotes) {
      if (ch === '"') {
        if (src[i + 1] === '"') {
          field += '"';
          i += 2;
        } else {
          inQuotes = false;
          i += 1;
        }
      } else if (ch === "\r") {
        field += "\n";
        i += src[i + 1] === "\n" ? 2 : 1;
      } else {
        field += ch;
        i += 1;
      }
      continue;
    }
    if (ch === '"' && field === "") {
      inQuotes = true;
      i += 1;
      continue;
    }
    if (ch === delimiter) {
      row.push(field);
      field = "";
      i += 1;
      continue;
    }
    if (ch === "\n" || ch === "\r") {
      i += ch === "\r" && src[i + 1] === "\n" ? 2 : 1;
      if (row.length === 0 && field === "") continue;
      row.push(field);
      rows.push(row);
      row = [];
      field = "";
      continue;
    }
    field += ch;
    i += 1;
  }
  if (row.length > 0 || field !== "") {
    row.push(field);
    rows.push(row);
  }
  while (rows.length > 0 && rows[rows.length - 1].every((c) => c === "")) rows.pop();
  return rows;
}

export function variantsToMatrix(variants: CaseVariant[], columns: VariantColumn[]): string[][] {
  return variants.map((v) => columns.map((c) => getVariantCell(v, c)));
}

function csvEscape(v: string): string {
  const s = v ?? "";
  if (/[",\r\n]/.test(s) || /^\s|\s$/.test(s)) return '"' + s.replace(/"/g, '""') + '"';
  return s;
}

/** 生成带 UTF-8 BOM 的 CSV 文本（Excel 直接打开中文不乱码）。 */
export function variantsToCsvText(variants: CaseVariant[], columns: VariantColumn[]): string {
  const header = columns.map((c) => csvEscape(c.label)).join(",");
  const lines = variantsToMatrix(variants, columns).map((r) => r.map(csvEscape).join(","));
  return "\uFEFF" + [header, ...lines].join("\r\n") + "\r\n";
}
