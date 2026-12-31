// 自测报告表格视图：Excel/飞书 TSV 与 CSV 互转、粘贴导入列映射与状态归一（纯 TS，可直接在 Node 22 单测）

export interface ParsedCaseDraft {
  category: string;
  priority: string;
  title: string;
  precondition: string;
  note: string;
  steps: Array<{
    action: string;
    expected: string;
    actual: string;
    status: string;
    note: string;
    interfaceId: string;
    images: string[];
  }>;
}

const STATUS_LABELS: Record<string, string> = {
  pending: "未执行",
  pass: "通过",
  partial: "部分通过",
  fail: "不通过",
  block: "阻塞",
};

export function itemStatusLabel(st: string): string {
  return STATUS_LABELS[st] ?? "未执行";
}

export function statusFromLabel(raw: string): string | null {
  const s = raw.trim().toLowerCase();
  if (!s) return null;
  if (["通过", "pass", "passed", "成功", "✓", "√", "p"].some((k) => s === k || (k.length >= 2 && s.includes(k)))) return "pass";
  if (["部分通过", "部分", "partial"].some((k) => s === k || (k.length >= 2 && s.includes(k)))) return "partial";
  if (["不通过", "失败", "fail", "failed", "ng", "未通过"].some((k) => s === k || (k.length >= 2 && s.includes(k)))) return "fail";
  if (["阻塞", "block", "blocked"].some((k) => s === k || (k.length >= 2 && s.includes(k)))) return "block";
  if (["未执行", "未测", "pending", "todo", "待测", "未测"].some((k) => s === k || (k.length >= 2 && s.includes(k)))) return "pending";
  return null;
}

export function priorityFromLabel(raw: string): string {
  const s = raw.trim().toUpperCase().replace(/^P\s*/, "P");
  if (["P0", "0", "最高", "紧急", "高"].includes(s) || raw.includes("最高")) return "P0";
  if (s === "P0") return "P0";
  const m = s.match(/P([0-3])/);
  if (m) return `P${m[1]}`;
  if (s === "1") return "P1";
  if (s === "2") return "P2";
  if (s === "3") return "P3";
  return "P1";
}

