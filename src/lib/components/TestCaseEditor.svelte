<script lang="ts">
  import { onDestroy, tick, untrack } from "svelte";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import type {
    Assertion,
    CaseRunResult,
    CaseVariant,
    ExtractRule,
    KV,
    RequestOverride,
    ResponseExample,
    RunItemDetail,
    SyncCaseOptions,
    TestCase,
  } from "../types";
  import Icon from "./Icon.svelte";
  import KVEditor from "./KVEditor.svelte";
  import { HEADER_PRESETS } from "../headerPresets";
  import AssertionList from "./AssertionList.svelte";
  import Select, { type SelectOption } from "./Select.svelte";
  import TagInput from "./TagInput.svelte";
  import VariantTableEditor from "./VariantTableEditor.svelte";
  import CaseSyncPopover from "./CaseSyncPopover.svelte";
  import { fmtBytes, fmtMs, methodSlug, statusTone, uid } from "../format";
  import { exampleJson } from "../schemaExample";
  import { schemaFromSampleJson } from "../schemaTree";

  interface CaseForm {
    id: string;
    name: string;
    groupName: string;
    category: string;
    tags: string[];
    variants: CaseVariant[];
    note: string;
    enabled: boolean;
    ovMethod: string;
    ovUrl: string;
    ovHeaders: KV[];
    ovParams: KV[];
    ovBodyType: string;
    ovBodyRawLang: string;
    ovBody: string;
    assertions: Assertion[];
    extracts: ExtractRule[];
    sortOrder: number;
    createdAt: number;
  }

  interface LastRunInfo {
    ok: boolean;
    status: number | null;
    ms: number;
    at: number;
  }

  const METHODS = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
  const BODY_TYPES = [
    { value: "json", label: "json（JSON 请求体）" },
    { value: "none", label: "none（无请求体）" },
    { value: "raw", label: "raw（原始文本）" },
    { value: "urlencoded", label: "urlencoded（表单）" },
    { value: "formData", label: "formData（表单字段）" },
    { value: "graphql", label: "graphql" },
    { value: "binary", label: "binary（二进制文件）" },
  ];
  const RAW_LANGS = [
    { value: "json", label: "json" },
    { value: "xml", label: "xml" },
    { value: "html", label: "html" },
    { value: "plain", label: "plain" },
    { value: "javascript", label: "javascript" },
  ];
  const BUILTIN_CATEGORIES = ["正向", "负向", "边界值", "安全性", "其他"];

  const EXTRACT_KINDS = [
    { value: "jsonPath", label: "JSON 路径" },
    { value: "regex", label: "正则" },
    { value: "header", label: "响应头" },
    { value: "cookie", label: "Cookie" },
    { value: "status", label: "状态码" },
  ];
  const EXTRACT_SCOPES = [
    { value: "temp", label: "临时变量" },
    { value: "env", label: "环境变量" },
    { value: "global", label: "全局变量" },
  ];
  const SCOPE_LABELS: Record<string, string> = { env: "环境", global: "全局", temp: "临时" };
  const KIND_SHORT_LABELS: Record<string, string> = {
    status: "状态码",
    statusRange: "状态码范围",
    jsonPath: "JSON 路径",
    schema: "契约校验",
    header: "响应头",
    cookie: "Cookie",
    duration: "耗时",
    text: "文本",
    regex: "正则",
  };

  const METHOD_OPTIONS: SelectOption[] = [
    { value: "", label: "不覆盖", hint: "沿用接口方法" },
    ...METHODS.map((m) => ({ value: m, label: m, tone: "m-" + m.toLowerCase() })),
  ];
  const BODY_TYPE_OPTIONS: SelectOption[] = [
    { value: "", label: "不覆盖", hint: "沿用接口 Body" },
    ...BODY_TYPES.map((b) => ({ value: b.value, label: b.label })),
  ];
  const RAW_LANG_OPTIONS: SelectOption[] = RAW_LANGS.map((l) => ({ value: l.value, label: l.label }));
  const EXTRACT_KIND_OPTIONS: SelectOption[] = EXTRACT_KINDS.map((k) => ({ value: k.value, label: k.label }));
  const EXTRACT_SCOPE_OPTIONS: SelectOption[] = EXTRACT_SCOPES.map((s) => ({ value: s.value, label: s.label }));

  function emptyOverride(): RequestOverride {
    return {
      method: "",
      url: "",
      headers: [],
      params: [],
      bodyType: "",
      body: "",
      bodyRawLang: "",
      auth: null,
    };
  }

  function blankForm(): CaseForm {
    return {
      id: uid(),
      name: "",
      groupName: "",
      category: "正向",
      tags: [],
      variants: [],
      note: "",
      enabled: true,
      ovMethod: "",
      ovUrl: "",
      ovHeaders: [],
      ovParams: [],
      ovBodyType: "",
      ovBodyRawLang: "json",
      ovBody: "",
      assertions: [],
      extracts: [],
      sortOrder: 0,
      createdAt: 0,
    };
  }

  function cloneKV(rows: KV[] | undefined): KV[] {
    return (rows ?? []).map((r) => ({
      key: r?.key ?? "",
      value: r?.value ?? "",
      enabled: r?.enabled !== false,
      description: r?.description ?? "",
    }));
  }

  function formFromCase(c: TestCase): CaseForm {
    const ov = c.requestOverride ?? emptyOverride();
    const tags = c.tags && c.tags.length > 0 ? [...c.tags] : c.channel ? [c.channel] : [];
    return {
      id: c.id || uid(),
      name: c.name ?? "",
      groupName: c.groupName ?? "",
      category: c.category || "正向",
      tags,
      variants: (c.variants ?? []).map((v) => ({
        id: v.id || uid(),
        name: v.name ?? "",
        channel: v.channel ?? "",
        enabled: v.enabled !== false,
        vars: cloneKV(v.vars),
        params: cloneKV(v.params),
        headers: cloneKV(v.headers),
        body: v.body ?? "",
        note: v.note ?? "",
      })),
      note: c.note ?? "",
      enabled: c.enabled !== false,
      ovMethod: (ov.method ?? "").toUpperCase(),
      ovUrl: ov.url ?? "",
      ovHeaders: cloneKV(ov.headers),
      ovParams: cloneKV(ov.params),
      ovBodyType: ov.bodyType ?? "",
      ovBodyRawLang: ov.bodyRawLang || "json",
      ovBody: ov.body ?? "",
      assertions: (c.assertions ?? []).map((a) => ({
        id: a.id || uid(),
        kind: a.kind || "status",
        target: a.target ?? "",
        operator: a.operator || "eq",
        expected: a.expected ?? "",
        enabled: a.enabled !== false,
      })),
      extracts: (c.extracts ?? []).map((x) => ({
        id: x.id || uid(),
        kind: x.kind || "jsonPath",
        target: x.target ?? "",
        variable: x.variable ?? "",
        scope: x.scope || "temp",
        template: x.template ?? "",
        enabled: x.enabled !== false,
      })),
      sortOrder: c.sortOrder ?? 0,
      createdAt: c.createdAt ?? 0,
    };
  }

  function cleanKV(rows: KV[]): KV[] {
    return rows
      .filter((r) => (r.key ?? "").trim() !== "" || (r.value ?? "").trim() !== "")
      .map((r) => ({
        key: (r.key ?? "").trim(),
        value: r.value ?? "",
        enabled: r.enabled !== false,
        description: r.description ?? "",
      }));
  }

  function cleanTags(tags: string[]): string[] {
    const out: string[] = [];
    for (const raw of tags) {
      const t = (raw ?? "").trim();
      if (t && !out.includes(t)) out.push(t);
    }
    return out;
  }

  function buildOverrideFrom(f: CaseForm): RequestOverride {
    const bt = f.ovBodyType;
    return {
      method: f.ovMethod.trim().toUpperCase(),
      url: f.ovUrl.trim(),
      headers: cleanKV(f.ovHeaders),
      params: cleanKV(f.ovParams),
      bodyType: bt,
      body: bt && bt !== "none" ? f.ovBody : "",
      bodyRawLang: bt === "raw" ? f.ovBodyRawLang || "json" : bt === "json" ? "json" : "",
      auth: null,
    };
  }

  function buildPayloadFrom(snap: CaseForm, ifaceId: string): TestCase {
    const tags = cleanTags(snap.tags);
    return {
      id: snap.id || uid(),
      projectId: app.activeProjectId ?? "",
      interfaceId: ifaceId,
      name: snap.name.trim(),
      groupName: snap.groupName,
      category: snap.category.trim() || "正向",
      tags,
      channel: tags[0] ?? "",
      variants: snap.variants.map((v) => ({
        id: v.id || uid(),
        name: v.name.trim(),
        channel: (v.channel ?? "").trim(),
        enabled: v.enabled !== false,
        vars: cleanKV(v.vars),
        params: cleanKV(v.params),
        headers: cleanKV(v.headers),
        body: v.body ?? "",
        note: v.note ?? "",
      })),
      note: snap.note,
      requestOverride: buildOverrideFrom(snap),
      assertions: snap.assertions.map((a) => ({
        id: a.id || uid(),
        kind: a.kind,
        target: (a.target ?? "").trim(),
        operator: a.operator,
        expected: a.expected ?? "",
        enabled: a.enabled !== false,
      })),
      extracts: snap.extracts.map((x) => ({
        id: x.id || uid(),
        kind: x.kind,
        target: (x.target ?? "").trim(),
        variable: (x.variable ?? "").trim(),
        scope: x.scope || "temp",
        template: (x.template ?? "").trim(),
        enabled: x.enabled !== false,
      })),
      enabled: snap.enabled !== false,
      sortOrder: snap.sortOrder,
      createdAt: snap.createdAt,
      updatedAt: 0,
    };
  }

  function categoryToneClass(cat: string): string {
    const c = (cat || "正向").trim();
    if (c === "正向") return "cat-pos";
    if (c === "负向") return "cat-neg";
    if (c === "边界值") return "cat-bound";
    if (c === "安全性") return "cat-sec";
    return "cat-other";
  }

  function extractHint(kind: string): string {
    if (kind === "jsonPath") return "如 $.data.token（支持 [-1] 倒数）";
    if (kind === "regex") return "正则表达式，如 token=(\\w+)";
    if (kind === "header") return "响应头名，如 Authorization";
    if (kind === "cookie") return "Cookie 名，如 session_id";
    return "无需填写";
  }

  function extractTplHint(kind: string): string {
    if (kind === "regex") return "可选，如 $1";
    if (kind === "jsonPath") return "数组下标，可选";
    return "—";
  }

  // ---------- 状态 ----------
  let interfaceId = $state("");
  let cases = $state<TestCase[]>([]);
  let responseExamples = $state<ResponseExample[]>([]);
  let loading = $state(false);
  let saving = $state(false);
  let running = $state(false);
  let mode = $state<"none" | "new" | "edit">("none");
  let currentId = $state<string | null>(null);
  let form = $state<CaseForm>(blankForm());
  let editorTab = $state<"params" | "variants" | "post">("params");
  let catTab = $state("ALL");
  let tagFilter = $state("");
  let checkedIds = $state<string[]>([]);
  let batchRunning = $state(false);
  let batchSummary = $state<{ total: number; passed: number; failed: number } | null>(null);
  let lastRunMap = $state<Record<string, LastRunInfo>>({});
  let runningVariants = $state(false);
  let variantItems = $state<RunItemDetail[]>([]);
  let runResult = $state<CaseRunResult | null>(null);
  let runError = $state<string | null>(null);
  let dockOpen = $state(true);
  let resultTab = $state<"body" | "headers" | "request">("body");
  let checkTab = $state<"assertions" | "extracts" | "logs">("assertions");
  let confirmDelete = $state(false);
  let confirmTimer: number | null = null;
  let loadSeq = 0;
  let lastFilterIfaceId = "";
  let syncOpen = $state(false);
  let syncBusy = $state(false);
  let syncAnchorEl = $state<HTMLButtonElement | undefined>();
  let saveExampleOpen = $state(false);
  let exampleNameDraft = $state("");
  let savingExample = $state(false);

  let pendingFocusCaseId: string | null = null;
  let lastCaseFocusTs = 0;
  let nameInputEl = $state<HTMLInputElement | undefined>();
  let batchOpen = $state(false);
  let batchText = $state("");
  let batchTags = $state("");
  let batchBusy = $state(false);

  // ---------- 派生数据 ----------
  const ifaces = $derived(app.interfaces);
  const selectedIface = $derived(ifaces.find((i) => i.id === interfaceId) ?? null);
  const enabledCount = $derived(cases.filter((c) => c.enabled !== false).length);

  const ifaceOptions = $derived(
    ifaces.map((it) => ({
      value: it.id,
      label: it.method + " · " + (it.name || it.url || "未命名接口"),
    })),
  );

  const categoryCounts = $derived.by(() => {
    const map = new Map<string, number>();
    for (const c of cases) {
      const cat = (c.category || "正向").trim() || "正向";
      map.set(cat, (map.get(cat) ?? 0) + 1);
    }
    return map;
  });

  const categoryTabs = $derived.by(() => {
    const custom: string[] = [];
    for (const key of categoryCounts.keys()) {
      if (!BUILTIN_CATEGORIES.includes(key)) custom.push(key);
    }
    custom.sort();
    const names = [...BUILTIN_CATEGORIES, ...custom];
    return [
      { value: "ALL", label: `全部 (${cases.length})` },
      ...names.map((n) => ({ value: n, label: `${n} (${categoryCounts.get(n) ?? 0})` })),
    ];
  });

  const allCategoryOptions = $derived.by(() => {
    const set = new Set<string>(BUILTIN_CATEGORIES);
    for (const c of app.projectCases) {
      const cat = (c.category ?? "").trim();
      if (cat) set.add(cat);
    }
    for (const c of cases) {
      const cat = (c.category ?? "").trim();
      if (cat) set.add(cat);
    }
    return Array.from(set);
  });
  const catDatalistId = "case-category-datalist-main";

  const tagSuggestions = $derived.by(() => {
    const set = new Set<string>();
    for (const c of app.projectCases) {
      for (const t of c.tags ?? []) if (t.trim()) set.add(t.trim());
      const ch = (c.channel ?? "").trim();
      if (ch) set.add(ch);
    }
    for (const c of cases) {
      for (const t of c.tags ?? []) if (t.trim()) set.add(t.trim());
      for (const v of c.variants ?? []) if ((v.channel ?? "").trim()) set.add(v.channel.trim());
    }
    for (const t of form.tags) if (t.trim()) set.add(t.trim());
    return Array.from(set).sort();
  });

  const tagFilterOptions = $derived<SelectOption[]>([
    { value: "", label: `全部标签（${cases.length}）` },
    ...tagSuggestions.map((t) => ({ value: t, label: t })),
  ]);

  const filteredCases = $derived.by(() => {
    return cases.filter((c) => {
      const cat = (c.category || "正向").trim() || "正向";
      if (catTab !== "ALL" && cat !== catTab) return false;
      if (tagFilter) {
        const tags = c.tags ?? [];
        const hit = tags.includes(tagFilter) || c.channel === tagFilter || (c.variants ?? []).some((v) => v.channel === tagFilter);
        if (!hit) return false;
      }
      return true;
    });
  });

  const filteredEnabledIds = $derived(filteredCases.filter((c) => c.enabled !== false).map((c) => c.id));
  const allFilteredChecked = $derived(
    filteredCases.length > 0 && filteredCases.every((c) => checkedIds.includes(c.id)),
  );

  const ovActiveCount = $derived.by(() => {
    let n = 0;
    if (form.ovMethod) n += 1;
    if (form.ovUrl.trim()) n += 1;
    const countKV = (rows: KV[]) => rows.filter((r) => (r.key ?? "").trim() !== "" || (r.value ?? "").trim() !== "").length;
    n += countKV(form.ovHeaders);
    n += countKV(form.ovParams);
    if (form.ovBodyType) n += 1;
    return n;
  });

  const assertTotal = $derived(runResult ? runResult.assertions.length : 0);
  const assertPassed = $derived(runResult ? runResult.assertions.filter((a) => a.passed).length : 0);
  const activeAssertTabCount = $derived(
    form.assertions.filter((a) => a.enabled !== false).length + form.extracts.filter((x) => x.enabled !== false).length,
  );

  const prettyResponseBody = $derived(formatMaybeJson(runResult?.responseBody ?? runResult?.responsePreview ?? ""));
  const prettyRequestJson = $derived(formatMaybeJson(runResult?.requestJson ?? ""));

  function formatMaybeJson(raw: string): string {
    const t = (raw ?? "").trim();
    if (!t) return "";
    if (t.startsWith("{") || t.startsWith("[")) {
      try {
        return JSON.stringify(JSON.parse(t), null, 2);
      } catch {
        return raw;
      }
    }
    return raw;
  }

  function caseDisplayTags(c: TestCase): string[] {
    if (c.tags && c.tags.length > 0) return c.tags.slice(0, 3);
    return c.channel ? [c.channel] : [];
  }

  // ---------- 生命周期与监听 ----------
  $effect(() => {
    const list = app.interfaces;
    if (list.length === 0) {
      if (interfaceId !== "") interfaceId = "";
      return;
    }
    if (!interfaceId || !list.some((s) => s.id === interfaceId)) {
      const next = defaultInterfaceId();
      if (next !== interfaceId) interfaceId = next;
    }
  });

  $effect(() => {
    const f = app.caseFocus;
    if (!f || f.ts === lastCaseFocusTs) return;
    lastCaseFocusTs = f.ts;
    untrack(() => {
      tagFilter = "";
      catTab = "ALL";
      pendingFocusCaseId = f.caseId;
      if (interfaceId !== f.interfaceId) {
        interfaceId = f.interfaceId;
      } else {
        void loadCases();
      }
    });
  });

  $effect(() => {
    const id = interfaceId;
    untrack(() => {
      void loadCases();
    });
    void id;
  });

  onDestroy(() => {
    resetConfirm();
    loadSeq++;
  });

  function defaultInterfaceId(): string {
    const list = app.interfaces;
    const draftId = app.activeTab?.draft?.interfaceId ?? "";
    if (draftId && list.some((s) => s.id === draftId)) return draftId;
    return list[0]?.id ?? "";
  }

  async function focusNameSoon() {
    await tick();
    nameInputEl?.focus();
    nameInputEl?.select();
  }

  const batchNamesPreview = $derived(
    batchText
      .split(/[\n,，]+/)
      .map((s) => s.replace(/^\s*\d+\s*[.、)）:：-]\s*/, "").trim())
      .filter(Boolean),
  );

  // ---------- CRUD ----------
  async function loadCases() {
    const id = interfaceId;
    if (id !== lastFilterIfaceId) {
      lastFilterIfaceId = id;
      catTab = "ALL";
      tagFilter = "";
      checkedIds = [];
      batchSummary = null;
    }
    const seq = ++loadSeq;
    if (!id) {
      cases = [];
      responseExamples = [];
      mode = "none";
      currentId = null;
      loading = false;
      return;
    }
    loading = true;
    try {
      const list = await api.listCases(id);
      if (seq !== loadSeq) return;
      cases = list;
      void loadExamples(id, seq);
      checkedIds = checkedIds.filter((cid) => list.some((c) => c.id === cid));
      const focusId = pendingFocusCaseId;
      pendingFocusCaseId = null;
      if (focusId !== null) {
        if (focusId === "") {
          newCase();
        } else {
          const target = list.find((c) => c.id === focusId);
          if (target) {
            selectCase(target);
          } else if (list.length > 0) {
            selectCase(list[0]);
          } else {
            mode = "none";
            currentId = null;
            form = blankForm();
          }
        }
      } else if (mode === "edit" && currentId && list.some((c) => c.id === currentId)) {
        // 保持当前编辑状态
      } else if (list.length > 0) {
        selectCase(list[0]);
      } else {
        mode = "none";
        currentId = null;
        form = blankForm();
      }
    } catch (e) {
      if (seq === loadSeq) app.toast("加载用例失败：" + errorText(e), "err");
    } finally {
      if (seq === loadSeq) loading = false;
    }
  }

  async function loadExamples(id: string, seq?: number) {
    try {
      const list = await api.listResponseExamples(id);
      if (seq !== undefined && seq !== loadSeq) return;
      if (interfaceId === id) responseExamples = list;
    } catch {
      if (interfaceId === id) responseExamples = [];
    }
  }

  async function batchCreateCases() {
    const names = [...batchNamesPreview];
    if (!interfaceId || batchBusy || names.length === 0) return;
    batchBusy = true;
    try {
      const tags = batchTags.split(/[,，\n]+/).map((s) => s.trim()).filter(Boolean);
      let firstId = "";
      for (let i = 0; i < names.length; i++) {
        const draft = blankForm();
        draft.id = uid();
        draft.name = names[i];
        draft.category = catTab !== "ALL" ? catTab : "正向";
        draft.tags = [...tags];
        draft.sortOrder = cases.reduce((m, c) => Math.max(m, c.sortOrder || 0), 0) + i + 1;
        const saved = await api.saveCase(buildPayloadFrom(draft, interfaceId));
        if (!firstId) firstId = saved.id;
      }
      tagFilter = "";
      await loadCases();
      void app.loadProjectCases();
      batchOpen = false;
      batchText = "";
      batchTags = "";
      if (firstId) {
        const fresh = cases.find((c) => c.id === firstId);
        if (fresh) selectCase(fresh);
      }
      app.toast(`已在当前接口下创建 ${names.length} 条用例${tags.length ? `（标签：${tags.join("、")}）` : ""}`, "ok");
    } catch (e) {
      app.toast("批量创建失败：" + errorText(e), "err");
    } finally {
      batchBusy = false;
    }
  }

  function selectCase(c: TestCase) {
    form = formFromCase(c);
    currentId = c.id;
    mode = "edit";
    resetConfirm();
    clearRun();
  }

  function newCase() {
    form = blankForm();
    if (catTab !== "ALL") form.category = catTab;
    form.sortOrder = cases.reduce((m, c) => Math.max(m, c.sortOrder || 0), 0) + 1;
    currentId = null;
    mode = "new";
    resetConfirm();
    clearRun();
    void focusNameSoon();
  }

  function resetConfirm() {
    confirmDelete = false;
    if (confirmTimer !== null) {
      window.clearTimeout(confirmTimer);
      confirmTimer = null;
    }
  }

  function clearRun() {
    runResult = null;
    runError = null;
    variantItems = [];
    saveExampleOpen = false;
  }

  function addExtract() {
    form.extracts.push({
      id: uid(),
      kind: "jsonPath",
      target: "",
      variable: "",
      scope: "temp",
      template: "",
      enabled: true,
    });
  }

  async function saveCase(runAfter = false): Promise<boolean> {
    if (!interfaceId || saving || running) return false;
    if (!form.name.trim()) {
      app.toast("请填写用例名称", "err");
      return false;
    }
    const iface = interfaceId;
    saving = true;
    try {
      const snap = $state.snapshot(form);
      const payload = buildPayloadFrom(snap, iface);
      const saved = await api.saveCase(payload);
      if (interfaceId === iface) {
        form = formFromCase(saved);
        currentId = saved.id;
        mode = "edit";
        resetConfirm();
        try {
          cases = await api.listCases(iface);
        } catch {
          const exists = cases.some((c) => c.id === saved.id);
          cases = exists ? cases.map((c) => (c.id === saved.id ? saved : c)) : [...cases, saved];
        }
        void app.loadProjectCases();
        if (!runAfter) app.toast("用例已保存", "ok");
        if (runAfter) await runCaseById(saved.id);
      }
      return true;
    } catch (e) {
      app.toast("保存用例失败：" + errorText(e), "err");
      return false;
    } finally {
      saving = false;
    }
  }

  function recordLastRun(caseId: string, ok: boolean, status: number | null, ms: number) {
    if (!caseId) return;
    lastRunMap = { ...lastRunMap, [caseId]: { ok, status, ms, at: Date.now() } };
  }

  async function runCaseById(caseId: string) {
    running = true;
    runError = null;
    try {
      const res = await api.runCase(caseId, app.activeEnvId ?? null);
      runResult = res;
      dockOpen = true;
      resultTab = "body";
      checkTab = res.assertions.length > 0 ? "assertions" : res.extracts.length > 0 ? "extracts" : "assertions";
      recordLastRun(caseId, res.ok, res.status, res.totalMs);
      app.toast(res.ok ? "用例通过" : "用例未通过，请查看下方校验结果", res.ok ? "ok" : "err");
    } catch (e) {
      const msg = errorText(e);
      runError = msg;
      dockOpen = true;
      recordLastRun(caseId, false, null, 0);
      app.toast("运行用例失败：" + msg, "err");
    } finally {
      running = false;
    }
  }

  async function runRowCase(c: TestCase) {
    if (saving || running || runningVariants) return;
    selectCase(c);
    await runCaseById(c.id);
  }

  async function runSelectedBatch() {
    if (batchRunning || running || saving) return;
    const ids = checkedIds.length > 0 ? checkedIds : filteredEnabledIds;
    if (ids.length === 0) {
      app.toast("没有可运行的已启用用例", "err");
      return;
    }
    batchRunning = true;
    try {
      if (mode === "edit" && ids.includes(form.id)) {
        await saveCase(false);
      }
      const res = await api.runTestPlan({
        projectId: app.activeProjectId ?? "",
        envId: app.activeEnvId ?? null,
        interfaceIds: [],
        caseIds: ids,
        folderId: null,
        includeCases: false,
        channels: [],
        categories: [],
        concurrency: 4,
        loops: 1,
        intervalMs: 0,
        stopOnFailure: false,
      });
      const nextMap = { ...lastRunMap };
      for (const it of res.items) {
        if (it.caseId) nextMap[it.caseId] = { ok: it.ok, status: it.status, ms: it.totalMs, at: Date.now() };
      }
      lastRunMap = nextMap;
      const failed = res.run.failed + res.run.errors;
      batchSummary = { total: res.items.length, passed: res.run.passed, failed };
      if (ids.length === 1) {
        await runCaseById(ids[0]);
      }
      app.toast(`批量运行完成：共 ${res.items.length} 项（含参数组展开），通过 ${res.run.passed}，未通过 ${failed}`, failed > 0 ? "err" : "ok");
    } catch (e) {
      app.toast("批量运行失败：" + errorText(e), "err");
    } finally {
      batchRunning = false;
    }
  }

  function toggleCheck(id: string) {
    checkedIds = checkedIds.includes(id) ? checkedIds.filter((x) => x !== id) : [...checkedIds, id];
  }

  function toggleCheckAll() {
    if (allFilteredChecked) {
      const set = new Set(filteredCases.map((c) => c.id));
      checkedIds = checkedIds.filter((id) => !set.has(id));
    } else {
      const set = new Set(checkedIds);
      for (const c of filteredCases) set.add(c.id);
      checkedIds = Array.from(set);
    }
  }

  async function runAllVariants() {
    if (!interfaceId || saving || running || runningVariants) return;
    runningVariants = true;
    variantItems = [];
    try {
      const ok = await saveCase(false);
      if (!ok) return;
      const res = await api.runTestPlan({
        projectId: app.activeProjectId ?? "",
        envId: app.activeEnvId ?? null,
        interfaceIds: [],
        caseIds: [form.id],
        folderId: null,
        includeCases: false,
        channels: [],
        categories: [],
        concurrency: 4,
        loops: 1,
        intervalMs: 0,
        stopOnFailure: false,
      });
      variantItems = res.items;
      for (const it of res.items) {
        if (it.caseId) recordLastRun(it.caseId, res.items.every((x) => x.ok), it.status, it.totalMs);
      }
      const bad = res.run.failed + res.run.errors;
      app.toast(`参数组执行完成：通过 ${res.run.passed} 项，未通过 ${bad} 项`, bad > 0 ? "err" : "ok");
    } catch (e) {
      app.toast("运行参数组失败：" + errorText(e), "err");
    } finally {
      runningVariants = false;
    }
  }

  async function onDeleteClick() {
    if (mode !== "edit" || !currentId || saving || running) return;
    if (!confirmDelete) {
      confirmDelete = true;
      if (confirmTimer !== null) window.clearTimeout(confirmTimer);
      confirmTimer = window.setTimeout(() => {
        confirmDelete = false;
        confirmTimer = null;
      }, 3500);
      return;
    }
    resetConfirm();
    const id = currentId;
    currentId = null;
    mode = "none";
    clearRun();
    form = blankForm();
    try {
      await api.deleteCase(id);
      void app.loadProjectCases();
      app.toast("用例已删除", "ok");
    } catch (e) {
      app.toast("删除用例失败：" + errorText(e), "err");
    }
    await loadCases();
  }

  // ---------- 同步接口参数 ----------
  async function confirmSync(options: SyncCaseOptions) {
    if (!interfaceId || syncBusy) return;
    syncBusy = true;
    try {
      const snap = $state.snapshot(form);
      const payload = buildPayloadFrom(snap, interfaceId);
      const res = await api.syncCaseFromInterface(payload, options, null);
      const ov = res.case.requestOverride;
      form.ovMethod = (ov.method ?? "").toUpperCase();
      form.ovUrl = ov.url ?? "";
      form.ovHeaders = cloneKV(ov.headers);
      form.ovParams = cloneKV(ov.params);
      form.ovBodyType = ov.bodyType ?? "";
      form.ovBodyRawLang = ov.bodyRawLang || "json";
      form.ovBody = ov.body ?? "";
      syncOpen = false;
      if (options.syncParams || options.syncHeaders || options.syncBody || options.syncUrl) {
        editorTab = "params";
      }
      const parts: string[] = [];
      if (res.summary.addedParams > 0) parts.push(`新增参数 ${res.summary.addedParams}`);
      if (res.summary.removedParams > 0) parts.push(`移除已删参数 ${res.summary.removedParams}`);
      if (res.summary.addedHeaders > 0) parts.push(`新增请求头 ${res.summary.addedHeaders}`);
      if (res.summary.addedBodyFields > 0) parts.push(`补充 Body 字段 ${res.summary.addedBodyFields}`);
      const detail = parts.length > 0 ? parts.join("、") : "结构与接口一致，无需变更";
      app.toast(`已同步到编辑区：${detail}；已填参数值均保留。点击「保存」或「运行」生效`, "ok");
    } catch (e) {
      app.toast("同步失败：" + errorText(e), "err");
    } finally {
      syncBusy = false;
    }
  }

  function fillBodyFromInterface() {
    if (!selectedIface) return;
    const schemaText = selectedIface.designParams?.bodySchema?.trim() ?? "";
    if (schemaText) {
      try {
        const sample = exampleJson(schemaText);
        const parsed: unknown = JSON.parse(sample);
        if (parsed !== null && typeof parsed === "object") {
          form.ovBodyType = "json";
          form.ovBodyRawLang = "json";
          form.ovBody = sample;
          app.toast("已按接口设计的 Body Schema 生成示例结构，可直接修改参数值", "ok");
          return;
        }
      } catch {
        /* fallback to interface body */
      }
    }
    if (selectedIface.body && selectedIface.body.trim()) {
      form.ovBodyType = selectedIface.bodyType || "json";
      form.ovBodyRawLang = selectedIface.bodyRawLang || "json";
      form.ovBody = selectedIface.body;
      app.toast("已填入接口默认请求体内容", "ok");
      return;
    }
    app.toast("接口暂无 Body 内容或设计 Schema", "err");
  }

  // ---------- 保存响应为参考示例 ----------
  async function saveAsExample() {
    if (!runResult || !interfaceId || savingExample) return;
    const body = runResult.responseBody ?? runResult.responsePreview ?? "";
    if (!body.trim()) {
      app.toast("当前响应体为空，无法保存为参考响应", "err");
      return;
    }
    savingExample = true;
    try {
      const isJson = body.trim().startsWith("{") || body.trim().startsWith("[");
      const schemaRes = isJson ? schemaFromSampleJson(body) : { schema: "" };
      const name = exampleNameDraft.trim() || `${form.name || "用例"}（${runResult.status ?? "响应"}）`;
      const saved = await api.saveResponseExample({
        id: uid(),
        projectId: app.activeProjectId ?? "",
        interfaceId,
        name,
        statusCode: runResult.status ?? 200,
        contentType: isJson ? "application/json" : "text/plain",
        body,
        schemaJson: schemaRes.schema ?? "",
        createdAt: 0,
        updatedAt: 0,
      });
      responseExamples = [...responseExamples, saved];
      saveExampleOpen = false;
      exampleNameDraft = "";
      app.toast(`已保存参考响应「${name}」${saved.schemaJson ? "（已自动提取字段 Schema）" : ""}，可在契约校验断言中选用`, "ok");
    } catch (e) {
      app.toast("保存参考响应失败：" + errorText(e), "err");
    } finally {
      savingExample = false;
    }
  }

  function openSaveExampleBar() {
    if (!runResult) return;
    exampleNameDraft = `${form.name || "用例"}（${runResult.status ?? 200}）`;
    saveExampleOpen = !saveExampleOpen;
  }

  function copyTextToClipboard(text: string, label: string) {
    navigator.clipboard
      .writeText(text)
      .then(() => app.toast(`已复制${label}`, "ok"))
      .catch(() => app.toast("复制失败：剪贴板不可用", "err"));
  }

  function extractResultScopeLabel(s: string): string {
    return SCOPE_LABELS[s] ?? s;
  }

  function catTabButtonClass(v: string): string {
    return catTab === v ? "cat-tab active" : "cat-tab";
  }
