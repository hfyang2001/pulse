import type { Assertion, ApiSpec, SelfTestItem, SelfTestReport, SelfTestStep, TestCase } from "./types";

export const OP_LABELS: Record<string, string> = {
  eq: "等于",
  ne: "不等于",
  contains: "包含",
  notContains: "不包含",
  exists: "存在",
  notExists: "不存在",
  lt: "小于",
  gt: "大于",
  gte: "大于等于",
  lte: "小于等于",
  match: "正则匹配",
  notMatch: "正则不匹配",
  in: "属于集合",
  notIn: "不属于集合",
  isEmpty: "为空",
  isNotEmpty: "不为空",
};

const KIND_LABELS: Record<string, string> = {
  status: "HTTP 状态码",
  statusRange: "状态码范围",
  jsonPath: "JSON 路径",
  header: "响应头",
  cookie: "响应 Cookie",
  duration: "耗时(ms)",
  text: "响应文本",
  regex: "正则匹配",
  schema: "响应契约",
};

/** 从用例断言自动生成人话「预期结果」，开发不用再手敲一遍断言条件 */
export function expectedFromAssertions(assertions: Assertion[] | undefined, fallback?: string): string {
  const enabled = (assertions ?? []).filter((a) => a.enabled !== false);
  if (!enabled.length) return fallback || "接口返回正常业务结果（HTTP 2xx，响应符合业务预期）";
  const lines = enabled.slice(0, 6).map((a) => {
    if (a.kind === "status" && a.operator === "eq") return `HTTP ${a.expected.trim() || "200"}`;
    if (a.kind === "statusRange") return `HTTP 状态码在 ${a.expected} 范围内`;
    const kindLbl = KIND_LABELS[a.kind] ?? a.kind;
    const opLbl = OP_LABELS[a.operator] ?? a.operator;
    const noExpected = a.operator === "exists" || a.operator === "notExists" || a.operator === "isEmpty" || a.operator === "isNotEmpty";
    const noTarget = a.kind === "status";
    const left = noTarget ? kindLbl : `${kindLbl} ${a.target}`.trim();
    return `${left} ${opLbl}${noExpected ? "" : " " + a.expected}`.trim();
  });
  return lines.join("；") + (enabled.length > 6 ? ` 等 ${enabled.length} 条断言` : "");
}

export function stepExecSource(s: SelfTestStep): string {
  return (s.execSource ?? "").trim();
}

export function itemHasAutoExec(it: SelfTestItem): boolean {
  return (it.steps ?? []).some((s) => stepExecSource(s) === "case" || stepExecSource(s) === "interface");
}

export function itemLastRunAt(it: SelfTestItem): number {
  return (it.steps ?? []).reduce((m, s) => Math.max(m, s.lastRunAt ?? 0), 0);
}

export function itemAssertSummary(it: SelfTestItem): string {
  let total = 0;
  let pass = 0;
  for (const s of it.steps ?? []) {
    if ((s.assertTotal ?? 0) > 0) {
      total += s.assertTotal ?? 0;
      pass += s.assertPass ?? 0;
    }
  }
  return total > 0 ? `${pass}/${total}` : "";
}

export function itemEvidenceLabel(it: SelfTestItem): { kind: "case" | "interface" | "manual" | "none"; text: string } {
  const steps = it.steps ?? [];
  if (steps.some((s) => s.execSource === "case")) return { kind: "case", text: "用例实测" };
  if (steps.some((s) => s.execSource === "interface")) return { kind: "interface", text: "接口直跑" };
  if (it.status === "pass") return { kind: "manual", text: "手工标记" };
  return { kind: "none", text: "未实测" };
}

export interface ReviewSummary {
  total: number;
  pass: number;
  partial: number;
  fail: number;
  block: number;
  pending: number;
  p0Total: number;
  p0Pass: number;
  p0RateText: string;
  autoPass: number;
  manualPass: number;
  lastRunAt: number;
  rate: string;
  verdictLevel: "pass" | "risk" | "block";
  verdictLabel: string;
  verdictAuto: boolean;
}