/** 按 RFC 4180 规则对含 Tab、换行或双引号的单元格加双引号包裹（Excel / 飞书粘贴可识别单元格内换行） */
export function tsvEscapeCell(raw: string): string {
  const v = (raw ?? "").replace(/\r\n/g, "\n").replace(/\r/g, "\n");
  return /[\t\n"]/.test(v) ? `"${v.replace(/"/g, '""')}"` : v;
}

/** 解析剪贴板 TSV 文本为二维数组，正确处理双引号包裹的单元格内换行与双引号转义 */
export function parseTsvGrid(text: string): string[][] {
  const src = (text ?? "").replace(/\r\n/g, "\n").replace(/\r/g, "\n");
  const rows: string[][] = [];
  let row: string[] = [];
  let cell = "";
  let inQuotes = false;

  for (let i = 0; i < src.length; i++) {
    const ch = src[i];
    if (inQuotes) {
      if (ch === '"') {
        if (src[i + 1] === '"') {
          cell += '"';
          i++;
        } else {
          inQuotes = false;
        }
      } else {
        cell += ch;
      }
      continue;
    }
    if (ch === '"' && cell.trim() === "") {
      cell = "";
      inQuotes = true;
      continue;
    }
    if (ch === "\t") {
      row.push(cell);
      cell = "";
      continue;
    }
    if (ch === "\n") {
      row.push(cell);
      if (row.some((c) => c.trim() !== "")) rows.push(row);
      row = [];
      cell = "";
      continue;
    }
    cell += ch;
  }
  if (cell !== "" || row.length > 0) {
    row.push(cell);
    if (row.some((c) => c.trim() !== "")) rows.push(row);
  }
  return rows;
}

export function stripLeadingIndex(raw: string): string {
  return raw.trim().replace(/^(?:用例|案例|场景)?\s*\d+\s*[.、)）:：-]\s*/, "").trim();
}

type ColField = "category" | "priority" | "title" | "action" | "expected" | "actual" | "note" | "status" | "ignore";

function matchHeaderField(name: string): ColField | null {
  const n = name.trim().replace(/\s+/g, "");
  if (!n) return null;
  if (/预期/.test(n)) return "expected";
  if (/^(实际结果|实际|验证结果|实测结果|验证情况)$/.test(n)) return "actual";
  if (/执行结果|测试结果|状态|结论/.test(n)) return "status";
  if (/实际|验证结果/.test(n)) return "actual";
  if (/优先级|优先级别|P级/.test(n) || n === "P") return "priority";
  if (/分类|模块|目录|分组|功能模块/.test(n)) return "category";
  if (/备注|说明|备注说明/.test(n)) return "note";
  if (/前置/.test(n)) return "ignore";
  if (/步骤|操作|测试动作|操作描述|执行步骤|测试步骤/.test(n)) return "action";
  if (/用例名称|场景名称|用例标题|测试点|标题|名称|场景|用例|自测项|测试内容/.test(n) || n === "title" || n === "name") return "title";
  return null;
}

function defaultFieldsForCols(colCount: number): ColField[] {
  if (colCount <= 1) return ["title"];
  if (colCount === 2) return ["title", "expected"];
  if (colCount === 3) return ["title", "action", "expected"];
  if (colCount === 4) return ["category", "title", "action", "expected"];
  // >= 5 默认：分类 | 优先级 | 场景名称 | 操作步骤 | 预期结果 | 实际结果 | 备注
  const base: ColField[] = ["category", "priority", "title", "action", "expected", "actual", "note"];
  while (base.length < colCount) base.push("ignore");
  return base;
}

/**
 * 把剪贴板 / Excel 导入文本解析成自测案例草稿：
 * - 无制表符的纯文本：非空行每行一条案例标题（自动去掉 `1. ` `2、` 序号前缀）
 * - 含制表符的表格文本：支持 RFC 多行引号单元格；首行若识别为表头（含“用例/场景/步骤/预期”等字样）自动按列名映射，否则按位置映射
 */
export function parseCasesFromClipboard(text: string): ParsedCaseDraft[] {
  const clean = (text ?? "").replace(/\r\n/g, "\n").replace(/\r/g, "\n");
  if (!clean.trim()) return [];

  if (!clean.includes("\t")) {
    return clean
      .split("\n")
      .map((l) => stripLeadingIndex(l))
      .filter(Boolean)
      .map((title) => ({
        category: "",
        priority: "P1",
        title,
        precondition: "",
        note: "",
        steps: [{ action: title, expected: "", actual: "", status: "pending", note: "", interfaceId: "", images: [] }],
      }));
  }

  const grid = parseTsvGrid(clean);
  if (grid.length === 0) return [];

  const firstRow = grid[0];
  const mappedHeaders = firstRow.map((c) => matchHeaderField(c));
  const nonNullCount = mappedHeaders.filter(Boolean).length;
  const hasHeader = nonNullCount >= 2 || (nonNullCount === 1 && mappedHeaders.includes("title"));
  const fields: ColField[] = hasHeader
    ? mappedHeaders.map((f, i) => f ?? (i >= 5 ? "ignore" : defaultFieldsForCols(firstRow.length)[i] ?? "ignore"))
    : defaultFieldsForCols(Math.max(...grid.map((r) => r.length)));
  const body = hasHeader ? grid.slice(1) : grid;

  const out: ParsedCaseDraft[] = [];
  for (const row of body) {
    const draft: ParsedCaseDraft = {
      category: "",
      priority: "P1",
      title: "",
      precondition: "",
      note: "",
      steps: [],
    };
    let action = "";
    let expected = "";
    let actual = "";
    let note = draft.note;
    let status = "pending";

    row.forEach((cellVal, ci) => {
      const f = fields[ci] ?? "ignore";
      const v = cellVal ?? "";
      switch (f) {
        case "category":
          draft.category = v.trim();
          break;
        case "priority":
          draft.priority = priorityFromLabel(v);
          break;
        case "title":
          draft.title = v.trim();
          break;
        case "action":
          action = action ? action + "\n" + v.trim() : v.trim();
          break;
        case "expected":
          expected = expected ? expected + "\n" + v.trim() : v.trim();
          break;
        case "actual":
          actual = actual ? actual + "\n" + v.trim() : v.trim();
          break;
        case "status": {
          const st = statusFromLabel(v);
          if (st) status = st;
          break;
        }
        case "note":
          note = note ? note + "；" + v.trim() : v.trim();
          break;
        default:
          break;
      }
    });
    draft.note = note;

    // 若标题为空但步骤/预期非空，用第一条非空步骤做默认标题；整行完全为空则跳过
    if (!draft.title) {
      draft.title = (action.split("\n").find((x) => x.trim()) ?? expected.split("\n").find((x) => x.trim()) ?? "").trim();
    }
    if (!draft.title) continue;

    // 仅当步骤/预期/实际三者的非空行数一致且 >1 时逐行对齐拆分；否则完整保留单元格原文放进单步，避免错位或切碎内嵌换行
    const actLines = action ? action.split("\n") : [];
    const expLines = expected ? expected.split("\n") : [];
    const resLines = actual ? actual.split("\n") : [];
    const nonEmptyCounts = [actLines, expLines, resLines].filter((arr) => arr.filter((x) => x.trim()).length > 0).map((arr) => arr.filter((x) => x.trim()).length);
    const aligned = nonEmptyCounts.length >= 2 && new Set(nonEmptyCounts).size === 1 && nonEmptyCounts[0] > 1;
    const count = aligned ? nonEmptyCounts[0] : 1;
    for (let i = 0; i < count; i++) {
      const a = aligned ? actLines[i] ?? "" : action;
      const e = aligned ? expLines[i] ?? "" : expected;
      const ac = aligned ? resLines[i] ?? "" : actual;
      draft.steps.push({
        action: a || draft.title,
        expected: e,
        actual: ac,
        status: status !== "pending" ? status : "pending",
        note: "",
        interfaceId: "",
        images: [],
      });
    }
    out.push(draft);
  }
  return out;
}

export interface ExportableCase {
  category: string;
  priority: string;
  title: string;
  status: string;
  note: string;
  steps: Array<{ action: string; expected: string; actual: string }>;
}

/** 生成可直接粘贴进 Excel / 飞书表格的 TSV（带表头，多行单元格自动加引号保护） */
export function buildSelftestTsv(items: ExportableCase[]): string {
  const header = ["分类", "优先级", "场景名称", "操作步骤", "预期结果", "实际结果", "执行状态", "备注"];
  const rows = items.map((it) =>
    [
      it.category || "未分类",
      it.priority || "P1",
      it.title,
      it.steps.map((s) => s.action).join("\n"),
      it.steps.map((s) => s.expected).join("\n"),
      it.steps.map((s) => s.actual).join("\n"),
      itemStatusLabel(it.status),
      it.note,
    ]
      .map(tsvEscapeCell)
      .join("\t"),
  );
  return [header.join("\t"), ...rows].join("\r\n");
}