</script>

<div class="tce">
  <!-- 顶部接口栏 -->
  <div class="tce-top">
    <span class="top-lbl"><Icon name="layers" size={12} /> 接口</span>
    {#if ifaces.length === 0}
      <span class="no-iface">当前项目暂无接口，请先保存接口</span>
    {:else}
      <Select
        value={interfaceId}
        options={ifaceOptions}
        onchange={(v) => (interfaceId = v)}
        width="290px"
        searchable="auto"
        disabled={saving || running}
        ariaLabel="选择要配置用例的接口"
      />
      <button type="button" class="btn btn-subtle btn-sm" onclick={newCase} disabled={saving || running || !interfaceId}>
        <Icon name="plus" size={13} /> 新建用例
      </button>
      <button
        type="button"
        class={["btn btn-ghost btn-sm", { active: batchOpen }]}
        onclick={() => (batchOpen = !batchOpen)}
        disabled={!interfaceId}
        title="按自定义名称列表一次创建多条用例（如：比亚迪成功、吉利成功、长城汽车成功）"
      >
        <Icon name="list" size={13} /> 批量新建
      </button>
    {/if}
    {#if loading}
      <span class="load-hint"><span class="spin"><Icon name="refresh" size={12} /></span> 加载中…</span>
    {/if}
    {#if selectedIface}
      <span class="iface-url mono" title={selectedIface.url}><Icon name="link" size={11} /> <span class="iface-url-txt">{selectedIface.url}</span></span>
    {/if}
  </div>

  {#if batchOpen && interfaceId}
    <div class="batch-case-panel">
      <div class="bcp-head">
        <span class="bcp-title">批量新建用例（名称完全自定义，可统一挂分组与标签）</span>
        <button type="button" class="icon-btn sm" onclick={() => (batchOpen = false)} aria-label="收起批量新建" title="收起">
          <Icon name="close" size={13} />
        </button>
      </div>
      <div class="bcp-body">
        <textarea
          class="input bcp-ta mono"
          rows="3"
          bind:value={batchText}
          placeholder={"每行一条（或用逗号分隔），自动忽略序号前缀，例如：\n比亚迪成功\n吉利成功\n长城汽车成功"}
          spellcheck="false"
          aria-label="批量用例名称"
        ></textarea>
        <div class="bcp-side">
          <input
            class="input input-sm"
            bind:value={batchTags}
            placeholder="可选：统一附加标签，逗号分隔（如：车渠道,授信）"
            spellcheck="false"
            aria-label="批量附加标签"
          />
          {#if batchNamesPreview.length > 0}
            <div class="bcp-chips">
              {#each batchNamesPreview.slice(0, 12) as n, i (i)}
                <span class="bcp-chip">{n}</span>
              {/each}
              {#if batchNamesPreview.length > 12}<span class="bcp-more">等共 {batchNamesPreview.length} 条</span>{/if}
            </div>
          {:else}
            <span class="bcp-hint">创建后默认归入当前选中的分组页签（或「正向」），点左侧任意用例可继续配置参数与断言。</span>
          {/if}
          <button type="button" class="btn btn-primary btn-sm" onclick={() => void batchCreateCases()} disabled={batchBusy || batchNamesPreview.length === 0}>
            <Icon name="plus" size={12} /> {batchBusy ? "创建中…" : `创建 ${batchNamesPreview.length} 条用例`}
          </button>
        </div>
      </div>
    </div>
  {/if}

  {#if ifaces.length === 0}
    <div class="tce-guide">
      <span class="guide-ico"><Icon name="flask" size={20} /></span>
      <p class="guide-title">当前项目暂无接口</p>
      <p class="guide-sub">请先在左侧新建并保存一个接口，再为它编写测试用例。</p>
    </div>
  {:else}
    <div class="tce-main">
      <!-- 左侧用例列表：分类页签 + 标签筛选 + 多选批量运行 -->
      <aside class="tce-list" aria-label="用例列表">
        <div class="list-head">
          <span class="list-title">用例<span class="pill num">{filteredCases.length}</span></span>
          {#if cases.length > 0}
            <span class="list-sub"><i class="on-dot"></i>启用 <b class="num">{enabledCount}</b></span>
          {/if}
        </div>

        {#if cases.length > 0}
          <div
            class="cat-tabs"
            data-testid="case-cat-tabs"
            role="tablist"
            aria-label="用例分组筛选"
            onwheel={(e) => {
              if (Math.abs(e.deltaY) > Math.abs(e.deltaX) && e.currentTarget.scrollWidth > e.currentTarget.clientWidth) {
                e.preventDefault();
                e.currentTarget.scrollLeft += e.deltaY;
              }
            }}
          >
            {#each categoryTabs as ct (ct.value)}
              <button
                type="button"
                class={catTabButtonClass(ct.value)}
                role="tab"
                aria-selected={catTab === ct.value}
                onclick={() => (catTab = ct.value)}
              >{ct.label}</button>
            {/each}
          </div>

          <div class="list-filter-row">
            <div class="tag-filter-sel">
              <Select
                value={tagFilter}
                options={tagFilterOptions}
                onchange={(v) => (tagFilter = v)}
                size="sm"
                width="100%"
                searchable="auto"
                ariaLabel="按标签筛选用例"
              />
            </div>
            <label class="sel-all-chk" title="勾选/取消当前筛选下全部用例">
              <input type="checkbox" checked={allFilteredChecked} onchange={toggleCheckAll} aria-label="全选筛选结果" />
            </label>
          </div>

          <div class="list-batch-bar">
            <span class="batch-info">
              {checkedIds.length > 0 ? `已勾选 ${checkedIds.length} 条` : `可运行筛选内 ${filteredEnabledIds.length} 条启用用例`}
            </span>
            <button
              type="button"
              class="btn btn-primary btn-xs run-sel-btn"
              onclick={() => void runSelectedBatch()}
              disabled={batchRunning || (checkedIds.length === 0 && filteredEnabledIds.length === 0)}
              title="批量运行勾选用例（未勾选时运行当前筛选下全部启用用例）"
            >
              <Icon name="play" size={11} /> {batchRunning ? "运行中…" : checkedIds.length > 0 ? `运行选中(${checkedIds.length})` : "全部运行"}
            </button>
          </div>

          {#if batchSummary}
            <div class={["batch-summary", { fail: batchSummary.failed > 0 }]}>
              <Icon name={batchSummary.failed > 0 ? "warning" : "checkCircle"} size={12} />
              <span>上次批量：共 {batchSummary.total} 项 · 通过 {batchSummary.passed} · 未过 {batchSummary.failed}</span>
            </div>
          {/if}
        {/if}

        <div class="list-scroll">
          {#if cases.length === 0}
            <div class="list-empty">
              <span class="empty-ico"><Icon name="flask" size={18} /></span>
              <p class="empty-title">{loading ? "加载中…" : "该接口还没有测试用例"}</p>
              {#if !loading}
                <p class="hint">自定义名称 + 标签区分渠道与场景</p>
                <button type="button" class="btn btn-subtle btn-sm" onclick={newCase}>
                  <Icon name="plus" size={13} /> 新建用例
                </button>
              {/if}
            </div>
          {:else if filteredCases.length === 0}
            <div class="list-empty"><p class="hint">当前分组 / 标签下没有用例</p></div>
          {:else}
            {#each filteredCases as c (c.id)}
              <div
                class={["case-item", { active: mode === "edit" && currentId === c.id, off: c.enabled === false }]}
                role="button"
                tabindex="0"
                onclick={() => selectCase(c)}
                onkeydown={(e) => { if (e.key === "Enter") selectCase(c); }}
                title={c.note || c.name}
              >
                <input
                  type="checkbox"
                  class="case-chk"
                  checked={checkedIds.includes(c.id)}
                  onclick={(e) => e.stopPropagation()}
                  onchange={() => toggleCheck(c.id)}
                  aria-label="勾选用例 {c.name}"
                />
                <div class="case-main">
                  <div class="case-top-line">
                    <span class="case-name">{c.name || "未命名用例"}</span>
                    <button
                      type="button"
                      class="icon-btn sm case-run-btn"
                      onclick={(e) => { e.stopPropagation(); void runRowCase(c); }}
                      disabled={saving || running}
                      title="立即运行此用例"
                      aria-label="运行用例 {c.name}"
                    >
                      <Icon name="play" size={11} />
                    </button>
                  </div>
                  <div class="case-meta">
                    <span class={["tag cat-tag", categoryToneClass(c.category || "正向")]}>{c.category || "正向"}</span>
                    {#each caseDisplayTags(c) as tg, ti (ti + ":" + tg)}
                      <span class="tag ch-tag">{tg}</span>
                    {/each}
                    {#if c.variants && c.variants.length}<span class="tag">参数×{c.variants.filter((v) => v.enabled).length}</span>{/if}
                    {#if lastRunMap[c.id]}
                      <span class={["last-badge", lastRunMap[c.id].ok ? "pass" : "fail"]} title={`上次运行：${lastRunMap[c.id].ok ? "通过" : "未通过"} · ${fmtMs(lastRunMap[c.id].ms)}`}>
                        {lastRunMap[c.id].ok ? "通过" : "未通过"}
                      </span>
                    {:else if c.enabled === false}
                      <span class="state-mark">停用</span>
                    {/if}
                  </div>
                </div>
              </div>
            {/each}
          {/if}
        </div>
      </aside>

      <!-- 右侧编辑区 + 底部响应 Dock -->
      <section class="tce-edit">
        {#if mode === "none"}
          <div class="tce-guide">
            <span class="guide-ico"><Icon name="edit" size={20} /></span>
            <p class="guide-title">还没有选中的用例</p>
            <p class="guide-sub">从左侧选择一个用例进行编辑，或新建一条测试用例。</p>
            <button type="button" class="btn btn-primary" onclick={newCase}>
              <Icon name="plus" size={13} /> 新建用例
            </button>
          </div>
        {:else}
          <div class="form-head">
            <div class="fh-name-row">
              <span class={["method-badge", methodSlug(selectedIface?.method ?? "GET")]}>{form.ovMethod || selectedIface?.method || "GET"}</span>
              <input
                bind:this={nameInputEl}
                class="input fh-name-input"
                bind:value={form.name}
                placeholder="用例名称（如：比亚迪成功）"
                spellcheck="false"
                autocomplete="off"
                aria-label="用例名称"
              />
            </div>
            <div class="form-actions">
              <button
                bind:this={syncAnchorEl}
                type="button"
                class={["btn btn-subtle btn-sm", { active: syncOpen }]}
                onclick={() => (syncOpen = !syncOpen)}
                title="从接口同步参数名与结构，保留已填参数值"
              >
                <Icon name="repeat" size={12} /> 同步
              </button>
              <button type="button" class="btn btn-subtle btn-sm" onclick={() => void saveCase(false)} disabled={saving || running || runningVariants}>
                <Icon name="save" size={12} /> {saving && !running ? "保存中…" : "保存"}
              </button>
              <button
                type="button"
                class="btn btn-primary btn-sm run-main-btn"
                data-testid="run-case-btn"
                onclick={() => void saveCase(true)}
                disabled={saving || running || runningVariants || !interfaceId}
              >
                <Icon name="play" size={12} /> {running ? "运行中…" : "运行"}
              </button>
              {#if mode === "edit"}
                <button type="button" class={["btn btn-ghost btn-sm", { danger: confirmDelete }]} onclick={() => void onDeleteClick()} disabled={saving || running} title={confirmDelete ? "再次点击确认删除" : "删除用例"}>
                  <Icon name={confirmDelete ? "warning" : "trash"} size={13} /> {confirmDelete ? "确认删除" : ""}
                </button>
              {/if}
            </div>
          </div>

          <div class="meta-bar">
            <div class="meta-cat">
              <span class="meta-lbl">分组</span>
              <input
                class="input input-sm meta-cat-in"
                list={catDatalistId}
                bind:value={form.category}
                placeholder="正向 / 自定义分组"
                spellcheck="false"
                aria-label="用例分组"
              />
              <datalist id={catDatalistId}>
                {#each allCategoryOptions as cat (cat)}
                  <option value={cat}></option>
                {/each}
              </datalist>
            </div>
            <div class="meta-tags">
              <TagInput tags={form.tags} suggestions={tagSuggestions} placeholder="添加标签（如：比亚迪、吉利），回车确认" ariaLabel="用例多标签" />
            </div>
            <label class="meta-enable" title="停用后不会参与批量运行">
              <input type="checkbox" bind:checked={form.enabled} />
              <span>启用</span>
            </label>
          </div>

          <div class="ed-tabs" role="tablist" aria-label="用例编辑页签" data-testid="case-editor-tabs">
            <button type="button" class={["ed-tab", { active: editorTab === "params" }]} onclick={() => (editorTab = "params")}>
              请求参数
              {#if ovActiveCount > 0}<span class="ed-badge accent">{ovActiveCount}</span>{/if}
            </button>
            <button type="button" class={["ed-tab", { active: editorTab === "variants" }]} onclick={() => (editorTab = "variants")}>
              参数组
              {#if form.variants.length > 0}<span class="ed-badge">{form.variants.filter((v) => v.enabled !== false).length}</span>{/if}
            </button>
            <button type="button" class={["ed-tab", { active: editorTab === "post" }]} onclick={() => (editorTab = "post")}>
              断言与提取
              {#if activeAssertTabCount > 0}<span class="ed-badge accent">{activeAssertTabCount}</span>{/if}
            </button>
            <span class="ed-tabs-hint">接口：{selectedIface?.name || ""} · 留空参数自动继承接口</span>
          </div>

          <div class="tce-edit-scroll">
            {#if editorTab === "params"}
              <div class="tab-pane" data-testid="params-pane">
                <div class="pane-toolbar">
                  <span class="hint">当前展示的是对原接口的「请求覆盖」：留空的项运行时沿用接口配置，填写后覆盖单次请求。</span>
                  <button type="button" class="btn btn-ghost btn-xs" onclick={fillBodyFromInterface} title="按接口设计中的 Body Schema 或默认 Body 填充模板">
                    <Icon name="wand" size={11} /> 填充接口 Body 模板
                  </button>
                </div>
                <div class="grid2">
                  <div class="field">
                    <span class="field-lbl">Method（留空不覆盖）</span>
                    <Select
                      value={form.ovMethod}
                      options={METHOD_OPTIONS}
                      onchange={(v) => (form.ovMethod = v)}
                      width="100%"
                      searchable={false}
                      ariaLabel="覆盖请求方法"
                    />
                  </div>
                  <label class="field">
                    <span class="field-lbl">URL 路径（留空不覆盖）</span>
                    <input
                      class="input mono"
                      bind:value={form.ovUrl}
                      placeholder={selectedIface ? `留空沿用 ${selectedIface.url}` : "如 /api/buzz/credit/apply"}
                      spellcheck="false"
                      autocomplete="off"
                    />
                  </label>
                </div>
                <div class="field">
                  <span class="field-lbl">覆盖查询参数 Params（同名 key 替换 URL 中的参数）</span>
                  <KVEditor rows={form.ovParams} allowBulk={false} keyPlaceholder="Param" valuePlaceholder={"Value（支持 {{变量}}）"} />
                </div>
                <div class="field">
                  <span class="field-lbl">覆盖请求头 Headers（留空不覆盖；填入则整组替换接口请求头）</span>
                  <KVEditor rows={form.ovHeaders} allowBulk={false} keyPlaceholder="Header" valuePlaceholder="Value" presets={HEADER_PRESETS} />
                </div>
                <div class="grid2">
                  <div class="field">
                    <span class="field-lbl">Body 类型（不覆盖 / none 清空）</span>
                    <Select
                      value={form.ovBodyType}
                      options={BODY_TYPE_OPTIONS}
                      onchange={(v) => (form.ovBodyType = v)}
                      width="100%"
                      searchable={false}
                      ariaLabel="覆盖 Body 类型"
                    />
                  </div>
                  {#if form.ovBodyType === "raw"}
                    <div class="field">
                      <span class="field-lbl">Raw 子格式</span>
                      <Select
                        value={form.ovBodyRawLang}
                        options={RAW_LANG_OPTIONS}
                        onchange={(v) => (form.ovBodyRawLang = v)}
                        width="100%"
                        searchable={false}
                        ariaLabel="Raw 子格式"
                      />
                    </div>
                  {/if}
                </div>
                {#if form.ovBodyType && form.ovBodyType !== "none" && form.ovBodyType !== "binary"}
                  <label class="field">
                    <span class="field-lbl">Body 内容（支持 {"{{变量}}"}）</span>
                    <textarea
                      class="input mono body-area"
                      bind:value={form.ovBody}
                      placeholder={"{\n  \"channel\": \"{{channel}}\",\n  \"amount\": 100\n}"}
                      spellcheck="false"
                      rows="9"
                    ></textarea>
                  </label>
                {/if}
                <label class="field">
                  <span class="field-lbl">备注说明</span>
                  <textarea class="input note" bind:value={form.note} placeholder="这条用例验证什么业务场景？（可选）" rows="2"></textarea>
                </label>
              </div>
            {:else if editorTab === "variants"}
              <div class="tab-pane">
                <VariantTableEditor
                  variants={form.variants}
                  defaultChannel={form.tags[0] ?? ""}
                  runningVariants={runningVariants}
                  variantItems={variantItems}
                  onRunAll={() => void runAllVariants()}
                />
              </div>
            {:else}
              <div class="tab-pane" data-testid="post-pane">
                <div class="group">
                  <div class="group-head">
                    <span class="group-ico"><Icon name="shield" size={13} /></span>
                    <h4>断言规则</h4>
                    <span class="group-hint">响应返回后逐条校验，任一启用断言失败则用例不通过；契约校验直接比对参考响应 Schema</span>
                  </div>
                  <AssertionList assertions={form.assertions} examples={responseExamples} />
                </div>

                <div class="group">
                  <div class="group-head">
                    <span class="group-ico"><Icon name="braces" size={13} /></span>
                    <h4>变量提取</h4>
                    <span class="group-hint">提取结果写入变量供后续请求或场景引用（支持 Cookie、正则 $1 模板、数组下标）</span>
                  </div>
                  {#if form.extracts.length === 0}
                    <div class="ex-empty">
                      <span class="ex-empty-ico"><Icon name="braces" size={18} /></span>
                      <div class="ex-empty-text">
                        <p class="ex-empty-title">暂无提取规则</p>
                        <p class="hint">如提取 $.data.token 到「临时变量」token，后续接口写 {"{{token}}"} 即可使用</p>
                      </div>
                      <button type="button" class="btn btn-subtle btn-sm" onclick={addExtract}>
                        <Icon name="plus" size={13} /> 添加提取
                      </button>
                    </div>
                  {:else}
                    <div class="ex-table">
                      <div class="ex-head">
                        <span>类型</span>
                        <span>目标 / 表达式</span>
                        <span>变量名</span>
                        <span>模板/下标</span>
                        <span>作用域</span>
                        <span class="col-en">启</span>
                        <span></span>
                      </div>
                      {#each form.extracts as x, i (x.id + ":" + i)}
                        <div class={["ex-row", { off: !x.enabled }]}>
                          <div class="ex-cell">
                            <Select
                              value={x.kind}
                              options={EXTRACT_KIND_OPTIONS}
                              onchange={(v) => (x.kind = v)}
                              size="sm"
                              searchable={false}
                              width="100%"
                              minWidth={112}
                              ariaLabel="提取类型"
                            />
                          </div>
                          <input
                            class="input input-sm mono ex-input"
                            bind:value={x.target}
                            placeholder={extractHint(x.kind)}
                            spellcheck="false"
                            autocomplete="off"
                            aria-label="提取目标"
                          />
                          <input
                            class="input input-sm mono ex-input"
                            bind:value={x.variable}
                            placeholder="变量名"
                            spellcheck="false"
                            autocomplete="off"
                            aria-label="变量名"
                          />
                          <input
                            class="input input-sm mono ex-input"
                            bind:value={x.template}
                            disabled={x.kind !== "regex" && x.kind !== "jsonPath"}
                            placeholder={extractTplHint(x.kind)}
                            spellcheck="false"
                            title="正则：替换模板（如 $1）；JSON 路径：当路径结果是数组时按下标取元素（支持负数）"
                            aria-label="提取模板或数组下标"
                          />
                          <div class="ex-cell">
                            <Select
                              value={x.scope}
                              options={EXTRACT_SCOPE_OPTIONS}
                              onchange={(v) => (x.scope = v)}
                              size="sm"
                              searchable={false}
                              width="100%"
                              minWidth={100}
                              ariaLabel="变量作用域"
                            />
                          </div>
                          <span class="ex-en">
                            <input type="checkbox" bind:checked={x.enabled} title="启用该提取" aria-label="启用该提取" />
                          </span>
                          <button
                            type="button"
                            class="icon-btn sm danger ex-rm"
                            onclick={() => form.extracts.splice(i, 1)}
                            title="删除提取"
                            aria-label="删除提取"
                          >
                            <Icon name="close" size={13} />
                          </button>
                        </div>
                      {/each}
                      <button type="button" class="ex-add" onclick={addExtract}><Icon name="plus" size={13} /> 添加提取</button>
                    </div>
                  {/if}
                </div>
              </div>
            {/if}
          </div>

          <!-- 底部返回响应 + 校验结果 Dock -->
          <div class="res-dock" data-testid="case-result-dock">
            <div class="dock-head">
              <button type="button" class="dock-toggle" onclick={() => (dockOpen = !dockOpen)} aria-expanded={dockOpen}>
                <span class={["ov-caret", { open: dockOpen }]}><Icon name="chevronDown" size={12} /></span>
                <strong>返回响应</strong>
                {#if running}
                  <span class="dock-state running"><span class="spin"><Icon name="loader" size={12} /></span> 请求执行中…</span>
                {:else if runError}
                  <span class="dock-state fail">运行出错</span>
                {:else if runResult}
                  <span class={["rc-status mono", "s-" + statusTone(runResult.status)]}>{runResult.status ?? "-"}</span>
                  <span class={["dock-verdict", runResult.ok ? "pass" : "fail"]}>{runResult.ok ? "通过" : "未通过"}</span>
                  <span class="dock-metric">{fmtMs(runResult.totalMs)}</span>
                  <span class="dock-metric">{fmtBytes(runResult.sizeBytes)}</span>
                {:else}
                  <span class="dock-state">点击右上角「运行」或「保存并运行」查看响应与校验结果</span>
                {/if}
              </button>
              {#if runResult}
                <div class="dock-actions">
                  <button type="button" class="btn btn-ghost btn-xs" onclick={openSaveExampleBar} title="把本次响应保存为接口参考响应并自动提取 Schema">
                    <Icon name="saveAs" size={11} /> 存为参考响应
                  </button>
                </div>
              {/if}
            </div>

            {#if dockOpen}
              {#if saveExampleOpen && runResult}
                <div class="save-ex-bar">
                  <span>名称</span>
                  <input class="input input-sm se-in" bind:value={exampleNameDraft} placeholder="参考响应名称" spellcheck="false" aria-label="参考响应名称" />
                  <button type="button" class="btn btn-primary btn-xs" onclick={() => void saveAsExample()} disabled={savingExample}>{savingExample ? "保存中…" : "保存"}</button>
                  <button type="button" class="btn btn-ghost btn-xs" onclick={() => (saveExampleOpen = false)}>取消</button>
                </div>
              {/if}
              <div class="dock-body">
                <div class="dock-pane">
                  <div class="sub-tabs">
                    <button type="button" class={["sub-tab", { active: resultTab === "body" }]} onclick={() => (resultTab = "body")}>响应体</button>
                    <button type="button" class={["sub-tab", { active: resultTab === "headers" }]} onclick={() => (resultTab = "headers")}>响应头{runResult ? ` (${runResult.responseHeaders.length})` : ""}</button>
                    <button type="button" class={["sub-tab", { active: resultTab === "request" }]} onclick={() => (resultTab = "request")}>实际请求</button>
                    <button
                      type="button"
                      class="icon-btn sm dock-copy"
                      onclick={() => {
                        if (resultTab === "headers") copyTextToClipboard(JSON.stringify(runResult?.responseHeaders ?? [], null, 2), "响应头");
                        else if (resultTab === "request") copyTextToClipboard(prettyRequestJson, "请求报文");
                        else copyTextToClipboard(prettyResponseBody, "响应体");
                      }}
                      title="复制当前内容"
                      aria-label="复制当前响应内容"
                    >
                      <Icon name="copy" size={12} />
                    </button>
                  </div>
                  <div class="dock-pane-body">
                    {#if runError}
                      <div class="rc-err"><Icon name="warning" size={13} /> <span>{runError}</span></div>
                    {:else if !runResult}
                      <div class="dock-empty">暂无响应内容</div>
                    {:else if resultTab === "body"}
                      <pre class="dock-pre">{prettyResponseBody || "（空响应体）"}</pre>
                    {:else if resultTab === "headers"}
                      <div class="hdr-list">
                        {#each runResult.responseHeaders as h, i (i + ":" + h.key)}
                          <div class="hdr-row mono"><span class="hk">{h.key}</span><span class="hv">{h.value}</span></div>
                        {/each}
                      </div>
                    {:else}
                      <div class="req-url mono">{runResult.method || selectedIface?.method || ""} {runResult.actualUrl || ""}</div>
                      <pre class="dock-pre">{prettyRequestJson}</pre>
                    {/if}
                  </div>
                </div>

                <div class="dock-pane right">
                  <div class="sub-tabs">
                    <button type="button" class={["sub-tab", { active: checkTab === "assertions" }]} onclick={() => (checkTab = "assertions")}>
                      断言{runResult ? ` ${assertPassed}/${assertTotal}` : ""}
                    </button>
                    <button type="button" class={["sub-tab", { active: checkTab === "extracts" }]} onclick={() => (checkTab = "extracts")}>
                      提取{runResult && runResult.extracts.length > 0 ? ` (${runResult.extracts.length})` : ""}
                    </button>
                    <button type="button" class={["sub-tab", { active: checkTab === "logs" }]} onclick={() => (checkTab = "logs")}>
                      日志{runResult && runResult.scriptLogs.length > 0 ? ` (${runResult.scriptLogs.length})` : ""}
                    </button>
                  </div>
                  <div class="dock-pane-body">
                    {#if !runResult}
                      <div class="dock-empty">运行后在这里查看逐条断言与变量提取结果</div>
                    {:else if checkTab === "assertions"}
                      {#if runResult.assertions.length === 0}
                        <div class="dock-empty">未配置断言规则，可在上方「断言与提取」页签添加</div>
                      {:else}
                        {#each runResult.assertions as a, i (i)}
                          <div class={["dock-res-row", { bad: !a.passed }]}>
                            <Icon name={a.passed ? "checkCircle" : "xCircle"} size={13} />
                            <span class="dr-kind">{KIND_SHORT_LABELS[a.kind] ?? a.kind}</span>
                            <div class="dr-main">
                              <span class="dr-msg">{a.message}</span>
                              {#if !a.passed && (a.expected || a.actual)}
                                <span class="dr-vals mono">期望: {a.expected || "—"} ｜ 实际: {a.actual || "—"}</span>
                              {/if}
                            </div>
                          </div>
                        {/each}
                      {/if}
                    {:else if checkTab === "extracts"}
                      {#if runResult.extracts.length === 0}
                        <div class="dock-empty">未配置变量提取规则</div>
                      {:else}
                        {#each runResult.extracts as x, i (i)}
                          <div class={["dock-res-row", { bad: !x.ok }]}>
                            <Icon name={x.ok ? "checkCircle" : "xCircle"} size={13} />
                            <span class="dr-kind mono">{x.variable || "—"}</span>
                            <div class="dr-main">
                              <span class="dr-msg mono">{x.value || x.message}</span>
                              <span class="dr-vals">写入：{extractResultScopeLabel(x.scope)}变量{x.message ? ` · ${x.message}` : ""}</span>
                            </div>
                          </div>
                        {/each}
                      {/if}
                    {:else}
                      {#if runResult.scriptLogs.length === 0}
                        <div class="dock-empty">无脚本日志输出</div>
                      {:else}
                        <pre class="dock-pre">{runResult.scriptLogs.join("\n")}</pre>
                      {/if}
                    {/if}
                  </div>
                </div>
              </div>
            {/if}
          </div>
        {/if}
      </section>
    </div>
  {/if}

  <CaseSyncPopover
    open={syncOpen}
    anchor={syncAnchorEl ?? null}
    busy={syncBusy}
    onClose={() => (syncOpen = false)}
    onConfirm={(opts: SyncCaseOptions) => void confirmSync(opts)}
  />
</div>

<style>
  .tce {
    display: flex;
    flex-direction: column;
    gap: 8px;
    height: 100%;
    min-height: 0;
    min-width: 0;
  }
  .tce-top {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    flex-shrink: 0;
  }
  .top-lbl {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: var(--text-xs);
    color: var(--text-dim);
    font-weight: var(--weight-medium);
  }
  .no-iface,
  .load-hint {
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .iface-url {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    flex: 1;
    justify-content: flex-end;
    font-size: 11px;
    color: var(--text-faint);
  }
  .iface-url-txt {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 320px;
  }
  .batch-case-panel {
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--surface-1);
    padding: 8px 10px;
    flex-shrink: 0;
  }
  .bcp-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 6px;
  }
  .bcp-title {
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
  }
  .bcp-body {
    display: grid;
    grid-template-columns: minmax(220px, 1fr) minmax(260px, 1.2fr);
    gap: 10px;
  }
  .bcp-ta {
    font-family: var(--mono);
    font-size: var(--text-xs);
    resize: vertical;
  }
  .bcp-side {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .bcp-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    max-height: 44px;
    overflow: hidden;
  }
  .bcp-chip {
    font-size: 11px;
    background: rgba(var(--accent-rgb), 0.1);
    color: var(--accent-ink);
    padding: 1px 6px;
    border-radius: 4px;
  }
  .bcp-more,
  .bcp-hint {
    font-size: 11px;
    color: var(--text-faint);
  }

  .tce-main {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 286px minmax(0, 1fr);
    gap: 10px;
  }

  /* 左侧列表 */
  .tce-list {
    min-height: 0;
    display: flex;
    flex-direction: column;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-1);
    overflow: hidden;
  }
  .list-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 10px 6px;
  }
  .list-title {
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .list-sub {
    font-size: 11px;
    color: var(--text-faint);
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .on-dot {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--ok);
  }
  .pill {
    font-size: 11px;
    padding: 0 6px;
    border-radius: 8px;
    background: var(--surface-2);
    color: var(--text-dim);
  }

  .cat-tabs {
    display: flex;
    align-items: center;
    gap: 3px;
    padding: 0 8px 6px;
    overflow-x: auto;
    scrollbar-width: none;
    border-bottom: 1px solid var(--divider);
    flex-shrink: 0;
  }
  .cat-tabs::-webkit-scrollbar {
    display: none;
  }
  .cat-tab {
    flex-shrink: 0;
    height: 23px;
    padding: 0 7px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--text-dim);
    font-size: 11px;
    white-space: nowrap;
    cursor: pointer;
  }
  .cat-tab:hover {
    background: var(--hover);
    color: var(--text);
  }
  .cat-tab.active {
    background: rgba(var(--accent-rgb), 0.14);
    color: var(--accent-ink);
    font-weight: var(--weight-semibold);
  }

  .list-filter-row {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px 4px;
  }
  .tag-filter-sel {
    flex: 1;
    min-width: 0;
  }
  .sel-all-chk {
    display: inline-flex;
    align-items: center;
    cursor: pointer;
  }
  .list-batch-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 2px 8px 6px;
    gap: 6px;
    border-bottom: 1px solid var(--divider);
  }
  .batch-info {
    font-size: 11px;
    color: var(--text-faint);
  }
  .btn-xs {
    height: 24px;
    padding: 0 8px;
    font-size: 11px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .batch-summary {
    display: flex;
    align-items: center;
    gap: 5px;
    margin: 4px 8px 0;
    padding: 4px 8px;
    font-size: 11px;
    color: var(--ok);
    background: rgba(46, 196, 141, 0.08);
    border-radius: 4px;
  }
  .batch-summary.fail {
    color: var(--danger);
    background: rgba(240, 98, 110, 0.08);
  }

  .list-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 4px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .case-item {
    display: flex;
    align-items: flex-start;
    gap: 7px;
    padding: 7px;
    border-radius: var(--r-sm, 6px);
    cursor: pointer;
    border: 1px solid transparent;
    outline: none;
    transition: background var(--dur-1) var(--ease);
  }
  .case-item:hover {
    background: var(--hover);
  }
  .case-item.active {
    background: rgba(var(--accent-rgb), 0.11);
    border-color: rgba(var(--accent-rgb), 0.3);
  }
  .case-item.off .case-name {
    color: var(--text-faint);
  }
  .case-chk {
    margin-top: 3px;
    flex-shrink: 0;
    cursor: pointer;
  }
  .case-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .case-top-line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }
  .case-name {
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--text-strong);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .case-run-btn {
    opacity: 0;
    flex-shrink: 0;
  }
  .case-item:hover .case-run-btn,
  .case-item:focus-within .case-run-btn,
  .case-item.active .case-run-btn {
    opacity: 1;
  }
  .case-meta {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px;
  }
  .tag {
    display: inline-flex;
    align-items: center;
    height: 18px;
    padding: 0 5px;
    font-size: 10.5px;
    line-height: 1;
    border-radius: 3px;
    background: var(--surface-2);
    color: var(--text-dim);
    white-space: nowrap;
  }
  .tag.ch-tag {
    color: var(--accent-ink);
    background: rgba(var(--accent-rgb), 0.1);
  }
  .cat-tag.cat-pos { color: #10b981; background: rgba(16, 185, 129, 0.12); }
  .cat-tag.cat-neg { color: #ef4444; background: rgba(239, 68, 68, 0.12); }
  .cat-tag.cat-bound { color: #f59e0b; background: rgba(245, 158, 11, 0.13); }
  .cat-tag.cat-sec { color: #a855f7; background: rgba(168, 85, 247, 0.13); }
  .cat-tag.cat-other { color: var(--text-dim); background: var(--surface-2); }
  /* 亮色主题：用例分类标签改用深色阶，提升浅底可读性 */
  :global([data-theme="light"]) .cat-tag.cat-pos { color: #047857; }
  :global([data-theme="light"]) .cat-tag.cat-neg { color: #b91c1c; }
  :global([data-theme="light"]) .cat-tag.cat-bound { color: #b45309; }
  :global([data-theme="light"]) .cat-tag.cat-sec { color: #7e22ce; }

  .last-badge {
    font-size: 10.5px;
    margin-left: auto;
  }
  .last-badge.pass { color: var(--ok); }
  .last-badge.fail { color: var(--danger); }
  .state-mark {
    margin-left: auto;
    font-size: 10.5px;
    color: var(--text-faint);
  }
  .list-empty {
    padding: 24px 10px;
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
  }
  .empty-title {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--text-dim);
  }
  .hint {
    margin: 0;
    font-size: var(--text-xs);
    color: var(--text-faint);
  }

  /* 右侧编辑 */
  .tce-edit {
    min-height: 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--surface-1);
    overflow: hidden;
  }
  .tce-guide {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 30px;
    text-align: center;
  }
  .guide-ico {
    color: var(--text-faint);
  }
  .guide-title {
    margin: 0;
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
  }
  .guide-sub {
    margin: 0 0 8px;
    font-size: var(--text-xs);
    color: var(--text-faint);
  }

  .form-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
    padding: 8px 12px 6px;
    flex-shrink: 0;
  }
  .fh-name-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: 1;
    min-width: 220px;
  }
  .method-badge {
    flex-shrink: 0;
    font-size: 11px;
    font-weight: 700;
    font-family: var(--mono);
    padding: 3px 7px;
    border-radius: 4px;
    background: var(--surface-2);
  }
  .fh-name-input {
    flex: 1;
    min-width: 0;
    font-weight: var(--weight-semibold);
    font-size: var(--text-base);
    background: transparent;
    border-color: transparent;
    box-shadow: none;
  }
  .fh-name-input:hover {
    border-color: var(--border);
    background: var(--surface-2);
  }
  .fh-name-input:focus {
    background: var(--surface-2);
    border-color: rgba(var(--accent-rgb), 0.65);
  }
  .form-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }
  .btn.danger {
    color: var(--danger);
  }

  .meta-bar {
    display: flex;
    align-items: flex-start;
    flex-wrap: wrap;
    gap: 8px 12px;
    padding: 0 12px 8px;
    flex-shrink: 0;
  }
  .meta-cat {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
    padding-top: 1px;
  }
  .meta-lbl {
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .meta-cat-in {
    width: 132px;
  }
  .meta-tags {
    flex: 1;
    min-width: 220px;
  }
  .meta-enable {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: var(--text-xs);
    color: var(--text-dim);
    height: 32px;
    cursor: pointer;
    flex-shrink: 0;
  }

  .ed-tabs {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 0 12px;
    border-bottom: 1px solid var(--border);
    background: var(--panel-inset);
    flex-shrink: 0;
    overflow-x: auto;
  }
  .ed-tab {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 32px;
    padding: 0 10px;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-sm);
    cursor: pointer;
    white-space: nowrap;
  }
  .ed-tab:hover {
    color: var(--text);
  }
  .ed-tab.active {
    color: var(--accent-ink);
    font-weight: var(--weight-semibold);
  }
  .ed-tab.active::after {
    content: "";
    position: absolute;
    left: 8px;
    right: 8px;
    bottom: 0;
    height: 2px;
    background: var(--accent);
  }
  .ed-badge {
    font-size: 10.5px;
    padding: 0 5px;
    border-radius: 8px;
    background: var(--surface-2);
    color: var(--text-dim);
  }
  .ed-badge.accent {
    background: rgba(var(--accent-rgb), 0.14);
    color: var(--accent-ink);
  }
  .ed-tabs-hint {
    margin-left: auto;
    font-size: 11px;
    color: var(--text-faint);
    white-space: nowrap;
    padding-left: 12px;
  }

  .tce-edit-scroll {
    flex: 1;
    min-height: 80px;
    overflow-y: auto;
    padding: 10px 12px;
  }
  .tab-pane {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .pane-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
  }
  .grid2 {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .field-lbl {
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .body-area {
    font-family: var(--mono);
    font-size: var(--text-sm);
    resize: vertical;
  }
  .note {
    resize: vertical;
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .group-head {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .group-ico {
    color: var(--accent-ink);
    display: inline-flex;
  }
  .group-head h4 {
    margin: 0;
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
  }
  .group-hint {
    font-size: 11px;
    color: var(--text-faint);
  }
  .ex-empty {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 14px;
    border: 1px dashed var(--border-strong);
    border-radius: var(--r-md);
    background: var(--panel-inset);
  }
  .ex-empty-text {
    flex: 1;
  }
  .ex-empty-title {
    margin: 0;
    font-size: var(--text-sm);
  }
  .ex-table {
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    overflow: hidden;
    background: var(--panel-inset);
  }
  .ex-head,
  .ex-row {
    display: grid;
    grid-template-columns: 118px minmax(120px, 1.3fr) minmax(80px, 0.9fr) minmax(95px, 1fr) 108px 26px 28px;
    align-items: center;
    gap: 6px;
    padding: 3px 8px;
  }
  .ex-head {
    height: 28px;
    background: var(--surface-1);
    color: var(--text-faint);
    font-size: 11px;
    font-weight: var(--weight-semibold);
  }
  .ex-row {
    min-height: 34px;
    border-top: 1px solid var(--divider);
  }
  .ex-row.off {
    opacity: 0.5;
  }
  .ex-input {
    height: 28px;
    min-width: 0;
    width: 100%;
    background: transparent;
  }
  .ex-en {
    text-align: center;
  }
  .col-en {
    text-align: center;
  }
  .ex-add {
    width: 100%;
    height: 30px;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    text-align: left;
    padding: 0 10px;
    font-size: var(--text-xs);
    cursor: pointer;
    display: flex;
    align-items: center;
    gap: 5px;
  }
  .ex-add:hover {
    color: var(--accent-ink);
    background: rgba(var(--accent-rgb), 0.06);
  }

  /* 底部返回响应 Dock */
  .res-dock {
    flex-shrink: 0;
    border-top: 1px solid var(--border);
    background: var(--panel-inset);
  }
  .dock-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 34px;
    padding: 0 12px;
    gap: 8px;
  }
  .dock-toggle {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 100%;
    border: 0;
    background: none;
    color: var(--text);
    font-size: var(--text-xs);
    cursor: pointer;
    flex: 1;
    min-width: 0;
    text-align: left;
  }
  .ov-caret {
    display: inline-flex;
    transition: transform 0.15s ease;
    transform: rotate(-90deg);
    color: var(--text-faint);
  }
  .ov-caret.open {
    transform: rotate(0deg);
  }
  .dock-state {
    color: var(--text-faint);
    font-size: 11px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .dock-state.fail {
    color: var(--danger);
  }
  .dock-state.running {
    color: var(--accent-ink);
  }
  .rc-status {
    font-weight: 700;
    font-size: var(--text-xs);
  }
  .s-ok { color: var(--ok); }
  .s-redirect { color: #eab308; }
  .s-client { color: #f59e0b; }
  .s-server { color: var(--danger); }
  :global([data-theme="light"]) .s-redirect { color: #0369a1; }
  :global([data-theme="light"]) .s-client { color: #b45309; }
  .s-err { color: var(--danger); }
  .s-idle { color: var(--text-dim); }
  .dock-verdict {
    font-size: 11px;
    font-weight: var(--weight-semibold);
    padding: 1px 6px;
    border-radius: 4px;
  }
  .dock-verdict.pass {
    color: var(--ok);
    background: rgba(46, 196, 141, 0.1);
  }
  .dock-verdict.fail {
    color: var(--danger);
    background: rgba(240, 98, 110, 0.1);
  }
  .dock-metric {
    font-size: 11px;
    color: var(--text-faint);
    font-family: var(--mono);
  }
  .save-ex-bar {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 12px 8px;
    font-size: var(--text-xs);
    color: var(--text-dim);
    border-top: 1px dashed var(--divider);
  }
  .se-in {
    flex: 1;
    max-width: 360px;
  }
  .dock-body {
    display: grid;
    grid-template-columns: minmax(0, 1.1fr) minmax(0, 1fr);
    border-top: 1px solid var(--divider);
    max-height: 220px;
    min-height: 140px;
    height: 21vh;
  }
  .dock-pane {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border-right: 1px solid var(--divider);
  }
  .dock-pane.right {
    border-right: 0;
  }
  .sub-tabs {
    display: flex;
    align-items: center;
    height: 27px;
    padding: 0 8px;
    gap: 2px;
    background: var(--surface-1);
    border-bottom: 1px solid var(--divider);
    flex-shrink: 0;
  }
  .sub-tab {
    height: 100%;
    padding: 0 8px;
    border: 0;
    background: none;
    color: var(--text-dim);
    font-size: 11px;
    cursor: pointer;
  }
  .sub-tab.active {
    color: var(--accent-ink);
    font-weight: var(--weight-semibold);
    box-shadow: inset 0 -2px 0 var(--accent);
  }
  .dock-copy {
    margin-left: auto;
  }
  .dock-pane-body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 6px 8px;
  }
  .dock-pre {
    margin: 0;
    font-family: var(--mono);
    font-size: 11.5px;
    line-height: 1.55;
    white-space: pre-wrap;
    word-break: break-all;
    color: var(--text);
  }
  .dock-empty {
    padding: 16px 8px;
    text-align: center;
    color: var(--text-faint);
    font-size: 11px;
  }
  .hdr-list {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .hdr-row {
    display: flex;
    gap: 10px;
    font-size: 11px;
    line-height: 1.5;
  }
  .hk {
    color: var(--accent-ink);
    flex-shrink: 0;
    min-width: 110px;
  }
  .hv {
    color: var(--text);
    word-break: break-all;
  }
  .req-url {
    font-size: 11px;
    color: var(--accent-ink);
    margin-bottom: 6px;
    word-break: break-all;
  }
  .dock-res-row {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    padding: 4px 2px;
    font-size: 11px;
    color: var(--ok);
    border-bottom: 1px solid var(--divider);
  }
  .dock-res-row.bad {
    color: var(--danger);
  }
  .dr-kind {
    flex-shrink: 0;
    color: var(--text-dim);
    min-width: 44px;
  }
  .dr-main {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .dr-msg {
    color: var(--text);
    word-break: break-all;
    line-height: 1.45;
  }
  .dr-vals {
    font-size: 10.5px;
    color: var(--text-faint);
    word-break: break-all;
  }
  .rc-err {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    color: var(--danger);
    font-size: var(--text-xs);
    padding: 6px 4px;
  }
  .spin {
    display: inline-flex;
    animation: tc-spin 1s linear infinite;
  }
  @keyframes tc-spin {
    to { transform: rotate(360deg); }
  }

  @media (max-width: 1180px) {
    .tce-main {
      grid-template-columns: 248px minmax(0, 1fr);
    }
    .ed-tabs-hint {
      display: none;
    }
    .ex-head,
    .ex-row {
      grid-template-columns: 105px minmax(100px, 1.2fr) minmax(70px, 0.8fr) 80px 96px 24px 26px;
    }
  }
</style>