export function computeReviewSummary(report: SelfTestReport, items: SelfTestItem[]): ReviewSummary {
  const total = items.length;
  const pass = items.filter((i) => i.status === "pass").length;
  const partial = items.filter((i) => i.status === "partial").length;
  const fail = items.filter((i) => i.status === "fail").length;
  const block = items.filter((i) => i.status === "block").length;
  const pending = items.filter((i) => !["pass", "partial", "fail", "block"].includes(i.status)).length;
  const p0s = items.filter((i) => i.priority === "P0");
  const p0Pass = p0s.filter((i) => i.status === "pass").length;
  const autoPass = items.filter((i) => i.status === "pass" && itemHasAutoExec(i)).length;
  const manualPass = pass - autoPass;
  const lastRunAt = items.reduce((m, it) => Math.max(m, itemLastRunAt(it)), 0);
  const rate = total > 0 ? `${((pass * 100) / total).toFixed(0)}%` : "—";

  const explicit = report.meta?.verdict ?? "";
  let verdictLevel: "pass" | "risk" | "block";
  let verdictLabel: string;
  if (explicit === "pass" || explicit === "risk" || explicit === "block") {
    verdictLevel = explicit;
    verdictLabel = explicit === "pass" ? "可提测（自测通过）" : explicit === "risk" ? "有条件提测（风险待评审确认）" : "不建议提测（存在阻塞/失败）";
  } else if (fail > 0 || block > 0) {
    verdictLevel = "block";
    verdictLabel = "不建议提测（存在失败或阻塞场景）";
  } else if (total === 0) {
    verdictLevel = "risk";
    verdictLabel = "待补充自测场景（暂不可提测）";
  } else if (pending > 0 || partial > 0) {
    verdictLevel = "risk";
    verdictLabel = "有条件提测（存在部分通过或未执行场景）";
  } else {
    verdictLevel = "pass";
    verdictLabel = "自测全部通过，可提测";
  }
  return {
    total, pass, partial, fail, block, pending, p0Total: p0s.length, p0Pass,
    p0RateText: p0s.length ? `${p0Pass}/${p0s.length}` : "无 P0",
    autoPass, manualPass, lastRunAt, rate, verdictLevel, verdictLabel, verdictAuto: !explicit,
  };
}

export interface ScopeCoverageEntry {
  interfaceId: string;
  label: string;
  covered: boolean;
  state: "uncovered" | "pass" | "partial" | "fail";
  stateText: string;
  itemIds: string[];
  itemTitles: string;
  lastRunAt: number;
}

export interface ScopeCoverageSummary {
  total: number;
  covered: number;
  uncoveredIds: string[];
  entries: ScopeCoverageEntry[];
}

export function computeScopeCoverage(
  report: SelfTestReport,
  items: SelfTestItem[],
  ifaceLabelOf: (id: string) => string,
  casesById?: Map<string, TestCase>,
): ScopeCoverageSummary {
  const ids = Array.from(new Set((report.meta?.scopeInterfaceIds ?? []).map((x) => x.trim()).filter(Boolean)));
  const entries: ScopeCoverageEntry[] = [];
  for (const iid of ids) {
    const matched = items.filter((it) =>
      (it.steps ?? []).some((s) => {
        if (s.interfaceId && s.interfaceId === iid) return true;
        if (s.caseId && casesById) return casesById.get(s.caseId)?.interfaceId === iid;
        return false;
      }),
    );
    const covered = matched.length > 0;
    let state: ScopeCoverageEntry["state"];
    let stateText: string;
    if (!covered) {
      state = "uncovered";
      stateText = "未覆盖";
    } else if (matched.some((m) => m.status === "fail" || m.status === "block")) {
      state = "fail";
      stateText = "存在未通过";
    } else if (matched.every((m) => m.status === "pass")) {
      state = "pass";
      stateText = "已覆盖 · 通过";
    } else {
      state = "partial";
      stateText = "已覆盖 · 未全通过";
    }
    entries.push({
      interfaceId: iid,
      label: ifaceLabelOf(iid),
      covered,
      state,
      stateText,
      itemIds: matched.map((m) => m.id),
      itemTitles: matched.map((m) => m.title).slice(0, 3).join("、") + (matched.length > 3 ? ` 等 ${matched.length} 条` : ""),
      lastRunAt: matched.reduce((mx, m) => Math.max(mx, itemLastRunAt(m)), 0),
    });
  }
  const covered = entries.filter((e) => e.covered).length;
  return {
    total: ids.length,
    covered,
    uncoveredIds: entries.filter((e) => !e.covered).map((e) => e.interfaceId),
    entries,
  };
}

