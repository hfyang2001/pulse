<script lang="ts">
  import { untrack } from "svelte";
  import { open, save } from "@tauri-apps/plugin-dialog";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import type { SelfTestItem, SelfTestReport, SelfTestStep, TestCase } from "../types";
  import Icon from "./Icon.svelte";
  import Select from "./Select.svelte";
  import SelfTestTable from "./SelfTestTable.svelte";
  import SelftestGenerateModal from "./SelftestGenerateModal.svelte";
  import SelftestScopeModal from "./SelftestScopeModal.svelte";
  import SelftestPlanImportModal from "./SelftestPlanImportModal.svelte";
  import { uid } from "../format";
  import {
    buildPrMarkdown,
    computeReviewSummary,
    computeScopeCoverage,
    itemEvidenceLabel,
    expectedFromAssertions,
    buildCandidatesFromProject,
  } from "../selftestReview";

  const PRI_OPTIONS = [
    { value: "P0", label: "P0（最高优先级 · 核心阻塞）" },
    { value: "P1", label: "P1（高优先级）" },
    { value: "P2", label: "P2（中优先级）" },
    { value: "P3", label: "P3（低优先级）" },
  ];
  const ITEM_STATUS_OPTIONS = [
    { value: "pending", label: "未执行" },
    { value: "pass", label: "通过" },
    { value: "partial", label: "部分通过" },
    { value: "fail", label: "不通过" },
    { value: "block", label: "阻塞" },
  ];
  const STEP_STATUS_OPTIONS = [
    { value: "pending", label: "未执行" },
    { value: "pass", label: "通过" },
    { value: "fail", label: "失败" },
    { value: "skip", label: "跳过" },
    { value: "block", label: "阻塞" },
  ];
  const REPORT_STATUS_OPTIONS = [
    { value: "draft", label: "草稿" },
    { value: "active", label: "进行中" },
    { value: "done", label: "已完成" },
  ];
  const VERDICT_OPTIONS = [
    { value: "", label: "自动判定结论" },
    { value: "pass", label: "指定：可提测" },
    { value: "risk", label: "指定：有条件提测" },
    { value: "block", label: "指定：不建议提测" },
  ];

  function defaultMeta() {
    return { branch: "", commitSha: "", scopeNote: "", riskNote: "", verdict: "", scopeInterfaceIds: [] as string[] };
  }
  function withMeta(r: SelfTestReport): SelfTestReport {
    const c = JSON.parse(JSON.stringify(r)) as SelfTestReport;
    c.meta = { ...defaultMeta(), ...(c.meta ?? {}), scopeInterfaceIds: [...(c.meta?.scopeInterfaceIds ?? [])] };
    return c;
  }

  let reports = $state<SelfTestReport[]>([]);
  let selectedReportId = $state<string | null>(null);
  let reportForm = $state<SelfTestReport | null>(null);

  let items = $state<SelfTestItem[]>([]);
  let form = $state<SelfTestItem | null>(null);
  let loading = $state(false);
  let saving = $state(false);
  let viewMode = $state<"table" | "detail">("table");
  let tableFlush: (() => Promise<void>) | null = null;
  let catFilter = $state("");
  let priFilter = $state("");
  let searchQuery = $state("");

  let confirmDelReport = $state(false);
  let confirmDelItem = $state(false);
  let exportBusy = $state(false);
  let runningStepId = $state<string | null>(null);
  let genModalOpen = $state(false);
  let planModalOpen = $state(false);
  let scopeModalOpen = $state(false);
  let backfillBusy = $state(false);
  let covPanelOpen = $state(false);
  let gitBusy = $state(false);
  let gitDirtyCount = $state<number | null>(null);
  let gitRepoPath = $state(localStorage.getItem("pulse.st.gitRepo") || "");
  let projectCases = $state<TestCase[]>([]);

  let imgUrls = $state<Record<string, string>>({});
  let previewImg = $state<string | null>(null);
  let fileInputEl = $state<HTMLInputElement | undefined>();
  let uploadTargetStepId = $state("");

  let listSeq = 0;
  let itemSeq = 0;

  const reportOptions = $derived(reports.map((r) => ({ value: r.id, label: `${r.name}${r.version ? "（" + r.version + "）" : ""}` })));
  const categories = $derived.by(() => {
    const set = new Set<string>();
    for (const it of items) set.add(it.category.trim() || "未分类");
    return Array.from(set).sort((a, b) => a.localeCompare(b, "zh-CN"));
  });
  const catOptions = $derived([
    { value: "", label: `全部分类（${items.length}）` },
    ...categories.map((c) => ({ value: c, label: c })),
  ]);
  const casesByIdMap = $derived(new Map(projectCases.map((c) => [c.id, c])));

  const stepBindOptions = $derived.by(() => {
    const shortU = (u: string) => {
      const s = (u || "").replace(/^\{\{baseUrl\}\}/, "");
      return s.length > 36 ? s.slice(0, 36) + "…" : s || "/";
    };
    const caseOpts = projectCases.map((c) => {
      const spec = app.interfaces.find((i) => i.id === c.interfaceId);
      const m = (c.requestOverride?.method || spec?.method || "GET").toUpperCase();
      return { value: "case:" + c.id, label: `用例｜${c.name}（${m} ${shortU(c.requestOverride?.url || spec?.url || "")}）`, hint: "带断言" };
    });
    const ifaceOpts = app.interfaces.map((s) => ({ value: "iface:" + s.id, label: `接口｜${s.method} ${s.name || s.url || "未命名"}`, hint: "仅状态码" }));
    return [{ value: "", label: "纯手测步骤（手工填写结果 / 贴截图）" }, ...caseOpts, ...ifaceOpts];
  });

  function stepBindValue(s: SelfTestStep): string {
    if (s.caseId) return "case:" + s.caseId;
    if (s.interfaceId) return "iface:" + s.interfaceId;
    return "";
  }

  function onStepBindChange(s: SelfTestStep, v: string) {
    if (v.startsWith("case:")) {
      const cid = v.slice(5);
      const c = casesByIdMap.get(cid);
      s.caseId = cid;
      if (c) {
        s.interfaceId = c.interfaceId;
        if (!s.expected.trim()) s.expected = expectedFromAssertions(c.assertions);
        if (!s.action.trim()) s.action = `执行测试用例「${c.name}」并核对断言结果`;
      }
    } else if (v.startsWith("iface:")) {
      s.caseId = "";
      s.interfaceId = v.slice(6);
      if (!s.action.trim() && s.interfaceId) {
        const spec = app.interfaces.find((x) => x.id === s.interfaceId);
        if (spec) s.action = `调用 ${spec.method} ${spec.name || spec.url}`;
      }
    } else {
      s.caseId = "";
      s.interfaceId = "";
    }
  }

  function ifaceLabelOf(id: string): string {
    const s = app.interfaces.find((i) => i.id === id);
    return s ? `${s.method} ${s.url}（${s.name}）` : `接口 ${id.slice(0, 8)}`;
  }

  const review = $derived(reportForm ? computeReviewSummary(reportForm, items) : null);
  const scopeCov = $derived(reportForm ? computeScopeCoverage(reportForm, items, ifaceLabelOf, casesByIdMap) : null);
  const riskItems = $derived(items.filter((i) => i.status !== "pass"));
  const nonPassP0Count = $derived(items.filter((i) => i.priority === "P0" && i.status !== "pass").length);

  const filteredGroups = $derived.by(() => {
    const q = searchQuery.trim().toLowerCase();
    const list = items.filter((it) => {
      if (catFilter && (it.category || "未分类") !== catFilter) return false;
      if (priFilter && it.priority !== priFilter) return false;
      if (q) {
        const hay = (it.title + " " + it.category + " " + it.note + " " + it.steps.map((s) => s.action + " " + s.expected + " " + s.actual).join(" ")).toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });
    const groups: Array<{ category: string; list: SelfTestItem[] }> = [];
    for (const it of list) {
      const c = it.category || "未分类";
      let g = groups.find((x) => x.category === c);
      if (!g) {
        g = { category: c, list: [] };
        groups.push(g);
      }
      g.list.push(it);
    }
    return groups;
  });

  const dirtyReport = $derived.by(() => {
    if (!reportForm) return false;
    const saved = reports.find((r) => r.id === reportForm!.id);
    return saved ? JSON.stringify(saved) !== JSON.stringify(reportForm) : true;
  });
  const dirtyItem = $derived.by(() => {
    if (!form) return false;
    if (form.id === "") return true; // 尚未落库的新场景草稿
    const saved = items.find((i) => i.id === form!.id);
    return saved ? JSON.stringify(saved) !== JSON.stringify(form) : true;
  });

  // 步骤状态汇总统计（右侧顶部展示）
  const stats = $derived.by(() => {
    const pass = items.filter((i) => i.status === "pass").length;
    const fail = items.filter((i) => i.status === "fail").length;
    const block = items.filter((i) => i.status === "block").length;
    return { total: items.length, pass, fail, block, rate: items.length ? Math.round((pass * 100) / items.length) + "%" : "—" };
  });

  $effect(() => {
    const pid = app.activeProjectId;
    untrack(() => {
      void loadReports(pid);
      void loadProjectCases(pid);
    });
  });

  async function loadProjectCases(pid: string | null) {
    if (!pid) {
      projectCases = [];
      return;
    }
    try {
      projectCases = await api.listProjectCases(pid);
    } catch {
      projectCases = [];
    }
  }

  function clone<T>(v: T): T {
    return JSON.parse(JSON.stringify(v)) as T;
  }

  async function loadReports(pid: string | null) {
    const seq = ++listSeq;
    ++itemSeq;
    reports = [];
    items = [];
    selectedReportId = null;
    reportForm = null;
    form = null;
    if (!pid) return;
    loading = true;
    try {
      const list = await api.listSelftestReports(pid);
      if (seq !== listSeq) return;
      reports = list;
      if (list.length > 0) {
        await selectReport(list[0].id);
      }
    } catch (e) {
      if (seq === listSeq) app.toast("加载自测报告失败：" + errorText(e), "err");
    } finally {
      if (seq === listSeq) loading = false;
    }
  }

  async function flushPendingEdits() {
    if (tableFlush) await tableFlush();
    if (form && dirtyItem && form.title.trim()) {
      await saveItem(false);
    }
  }

  async function setViewMode(mode: "table" | "detail") {
    if (viewMode === mode) return;
    await flushPendingEdits();
    viewMode = mode;
    if (mode === "detail" && form) {
      void ensureImageUrls(form.steps.flatMap((s) => s.images));
    }
  }

  async function openDetailFromTable(it: SelfTestItem) {
    await flushPendingEdits();
    const fresh = items.find((x) => x.id === it.id) ?? it;
    form = clone(fresh);
    confirmDelItem = false;
    void ensureImageUrls(form.steps.flatMap((s) => s.images));
    viewMode = "detail";
  }

  async function selectReport(id: string) {
    if (!id) return;
    if (selectedReportId && selectedReportId !== id) await flushPendingEdits();
    if (selectedReportId === id && reportForm) return;
    selectedReportId = id;
    const r = reports.find((x) => x.id === id) ?? null;
    reportForm = r ? withMeta(r) : null;
    items = [];
    form = null;
    confirmDelReport = false;
    catFilter = "";
    priFilter = "";
    const seq = ++itemSeq;
    try {
      const list = await api.listSelftestItems(id);
      if (seq !== itemSeq || selectedReportId !== id) return;
      items = list;
      if (list.length > 0) openItem(list[0], true);
      void ensureImageUrls(list.flatMap((i) => i.steps.flatMap((s) => s.images)));
    } catch (e) {
      app.toast("加载场景列表失败：" + errorText(e), "err");
    }
  }

  function openItem(it: SelfTestItem, force = false) {
    if (!force && dirtyItem && form && form.id !== it.id) {
      app.toast("当前场景有未保存的修改，请先「保存场景」或点「还原」放弃更改", "err");
      return;
    }
    form = clone(it);
    confirmDelItem = false;
    void ensureImageUrls(form.steps.flatMap((s) => s.images));
  }

  async function ensureImageUrls(names: string[]) {
    const missing = names.filter((n) => n && !imgUrls[n]);
    if (missing.length === 0) return;
    const entries: Array<[string, string]> = [];
    await Promise.all(
      missing.map(async (name) => {
        try {
          const url = await api.getSelftestImage(name);
          entries.push([name, url]);
        } catch {
          /* 图片可能已被清理 */
        }
      }),
    );
    if (entries.length > 0) imgUrls = { ...imgUrls, ...Object.fromEntries(entries) };
  }

  async function createReport() {
    const pid = app.activeProjectId;
    if (!pid) {
      app.toast("请先选择一个项目", "err");
      return;
    }
    if (dirtyReport && reportForm) {
      app.toast("请先保存当前报告的基础信息修改", "err");
      return;
    }
    try {
      const envLabel = app.activeOverlayEnvs.length > 0 ? app.activeOverlayEnvs[0].name : app.activeEnv?.name ?? "SIT";
      const saved = await api.saveSelftestReport({
        id: "",
        projectId: pid,
        name: `自测报告 ${reports.length + 1}`,
        version: "",
        envLabel,
        author: "",
        status: "draft",
        summaryNote: "",
        meta: defaultMeta(),
        createdAt: 0,
        updatedAt: 0,
      });
      reports = [saved, ...reports];
      selectedReportId = null;
      await selectReport(saved.id);
      app.toast("已创建自测报告，可直接修改名称或新增场景", "ok");
      startNewItem();
    } catch (e) {
      app.toast("新建报告失败：" + errorText(e), "err");
    }
  }

  async function saveReportForm(showToast = true): Promise<boolean> {
    if (!reportForm || saving) return false;
    saving = true;
    try {
      const saved = await api.saveSelftestReport(clone(reportForm));
      const idx = reports.findIndex((r) => r.id === saved.id);
      if (idx >= 0) reports[idx] = saved;
      reportForm = withMeta(saved);
      if (showToast) app.toast("报告信息已保存", "ok");
      return true;
    } catch (e) {
      app.toast("保存报告失败：" + errorText(e), "err");
      return false;
    } finally {
      saving = false;
    }
  }

  async function removeReport() {
    if (!selectedReportId) return;
    if (!confirmDelReport) {
      confirmDelReport = true;
      window.setTimeout(() => (confirmDelReport = false), 3500);
      return;
    }
    try {
      await api.deleteSelftestReport(selectedReportId);
      reports = reports.filter((r) => r.id !== selectedReportId);
      const next = reports[0]?.id ?? null;
      selectedReportId = null;
      reportForm = null;
      items = [];
      form = null;
      if (next) await selectReport(next);
      app.toast("报告及其场景已删除", "ok");
    } catch (e) {
      app.toast("删除报告失败：" + errorText(e), "err");
    }
  }

  function startNewItem() {
    if (!reportForm) return;
    if (dirtyItem) {
      app.toast("请先保存或还原当前未保存的场景草稿", "err");
      return;
    }
    form = {
      id: "",
      reportId: reportForm.id,
      projectId: reportForm.projectId,
      category: catFilter || categories[0] || "功能自测",
      title: "",
      priority: "P1",
      status: "pending",
      precondition: "",
      note: "",
      steps: [newStep()],
      sortOrder: items.length + 1,
      createdAt: 0,
      updatedAt: 0,
    };
    confirmDelItem = false;
  }

  function newStep(): SelfTestStep {
    return {
      id: uid(),
      action: "",
      expected: "",
      actual: "",
      status: "pending",
      note: "",
      interfaceId: "",
      images: [],
    };
  }

  async function saveItem(showToast = true): Promise<boolean> {
    if (!form || !reportForm || saving) return false;
    if (!form.title.trim()) {
      app.toast("请填写场景名称", "err");
      return false;
    }
    if (dirtyReport) {
      const ok = await saveReportForm(false);
      if (!ok) return false;
    }
    saving = true;
    try {
      const payload = clone(form);
      if (payload.steps.length === 0) payload.steps = [];
      const saved = await api.saveSelftestItem(payload);
      const idx = items.findIndex((i) => i.id === saved.id);
      if (idx >= 0) items[idx] = saved;
      else items = [...items, saved];
      form = clone(saved);
      if (showToast) app.toast("场景已保存（含步骤与截图关联）", "ok");
      return true;
    } catch (e) {
      app.toast("保存场景失败：" + errorText(e), "err");
      return false;
    } finally {
      saving = false;
    }
  }

  async function removeItem() {
    if (!form || form.id === "") {
      form = null;
      return;
    }
    if (!confirmDelItem) {
      confirmDelItem = true;
      window.setTimeout(() => (confirmDelItem = false), 3500);
      return;
    }
    try {
      await api.deleteSelftestItem(form.id);
      items = items.filter((i) => i.id !== form!.id);
      form = items.length > 0 ? clone(items[0]) : null;
      confirmDelItem = false;
      app.toast("场景已删除", "ok");
    } catch (e) {
      app.toast("删除场景失败：" + errorText(e), "err");
    }
  }

  function restoreItem() {
    if (!form) return;
    const saved = items.find((i) => i.id === form!.id);
    if (saved) openItem(saved, true);
    else form = null;
  }

  // ===================== 步骤编辑与截图 =====================
  function addStep() {
    form?.steps.push(newStep());
  }
  function removeStep(i: number) {
    form?.steps.splice(i, 1);
  }
  function moveStep(i: number, delta: number) {
    if (!form) return;
    const to = i + delta;
    if (to < 0 || to >= form.steps.length) return;
    const [s] = form.steps.splice(i, 1);
    form.steps.splice(to, 0, s);
  }

  function applyAutoItemStatus() {
    if (!form || form.steps.length === 0) {
      app.toast("请先添加步骤再自动汇总", "err");
      return;
    }
    const sts = form.steps.map((s) => s.status);
    if (sts.every((s) => s === "pass")) form.status = "pass";
    else if (sts.some((s) => s === "fail")) form.status = "fail";
    else if (sts.some((s) => s === "block")) form.status = "block";
    else if (sts.every((s) => s === "pending")) form.status = "pending";
    else form.status = "partial";
    app.toast("已按步骤状态汇总场景结论，点保存生效", "ok");
  }

  function pickImagesForStep(stepId: string) {
    uploadTargetStepId = stepId;
    if (fileInputEl) {
      fileInputEl.value = "";
      fileInputEl.click();
    }
  }

  function fileToDataUrl(file: File): Promise<string> {
    return new Promise((resolve, reject) => {
      const r = new FileReader();
      r.onload = () => resolve(String(r.result || ""));
      r.onerror = () => reject(new Error("读取图片失败"));
      r.readAsDataURL(file);
    });
  }

  /** P2-3：截图上传前压缩（最长边 1600px，优先 WebP，失败回落 JPEG），显著减小自测报告 HTML 体积。 */
  async function compressImageFile(file: File): Promise<{ dataUrl: string; ext: string }> {
    const rawExt = (file.type.split("/")[1] || "png").replace("jpeg", "jpg");
    const original = await fileToDataUrl(file);
    // GIF / SVG 保留原样（动图与矢量图不能走 Canvas）；小图不压缩
    if (file.type === "image/gif" || file.type === "image/svg+xml" || file.size < 80 * 1024) {
      return { dataUrl: original, ext: rawExt };
    }
    try {
      const img = await new Promise<HTMLImageElement>((resolve, reject) => {
        const el = new Image();
        el.onload = () => resolve(el);
        el.onerror = () => reject(new Error("图片解码失败"));
        el.src = original;
      });
      const maxSide = 1600;
      const naturalW = img.naturalWidth || maxSide;
      const naturalH = img.naturalHeight || 1;
      const scale = Math.min(1, maxSide / Math.max(naturalW, naturalH));
      const w = Math.max(1, Math.round(naturalW * scale));
      const h = Math.max(1, Math.round(naturalH * scale));
      const canvas = document.createElement("canvas");
      canvas.width = w;
      canvas.height = h;
      const ctx = canvas.getContext("2d");
      if (!ctx) return { dataUrl: original, ext: rawExt };
      ctx.drawImage(img, 0, 0, w, h);
      let compressed = canvas.toDataURL("image/webp", 0.82);
      let ext = "webp";
      if (!compressed.startsWith("data:image/webp")) {
        // 环境不支持 WebP 编码时回落 JPEG（白底铺底避免透明区域变黑）
        ctx.fillStyle = "#ffffff";
        ctx.fillRect(0, 0, w, h);
        ctx.drawImage(img, 0, 0, w, h);
        compressed = canvas.toDataURL("image/jpeg", 0.82);
        ext = "jpg";
      }
      // 只有压缩后确实更小才采用
      if (!compressed.startsWith("data:image/") || compressed.length >= original.length) {
        return { dataUrl: original, ext: rawExt };
      }
      return { dataUrl: compressed, ext };
    } catch {
      return { dataUrl: original, ext: rawExt };
    }
  }

  async function uploadImageFiles(stepId: string, files: File[]) {
    if (!form) return;
    const step = form.steps.find((s) => s.id === stepId);
    if (!step || files.length === 0) return;
    let added = 0;
    for (const f of files) {
      if (!f.type.startsWith("image/")) continue;
      try {
        const { dataUrl, ext } = await compressImageFile(f);
        const savedName = await api.saveSelftestImage(dataUrl, ext);
        step.images.push(savedName);
        imgUrls = { ...imgUrls, [savedName]: dataUrl };
        added++;
      } catch (e) {
        app.toast("图片保存失败：" + errorText(e), "err");
      }
    }
    if (added > 0) app.toast(`已添加 ${added} 张截图，保存场景后写入报告`, "ok");
  }

  async function onFilesPicked(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const files = input.files ? Array.from(input.files) : [];
    if (uploadTargetStepId) await uploadImageFiles(uploadTargetStepId, files);
  }

  async function onStepPaste(e: ClipboardEvent, s: SelfTestStep) {
    const itemsData = e.clipboardData?.items;
    if (!itemsData) return;
    const files: File[] = [];
    for (let i = 0; i < itemsData.length; i++) {
      const it = itemsData[i];
      if (it.kind === "file" && it.type.startsWith("image/")) {
        const f = it.getAsFile();
        if (f) files.push(f);
      }
    }
    if (files.length > 0) {
      e.preventDefault();
      await uploadImageFiles(s.id, files);
    }
  }

  async function pasteTextToStep(s: SelfTestStep) {
    try {
      const text = await navigator.clipboard.readText();
      if (!text.trim()) {
        app.toast("剪贴板中没有文本内容", "err");
        return;
      }
      s.actual = s.actual.trim() ? s.actual.trimEnd() + "\n" + text : text;
      app.toast("已将剪贴板文本追加到「实际结果」", "ok");
    } catch {
      app.toast("读取剪贴板失败，请在文本框内直接按 Ctrl+V", "err");
    }
  }

  async function runStepInterface(s: SelfTestStep) {
    if ((!s.caseId && !s.interfaceId) || runningStepId) return;
    runningStepId = s.id;
    const envSnapshot = `${app.activeEnv?.name || "默认环境"} · ${app.envStack.routeId || "默认入口"}`;
    try {
      if (s.caseId) {
        const res = await api.runCase(s.caseId, app.activeEnvId ?? null);
        const asserts = res.assertions ?? [];
        const passA = asserts.filter((a) => a.passed).length;
        const failedA = asserts.filter((a) => !a.passed);
        s.interfaceId = res.interfaceId || s.interfaceId;
        s.execSource = "case";
        s.httpStatus = res.status ?? 0;
        s.durationMs = Math.round((res.totalMs ?? 0) * 10) / 10;
        s.assertTotal = asserts.length;
        s.assertPass = passA;
        s.assertFailMsg = failedA.map((a) => a.message).join("；").slice(0, 240);
        s.lastRunAt = Date.now();
        s.finalUrl = res.actualUrl || "";
        s.envSnapshot = envSnapshot;
        s.status = res.ok ? "pass" : "fail";
        if (!s.action.trim()) s.action = `执行测试用例「${res.name}」`;
        s.actual = res.ok
          ? `HTTP ${s.httpStatus} · ${Math.round(s.durationMs)}ms${asserts.length ? ` · 断言 ${passA}/${asserts.length} 通过` : ""}`
          : `未通过：${res.error || s.assertFailMsg || "断言失败"}（断言 ${passA}/${asserts.length}）`;
        s.evidence = [
          `用例：${res.name}`,
          `实际请求：${(res.method || "GET").toUpperCase()} ${s.finalUrl}`,
          `环境：${envSnapshot}`,
          `断言：${passA}/${asserts.length} 通过`,
          ...asserts.map((a) => `${a.passed ? "[PASS]" : "[FAIL]"} ${a.kind}：${a.message}`),
          "--- 响应片段 ---",
          (res.responseBody || res.responsePreview || "").slice(0, 1600),
        ].join("\n");
        app.toast(`用例实测${res.ok ? "通过" : "未通过"}，断言 ${passA}/${asserts.length}，已自动保存`, res.ok ? "ok" : "err");
      } else if (s.interfaceId) {
        const spec = app.interfaces.find((i) => i.id === s.interfaceId);
        if (!spec) {
          app.toast("找不到所选接口（可能已删除）", "err");
          return;
        }
        const res = await api.sendRequest({
          requestId: uid(),
          projectId: app.activeProjectId ?? spec.projectId,
          interfaceId: spec.id,
          baseUrlOverride: (spec.designParams?.baseUrlOverride ?? "").trim(),
          name: spec.name,
          method: spec.method,
          url: spec.url,
          headers: spec.headers.map((h) => ({ ...h })),
          auth: spec.auth,
          bodyType: spec.bodyType,
          body: spec.body,
          bodyRawLang: spec.bodyRawLang,
          bodyFields: spec.bodyFields ?? [],
          bodyFile: spec.bodyFile ?? "",
          graphqlVariables: spec.graphqlVariables ?? "",
          envId: app.activeEnvId ?? null,
          saveHistory: true,
        });
        const isOk = res.status >= 200 && res.status < 300;
        s.execSource = "interface";
        s.httpStatus = res.status;
        s.durationMs = Math.round((res.totalMs ?? 0) * 10) / 10;
        s.assertTotal = 0;
        s.assertPass = 0;
        s.lastRunAt = Date.now();
        s.finalUrl = res.finalUrl || spec.url;
        s.envSnapshot = envSnapshot;
        s.status = isOk ? "pass" : "fail";
        s.actual = `HTTP ${res.status} · ${Math.round(s.durationMs)}ms（裸接口直跑，仅按状态码判定）`;
        s.evidence = [
          `实际请求：${spec.method} ${s.finalUrl}`,
          `环境：${envSnapshot}`,
          "--- 响应片段 ---",
          (res.bodyPreview || "").slice(0, 1200),
        ].join("\n");
        if (!s.action.trim()) s.action = `调用接口「${spec.name}」`;
        app.toast("接口直跑完成（仅按状态码判定），已自动保存", isOk ? "ok" : "err");
      }
      // 自动汇总场景状态并保存
      applyAutoItemStatusQuiet();
      await saveItem(false);
    } catch (e) {
      const msg = errorText(e);
      s.execSource = s.caseId ? "case" : "interface";
      s.status = "fail";
      s.httpStatus = 0;
      s.lastRunAt = Date.now();
      s.envSnapshot = envSnapshot;
      s.actual = "执行失败：" + msg.slice(0, 120);
      s.evidence = `执行失败：\n${msg}`;
      applyAutoItemStatusQuiet();
      await saveItem(false);
      app.toast("接口执行失败，错误已写入证据：" + msg, "err");
    } finally {
      runningStepId = null;
    }
  }

  function applyAutoItemStatusQuiet() {
    if (!form || form.steps.length === 0) return;
    const sts = form.steps.map((s) => s.status);
    if (sts.every((s) => s === "pass")) form.status = "pass";
    else if (sts.some((s) => s === "fail")) form.status = "fail";
    else if (sts.some((s) => s === "block")) form.status = "block";
    else if (sts.every((s) => s === "pending")) form.status = "pending";
    else form.status = "partial";
  }

  async function flushForReview(): Promise<boolean> {
    if (tableFlush) await tableFlush();
    if (viewMode === "detail" && form && dirtyItem) {
      if (!form.title.trim()) {
        app.toast("请先给当前场景填写名称并保存（或删除未命名草稿）", "err");
        return false;
      }
      await saveItem(false);
    }
    if (dirtyReport) await saveReportForm(false);
    return true;
  }

  function mergeUpdatedItems(updated: SelfTestItem[]) {
    const map = new Map(updated.map((u) => [u.id, u]));
    items = items.map((it) => map.get(it.id) ?? it);
    if (form && map.has(form.id)) form = clone(map.get(form.id)!);
  }

  async function runBatchAll(onlyNonPass = false) {
    if (!reportForm || app.selftestRun.running) return;
    if (!(await flushForReview())) return;
    const ids = items
      .filter((it) => (onlyNonPass ? it.status !== "pass" : true))
      .map((it) => it.id);
    if (!ids.length) {
      app.toast("没有需要执行的场景", "err");
      return;
    }
    if (!reportForm.envLabel) {
      reportForm.envLabel = app.activeEnv?.name || "默认环境";
    }
    const res = await app.runSelftestItems(items, ids);
    mergeUpdatedItems(res.updated);
    await loadProjectCases(app.activeProjectId);
    if (reportForm.status === "draft" && res.ranSteps > 0) {
      reportForm.status = "active";
      await saveReportForm(false);
    }
  }

  async function runCurrentFormItem() {
    if (!form || !reportForm || app.selftestRun.running) return;
    if (!(await flushForReview())) return;
    if (!form.id) {
      app.toast("请先保存当前场景", "err");
      return;
    }
    const res = await app.runSelftestItems(items, [form.id]);
    mergeUpdatedItems(res.updated);
  }

  async function readGitFromRepo() {
    if (!reportForm || gitBusy) return;
    gitBusy = true;
    try {
      let repo = gitRepoPath.trim();
      if (!repo) {
        const picked = await open({ directory: true, title: "选择本地 Git 仓库目录（读取当前分支与 Commit）" });
        if (!picked || typeof picked !== "string") {
          gitBusy = false;
          return;
        }
        repo = picked;
        gitRepoPath = repo;
        localStorage.setItem("pulse.st.gitRepo", repo);
      }
      try {
        const info = await api.readSelftestGitInfo(repo);
        if (!reportForm.meta) reportForm.meta = defaultMeta();
        reportForm.meta.branch = info.branch;
        reportForm.meta.commitSha = info.commitSha;
        gitDirtyCount = info.dirtyCount;
        await saveReportForm(false);
        app.toast(
          `已读取 Git：${info.branch} (${info.commitSha})` + (info.dirtyCount > 0 ? `，注意当前仓库还有 ${info.dirtyCount} 个未提交文件改动` : "，工作区干净"),
          info.dirtyCount > 0 ? "err" : "ok",
        );
      } catch (e) {
        gitRepoPath = "";
        localStorage.removeItem("pulse.st.gitRepo");
        app.toast("读取 Git 失败（可重新点按钮换目录）：" + errorText(e), "err");
      }
    } finally {
      gitBusy = false;
    }
  }

  async function fillUncoveredScenarios() {
    if (!reportForm || !scopeCov || !scopeCov.uncoveredIds.length || app.selftestRun.running) return;
    if (!(await flushForReview())) return;
    const uncoveredSet = new Set(scopeCov.uncoveredIds);
    const specs = app.interfaces.filter((i) => uncoveredSet.has(i.id));
    const uncCases = projectCases.filter((c) => uncoveredSet.has(c.interfaceId));
    // 优先用有断言的测试用例补齐；没有测试用例的接口再用裸接口生成
    const caseIds = new Set(uncCases.map((c) => c.id));
    const caseCandidates = allCaseCandidatesCache.filter((c) => c.mode === "case" && caseIds.has(c.caseId));
    const caseBuilt = await app.generateSelftestScenarios(
      reportForm.id,
      app.activeProjectId ?? "",
      caseCandidates,
      { priority: "P1", existingItems: items, runImmediately: false },
    );
    mergeGeneratedOnly(caseBuilt.created);
    const alreadyCoveredByNew = new Set(caseBuilt.created.flatMap((it) => it.steps.map((s) => s.caseId ? casesByIdMap.get(s.caseId)?.interfaceId || s.interfaceId : s.interfaceId)));
    const noCaseSpecs = specs.filter((sp) => !alreadyCoveredByNew.has(sp.id) && !caseBuilt.created.some((it) => it.steps.some((st) => st.interfaceId === sp.id)));
    const ifaceCands = noCaseSpecs.map((s) => ({
      key: "iface:" + s.id,
      mode: "interface" as const,
      caseId: "",
      interfaceId: s.id,
      title: s.name || s.url,
      method: s.method,
      url: s.url,
      category: app.folders.find((f) => f.id === s.folderId)?.name || "接口自测",
      priority: "P1",
      expected: expectedFromAssertions(undefined, "HTTP 2xx 接口返回正常"),
      action: `调用接口 ${s.method} ${s.url}`,
    }));
    let createdAll = [...caseBuilt.created];
    if (ifaceCands.length > 0) {
      const r2 = await app.generateSelftestScenarios(reportForm.id, app.activeProjectId ?? "", ifaceCands, {
        priority: "P1",
        existingItems: [...items, ...createdAll],
        runImmediately: false,
      });
      createdAll = [...createdAll, ...r2.created];
      mergeGeneratedOnly(r2.created);
    }
    if (createdAll.length > 0) {
      const ran = await app.runSelftestItems(createdAll);
      mergeUpdatedItems(ran.updated);
      app.toast(`已为 ${createdAll.length} 个未覆盖接口补齐场景并完成实测`, "ok");
    }
  }

  const allCaseCandidatesCache = $derived(
    buildCandidatesFromProject(app.interfaces, projectCases, (fid) => (fid ? app.folders.find((f) => f.id === fid)?.name || "接口自测" : "未分目录")),
  );

  function mergeGeneratedOnly(created: SelfTestItem[]) {
    const existIds = new Set(items.map((i) => i.id));
    items = [...items, ...created.filter((c) => !existIds.has(c.id))];
  }

  function fmtLocalTs(ms?: number): string {
    if (!ms) return "-";
    const d = new Date(ms);
    const p = (n: number) => String(n).padStart(2, "0");
    return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
  }

  function priTextColor(p: string): string {
    return "pri-" + p.toLowerCase();
  }

  function itemStatusText(st: string): string {
    return ITEM_STATUS_OPTIONS.find((o) => o.value === st)?.label ?? "未执行";
  }

  // ===================== 导出与分享 =====================
  function fileSafe(name: string): string {
    return name.trim().replace(/[\\/:*?"<>|]/g, "_") || "自测报告";
  }

  async function exportHtmlReport() {
    if (!reportForm || exportBusy) return;
    exportBusy = true;
    try {
      // 导出前自动保存当前未落库内容（含表格行内编辑），保证报告与屏幕一致
      if (!(await flushForReview())) {
        exportBusy = false;
        return;
      }
      const name = reportForm.name;
      const path = await save({
        defaultPath: `${fileSafe(name)}.html`,
        filters: [{ name: "HTML 自测报告", extensions: ["html"] }],
      });
      if (!path) return;
      const out = await api.exportSelftestHtml(reportForm.id, path);
      app.toast("已导出评审版单文件 HTML 报告（含风险专区、变更覆盖与折叠断言证据）：" + out, "ok");
    } catch (e) {
      app.toast("导出 HTML 报告失败：" + errorText(e), "err");
    } finally {
      exportBusy = false;
    }
  }

  /** 导出 Markdown 文件（含隐藏回填数据与截图文件名，方便再次回填导入）。 */
  async function exportMarkdownReport() {
    if (!reportForm || exportBusy) return;
    exportBusy = true;
    try {
      if (!(await flushForReview())) return;
      const md = buildPrMarkdown(reportForm, items, { ifaceLabelOf, casesById: casesByIdMap, embedBackfill: true });
      const path = await save({
        defaultPath: `${fileSafe(reportForm.name)}.md`,
        filters: [{ name: "Markdown 自测报告", extensions: ["md"] }],
      });
      if (!path) return;
      const out = await api.saveResponseBody({ path, bodyText: md });
      app.toast("已导出 Markdown 报告（含隐藏回填数据，可再次导入回填）：" + out, "ok");
    } catch (e) {
      app.toast("导出 Markdown 报告失败：" + errorText(e), "err");
    } finally {
      exportBusy = false;
    }
  }

  /** 选择 Pulse 导出的 HTML / Markdown 文件，回填恢复为新的自测报告。 */
  async function importBackfillReport() {
    const pid = app.activeProjectId;
    if (!pid || backfillBusy) return;
    if (reportForm && !(await flushForReview())) return;
    try {
      const picked = await open({
        multiple: false,
        title: "选择 Pulse 导出的 HTML / Markdown 自测报告（含隐藏回填数据）",
        filters: [{ name: "自测报告 HTML / Markdown", extensions: ["html", "htm", "md", "markdown"] }],
      });
      if (!picked || typeof picked !== "string") return;
      backfillBusy = true;
      const res = await api.importSelftestReport(pid, picked);
      await loadReports(pid);
      if (res.report?.id) await selectReport(res.report.id);
      const extra: string[] = [];
      if (res.imagesRestored > 0) extra.push(`恢复截图 ${res.imagesRestored} 张`);
      if (res.missingBindings > 0) extra.push(`清理已失效的接口/用例绑定 ${res.missingBindings} 处`);
      app.toast(`回填导入完成：${res.items.length} 个场景${extra.length ? "，" + extra.join("，") : ""}`, "ok");
    } catch (e) {
      app.toast("回填导入失败：" + errorText(e), "err");
    } finally {
      backfillBusy = false;
    }
  }

  async function copyMarkdownSummary() {
    if (!reportForm) return;
    try {
      if (!(await flushForReview())) return;
    } catch {
      /* 尽力导出 */
    }
    const md = buildPrMarkdown(reportForm, items, { ifaceLabelOf, casesById: casesByIdMap });
    try {
      await navigator.clipboard.writeText(md);
      app.toast("已复制评审友好的 PR 摘要（风险置顶、明细折叠），可直接粘贴到 GitLab / GitHub PR 描述", "ok");
    } catch {
      app.toast("复制失败，请改用导出 HTML 报告", "err");
    }
  }

  function onWinKey(e: KeyboardEvent) {
    if (e.key === "Escape" && previewImg) {
      e.stopPropagation();
      previewImg = null;
    }
  }
</script>

<svelte:window onkeydown={onWinKey} />
<input bind:this={fileInputEl} type="file" accept="image/*" multiple style="display:none" onchange={onFilesPicked} />

<div class="st-page">
  <header class="st-top">
    <div class="st-row1">
      <div class="rp-pick">
        <span class="lbl">自测报告</span>
        <Select
          value={selectedReportId ?? ""}
          options={reportOptions}
          onchange={(v) => void selectReport(v)}
          width="230px"
          size="md"
          placeholder="选择自测报告"
          ariaLabel="选择自测报告"
        />
        <button type="button" class="btn btn-primary btn-sm" onclick={createReport} disabled={!app.activeProjectId}>
          <Icon name="plus" size={12} /> 新建报告
        </button>
        <button
          type="button"
          class="btn btn-subtle btn-sm"
          data-testid="st-import-backfill-btn"
          onclick={() => void importBackfillReport()}
          disabled={!app.activeProjectId || backfillBusy}
          title="选择 Pulse 导出的 HTML 报告或 Markdown 文件（含隐藏回填数据），还原为可编辑自测报告"
        >
          <Icon name="download" size={12} /> {backfillBusy ? "回填中…" : "回填导入"}
        </button>
        {#if reportForm}
          <button type="button" class={["btn btn-sm", { "btn-danger": confirmDelReport, "btn-ghost": !confirmDelReport }]} onclick={removeReport} title="删除当前报告及全部场景">
            <Icon name="trash" size={12} /> {confirmDelReport ? "确认删除？" : "删除"}
          </button>
        {/if}
      </div>
      <div class="st-view-seg" role="group" aria-label="自测报告展示方式">
        <button type="button" class={["vs-btn", { active: viewMode === "table" }]} onclick={() => void setViewMode("table")} title="表格视图：一屏展示 10–30+ 条案例，行内直接编辑与批量操作">
          <Icon name="table" size={12} /> 表格视图
        </button>
        <button type="button" class={["vs-btn", { active: viewMode === "detail" }]} onclick={() => void setViewMode("detail")} title="卡片详情：多步骤精细编排与逐步接口回填">
          <Icon name="list" size={12} /> 卡片详情
        </button>
      </div>
      <div class="rp-stats">
        <span>场景 <b class="mono">{stats.total}</b></span>
        <span class="ok">通过 {stats.pass}</span>
        <span class="bad">失败 {stats.fail}</span>
        <span class="warn">阻塞 {stats.block}</span>
        <span>通过率 <b class="mono">{stats.rate}</b></span>
      </div>
    </div>

    {#if reportForm && reportForm.meta && review}
      <div class="st-row2">
        <input class="input rp-name" bind:value={reportForm.name} placeholder="报告名称（如：订单中心 v1.2 提测自测报告）" aria-label="报告名称" />
        <input class="input meta-in" bind:value={reportForm.version} placeholder="版本 如 v1.2" aria-label="版本号" />
        <input class="input meta-in" bind:value={reportForm.envLabel} placeholder="环境 如 SIT-07" aria-label="测试环境描述" />
        <input class="input meta-in sm-in" bind:value={reportForm.author} placeholder="负责人" aria-label="负责人" />
        <Select
          value={reportForm.status}
          options={REPORT_STATUS_OPTIONS}
          onchange={(v) => { if (reportForm) reportForm.status = v; }}
          width="96px"
          size="md"
          searchable={false}
          ariaLabel="报告状态"
        />
        <button type="button" class={["btn btn-sm", { "btn-primary": dirtyReport, "btn-ghost": !dirtyReport }]} onclick={() => saveReportForm()} disabled={saving || !dirtyReport}>
          {saving ? "保存中…" : dirtyReport ? "保存报告信息" : "报告已保存"}
        </button>
      </div>
      <div class="st-row3">
        <input class="input sum-in" data-testid="st-scope-note" bind:value={reportForm.meta.scopeNote} onblur={() => { if (dirtyReport) void saveReportForm(false); }} placeholder="本次改动说明（写给评审：改了什么、影响哪些模块或接口）" aria-label="本次改动说明" />
        <button type="button" class="btn btn-sm" data-testid="copy-pr-md-btn" onclick={copyMarkdownSummary} title="复制精简 PR 评审摘要：结论置顶、风险清单、变更接口覆盖，明细用 details 折叠不刷屏">
          <Icon name="copy" size={12} /> 复制 PR 摘要
        </button>
        <button type="button" class="btn btn-primary btn-sm" data-testid="st-export-html-btn" onclick={exportHtmlReport} disabled={exportBusy}>
          <Icon name="download" size={12} /> {exportBusy ? "导出中…" : "导出评审版 HTML"}
        </button>
        <button type="button" class="btn btn-sm" data-testid="st-export-md-btn" onclick={exportMarkdownReport} disabled={exportBusy} title="导出 Markdown 文件（附隐藏回填数据，可再次导入回填）">
          <Icon name="doc" size={12} /> 导出 Markdown
        </button>
      </div>
      <div class="st-ctx-row">
        <span class="ctx-lbl">代码版本</span>
        <input class="input input-sm branch-in mono" data-testid="st-branch-input" bind:value={reportForm.meta.branch} onblur={() => { if (dirtyReport) void saveReportForm(false); }} placeholder="分支 如 feat/order" aria-label="Git 分支" />
        <input class="input input-sm commit-in mono" data-testid="st-commit-input" bind:value={reportForm.meta.commitSha} onblur={() => { if (dirtyReport) void saveReportForm(false); }} placeholder="Commit 如 a1b2c3d" aria-label="Commit 哈希" />
        <button type="button" class="btn btn-subtle btn-sm" data-testid="st-read-git-btn" onclick={() => void readGitFromRepo()} disabled={gitBusy} title={gitRepoPath ? `从已记忆的仓库读取：${gitRepoPath}（若报错可重选目录）` : "选择本地 Git 仓库目录，自动读取当前分支、Commit 和未提交文件数"}>
          <Icon name="refresh" size={11} /> {gitBusy ? "读取中…" : "读取 Git"}
        </button>
        {#if gitDirtyCount !== null && gitDirtyCount > 0}
          <span class="dirty-git-badge" title="自测之后或读取时仓库存在未提交文件，建议提交后再确认 Commit 哈希">仓库有 {gitDirtyCount} 个未提交文件</span>
        {/if}
        <span class="ctx-sp"></span>
        <button type="button" class="btn btn-subtle btn-sm" data-testid="st-scope-btn" onclick={() => (scopeModalOpen = true)}>
          <Icon name="target" size={12} /> 圈选变更接口{reportForm.meta.scopeInterfaceIds?.length ? `（${reportForm.meta.scopeInterfaceIds.length}）` : ""}
        </button>
        <button type="button" class="btn btn-subtle btn-sm" data-testid="st-open-gen-btn" onclick={async () => { if (await flushForReview()) genModalOpen = true; }} disabled={!reportForm}>
          <Icon name="wand" size={12} /> 从接口/用例生成场景
        </button>
        <button
          type="button"
          class="btn btn-subtle btn-sm"
          data-testid="st-import-plan-btn"
          onclick={async () => { if (await flushForReview()) planModalOpen = true; }}
          disabled={!reportForm}
          title="把一次「测试计划」执行报告整套导入为自测场景（按目录分类、自动带入实测结果与断言证据）"
        >
          <Icon name="download" size={12} /> 导入测试计划
        </button>
        <button type="button" class="btn btn-primary btn-sm" data-testid="st-run-all-btn" onclick={() => void runBatchAll(false)} disabled={app.selftestRun.running}>
          <Icon name="play" size={12} /> {app.selftestRun.running ? `实测中 ${app.selftestRun.done}/${app.selftestRun.total}` : "一键实测全部"}
        </button>
        {#if app.selftestRun.running}
          <button type="button" class="btn btn-ghost btn-sm stop-btn" data-testid="st-stop-run-btn" onclick={() => app.cancelSelftestRun()}>停止</button>
        {:else}
          <button type="button" class="btn btn-ghost btn-sm" onclick={() => void runBatchAll(true)} disabled={!items.length} title="只重跑未执行、部分通过、失败或阻塞的场景">重跑未通过</button>
        {/if}
      </div>

      <!-- 评审视角看板 -->
      <div class="review-board" data-testid="review-board">
        <div class="rb-verdict-cell">
          <span class={["verdict-pill", "lv-" + review.verdictLevel]} data-testid="review-verdict-pill">{review.verdictLabel}</span>
          <Select value={reportForm.meta.verdict ?? ""} options={VERDICT_OPTIONS} onchange={(v) => { if (reportForm?.meta) { reportForm.meta.verdict = v; void saveReportForm(false); } }} width="116px" size="sm" searchable={false} ariaLabel="提测结论方式" />
        </div>
        <div class="rb-metrics">
          <div class={["rb-metric", { bad: nonPassP0Count > 0 }]} title="P0 核心场景通过率">
            <span class="rb-lbl">P0 核心通过</span>
            <strong class="mono">{review.p0RateText}</strong>
          </div>
          <div class="rb-metric auto" title="通过且执行过接口/测试用例的真实实测场景数（含执行证据）">
            <span class="rb-lbl">实测自动通过</span>
            <strong class="mono">{review.autoPass}</strong>
          </div>
          <div class={["rb-metric", { warn: review.manualPass > 0 }]} title="状态为通过、但没有任何接口/用例执行记录的场景（纯人工勾选，评审请留意）">
            <span class="rb-lbl">手工标记通过</span>
            <strong class="mono">{review.manualPass}</strong>
          </div>
          <div class={["rb-metric", { bad: review.fail + review.block > 0 }]} title="不通过和阻塞的场景数">
            <span class="rb-lbl">失败 / 阻塞</span>
            <strong class="mono">{review.fail} / {review.block}</strong>
          </div>
          <div class={["rb-metric", { warn: review.pending + review.partial > 0 }]} title="未执行或部分通过的场景数">
            <span class="rb-lbl">未执行/部分过</span>
            <strong class="mono">{review.pending} / {review.partial}</strong>
          </div>
          <button type="button" class={["rb-metric cov-btn", { bad: scopeCov ? scopeCov.uncoveredIds.length > 0 : false }]} onclick={() => (covPanelOpen = !covPanelOpen)} title="本次圈选的变更接口中有多少已被自测场景覆盖（点击展开明细）">
            <span class="rb-lbl">变更接口覆盖</span>
            <strong class="mono">{scopeCov && scopeCov.total ? `${scopeCov.covered}/${scopeCov.total}` : "未圈选"}</strong>
          </button>
        </div>
      </div>
      <div class="risk-inline-row">
        <span class="rk-lbl">遗留风险与规避</span>
        <input class="input input-sm rk-in" data-testid="st-risk-note" bind:value={reportForm.meta.riskNote} onblur={() => { if (dirtyReport) void saveReportForm(false); }} placeholder="遗留问题 / 已知风险 / 规避措施（没有可留空；将在报告与 PR 摘要中置顶展示给评审）" aria-label="遗留风险与规避说明" />
        {#if riskItems.length > 0}
          <span class="rk-count" title={riskItems.slice(0, 5).map((i) => i.title).join("、")}>{riskItems.length} 个场景未全通过</span>
        {/if}
      </div>

      {#if covPanelOpen && scopeCov}
        <div class="cov-panel" data-testid="cov-detail-panel">
          <div class="cov-panel-h">
            <strong>变更涉及接口覆盖明细（{scopeCov.covered}/{scopeCov.total}）</strong>
            <div class="cov-panel-btns">
              {#if scopeCov.uncoveredIds.length > 0}
                <button type="button" class="btn btn-primary btn-sm" data-testid="st-fill-uncovered-btn" onclick={() => void fillUncoveredScenarios()} disabled={app.selftestRun.running}>
                  <Icon name="plus" size={11} /> 补齐并实测 {scopeCov.uncoveredIds.length} 个未覆盖接口
                </button>
              {/if}
              <button type="button" class="btn btn-ghost btn-sm" onclick={() => (scopeModalOpen = true)}>调整圈选</button>
            </div>
          </div>
          <div class="cov-list">
            {#each scopeCov.entries as e (e.interfaceId)}
              <div class={["cov-row", { un: !e.covered }]}>
                <span class="cov-state">{e.stateText}</span>
                <span class="cov-label mono">{e.label}</span>
                <span class="cov-items">{e.itemTitles || "尚无场景覆盖此接口"}</span>
              </div>
            {/each}
          </div>
        </div>
      {/if}
    {/if}
  </header>

  {#if viewMode === "table"}
    <div class="st-table-host">
      {#if reportForm}
        <SelfTestTable
          bind:items={items}
          reportId={reportForm.id}
          reportName={reportForm.name}
          categories={categories}
          onOpenDetail={(it) => void openDetailFromTable(it)}
          onRegisterFlush={(fn) => (tableFlush = fn)}
          onPreviewImage={(url) => (previewImg = url)}
        />
      {:else}
        <div class="st-guide">
          <span class="gd-ico"><Icon name="clipboardCheck" size={28} /></span>
          <h3>表格视图 · 像 Excel 一样管理自测案例</h3>
          <p>先创建一份自测报告，即可在表格中逐行填写或用 Excel 批量导入 10–30+ 条自测案例，支持分类、优先级、步骤与预期、实际结果、行内 Ctrl+V 截图与批量标记通过。</p>
          <div class="gd-actions">
            <button type="button" class="btn btn-primary" onclick={createReport} disabled={!app.activeProjectId}><Icon name="plus" size={13} /> 新建第一份自测报告</button>
          </div>
        </div>
      {/if}
    </div>
  {:else}
  <div class="st-body">
    <aside class="st-list">
      <div class="filters">
        <input class="input input-sm" bind:value={searchQuery} placeholder="搜索场景 / 步骤内容…" aria-label="搜索自测场景" />
        <Select
          value={catFilter}
          options={catOptions}
          onchange={(v) => (catFilter = v)}
          width="100%"
          size="sm"
          ariaLabel="按分类筛选"
        />
        <div class="pri-chips">
          {#each ["", "P0", "P1", "P2", "P3"] as p (p)}
            <button
              type="button"
              class={["pri-chip", { active: priFilter === p }, p ? priTextColor(p) : ""]}
              onclick={() => (priFilter = p)}
            >{p === "" ? "全部优先级" : p}</button>
          {/each}
        </div>
      </div>

      <div class="scene-scroll">
        {#each filteredGroups as grp (grp.category)}
          <div class="cat-head">{grp.category}<span class="mono">{grp.list.length}</span></div>
          {#each grp.list as it (it.id)}
            <button
              type="button"
              class={["scene-row", { active: form && form.id === it.id && form.id !== "" }]}
              onclick={() => openItem(it)}
            >
              <div class="sc-line1">
                <span class={["pri-dot", priTextColor(it.priority)]}>{it.priority}</span>
                <span class="sc-title">{it.title}</span>
              </div>
              <div class="sc-line2">
                <span class={["sc-st", "st-" + it.status]}>{itemStatusText(it.status)}</span>
                <span class="sc-cnt mono">{it.steps.length} 步</span>
              </div>
            </button>
          {/each}
        {/each}
        {#if reportForm && filteredGroups.length === 0}
          <p class="list-empty">{loading ? "加载中…" : items.length === 0 ? "该报告还没有测试场景" : "没有符合筛选条件的场景"}</p>
        {/if}
        {#if !reportForm}
          <div class="list-empty">先点击上方「新建报告」创建一份自测报告</div>
        {/if}
      </div>

      <div class="list-foot">
        <button type="button" class="btn btn-subtle btn-sm add-sc-btn" onclick={startNewItem} disabled={!reportForm}>
          <Icon name="plus" size={12} /> 新建测试场景
        </button>
      </div>
    </aside>

    <section class="st-editor">
      {#if !form}
        <div class="st-guide">
          <span class="gd-ico"><Icon name="clipboardCheck" size={28} /></span>
          <h3>{reportForm ? "选择左侧场景进行编辑，或新建一个测试场景" : "自测报告 · 让提测自测过程清晰可追溯"}</h3>
          <p>
            支持按模块分类与 P0–P3 优先级组织场景和步骤，逐条记录操作步骤、预期结果、实际结果、执行状态与备注。纯手测步骤可直接粘贴验证文本或 Ctrl+V 粘贴截图；涉及接口的步骤可一键执行并回填真实响应。
          </p>
          <div class="gd-actions">
            {#if !reportForm}
              <button type="button" class="btn btn-primary" onclick={createReport}><Icon name="plus" size={13} /> 新建第一份自测报告</button>
            {:else}
              <button type="button" class="btn btn-primary" onclick={startNewItem}><Icon name="plus" size={13} /> 新建测试场景</button>
            {/if}
          </div>
          <ul class="gd-tips">
            <li>粘贴图片：点击任意步骤卡片后按 Ctrl+V（支持系统截图工具复制），或点「选择图片」上传本地图片，点缩略图可放大查看。</li>
            <li>导出交付：右上角「导出 HTML 报告（含截图）」生成单文件网页，截图内嵌、带分类汇总表与统计卡片，可直接转发或用浏览器打印成 PDF。</li>
          </ul>
        </div>
      {:else}
        <div class="ed-head">
          <div class="ed-badges">
            {#if form.id === ""}<span class="tag warn">未落库新场景</span>{:else if dirtyItem}<span class="tag warn">未保存</span>{:else}<span class="tag ok">已保存</span>{/if}
            <span class="tag">{form.steps.length} 个步骤</span>
          </div>
          <div class="ed-actions">
            <button type="button" class="btn btn-ghost btn-sm" onclick={restoreItem} disabled={!dirtyItem}>还原</button>
            <button type="button" class={["btn btn-sm", { "btn-danger": confirmDelItem, "btn-ghost": !confirmDelItem }]} onclick={removeItem}>
              <Icon name="trash" size={12} /> {confirmDelItem ? "确认删除？" : "删除场景"}
            </button>
            <button type="button" class="btn btn-primary btn-sm" onclick={() => saveItem()} disabled={saving}>
              <Icon name="save" size={12} /> {saving ? "保存中…" : "保存场景"}
            </button>
          </div>
        </div>

        <div class="basic-grid">
          <label class="fld">
            <span class="fl">场景名称 <i>*</i></span>
            <input class="input" bind:value={form.title} placeholder="如：微信渠道正常金额下单并扣减库存" maxlength="160" />
          </label>
          <div class="fld tri">
            <div>
              <span class="fl">模块分类</span>
              <input class="input" bind:value={form.category} placeholder="如：支付模块" />
            </div>
            <div>
              <span class="fl">优先级</span>
              <Select value={form.priority} options={PRI_OPTIONS} onchange={(v) => { if (form) form.priority = v; }} width="100%" size="md" searchable={false} ariaLabel="优先级" />
            </div>
            <div>
              <span class="fl">场景执行结果</span>
              <Select value={form.status} options={ITEM_STATUS_OPTIONS} onchange={(v) => { if (form) form.status = v; }} width="100%" size="md" searchable={false} ariaLabel="场景执行结果" />
            </div>
          </div>
          {#if categories.length > 0}
            <div class="quick-cats">
              <span>已有分类快捷填入：</span>
              {#each categories.slice(0, 8) as c (c)}
                <button type="button" class={["cat-chip", { on: form.category === c }]} onclick={() => { if (form) form.category = c; }}>{c}</button>
              {/each}
            </div>
          {/if}
          <div class="two-col">
            <label class="fld">
              <span class="fl">前置条件（可选）</span>
              <input class="input input-sm" bind:value={form.precondition} placeholder="如：SIT-07 环境已部署、账号已登录" />
            </label>
            <label class="fld">
              <span class="fl">场景备注（可选）</span>
              <input class="input input-sm" bind:value={form.note} placeholder="补充说明 / 风险点 / 遗留问题" />
            </label>
          </div>
        </div>

        <div class="steps-bar">
          <h4>场景步骤 <span class="mono">{form.steps.length}</span></h4>
          <span class={["ev-source-tag", "evk-" + itemEvidenceLabel(form).kind]}>{itemEvidenceLabel(form).text}</span>
          <span class="steps-hint">绑定用例的步骤执行时自动跑断言与脚本并判定结果</span>
          <span class="tp-sp"></span>
          <button type="button" class="btn btn-subtle btn-sm" data-testid="st-run-item-btn" onclick={() => void runCurrentFormItem()} disabled={app.selftestRun.running || !form.steps.some((s) => s.caseId || s.interfaceId)} title="执行本场景下所有已绑定用例/接口的步骤">
            <Icon name="play" size={11} /> 实测此场景
          </button>
          <button type="button" class="btn btn-ghost btn-sm" onclick={applyAutoItemStatus}>按步骤汇总状态</button>
          <button type="button" class="btn btn-subtle btn-sm" onclick={addStep}><Icon name="plus" size={12} /> 添加步骤</button>
        </div>

        <div class="steps-list">
          {#each form.steps as s, i (s.id)}
            <div class="step-card" onpaste={(e) => void onStepPaste(e, s)}>
              <div class="step-head">
                <span class="step-no mono">{i + 1}</span>
                <span class="step-title">步骤 {i + 1}</span>
                {#if s.interfaceId}<span class="tag-api"><Icon name="link" size={10} /> 关联接口步骤</span>{/if}
                <span class="tp-sp"></span>
                <button type="button" class="icon-btn sm" onclick={() => moveStep(i, -1)} disabled={i === 0} title="上移步骤" aria-label="上移步骤">
                  <Icon name="chevronUp" size={13} />
                </button>
                <button type="button" class="icon-btn sm" onclick={() => moveStep(i, 1)} disabled={i === form.steps.length - 1} title="下移步骤" aria-label="下移步骤">
                  <Icon name="chevronDown" size={13} />
                </button>
                <button type="button" class="icon-btn sm danger" onclick={() => removeStep(i)} title="删除该步骤" aria-label="删除步骤">
                  <Icon name="close" size={13} />
                </button>
              </div>

              <div class="step-body">
                <div class="step-grid2">
                  <label class="fld">
                    <span class="fl">操作步骤 / 执行动作</span>
                    <textarea class="input st-ta" rows="2" bind:value={s.action} placeholder="如：使用微信渠道用户提交金额为 99.9 的订单；或手工打开页面点击导出"></textarea>
                  </label>
                  <label class="fld">
                    <span class="fl">预期结果</span>
                    <textarea class="input st-ta" rows="2" bind:value={s.expected} placeholder="如：返回业务码 200，生成订单并扣减对应库存"></textarea>
                  </label>
                </div>
                <div class="step-grid2 res-row">
                  <div class="fld">
                    <div class="fl-row">
                      <span class="fl">实际结果 / 验证结果</span>
                      <button type="button" class="mini-link" onclick={() => void pasteTextToStep(s)} title="读取剪贴板文本追加到这里">粘贴剪贴板文本</button>
                    </div>
                    <textarea class="input st-ta actual-ta" rows="3" bind:value={s.actual} placeholder="粘贴验证结果、返回报文或实测现象；也可点下方「执行并回填」自动获取接口响应"></textarea>
                  </div>
                  <div class="st-right-col">
                    <div class="status-note-grid">
                      <label class="fld">
                        <span class="fl">本步状态</span>
                        <Select value={s.status} options={STEP_STATUS_OPTIONS} onchange={(v) => { s.status = v; }} width="100%" size="sm" searchable={false} ariaLabel="步骤状态" />
                      </label>
                      <label class="fld">
                        <span class="fl">步骤备注</span>
                        <input class="input input-sm" bind:value={s.note} placeholder="可选备注" />
                      </label>
                    </div>

                    <div class="img-row">
                      <span class="fl">验证截图（{s.images.length}）</span>
                      <button type="button" class="btn btn-ghost btn-sm" onclick={() => pickImagesForStep(s.id)} title="从本地选择图片上传">
                        <Icon name="image" size={12} /> 选择图片
                      </button>
                      <span class="img-tip">在此卡片按 Ctrl+V 粘贴截图</span>
                    </div>
                    {#if s.images.length > 0}
                      <div class="thumbs">
                        {#each s.images as imgName (imgName)}
                          <div class="thumb-wrap">
                            {#if imgUrls[imgName]}
                              <button type="button" class="thumb-btn" onclick={() => (previewImg = imgUrls[imgName])} title="点击查看大图" aria-label="查看截图大图">
                                <img class="thumb" src={imgUrls[imgName]} alt="步骤截图" />
                              </button>
                            {:else}
                              <div class="thumb thumb-loading">加载中</div>
                            {/if}
                            <button type="button" class="thumb-rm" onclick={() => { s.images = s.images.filter((x) => x !== imgName); }} title="移除该截图" aria-label="移除截图">×</button>
                          </div>
                        {/each}
                      </div>
                    {/if}
                  </div>
                </div>

                <div class="step-api-bar">
                  <Icon name="link" size={12} />
                  <span class="api-lbl">绑定执行</span>
                  <Select
                    value={stepBindValue(s)}
                    options={stepBindOptions}
                    onchange={(v) => onStepBindChange(s, v)}
                    width="330px"
                    size="sm"
                    searchable={true}
                    ariaLabel="绑定测试用例或接口"
                  />
                  <button
                    type="button"
                    class="btn btn-subtle btn-sm"
                    onclick={() => void runStepInterface(s)}
                    disabled={(!s.interfaceId && !s.caseId) || runningStepId !== null || app.selftestRun.running}
                  >
                    <Icon name="play" size={11} /> {runningStepId === s.id ? "执行中…" : s.caseId ? "执行用例（含断言）" : "执行接口（按状态码）"}
                  </button>
                  {#if s.caseId}
                    <button type="button" class="btn btn-ghost btn-sm" onclick={() => void app.openCaseTabById(s.caseId ?? "", s.interfaceId)} title="在独立用例 Tab 中打开调试参数、脚本和断言">
                      打开用例调试
                    </button>
                  {/if}
                  <span class="api-hint">{s.caseId ? "跑测试用例（脚本+断言），按断言结果判定通过与否" : s.interfaceId ? "未绑用例仅校验 HTTP 2xx，建议绑定带断言用例" : "纯手测步骤可手工勾选状态"}</span>
                </div>

                {#if s.execSource}
                  <div class="exec-ev-box" data-testid="step-evidence-box">
                    <div class="ev-badges">
                      <span class={["evb src", s.execSource]}>{s.execSource === "case" ? "用例实测证据" : "接口直跑证据"}</span>
                      <span class="evb mono">HTTP {s.httpStatus || "-"}</span>
                      <span class="evb mono">{Math.round(s.durationMs || 0)} ms</span>
                      {#if (s.assertTotal ?? 0) > 0}
                        <span class={["evb mono", { ok: s.assertPass === s.assertTotal, bad: s.assertPass !== s.assertTotal }]}>断言 {s.assertPass}/{s.assertTotal}</span>
                      {:else}
                        <span class="evb dim">未配断言</span>
                      {/if}
                      {#if s.envSnapshot}<span class="evb dim">{s.envSnapshot}</span>{/if}
                      <span class="evb time mono">{fmtLocalTs(s.lastRunAt)}</span>
                    </div>
                    {#if s.evidence}
                      <details class="ev-pre-det">
                        <summary>展开查看请求地址、逐条断言与响应片段</summary>
                        <pre>{s.evidence}</pre>
                      </details>
                    {/if}
                  </div>
                {/if}
              </div>
            </div>
          {/each}
          {#if form.steps.length === 0}
            <div class="no-steps">
              <p>暂无步骤，点击上方「添加步骤」创建。</p>
              <button type="button" class="btn btn-subtle btn-sm" onclick={addStep}><Icon name="plus" size={12} /> 添加第一个步骤</button>
            </div>
          {/if}
        </div>
      {/if}
    </section>
  </div>
  {/if}
</div>

{#if previewImg}
  <button type="button" class="st-lightbox" aria-label="关闭大图预览（Esc）" onclick={() => (previewImg = null)}>
    <img src={previewImg} alt="大图预览" />
    <span class="lb-tip">点击任意处或按 Esc 关闭</span>
  </button>
{/if}

{#if genModalOpen && reportForm}
  <SelftestGenerateModal
    reportId={reportForm.id}
    items={items}
    onClose={() => (genModalOpen = false)}
    onDone={(created) => {
      mergeGeneratedOnly(created);
      items = [...items];
      void loadProjectCases(app.activeProjectId);
    }}
  />
{/if}

{#if scopeModalOpen && reportForm}
  <SelftestScopeModal
    selectedIds={reportForm.meta?.scopeInterfaceIds ?? []}
    onClose={() => (scopeModalOpen = false)}
    onSave={(ids) => {
      if (reportForm) {
        if (!reportForm.meta) reportForm.meta = defaultMeta();
        reportForm.meta.scopeInterfaceIds = ids;
        covPanelOpen = ids.length > 0;
        void saveReportForm(false);
      }
    }}
  />
{/if}

{#if planModalOpen && reportForm}
  <SelftestPlanImportModal
    reportId={reportForm.id}
    items={items}
    onClose={() => (planModalOpen = false)}
    onDone={(created) => {
      mergeGeneratedOnly(created);
      items = [...items];
      if (reportForm && reportForm.status === "draft" && created.length > 0) {
        reportForm.status = "active";
        void saveReportForm(false);
      }
      void loadProjectCases(app.activeProjectId);
    }}
  />
{/if}

<style>
  .st-page {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--panel);
  }
  .st-top {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    gap: 7px;
    padding: 9px 14px;
    border-bottom: 1px solid var(--border);
  }
  .st-row1,
  .st-row2,
  .st-row3 {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .rp-pick {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .lbl {
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    margin-right: 4px;
  }
  .rp-stats {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 14px;
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .rp-stats b {
    color: var(--text-strong);
  }
  .rp-stats .ok { color: var(--ok); }
  .rp-stats .bad { color: var(--danger); }
  .rp-stats .warn { color: var(--warn); }
  .rp-name {
    flex: 1;
    min-width: 200px;
    font-weight: var(--weight-semibold);
  }
  .meta-in {
    width: 130px;
  }
  .sm-in {
    width: 96px;
  }
  .sum-in {
    flex: 1;
    min-width: 0;
    height: 28px;
    font-size: var(--text-xs);
  }

  .st-body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 268px minmax(0, 1fr);
  }
  .st-list {
    min-height: 0;
    display: flex;
    flex-direction: column;
    border-right: 1px solid var(--border);
    background: var(--panel-inset);
  }
  .filters {
    display: flex;
    flex-direction: column;
    gap: 7px;
    padding: 10px;
    border-bottom: 1px solid var(--border);
  }
  .pri-chips {
    display: flex;
    gap: 4px;
  }
  .pri-chip {
    flex: 1;
    padding: 3px 2px;
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    background: var(--panel);
    color: var(--text-dim);
    font-size: 11px;
    cursor: pointer;
    white-space: nowrap;
  }
  .pri-chip.active {
    background: var(--accent-soft);
    border-color: rgba(var(--accent-rgb), 0.4);
    color: var(--accent-ink);
  }
  .pri-p0 { color: #ef4444 !important; }
  .pri-p1 { color: #f97316 !important; }
  .pri-p2 { color: #3b82f6 !important; }
  .pri-p3 { color: var(--text-dim) !important; }
  /* 亮色主题下 P0–P2 改用深一档色阶，保证在白底 / 浅灰底上对比度 ≥ 4.5 */
  :global([data-theme="light"]) .pri-p0 { color: #dc2626 !important; }
  :global([data-theme="light"]) .pri-p1 { color: #c2410c !important; }
  :global([data-theme="light"]) .pri-p2 { color: #2563eb !important; }

  .scene-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 4px 0 10px;
  }
  .cat-head {
    display: flex;
    justify-content: space-between;
    padding: 9px 12px 4px;
    font-size: 11px;
    font-weight: var(--weight-semibold);
    color: var(--text-faint);
  }
  .scene-row {
    display: flex;
    flex-direction: column;
    gap: 3px;
    width: calc(100% - 12px);
    margin: 1px 6px;
    padding: 7px 9px;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }
  .scene-row:hover {
    background: var(--hover);
  }
  .scene-row.active {
    background: var(--accent-soft);
  }
  .sc-line1 {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  .pri-dot {
    font-size: 10px;
    font-weight: 700;
    font-family: var(--mono);
    flex-shrink: 0;
  }
  .sc-title {
    flex: 1;
    min-width: 0;
    font-size: var(--text-sm);
    color: var(--text-strong);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sc-line2 {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-left: 28px;
    font-size: 11px;
  }
  .sc-cnt {
    color: var(--text-faint);
  }
  .st-pass { color: var(--ok); }
  .st-fail { color: var(--danger); }
  .st-partial, .st-block { color: var(--warn); }
  .st-pending { color: var(--text-faint); }
  .list-empty {
    margin: 20px 12px;
    font-size: var(--text-xs);
    color: var(--text-faint);
    text-align: center;
    line-height: 1.6;
  }
  .list-foot {
    padding: 8px 10px;
    border-top: 1px solid var(--border);
  }
  .add-sc-btn {
    width: 100%;
    justify-content: center;
  }

  .st-editor {
    min-height: 0;
    overflow-y: auto;
    padding: 12px 16px 28px;
    background: var(--panel);
  }
  .st-guide {
    max-width: 660px;
    margin: 40px auto 0;
    padding: 28px;
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
    background: var(--panel-inset);
  }
  .gd-ico {
    display: inline-flex;
    color: var(--accent-ink);
    margin-bottom: 8px;
  }
  .st-guide h3 {
    margin: 0 0 10px;
    font-size: var(--text-lg);
    color: var(--text-strong);
  }
  .st-guide p {
    margin: 0;
    font-size: var(--text-sm);
    line-height: 1.7;
    color: var(--text-dim);
  }
  .gd-actions {
    margin-top: 16px;
  }
  .gd-tips {
    margin: 18px 0 0;
    padding-left: 18px;
    font-size: var(--text-xs);
    line-height: 1.8;
    color: var(--text-faint);
  }

  .ed-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 10px;
  }
  .ed-badges,
  .ed-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .basic-grid {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--border);
  }
  .fld {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .fl {
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .fl i {
    color: var(--danger);
    font-style: normal;
  }
  .fld.tri {
    display: grid;
    grid-template-columns: 1fr 200px 180px;
    gap: 10px;
  }
  .fld.tri > div {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .quick-cats {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
    font-size: 11px;
    color: var(--text-faint);
  }
  .cat-chip {
    padding: 2px 7px;
    border-radius: 3px;
    border: 1px solid var(--border);
    background: var(--panel-inset);
    color: var(--text-dim);
    font-size: 11px;
    cursor: pointer;
  }
  .cat-chip.on,
  .cat-chip:hover {
    background: var(--accent-soft);
    color: var(--accent-ink);
    border-color: rgba(var(--accent-rgb), 0.35);
  }
  .two-col {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }

  .steps-bar {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 12px 0 9px;
    flex-wrap: wrap;
  }
  .steps-bar h4 {
    margin: 0;
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
  }
  .steps-bar h4 .mono {
    color: var(--accent-ink);
    margin-left: 4px;
  }
  .steps-hint {
    font-size: 11.5px;
    color: var(--text-faint);
  }
  .tp-sp {
    flex: 1;
  }
  .steps-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .step-card {
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel);
    overflow: hidden;
  }
  .step-head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 10px;
    border-bottom: 1px solid var(--border);
    background: var(--panel-inset);
  }
  .step-no {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    border-radius: 4px;
    background: var(--surface-2);
    color: var(--text-strong);
    font-size: 11px;
    font-weight: 600;
  }
  .step-title {
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--text-strong);
  }
  .tag-api {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    font-size: 11px;
    color: var(--accent-ink);
    background: var(--accent-soft);
    padding: 1px 6px;
    border-radius: 3px;
  }
  .step-body {
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 9px;
  }
  .step-grid2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }
  .st-ta {
    resize: vertical;
    min-height: 50px;
    font-size: var(--text-sm);
    line-height: 1.5;
  }
  .actual-ta {
    min-height: 74px;
    font-size: var(--text-xs);
    font-family: var(--mono);
  }
  .fl-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .mini-link {
    border: 0;
    background: none;
    color: var(--accent-ink);
    font-size: 11px;
    cursor: pointer;
    padding: 0;
  }
  .st-right-col {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .status-note-grid {
    display: grid;
    grid-template-columns: 116px minmax(0, 1fr);
    gap: 8px;
  }
  .img-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .img-tip {
    font-size: 11px;
    color: var(--text-faint);
  }
  .thumbs {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .thumb-wrap {
    position: relative;
    width: 96px;
    height: 68px;
  }
  .thumb-btn {
    width: 100%;
    height: 100%;
    padding: 0;
    border: 0;
    background: none;
    cursor: zoom-in;
    display: block;
  }
  .thumb {
    width: 100%;
    height: 100%;
    object-fit: cover;
    border-radius: var(--r-sm);
    border: 1px solid var(--border-strong);
    cursor: zoom-in;
    display: block;
  }
  .thumb-loading {
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 10px;
    color: var(--text-faint);
    background: var(--panel-inset);
  }
  .thumb-rm {
    position: absolute;
    top: -5px;
    right: -5px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    border: 1px solid var(--border-strong);
    background: var(--panel);
    color: var(--text-dim);
    font-size: 12px;
    line-height: 1;
    cursor: pointer;
  }
  .thumb-rm:hover {
    color: var(--danger);
  }

  .step-api-bar {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    padding-top: 8px;
    border-top: 1px dashed var(--border);
    color: var(--text-dim);
  }
  .api-lbl {
    font-size: var(--text-xs);
    color: var(--text);
    white-space: nowrap;
  }
  .api-hint {
    font-size: 11px;
    color: var(--text-faint);
  }
  .no-steps {
    padding: 24px;
    border: 1px dashed var(--border-strong);
    border-radius: var(--r-md);
    text-align: center;
    font-size: var(--text-xs);
    color: var(--text-faint);
  }

  .st-lightbox {
    position: fixed;
    inset: 0;
    width: 100%;
    border: 0;
    padding: 0;
    z-index: 220;
    background: rgba(0, 0, 0, 0.82);
    display: flex;
    align-items: center;
    justify-content: center;
    flex-direction: column;
    gap: 10px;
    cursor: zoom-out;
  }
  .st-lightbox img {
    max-width: 92vw;
    max-height: 88vh;
    border-radius: var(--r-md);
    background: #fff;
  }
  .lb-tip {
    font-size: var(--text-xs);
    color: #d1d5db;
  }
  .st-view-seg {
    display: inline-flex;
    align-items: center;
    padding: 2px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-1);
    flex-shrink: 0;
  }
  .vs-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    padding: 0 9px;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-xs);
    cursor: pointer;
    white-space: nowrap;
  }
  .vs-btn:hover {
    color: var(--text-strong);
  }
  .vs-btn.active {
    background: var(--panel);
    color: var(--text-strong);
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.12);
  }
  .st-table-host {
    flex: 1;
    min-height: 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }

  /* 评审视角头部 */
  .st-ctx-row {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    margin-top: 8px;
  }
  .ctx-lbl {
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .branch-in {
    width: 135px;
  }
  .commit-in {
    width: 105px;
  }
  .ctx-sp {
    flex: 1;
    min-width: 4px;
  }
  .dirty-git-badge {
    font-size: 10.5px;
    padding: 2px 6px;
    border-radius: 4px;
    background: rgba(229, 174, 56, 0.16);
    color: var(--warn);
  }
  .stop-btn {
    color: var(--danger);
  }
  .review-board {
    margin-top: 10px;
    padding: 8px 10px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background: var(--panel-inset);
    display: flex;
    align-items: center;
    gap: 14px;
    flex-wrap: wrap;
  }
  .rb-verdict-cell {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }
  .verdict-pill {
    font-size: 12px;
    font-weight: 700;
    padding: 5px 11px;
    border-radius: 999px;
    white-space: nowrap;
  }
  .verdict-pill.lv-pass {
    background: rgba(46, 196, 141, 0.15);
    color: var(--ok);
  }
  .verdict-pill.lv-risk {
    background: rgba(229, 174, 56, 0.16);
    color: var(--warn);
  }
  .verdict-pill.lv-block {
    background: rgba(239, 68, 68, 0.16);
    color: var(--danger);
  }
  .rb-metrics {
    display: flex;
    align-items: stretch;
    gap: 8px;
    flex: 1;
    flex-wrap: wrap;
  }
  .rb-metric {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 78px;
    padding: 4px 10px;
    border-radius: 7px;
    background: var(--panel);
    border: 1px solid var(--border);
  }
  .rb-metric .rb-lbl {
    font-size: 10.5px;
    color: var(--text-faint);
  }
  .rb-metric strong {
    font-size: 15px;
    color: var(--text);
  }
  .rb-metric.auto strong {
    color: var(--ok);
  }
  .rb-metric.warn strong {
    color: var(--warn);
  }
  .rb-metric.bad {
    border-color: rgba(239, 68, 68, 0.4);
  }
  .rb-metric.bad strong {
    color: var(--danger);
  }
  .cov-btn {
    cursor: pointer;
    text-align: left;
  }
  .risk-inline-row {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 7px;
  }
  .rk-lbl {
    font-size: var(--text-xs);
    color: var(--text-dim);
    white-space: nowrap;
  }
  .rk-in {
    flex: 1;
    min-width: 120px;
  }
  .rk-count {
    font-size: 11px;
    color: var(--warn);
    white-space: nowrap;
  }
  .cov-panel {
    margin-top: 8px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--panel-inset);
    padding: 9px 11px;
  }
  .cov-panel-h {
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 12px;
    margin-bottom: 6px;
  }
  .cov-panel-btns {
    display: flex;
    gap: 6px;
  }
  .cov-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 160px;
    overflow-y: auto;
  }
  .cov-row {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 11.5px;
    padding: 4px 6px;
    border-radius: 5px;
  }
  .cov-row.un {
    background: rgba(239, 68, 68, 0.09);
  }
  .cov-state {
    width: 92px;
    flex-shrink: 0;
    color: var(--ok);
  }
  .cov-row.un .cov-state {
    color: var(--danger);
    font-weight: 600;
  }
  .cov-label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cov-items {
    font-size: 11px;
    color: var(--text-faint);
    max-width: 38%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ev-source-tag {
    font-size: 11px;
    padding: 1px 7px;
    border-radius: 4px;
    background: var(--surface-1);
    color: var(--text-dim);
  }
  .evk-case {
    color: var(--accent-2);
    background: rgba(56, 189, 248, 0.12);
  }
  .evk-interface {
    color: #a78bfa;
  }
  :global([data-theme="light"]) .evk-interface {
    color: #6d28d9;
  }
  .evk-manual {
    color: var(--warn);
    background: rgba(229, 174, 56, 0.1);
  }
  .exec-ev-box {
    margin-top: 8px;
    padding: 8px 10px;
    border-radius: 8px;
    border: 1px solid var(--border);
    background: var(--panel-inset);
  }
  .ev-badges {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .evb {
    font-size: 11px;
    padding: 2px 7px;
    border-radius: 4px;
    background: var(--surface-1);
    color: var(--text-dim);
    border: 1px solid var(--border);
  }
  .evb.src {
    font-weight: 600;
    color: var(--accent-ink);
  }
  .evb.ok {
    color: var(--ok);
    border-color: rgba(46, 196, 141, 0.4);
  }
  .evb.bad {
    color: var(--danger);
    border-color: rgba(239, 68, 68, 0.4);
  }
  .evb.dim,
  .evb.time {
    color: var(--text-faint);
  }
  .ev-pre-det {
    margin-top: 6px;
    font-size: 11.5px;
  }
  .ev-pre-det summary {
    cursor: pointer;
    color: var(--accent-ink);
  }
  .ev-pre-det pre {
    margin: 6px 0 0;
    padding: 8px 10px;
    border-radius: 6px;
    background: var(--code-bg, rgba(0, 0, 0, 0.22));
    color: var(--text);
    font-family: var(--font-mono, ui-monospace, Consolas, monospace);
    font-size: 11px;
    line-height: 1.5;
    white-space: pre-wrap;
    word-break: break-all;
    max-height: 240px;
    overflow-y: auto;
  }
</style>