function stepStatusText(st: string): string {
  switch (st) {
    case "pass":
      return "通过";
    case "fail":
      return "失败";
    case "skip":
      return "跳过";
    case "block":
      return "阻塞";
    default:
      return "未执行";
  }
}

function itemStatusText(st: string): string {
  switch (st) {
    case "pass":
      return "通过";
    case "partial":
      return "部分通过";
    case "fail":
      return "不通过";
    case "block":
      return "阻塞";
    default:
      return "未执行";
  }
}

function fmtShortTime(ms: number): string {
  if (!ms) return "未实测";
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function mdCell(raw: string): string {
  return (raw || "-").replace(/\|/g, "\\|").replace(/\r?\n/g, "<br>").trim() || "-";
}

/** UTF-8 安全的 Base64 编码（Markdown 隐藏回填注释用，避免中文乱码）。 */
function base64Utf8(text: string): string {
  const bytes = new TextEncoder().encode(text);
  let bin = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    bin += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(bin);
}

/** 生成 Markdown 隐藏回填注释，Pulse 导入时可还原报告与条目（与 Rust 端 BACKFILL_MD_PREFIX 对齐）。 */
export function buildBackfillComment(report: SelfTestReport, items: SelfTestItem[]): string {
  const payload = {
    kind: "pulse-selftest-backfill",
    version: 1,
    exportedAt: Date.now(),
    report,
    items,
    images: {},
  };
  return `<!-- pulse-selftest-backfill:${base64Utf8(JSON.stringify(payload))} -->`;
}

/** 生成适合贴进 GitLab/GitHub/飞书 PR 描述的精简 Markdown（风险置顶，完整明细放 details 折叠） */
export function buildPrMarkdown(
  report: SelfTestReport,
  items: SelfTestItem[],
  opts: {
    ifaceLabelOf?: (id: string) => string;
    casesById?: Map<string, TestCase>;
    /** 导出 Markdown 文件时附上隐藏回填数据；复制 PR 摘要时保持精简不附带 */
    embedBackfill?: boolean;
  } = {},
): string {
  const sum = computeReviewSummary(report, items);
  const ifaceLabel = opts.ifaceLabelOf ?? ((id: string) => `接口 ${id}`);
  const cov = computeScopeCoverage(report, items, ifaceLabel, opts.casesById);
  const scopeNote = (report.meta?.scopeNote || report.summaryNote || "").trim();
  const riskNote = (report.meta?.riskNote || "").trim();

  const lines: string[] = [];
  const tag = sum.verdictLevel === "pass" ? "[可提测]" : sum.verdictLevel === "risk" ? "[有条件提测]" : "[不建议提测]";
  lines.push(`## 自测报告：${report.name}`);
  lines.push("");
  lines.push(`> **自测结论：${tag} ${sum.verdictLabel}**${sum.verdictAuto ? "（按实测结果自动判定）" : "（负责人指定）"}`);
  lines.push("");
  lines.push(`- 分支 / Commit：\`${report.meta?.branch || "-"}\` / \`${report.meta?.commitSha || "-"}\``);
  lines.push(`- 版本 / 测试环境：${report.version || "-"} / ${report.envLabel || "-"}`);
  lines.push(`- 自测负责人：${report.author || "-"}　最近实测：${sum.lastRunAt ? fmtShortTime(sum.lastRunAt) : "未自动实测"}　提测结论：${sum.verdictLabel}`);
  if (scopeNote) lines.push(`- **本次改动说明**：${scopeNote.replace(/\r?\n/g, " ")}`);

  lines.push("");
  lines.push("| 场景总数 | 通过（实测 / 手工标记） | P0 核心通过 | 失败 / 阻塞 | 部分通过 / 未执行 | 变更接口覆盖 |");
  lines.push("| --- | --- | --- | --- | --- | --- |");
  lines.push(
    `| ${sum.total} | ${sum.pass}（实测 ${sum.autoPass} / 手标 ${sum.manualPass}） | ${sum.p0RateText} | ${sum.fail} / ${sum.block} | ${sum.partial} / ${sum.pending} | ${cov.total ? `${cov.covered}/${cov.total}` : "未圈选范围"} |`,
  );

  // 风险与未通过清单（评审第一眼看到）
  const riskItems = items.filter((i) => i.status !== "pass");
  lines.push("");
  lines.push("### 风险与未通过项（评审关注）");
  if (riskNote) lines.push(`- **遗留风险与规避**：${riskNote.replace(/\r?\n/g, " ")}`);
  if (riskItems.length === 0) {
    lines.push("- 无失败 / 阻塞 / 部分通过 / 未执行场景。");
  } else {
    for (const it of riskItems.slice(0, 30)) {
      lines.push(`- **[${it.priority}] ${it.title}**（${itemStatusText(it.status)}）${it.note.trim() ? `：${it.note.trim().replace(/\r?\n/g, " ")}` : "（未填写原因说明）"}`);
    }
    if (riskItems.length > 30) lines.push(`- …其余 ${riskItems.length - 30} 条见完整 HTML 报告`);
  }

  // 变更接口覆盖表
  if (cov.total > 0) {
    lines.push("");
    lines.push(`### 变更涉及接口覆盖（${cov.covered}/${cov.total}）`);
    lines.push("");
    lines.push("| 涉及接口 | 覆盖与实测状态 | 对应自测场景 |");
    lines.push("| --- | --- | --- |");
    for (const e of cov.entries) {
      lines.push(`| ${mdCell(e.label)} | ${e.stateText} | ${mdCell(e.itemTitles || "未覆盖")} |`);
    }
  }

  // 完整明细折叠（不刷屏，不贴大段 JSON 报文，只放关键实测指标）
  lines.push("");
  lines.push("<details><summary>点击展开：完整自测场景与实测证据摘要</summary>");
  lines.push("");
  const groups: Array<{ cat: string; list: SelfTestItem[] }> = [];
  for (const it of items) {
    const c = it.category || "未分类";
    let g = groups.find((x) => x.cat === c);
    if (!g) {
      g = { cat: c, list: [] };
      groups.push(g);
    }
    g.list.push(it);
  }
  for (const g of groups) {
    lines.push(`**分类：${g.cat}**`);
    lines.push("");
    for (const it of g.list) {
      const ev = itemEvidenceLabel(it);
      const assertTxt = itemAssertSummary(it);
      lines.push(`- **[${it.priority}] ${it.title}** — ${itemStatusText(it.status)} · ${ev.text}${assertTxt ? `（断言 ${assertTxt}）` : ""}${it.precondition ? ` · 前置：${it.precondition.replace(/\n/g, " ")}` : ""}`);
      for (const s of it.steps ?? []) {
        const sEv =
          s.execSource === "case" || s.execSource === "interface"
            ? ` [HTTP ${s.httpStatus ?? "-"} · ${Math.round(s.durationMs ?? 0)}ms${(s.assertTotal ?? 0) > 0 ? ` · 断言 ${s.assertPass}/${s.assertTotal}` : ""}]`
            : "";
        lines.push(`  - ${s.action || "（步骤未描述）"} ｜ 预期：${s.expected || "-"} ｜ 实测：${s.actual || "-"}${sEv}（${stepStatusText(s.status)}）${s.images.length ? ` [截图${s.images.length}张]` : ""}`);
      }
    }
    lines.push("");
  }
  lines.push("</details>");
  if (opts.embedBackfill) {
    lines.push("");
    lines.push(buildBackfillComment(report, items));
  }
  return lines.join("\n");
}

// ===================== 从接口/用例批量生成场景 =====================

export interface GenSourceCandidate {
  key: string;
  mode: "case" | "interface";
  caseId: string;
  interfaceId: string;
  title: string;
  method: string;
  url: string;
  category: string;
  priority: string;
  expected: string;
  action: string;
}

export function buildCandidatesFromProject(
  interfaces: ApiSpec[],
  cases: TestCase[],
  folderNameOf: (folderId: string | null) => string,
): GenSourceCandidate[] {
  const specMap = new Map(interfaces.map((i) => [i.id, i]));
  const out: GenSourceCandidate[] = [];
  const shortUrl = (u: string) => {
    const s = (u || "").replace(/^\{\{baseUrl\}\}/, "");
    return s.length > 56 ? s.slice(0, 56) + "…" : s || "/";
  };
  for (const c of cases) {
    const spec = specMap.get(c.interfaceId);
    const method = (c.requestOverride?.method || spec?.method || "GET").toUpperCase();
    const url = c.requestOverride?.url || spec?.url || "";
    const expected = expectedFromAssertions(c.assertions);
    out.push({
      key: "case:" + c.id,
      mode: "case",
      caseId: c.id,
      interfaceId: c.interfaceId,
      title: c.name || spec?.name || url,
      method,
      url,
      category: folderNameOf(spec?.folderId ?? null) || spec?.name || "接口自测",
      priority: "P1",
      expected,
      action: `调用 ${method} ${shortUrl(url)}（用例「${c.name}」验证）`,
    });
  }
  const caseIfaceSet = new Set(cases.map((c) => c.interfaceId));
  for (const s of interfaces) {
    out.push({
      key: "iface:" + s.id,
      mode: "interface",
      caseId: "",
      interfaceId: s.id,
      title: s.name || s.url,
      method: (s.method || "GET").toUpperCase(),
      url: s.url,
      category: folderNameOf(s.folderId) || "接口自测",
      priority: "P1",
      expected: expectedFromAssertions(undefined, "HTTP 2xx，接口返回正常（未绑定用例断言，仅校验状态码）"),
      action: `调用接口 ${(s.method || "GET").toUpperCase()} ${shortUrl(s.url)}${caseIfaceSet.has(s.id) ? "" : ""}`,
    });
  }
  return out;
}

export function itemsFromCandidates(
  candidates: GenSourceCandidate[],
  opts: {
    reportId: string;
    projectId: string;
    priority: string;
    fixedCategory?: string;
    existingItems: SelfTestItem[];
    makeStepId: () => string;
  },
): { items: SelfTestItem[]; skipped: number } {
  const existingCaseIds = new Set(opts.existingItems.flatMap((it) => (it.steps ?? []).map((s) => s.caseId ?? "").filter(Boolean)));
  const existingIfaceIds = new Set(
    opts.existingItems.filter((it) => (it.steps ?? []).every((s) => !s.caseId)).flatMap((it) => (it.steps ?? []).map((s) => s.interfaceId || "")).filter(Boolean),
  );
  const out: SelfTestItem[] = [];
  let skipped = 0;
  let sortBase = opts.existingItems.reduce((m, it) => Math.max(m, it.sortOrder || 0), 0);

  for (const c of candidates) {
    if (c.mode === "case" && c.caseId && (existingCaseIds.has(c.caseId) || out.some((x) => x.steps.some((s) => s.caseId === c.caseId)))) {
      skipped++;
      continue;
    }
    if (c.mode === "interface" && c.interfaceId && (existingIfaceIds.has(c.interfaceId) || out.some((x) => x.steps.some((s) => !s.caseId && s.interfaceId === c.interfaceId)))) {
      skipped++;
      continue;
    }
    out.push({
      id: "",
      reportId: opts.reportId,
      projectId: opts.projectId,
      category: opts.fixedCategory?.trim() || c.category || "接口自测",
      title: c.title,
      priority: opts.priority || c.priority || "P1",
      status: "pending",
      precondition: "",
      note: "",
      steps: [
        {
          id: opts.makeStepId(),
          action: c.action,
          expected: c.expected,
          actual: "",
          status: "pending",
          note: "",
          interfaceId: c.interfaceId,
          caseId: c.caseId,
          images: [],
        },
      ],
      sortOrder: ++sortBase,
      createdAt: 0,
      updatedAt: 0,
    });
  }
  return { items: out, skipped };
}
