<script lang="ts">
  import { untrack } from "svelte";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import { INTERFACE_STATUSES, applyParamsToUrl, methodSlug, uid } from "../format";
  import { renderMarkdown } from "../markdown";
  import type { ApiDesignParam, BodyField, KV, ResponseExample } from "../types";
  import { schemaFromSampleJson } from "../schemaTree";
  import { bindSchemaToModel, modelIdFromSchema, modelRefUri, unbindSchemaFromModel } from "../modelRef";
  import { exampleJson, schemaGenModeDef, type SchemaGenerateMode } from "../schemaExample";
  import { HEADER_PRESETS } from "../headerPresets";
  import Icon from "./Icon.svelte";
  import Select, { type SelectOption } from "./Select.svelte";
  import CodeEditor from "./CodeEditor.svelte";
  import SchemaTreeEditor from "./SchemaTreeEditor.svelte";
  import SchemaAutoGenModal from "./SchemaAutoGenModal.svelte";
  import MockValueInput from "./MockValueInput.svelte";

  const draft = $derived(app.draft!);

  type MainTab = "params" | "response" | "basic";
  let mainTab = $state<MainTab>("params");
  let paramSub = $state<"query" | "path" | "header" | "body">("query");

  let tagsText = $state("");
  let lastKey = "";
  $effect(() => {
    const key = app.activeTabKey ?? "";
    if (key !== lastKey) {
      lastKey = key;
      tagsText = draft.tags.join(", ");
    }
  });

  const previewHtml = $derived(draft.description.trim() ? renderMarkdown(draft.description) : "");
  const realIfaceId = $derived(app.activeTab?.kind === "interface" ? draft.interfaceId : "");

  const statusOptions = $derived<SelectOption[]>(
    INTERFACE_STATUSES.map((s) => ({ value: s.value, label: s.label, tone: statusTone(s.value) })),
  );

  function statusTone(v: string): string {
    switch (v) {
      case "released":
        return "s-ok";
      case "developing":
      case "testing":
        return "s-client";
      case "deprecated":
        return "s-server";
      case "design":
        return "s-redirect";
      default:
        return "s-idle";
    }
  }

  function onTagsInput(e: Event) {
    tagsText = (e.currentTarget as HTMLInputElement).value;
    const seen = new Set<string>();
    const next: string[] = [];
    for (const raw of tagsText.split(/[,，]/)) {
      const t = raw.trim();
      if (!t || seen.has(t)) continue;
      seen.add(t);
      next.push(t);
      if (next.length >= 20) break;
    }
    draft.tags = next;
  }

  // ===================== 请求参数设计 =====================
  const PARAM_TYPES = [
    { value: "string", label: "string" },
    { value: "integer", label: "integer" },
    { value: "number", label: "number" },
    { value: "boolean", label: "boolean" },
    { value: "array", label: "array" },
    { value: "object", label: "object" },
  ];

  const queryDesignCount = $derived(draft.designParams.query.filter((p) => p.key.trim()).length);
  const pathDesignCount = $derived(draft.designParams.path.filter((p) => p.key.trim()).length);
  const headerDesignCount = $derived(draft.designParams.headers.filter((p) => p.key.trim()).length);

  function blankParam(): ApiDesignParam {
    return { key: "", paramType: "string", required: false, example: "", description: "", enabled: true };
  }

  function listOf(kind: "query" | "header" | "path"): ApiDesignParam[] {
    return kind === "query" ? draft.designParams.query : kind === "path" ? draft.designParams.path : draft.designParams.headers;
  }

  function addParam(kind: "query" | "header" | "path") {
    listOf(kind).push(blankParam());
  }

  function removeParam(kind: "query" | "header" | "path", i: number) {
    listOf(kind).splice(i, 1);
  }

  function importFromRuntime(kind: "query" | "header") {
    const src: KV[] = kind === "query" ? draft.params : draft.headers;
    const target = listOf(kind);
    const existingByKey = new Map(target.filter((p) => p.key.trim()).map((p) => [p.key.trim().toLowerCase(), p]));
    const merged: ApiDesignParam[] = src
      .filter((kv) => kv.key.trim() !== "")
      .map((kv) => {
        const old = existingByKey.get(kv.key.trim().toLowerCase());
        return {
          key: kv.key,
          paramType: old?.paramType ?? "string",
          required: old?.required ?? false,
          example: kv.value,
          description: old?.description || kv.description || "",
          enabled: kv.enabled !== false,
        };
      });
    if (kind === "query") draft.designParams.query = merged;
    else draft.designParams.headers = merged;
    app.toast(`已从运行 ${kind === "query" ? "Params" : "Headers"} 导入 ${merged.length} 个参数到设计表`, "ok");
  }

  function syncDesignToRuntime(kind: "query" | "header") {
    const src = listOf(kind)
      .filter((p) => p.enabled && p.key.trim())
      .map((p) => ({ key: p.key.trim(), value: p.example, enabled: true, description: p.description }));
    if (kind === "query") {
      draft.params = src;
      draft.url = applyParamsToUrl(draft.url, src);
      app.toast(`已把 ${src.length} 个 Query 参数同步到「运行」标签（含示例值）`, "ok");
    } else {
      draft.headers = src;
      app.toast(`已把 ${src.length} 个请求头同步到「运行」标签`, "ok");
    }
  }

  function extractPathParamsFromUrl() {
    const u = draft.url || "";
    const found: string[] = [];
    const re = /(^|[^\\{])\{([A-Za-z_][\w.-]*)\}(?!\})/g;
    let m: RegExpExecArray | null;
    while ((m = re.exec(u)) !== null) {
      const name = m[2];
      if (!found.includes(name)) found.push(name);
    }
    const target = draft.designParams.path;
    for (const name of found) {
      if (!target.some((p) => p.key === name)) {
        target.push({ key: name, paramType: "string", required: true, example: "", description: "", enabled: true });
      }
    }
    app.toast(
      found.length > 0
        ? `已从 URL 识别 ${found.length} 个 {param} 路径参数（${found.map((x) => "{" + x + "}").join("、")}）`
        : "URL 中未找到 {param} 形式的路径参数（例如 /users/{id}），也可手动添加",
      found.length > 0 ? "ok" : "err",
    );
  }

  // ===================== Body 结构与设计 =====================
  const BODY_MODE_OPTIONS = [
    { value: "none", label: "none（无请求体）" },
    { value: "raw", label: "raw（JSON / 文本原始报文）" },
    { value: "urlencoded", label: "x-www-form-urlencoded" },
    { value: "formData", label: "multipart/form-data" },
  ];
  const RAW_LANG_OPTIONS = [
    { value: "json", label: "JSON（支持字段结构树设计）" },
    { value: "xml", label: "XML" },
    { value: "plain", label: "Text（纯文本）" },
    { value: "javascript", label: "JavaScript" },
    { value: "html", label: "HTML" },
  ];

  const modelSelectOptions = $derived([
    { value: "", label: "引用数据模型（联动更新）…" },
    ...app.dataModels.map((m) => ({ value: m.id, label: m.name })),
  ]);
  let modelPick = $state("");

  const bodyRefModelId = $derived(modelIdFromSchema(draft.designParams?.bodySchema));
  const bodyRefModel = $derived(app.dataModels.find((m) => m.id === bodyRefModelId) ?? null);

  async function onModelImportSchema(id: string) {
    const m = app.dataModels.find((x) => x.id === id);
    modelPick = "";
    if (!m) return;
    draft.designParams.bodySchema = bindSchemaToModel(m, draft.designParams.bodySchema);
    if (draft.bodyType === "none") draft.bodyType = "raw";
    if (draft.bodyType === "raw") draft.bodyRawLang = "json";
    if (!draft.body.trim() || draft.body.trim() === "{}") {
      try { draft.body = exampleJson(m.schemaJson || "{}"); } catch { /* ignore */ }
    }
    if (app.activeTab?.kind === "interface") {
      const ok = await app.saveDraft(false);
      if (ok) {
        app.toast(`已引用数据模型「${m.name}」并保存：修改模型后此处自动同步`, "ok");
        return;
      }
    }
    app.toast(`已引用模型「${m.name}」，点「保存」（Ctrl+S）后开启自动同步`, "ok");
  }

  function syncBodyFromModelNow() {
    if (!bodyRefModel) {
      app.toast("原数据模型已删除或不存在，可点「转为本地快照」保留当前字段", "err");
      return;
    }
    draft.designParams.bodySchema = bindSchemaToModel(bodyRefModel, draft.designParams.bodySchema);
    void app.saveDraft(false).then(() => app.toast(`已按模型「${bodyRefModel.name}」同步最新字段结构`, "ok"));
  }

  function unbindBodyModel() {
    draft.designParams.bodySchema = unbindSchemaFromModel(draft.designParams.bodySchema);
    void app.saveDraft(false).then(() => app.toast("已解除模型引用，当前字段已保留为本地独立快照", "ok"));
  }

  function bodySchemaOrSample(): string {
    if (draft.designParams.bodySchema.trim()) return draft.designParams.bodySchema;
    if (draft.body.trim()) {
      const r = schemaFromSampleJson(draft.body);
      if (!r.error && r.schema) {
        draft.designParams.bodySchema = r.schema;
        return r.schema;
      }
    }
    return '{ "type": "object", "properties": {} }';
  }

  function generateSchemaFromRuntimeBody() {
    if (!draft.body.trim()) {
      app.toast("当前运行 Body 为空，请先在 Body 标签填写一段示例 JSON，或用「从剪贴板示例生成」", "err");
      return;
    }
    const r = schemaFromSampleJson(draft.body);
    if (r.error || !r.schema) {
      app.toast("生成失败：" + (r.error || "未知错误"), "err");
      return;
    }
    draft.designParams.bodySchema = r.schema;
    app.toast("已根据当前运行 Body 自动生成字段类型结构（含示例值）", "ok");
  }

  let autoGenOpen = $state(false);
  let autoGenSchema = $state("");

  function openAutoGen() {
    try {
      const schemaText = bodySchemaOrSample();
      if (!draft.designParams.bodySchema.trim()) draft.designParams.bodySchema = schemaText;
      autoGenSchema = schemaText;
      autoGenOpen = true;
    } catch (e) {
      app.toast("读取字段结构失败：" + errorText(e), "err");
    }
  }

  function applyAutoGenerated(json: string, mode: SchemaGenerateMode) {
    draft.designParams.bodySchema = autoGenSchema || draft.designParams.bodySchema;
    draft.bodyType = "raw";
    draft.bodyRawLang = "json";
    draft.body = json;
    autoGenOpen = false;
    const label = schemaGenModeDef(mode).short;
    app.toast(`已按「${label}」自动生成并填入「运行 Body」，可直接发送调试`, "ok");
  }

  function addBodyField() {
    const bf: BodyField = { key: "", value: "", kind: "text", files: [], enabled: true };
    draft.bodyFields.push(bf);
  }

  // ===================== 返回响应（参考响应 + 数据结构） =====================
  interface ExRow {
    key: string;
    id: string;
    name: string;
    statusCode: number;
    contentType: string;
    body: string;
    schemaJson: string;
    /** 引用的公共响应 ID（非空时状态码 / 报文只读并随公共响应同步） */
    commonRef: string;
    dirty: boolean;
    saving: boolean;
  }

  let examples = $state<ExRow[]>([]);
  let exLoading = $state(false);
  let activeExKey = $state("");
  let loadedExIface = "";
  let exModelPick = $state("");
  let exCommonPick = $state("");

  const activeExample = $derived(examples.find((e) => e.key === activeExKey) ?? examples[0] ?? null);

  const exModelOptions = $derived(app.dataModels.map((m) => ({ value: m.id, label: m.name, hint: "引用绑定" })));
  const exRefModelId = $derived(activeExample ? modelIdFromSchema(activeExample.schemaJson) : "");
  const exRefModel = $derived(app.dataModels.find((m) => m.id === exRefModelId) ?? null);
  const exRefCommon = $derived(
    activeExample?.commonRef ? (app.commonResponses.find((r) => r.id === activeExample.commonRef) ?? null) : null,
  );

  // 数据模型保存级联后：若当前参考响应无未保存本地修改则重新拉取最新内容
  let lastCascadeVer = 0;
  $effect(() => {
    const ver = app.modelCascadeVersion;
    const id = realIfaceId;
    if (ver !== lastCascadeVer) {
      lastCascadeVer = ver;
      if (id && loadedExIface === id && !untrack(() => examples.some((e) => e.dirty))) {
        void loadExamples(id);
      }
    }
  });

  // 公共响应 / 模型列表刷新后：若当前参考响应无未保存本地修改则重新拉取级联后的内容
  let lastDocsVer = 0;
  $effect(() => {
    const ver = app.docsVersion;
    const id = realIfaceId;
    if (ver !== lastDocsVer) {
      lastDocsVer = ver;
      if (id && loadedExIface === id && !untrack(() => examples.some((e) => e.dirty))) {
        void loadExamples(id);
      }
    }
  });

  // 从模型 Tab 点击「引用位置」跳转：定位到请求 Body 或对应参考响应
  $effect(() => {
    const f = app.designFocusSection;
    if (!f || f.interfaceId !== realIfaceId) return;
    if (f.section === "requestBody") {
      mainTab = "params";
      paramSub = "body";
    } else {
      mainTab = "response";
      if (f.exampleId) {
        const row = examples.find((e) => e.id === f.exampleId);
        if (row) activeExKey = row.key;
      }
    }
  });
  const exCommonOptions = $derived(app.commonResponses.map((r) => ({ value: r.id, label: r.name, hint: String(r.statusCode) })));
  const CT_OPTIONS = [
    { value: "application/json", label: "application/json" },
    { value: "application/xml", label: "application/xml" },
    { value: "text/plain", label: "text/plain" },
    { value: "text/html", label: "text/html" },
  ];

  $effect(() => {
    const id = realIfaceId;
    if (id === loadedExIface) return;
    loadedExIface = id;
    examples = [];
    activeExKey = "";
    if (!id) return;
    untrack(() => {
      void loadExamples(id);
    });
  });

  function toExRow(e: ResponseExample): ExRow {
    return {
      key: e.id || uid(),
      id: e.id,
      name: e.name ?? "",
      statusCode: e.statusCode ?? 200,
      contentType: e.contentType ?? "application/json",
      body: e.body ?? "",
      schemaJson: e.schemaJson ?? "",
      commonRef: e.commonRef ?? "",
      dirty: false,
      saving: false,
    };
  }

  async function loadExamples(id: string) {
    exLoading = true;
    try {
      const list = await api.listResponseExamples(id);
      if (loadedExIface !== id) return;
      examples = (list ?? []).map(toExRow);
      activeExKey = examples[0]?.key ?? "";
    } catch (e) {
      if (loadedExIface === id) app.toast("加载参考响应失败：" + errorText(e), "err");
    } finally {
      if (loadedExIface === id) exLoading = false;
    }
  }

  function addReferenceExample(presetName?: string, code = 200) {
    const name = presetName || (code === 200 ? "成功响应" : `示例 ${examples.length + 1}`);
    const defaultBody = code === 200 ? '{\n  "code": 200,\n  "msg": "success",\n  "data": {}\n}' : '{\n  "code": ' + code + ',\n  "msg": "参数错误"\n}';
    const inferred = schemaFromSampleJson(defaultBody);
    const row: ExRow = {
      key: "new-" + uid(),
      id: "",
      name,
      statusCode: code,
      contentType: "application/json",
      body: defaultBody,
      schemaJson: inferred.schema || '{ "type": "object", "properties": {} }',
      commonRef: "",
      dirty: true,
      saving: false,
    };
    examples = [...examples, row];
    activeExKey = row.key;
  }

  async function saveExampleRow(row: ExRow, showToast = true): Promise<boolean> {
    if (!realIfaceId) {
      app.toast("当前为快捷请求，保存为接口后即可持久化参考响应", "err");
      return false;
    }
    if (!row.name.trim()) {
      app.toast("参考响应名称不能为空", "err");
      return false;
    }
    if (row.saving) return false;
    row.saving = true;
    try {
      const payload: ResponseExample = {
        id: row.id,
        projectId: app.activeProjectId ?? draft.projectId,
        interfaceId: realIfaceId,
        name: row.name.trim(),
        statusCode: Number(row.statusCode) || 200,
        contentType: row.contentType || "application/json",
        body: row.body,
        schemaJson: row.schemaJson,
        commonRef: row.commonRef || "",
        createdAt: 0,
        updatedAt: 0,
      };
      const saved = await api.saveResponseExample(payload);
      row.id = saved.id;
      row.key = saved.id || row.key;
      activeExKey = row.key;
      row.name = saved.name;
      row.statusCode = saved.statusCode;
      row.contentType = saved.contentType;
      row.body = saved.body;
      row.schemaJson = saved.schemaJson ?? row.schemaJson;
      row.commonRef = saved.commonRef ?? row.commonRef;
      row.dirty = false;
      if (showToast) app.toast("参考响应已保存（「文档」页同步可见）", "ok");
      return true;
    } catch (e) {
      app.toast("保存参考响应失败：" + errorText(e), "err");
      return false;
    } finally {
      row.saving = false;
    }
  }

  async function saveAllResponses(showToast = true) {
    for (const row of examples) {
      if (row.dirty) {
        const ok = await saveExampleRow(row, false);
        if (!ok) return false;
      }
    }
    if (showToast) app.toast("全部参考响应已保存", "ok");
    return true;
  }

  async function deleteExampleRow(row: ExRow) {
    if (row.id) {
      try {
        await api.deleteResponseExample(row.id);
      } catch (e) {
        app.toast("删除失败：" + errorText(e), "err");
        return;
      }
    }
    examples = examples.filter((x) => x !== row);
    activeExKey = examples[0]?.key ?? "";
    app.toast("已删除该参考响应", "ok");
  }

  function exImportModel(row: ExRow, id: string) {
    exModelPick = "";
    const m = app.dataModels.find((x) => x.id === id);
    if (!m) return;
    try {
      row.schemaJson = bindSchemaToModel(m, row.schemaJson);
      row.body = exampleJson(m.schemaJson || "{}");
    } catch {
      app.toast("该数据模型的 Schema 不是合法 JSON", "err");
      return;
    }
    row.contentType = "application/json";
    if (!row.name.trim()) row.name = m.name;
    row.dirty = true;
    void saveExampleRow(row, false).then((ok) => {
      app.toast(
        ok
          ? `已绑定模型「${m.name}」到参考响应：模型修改后自动同步字段与示例`
          : `已按数据模型「${m.name}」生成结构，点「保存此响应」后开始自动同步`,
        ok ? "ok" : "err",
      );
    });
  }

  function unbindExModel(row: ExRow) {
    row.schemaJson = unbindSchemaFromModel(row.schemaJson);
    void saveExampleRow(row, false).then(() => app.toast("已解除参考响应的模型引用，字段保留为本地快照", "ok"));
  }

  function exImportCommon(row: ExRow, id: string) {
    exCommonPick = "";
    const r = app.commonResponses.find((x) => x.id === id);
    if (!r) return;
    // 绑定引用：状态码 / Content-Type / 报文由公共响应统一维护，保存公共响应后自动同步到此参考响应
    row.commonRef = r.id;
    if (!row.name.trim() || /^示例/.test(row.name.trim())) row.name = r.name;
    row.statusCode = r.statusCode;
    row.contentType = r.contentType;
    row.body = r.body;
    const inf = schemaFromSampleJson(r.body);
    if (!inf.error && inf.schema) row.schemaJson = inf.schema;
    row.dirty = true;
    void saveExampleRow(row, false).then((ok) => {
      app.toast(
        ok
          ? `已引用公共响应「${r.name}」：状态码 / 报文随公共响应自动同步`
          : "已关联公共响应，点「保存此响应」后开始自动同步",
        ok ? "ok" : "err",
      );
    });
  }

  function unbindExCommon(row: ExRow) {
    row.commonRef = "";
    row.dirty = true;
    void saveExampleRow(row, false).then((ok) => {
      if (ok) app.toast("已解除公共响应引用，当前报文保留为本地快照", "ok");
    });
  }

  function exFromRuntimeResponse(row: ExRow) {
    const resp = app.response;
    if (!resp) {
      app.toast("当前还没有已执行的真实响应，请先在「运行」页发送一次请求", "err");
      return;
    }
    row.statusCode = resp.status;
    row.contentType = resp.contentType || "application/json";
    row.body = resp.bodyPreview;
    if (!row.name.trim() || row.name.startsWith("示例")) row.name = `HTTP ${resp.status} 实际响应`;
    const inf = schemaFromSampleJson(resp.bodyPreview);
    if (!inf.error && inf.schema) row.schemaJson = inf.schema;
    row.dirty = true;
    app.toast(`已从真实响应（HTTP ${resp.status}）抓取示例报文并生成字段结构`, "ok");
  }

  function exInferSchema(row: ExRow) {
    const r = schemaFromSampleJson(row.body);
    if (r.error || !r.schema) {
      app.toast("由示例生成结构失败：" + (r.error || "JSON 无效"), "err");
      return;
    }
    row.schemaJson = r.schema;
    row.dirty = true;
    app.toast("已根据左侧示例报文生成字段结构树", "ok");
  }

  function exSchemaToBody(row: ExRow) {
    try {
      row.body = exampleJson(row.schemaJson || "{}");
      row.dirty = true;
      app.toast("已按字段结构生成示例报文", "ok");
    } catch (e) {
      app.toast("生成失败：" + errorText(e), "err");
    }
  }

  function formatRowBody(row: ExRow) {
    try {
      row.body = JSON.stringify(JSON.parse(row.body || "{}"), null, 2);
      row.dirty = true;
    } catch {
      app.toast("当前报文不是合法 JSON，无法格式化", "err");
    }
  }

  async function saveEverything() {
    await app.saveDraft(true);
    if (examples.some((e) => e.dirty)) await saveAllResponses(false);
  }
</script>

<section class="design">
  <div class="bar">
    <span class={["method-tag", methodSlug(draft.method)]}>{draft.method}</span>
    <span class="bar-title">设计 · 接口定义与参考响应</span>
    <span class={["state-txt", { dirty: app.dirty }]}>{app.dirty ? "未保存" : "已保存"}</span>
    <span class="grow"></span>
    <button class="btn btn-ghost btn-sm" onclick={() => app.setView("doc")}>
      <Icon name="doc" size={13} /> 查看文档
    </button>
    <button class="btn btn-primary btn-sm" onclick={() => void saveEverything()} aria-label="保存接口设计">
      <Icon name="save" size={13} /> 保存
    </button>
  </div>

  <div class="design-tabs" role="tablist">
    <button type="button" role="tab" aria-selected={mainTab === "params"} class={{ active: mainTab === "params" }} onclick={() => (mainTab = "params")}>
      请求参数 {#if queryDesignCount + pathDesignCount + headerDesignCount > 0}<span class="pill">{queryDesignCount + pathDesignCount + headerDesignCount}</span>{/if}
    </button>
    <button type="button" role="tab" aria-selected={mainTab === "response"} class={{ active: mainTab === "response" }} onclick={() => (mainTab = "response")}>
      返回响应 {#if examples.length > 0}<span class="pill">{examples.length}</span>{/if}
    </button>
    <button type="button" role="tab" aria-selected={mainTab === "basic"} class={{ active: mainTab === "basic" }} onclick={() => (mainTab = "basic")}>
      基础与说明
    </button>
    <span class="tab-tip">
      {#if mainTab === "params"}定义参数名称、类型、必填、示例值与说明，可一键同步到「运行」调试
      {:else if mainTab === "response"}定义成功 / 失败等多组参考响应及字段数据结构，与「文档」页实时共享
      {:else}维护接口名称、状态、负责人、标签与 Markdown 说明{/if}
    </span>
  </div>

  {#if mainTab === "params"}
    <div class="dt-scroll">
      <div class="sub-bar">
        <div class="sub-seg">
          <button type="button" class={{ active: paramSub === "query" }} onclick={() => (paramSub = "query")}>Query 参数 ({queryDesignCount})</button>
          <button type="button" class={{ active: paramSub === "path" }} onclick={() => (paramSub = "path")}>Path 参数 ({pathDesignCount})</button>
          <button type="button" class={{ active: paramSub === "header" }} onclick={() => (paramSub = "header")}>Header 参数 ({headerDesignCount})</button>
          <button type="button" class={{ active: paramSub === "body" }} onclick={() => (paramSub = "body")}>Body 结构</button>
        </div>
        <span class="sp"></span>
        {#if paramSub === "query"}
          <button type="button" class="btn btn-ghost btn-sm" onclick={() => importFromRuntime("query")}>从运行 Params 导入</button>
          <button type="button" class="btn btn-subtle btn-sm" onclick={() => syncDesignToRuntime("query")} disabled={queryDesignCount === 0}>
            同步到运行 Params
          </button>
          <button type="button" class="btn btn-primary btn-sm" onclick={() => addParam("query")}><Icon name="plus" size={12} /> 添加参数</button>
        {:else if paramSub === "path"}
          <button type="button" class="btn btn-subtle btn-sm" onclick={extractPathParamsFromUrl} title={"从当前 URL 中的 {param} 占位符自动提取参数名"}>
            <Icon name="wand" size={12} /> 从 URL 提取 {"{param}"}
          </button>
          <button type="button" class="btn btn-primary btn-sm" onclick={() => addParam("path")}><Icon name="plus" size={12} /> 添加路径参数</button>
        {:else if paramSub === "header"}
          <button type="button" class="btn btn-ghost btn-sm" onclick={() => importFromRuntime("header")}>从运行 Headers 导入</button>
          <button type="button" class="btn btn-subtle btn-sm" onclick={() => syncDesignToRuntime("header")} disabled={headerDesignCount === 0}>
            同步到运行 Headers
          </button>
          <button type="button" class="btn btn-primary btn-sm" onclick={() => addParam("header")}><Icon name="plus" size={12} /> 添加请求头</button>
        {/if}
      </div>

      {#if paramSub === "query" || paramSub === "header"}
        {@render paramGrid(listOf(paramSub), paramSub)}
      {:else if paramSub === "path"}
        <div class="hint-box">
          提示：Path 参数对应 URL 中的 <code>{"{id}"}</code> 占位符（例如 <code>{"/api/vehicle/{creditId}"}</code>）。点击「从 URL 提取」自动识别参数名。
        </div>
        {@render paramGrid(listOf("path"), "path")}
      {:else}
        <div class="card body-card">
          <div class="body-mode-bar">
            <span class="lbl-sm">请求体类型</span>
            <Select
              value={draft.bodyType}
              options={BODY_MODE_OPTIONS}
              width="270px"
              size="sm"
              searchable={false}
              ariaLabel="请求体类型"
              onchange={(v) => {
                draft.bodyType = v;
                if (v === "raw" && !draft.bodyRawLang) draft.bodyRawLang = "json";
              }}
            />
            {#if draft.bodyType === "raw"}
              <Select
                value={draft.bodyRawLang || "json"}
                options={RAW_LANG_OPTIONS}
                width="240px"
                size="sm"
                searchable={false}
                ariaLabel="Raw 子格式"
                onchange={(v) => (draft.bodyRawLang = v)}
              />
            {/if}
          </div>

          {#if draft.bodyType === "none"}
            <div class="body-empty">
              <p>当前接口无请求体</p>
              <div class="be-btns">
                <button type="button" class="btn btn-primary btn-sm" onclick={() => { draft.bodyType = "raw"; draft.bodyRawLang = "json"; }}>
                  设计 JSON 字段结构
                </button>
                <button type="button" class="btn btn-subtle btn-sm" onclick={() => (draft.bodyType = "urlencoded")}>设计表单字段</button>
              </div>
            </div>
          {:else if draft.bodyType === "raw" && (draft.bodyRawLang || "json") === "json"}
            <div class="json-schema-tools">
              <Select
                value={modelPick}
                options={modelSelectOptions}
                onchange={(v) => void onModelImportSchema(v)}
                width="220px"
                size="sm"
                searchable={true}
                placeholder="引用数据模型（联动更新）…"
                ariaLabel="引用数据模型"
              />
              <button type="button" class="btn btn-subtle btn-sm" onclick={generateSchemaFromRuntimeBody} title="把「运行 Body」中的 JSON 示例自动反推成字段类型树（生成后为本地结构）">
                由运行 Body 生成结构
              </button>
              <button type="button" class="btn btn-subtle btn-sm" onclick={openAutoGen} title="选择生成策略（优先示例值 / 优先默认值 / Mock 随机值 / 仅字段名），根据字段结构自动生成报文并写入「运行 Body」" data-testid="design-auto-gen-btn">
                <Icon name="wand" size={12} /> 自动生成填入运行 Body
              </button>
              <span class="grow"></span>
              <button type="button" class="btn btn-ghost btn-sm" onclick={() => app.setView("run")}>去运行调试 →</button>
            </div>
            {#if bodyRefModelId}
              <div class={["mref-banner", { missing: !bodyRefModel }]} data-testid="body-model-ref-banner">
                <Icon name="link" size={13} />
                <span class="mrb-txt">
                  {#if bodyRefModel}
                    已引用模型：<strong>{bodyRefModel.name}</strong>
                  {:else}
                    引用的模型已被删除，字段已保留为本地快照
                  {/if}
                </span>
                {#if bodyRefModel}<code class="mrb-uri mono" title="引用地址（OpenAPI $ref）">{modelRefUri(bodyRefModel.name)}</code>{/if}
                <span class="grow"></span>
                {#if bodyRefModel}
                  <button type="button" class="btn btn-ghost btn-sm" onclick={() => app.openModelTab(bodyRefModel)} title="在新 Tab 中打开并编辑该数据模型">
                    <Icon name="edit" size={12} /> 编辑模型
                  </button>
                  <button type="button" class="btn btn-ghost btn-sm" onclick={syncBodyFromModelNow} title="立即拉取模型最新字段覆盖当前结构">
                    <Icon name="refresh" size={12} /> 立即同步
                  </button>
                {/if}
                <button type="button" class="btn btn-subtle btn-sm" onclick={unbindBodyModel} data-testid="unbind-body-model-btn" title="解除模型联动，当前字段保留为可自由编辑的本地结构">
                  转为本地快照
                </button>
              </div>
            {/if}
            <SchemaTreeEditor
              value={draft.designParams.bodySchema}
              onChange={(v) => (draft.designParams.bodySchema = v)}
              height="360px"
              readonly={!!bodyRefModel}
            />
            <p class="foot-note">
              {#if bodyRefModel}
                当前字段结构引用自数据模型（只读保护，防止单边改动失步）。在模型 Tab 的 Mock / 示例列可输入固定值或点右侧箭头选择 UUID、数值、邮箱、地址等动态变量；保存模型后自动同步到这里，「自动生成填入运行 Body」会按所选策略解析动态变量。
              {:else}
                从上方「引用数据模型」可绑定联动结构（模型改则接口自动改）；也可本地编辑，点「保存」或 Ctrl+S 写入接口资产。示例值列支持直接输入固定值，或点击右侧箭头插入 UUID、数值、邮箱、地址等动态变量；「自动生成填入运行 Body」可按示例值 / 默认值 / Mock 随机值 / 仅字段名生成报文。
              {/if}
            </p>
          {:else if draft.bodyType === "urlencoded" || draft.bodyType === "formData"}
            <div class="form-fields-head">
              <span>表单字段定义（直接关联运行视图中的 {draft.bodyType === "formData" ? "form-data" : "urlencoded"} 字段）</span>
              <button type="button" class="btn btn-subtle btn-sm" onclick={addBodyField}><Icon name="plus" size={11} /> 添加字段</button>
            </div>
            <div class="f-grid fh2">
              <span>字段名</span><span>字段类型</span><span>示例 / 默认值</span><span class="c">启用</span><span class="c">操作</span>
            </div>
            {#each draft.bodyFields as bf, i (i)}
              <div class="f-grid frow">
                <input class="input input-sm mono" bind:value={bf.key} placeholder="参数名" aria-label="表单字段名" />
                <Select value={bf.kind === "file" ? "file" : "text"} options={[{ value: "text", label: "文本 text" }, { value: "file", label: "文件 file" }]} width="100%" size="sm" searchable={false} ariaLabel="表单字段类型" onchange={(v) => (bf.kind = v)} />
                <MockValueInput
                  value={bf.value}
                  onChange={(v) => (bf.value = v)}
                  disabled={bf.kind === "file"}
                  inputClass="input input-sm mono"
                  placeholder={bf.kind === "file" ? "在运行页选择本地文件" : "示例值 / 动态变量"}
                  ariaLabel="表单示例值"
                />
                <span class="c"><input type="checkbox" bind:checked={bf.enabled} aria-label="启用字段" /></span>
                <span class="c"><button type="button" class="icon-btn sm danger" onclick={() => draft.bodyFields.splice(i, 1)} title="删除字段" aria-label="删除表单字段"><Icon name="trash" size={12} /></button></span>
              </div>
            {/each}
          {:else}
            <p class="plain-tip">当前为非 JSON 的 Raw 格式，直接编辑示例文本（可在「运行」页按 {"{{变量}}"} 替换后调试）：</p>
            <div class="raw-sample-box">
              <CodeEditor lang={draft.bodyRawLang === "xml" ? "xml" : draft.bodyRawLang === "javascript" ? "javascript" : "text"} value={draft.body} onChange={(v) => (draft.body = v)} />
            </div>
          {/if}
        </div>
      {/if}
    </div>
  {:else if mainTab === "response"}
    <div class="resp-layout">
      <aside class="ex-side">
        <div class="ex-side-head">
          <span>参考响应列表</span>
          <button type="button" class="icon-btn sm" onclick={() => addReferenceExample()} title="新增参考响应" aria-label="新增参考响应">
            <Icon name="plus" size={14} />
          </button>
        </div>
        <div class="ex-side-list">
          {#each examples as ex (ex.key)}
            <button
              type="button"
              class={["ex-item", { active: activeExample && activeExample.key === ex.key }]}
              onclick={() => (activeExKey = ex.key)}
            >
              <span class={["ex-code mono", ex.statusCode < 300 ? "c-ok" : ex.statusCode < 500 ? "c-warn" : "c-err"]}>{ex.statusCode}</span>
              <span class="ex-name">{ex.name || "未命名"}</span>
              {#if ex.dirty}<span class="ex-dot" title="有未保存修改"></span>{/if}
            </button>
          {/each}
          {#if examples.length === 0}
            <p class="ex-empty">{exLoading ? "加载中…" : "还没有参考响应"}</p>
          {/if}
        </div>
        <div class="ex-side-foot">
          <button type="button" class="btn btn-subtle btn-sm w-full" onclick={() => addReferenceExample()}>
            <Icon name="plus" size={12} /> 新增参考响应
          </button>
          <div class="preset-row">
            <button type="button" class="mini-link-btn" onclick={() => addReferenceExample("成功", 200)}>+200 成功</button>
            <button type="button" class="mini-link-btn" onclick={() => addReferenceExample("参数错误", 400)}>+400 参数错</button>
            <button type="button" class="mini-link-btn" onclick={() => addReferenceExample("服务异常", 500)}>+500 异常</button>
          </div>
        </div>
      </aside>

      <section class="ex-main">
        {#if !realIfaceId}
          <div class="ex-guide-box">
            <p>参考响应归属于接口资产，请先将当前请求保存为接口。</p>
          </div>
        {:else if activeExample}
          <div class="ex-meta-bar">
            <input class="input input-sm ex-name-in" bind:value={activeExample.name} oninput={() => (activeExample.dirty = true)} placeholder="响应名称，如：成功 / 授信拒绝" aria-label="参考响应名称" />
            <input class="input input-sm mono ex-code-in" type="number" value={activeExample.statusCode} disabled={!!activeExample.commonRef} oninput={(e) => { activeExample.statusCode = Number(e.currentTarget.value) || 200; activeExample.dirty = true; }} aria-label="HTTP 状态码" title={activeExample.commonRef ? "由引用的公共响应维护状态码" : "HTTP 状态码"} />
            <Select value={activeExample.contentType} options={CT_OPTIONS} onchange={(v) => { activeExample.contentType = v; activeExample.dirty = true; }} width="170px" size="sm" searchable={false} disabled={!!activeExample.commonRef} ariaLabel="响应 Content-Type" />
            <button type="button" class={["btn btn-primary btn-sm", { "btn-ghost": !activeExample.dirty }]} onclick={() => void saveExampleRow(activeExample)} disabled={activeExample.saving || !activeExample.dirty}>
              <Icon name="save" size={12} /> {activeExample.dirty ? "保存此响应" : "已保存"}
            </button>
            <button type="button" class="btn btn-ghost btn-sm" onclick={() => void saveAllResponses()} disabled={!examples.some((e) => e.dirty)} title="保存全部未落库的参考响应">保存全部</button>
            <button type="button" class="icon-btn sm danger" onclick={() => void deleteExampleRow(activeExample)} title="删除该参考响应" aria-label="删除该参考响应">
              <Icon name="trash" size={14} />
            </button>
          </div>
          <div class="ex-import-bar">
            <Select value={exModelPick} options={exModelOptions} onchange={(v) => exImportModel(activeExample, v)} width="175px" size="sm" searchable={false} placeholder="引用数据模型…" ariaLabel="引用数据模型生成参考响应" />
            <Select value={exCommonPick} options={exCommonOptions} onchange={(v) => exImportCommon(activeExample, v)} width="170px" size="sm" searchable={false} placeholder="引用公共响应…" ariaLabel="引用公共响应" />
            <button type="button" class="btn btn-subtle btn-sm" onclick={() => exFromRuntimeResponse(activeExample)} disabled={!app.response} title="把当前「运行」页刚拿到的真实响应状态码、Content-Type 和响应报文抓取为参考响应">
              <Icon name="download" size={12} /> 从真实响应抓取
            </button>
            <span class="sp"></span>
            {#if exRefModelId}
              <span class="ex-ref-chip" title={exRefModel ? `已绑定引用模型「${exRefModel.name}」，模型保存后自动同步此参考响应` : "引用的模型已删除，当前为本地快照"}>
                <Icon name="link" size={11} /> {exRefModel ? `引用：${exRefModel.name}` : "模型已删除"}
              </span>
              {#if exRefModel}
                <button type="button" class="btn btn-ghost btn-sm" onclick={() => app.openModelTab(exRefModel)}>编辑模型</button>
              {/if}
              <button type="button" class="btn btn-ghost btn-sm" onclick={() => unbindExModel(activeExample)}>解除引用</button>
            {/if}
            {#if activeExample.commonRef}
              <span
                class="ex-ref-chip"
                title={exRefCommon
                  ? `已引用公共响应「${exRefCommon.name}」：状态码 / Content-Type / 报文由公共响应统一维护，保存公共响应后自动同步到此参考响应`
                  : "引用的公共响应已删除，当前为本地快照"}
              >
                <Icon name="link" size={11} /> {exRefCommon ? `公共响应：${exRefCommon.name}` : "公共响应已删除"}
              </span>
              {#if exRefCommon}
                <button type="button" class="btn btn-ghost btn-sm" onclick={() => app.setModule("models")}>编辑公共响应</button>
              {/if}
              <button type="button" class="btn btn-ghost btn-sm" onclick={() => unbindExCommon(activeExample)}>解除引用</button>
            {/if}
            {#if activeExample.dirty}<span class="ex-dirty-hint">有修改未保存</span>{/if}
          </div>

          <div class="ex-panes">
            <div class="ex-pane">
              <div class="ep-head">
                <span class="ep-title">参考响应示例报文{activeExample.commonRef ? "（由公共响应维护 · 只读）" : ""}</span>
                {#if !activeExample.commonRef}
                  <button type="button" class="btn btn-ghost btn-sm" onclick={() => formatRowBody(activeExample)}><Icon name="wand" size={11} /> 美化 JSON</button>
                {/if}
              </div>
              <div class="ep-body">
                {#if activeExample.commonRef}
                  <pre class="ex-ro-body mono selectable">{activeExample.body}</pre>
                {:else}
                  <CodeEditor
                    lang={activeExample.contentType.includes("json") ? "json" : activeExample.contentType.includes("xml") ? "xml" : "text"}
                    value={activeExample.body}
                    onChange={(v) => { activeExample.body = v; activeExample.dirty = true; }}
                  />
                {/if}
              </div>
            </div>
            <div class="ex-pane">
              <div class="ep-head">
                <span class="ep-title">数据结构（字段类型定义）</span>
                <div class="ep-acts">
                  <button type="button" class="btn btn-ghost btn-sm" onclick={() => exInferSchema(activeExample)} title="从左侧示例 JSON 自动推断字段类型与示例值">由报文生成结构</button>
                  <button type="button" class="btn btn-subtle btn-sm" onclick={() => exSchemaToBody(activeExample)} title="按右侧字段结构生成示例 JSON 填入左侧报文">由结构生成报文</button>
                </div>
              </div>
              <div class="ep-body ste-host">
                <SchemaTreeEditor
                  value={activeExample.schemaJson}
                  onChange={(v) => { activeExample.schemaJson = v; activeExample.dirty = true; }}
                  height="100%"
                  readonly={!!exRefModel || !!activeExample.commonRef}
                />
              </div>
            </div>
          </div>
        {/if}
      </section>
    </div>
  {:else}
    <div class="dt-scroll">
      <div class="card">
        <div class="section-title card-title"><Icon name="edit" size={13} /> 基础信息</div>
        <div class="form-grid">
          <label class="lbl" for="d-name">接口名称</label>
          <div class="ctl"><input id="d-name" class="input" bind:value={draft.name} maxlength="80" placeholder="接口名称" /></div>
          <label class="lbl" for="d-status">状态</label>
          <div class="ctl">
            <Select value={draft.status} options={statusOptions} onchange={(v) => (draft.status = v)} width="240px" id="d-status" ariaLabel="接口状态" />
          </div>
          <label class="lbl" for="d-tags">标签</label>
          <div class="ctl">
            <input id="d-tags" class="input" value={tagsText} oninput={onTagsInput} onblur={() => (tagsText = draft.tags.join(", "))} placeholder="用逗号分隔，最多 20 个" spellcheck="false" />
          </div>
          <label class="lbl" for="d-owner">负责人</label>
          <div class="ctl"><input id="d-owner" class="input" bind:value={draft.owner} maxlength="80" placeholder="负责人或团队" /></div>
          <label class="lbl" for="d-url">请求地址</label>
          <div class="ctl">
            <input id="d-url" class="input mono" value={draft.url} oninput={(e) => (draft.url = e.currentTarget.value)} placeholder={"/api/xxx（自动带前置 baseUrl）或完整 http(s):// 地址"} spellcheck="false" />
            <p class="hint">支持以 <code>/</code> 开头的相对路径（自动拼接环境前置 <code>{"{{baseUrl}}"}</code>）或完整 <code>http(s)://</code> 地址，支持 <code>{"{{变量}}"}</code> 占位符。</p>
          </div>
        </div>
      </div>

      <div class="card">
        <div class="section-title card-title"><Icon name="doc" size={13} /> 说明文档（Markdown）</div>
        <div class="md-edit">
          <textarea
            id="d-desc"
            class="input desc-area mono"
            bind:value={draft.description}
            placeholder={"支持 Markdown：\n# 标题\n- 业务背景\n**字段规则**"}
            spellcheck="false"
          ></textarea>
          <div class="md-preview">
            <div class="md-preview-label">实时预览</div>
            {#if previewHtml}
              <article class="md">{@html previewHtml}</article>
            {:else}
              <p class="hint">预览将显示在这里…</p>
            {/if}
          </div>
        </div>
      </div>
    </div>
  {/if}
</section>

{#if autoGenOpen}
  <SchemaAutoGenModal schemaText={autoGenSchema} onClose={() => (autoGenOpen = false)} onApply={applyAutoGenerated} />
{/if}

{#snippet paramGrid(list: ApiDesignParam[], kind: "query" | "header" | "path")}
  <div class="p-grid-wrap">
    <datalist id="design-header-keys">
      {#each HEADER_PRESETS as hp (hp.key)}
        <option value={hp.key}></option>
      {/each}
    </datalist>
    {#if list.length === 0}
      <div class="empty-p-box">
        <p>{kind === "query" ? "尚未定义 Query 参数" : kind === "header" ? "尚未定义 Header 参数" : "尚未定义 Path 参数"}</p>
        <span>{kind === "path" ? "可从 URL 的 {param} 自动提取，也可手动添加" : "点击右上「添加参数」逐行设计类型与必填约束，或从运行页现有参数导入"}</span>
      </div>
    {:else}
      <div class="p-table">
        <div class="p-tr p-head">
          <span>参数名</span>
          <span>类型</span>
          <span class="c">必填</span>
          <span>示例值</span>
          <span>参数说明</span>
          <span class="c">启用 / 删除</span>
        </div>
        {#each list as p, i (i)}
          <div class={["p-tr", { off: !p.enabled }]}>
            <input
              class="input input-sm mono"
              bind:value={p.key}
              placeholder={kind === "header" ? "Header 名称" : "参数名"}
              list={kind === "header" ? "design-header-keys" : undefined}
              spellcheck="false"
              aria-label="参数名"
            />
            <Select
              value={p.paramType}
              options={PARAM_TYPES}
              onchange={(v) => (p.paramType = v)}
              width="100%"
              size="sm"
              searchable={false}
              ariaLabel="参数类型"
            />
            <span class="c"><input type="checkbox" bind:checked={p.required} aria-label="参数必填" title="是否必填" /></span>
            <MockValueInput
              value={p.example}
              onChange={(v) => (p.example = v)}
              inputClass="input input-sm mono"
              placeholder="示例值或动态变量"
              ariaLabel="示例值"
            />
            <input class="input input-sm" bind:value={p.description} placeholder="参数用途说明…" spellcheck="false" aria-label="参数说明" />
            <span class="c ops-c">
              <input type="checkbox" bind:checked={p.enabled} aria-label="启用参数" title="启用该参数" />
              <button type="button" class="icon-btn sm danger" onclick={() => removeParam(kind, i)} title="删除该参数" aria-label="删除参数">
                <Icon name="trash" size={12} />
              </button>
            </span>
          </div>
        {/each}
      </div>
    {/if}
  </div>
{/snippet}

<style>
  .design {
    flex: 1;
    min-height: 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    background: var(--panel);
  }
  .bar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 16px 7px;
  }
  .method-tag {
    font-family: var(--mono);
    font-size: 12px;
    font-weight: 700;
  }
  .bar-title {
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
  }
  .state-txt {
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .state-txt.dirty {
    color: var(--warn);
  }
  .grow,
  .sp {
    flex: 1;
  }
  .design-tabs {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 0 14px;
    border-bottom: 1px solid var(--border);
  }
  .design-tabs > button {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 34px;
    padding: 0 12px;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-sm);
    cursor: pointer;
  }
  .design-tabs > button::after {
    content: "";
    position: absolute;
    left: 10px;
    right: 10px;
    bottom: 0;
    height: 2px;
    background: var(--accent);
    opacity: 0;
  }
  .design-tabs > button.active {
    color: var(--accent-ink);
  }
  .design-tabs > button.active::after {
    opacity: 1;
  }
  .tab-tip {
    margin-left: auto;
    font-size: 11px;
    color: var(--text-faint);
  }

  .dt-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 10px 16px 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .sub-bar {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .sub-seg {
    display: inline-flex;
    padding: 2px;
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel-inset);
  }
  .sub-seg button {
    height: 25px;
    padding: 0 11px;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-xs);
    cursor: pointer;
  }
  .sub-seg button.active {
    background: var(--panel);
    color: var(--text-strong);
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.12);
  }
  .hint-box {
    font-size: 11.5px;
    color: var(--text-faint);
  }
  .hint-box code {
    color: var(--accent-ink);
  }

  .p-table {
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    overflow: hidden;
  }
  .p-tr {
    display: grid;
    grid-template-columns: minmax(130px, 1.2fr) 118px 46px minmax(120px, 1fr) minmax(150px, 1.4fr) 84px;
    align-items: center;
    gap: 8px;
    padding: 5px 10px;
    border-bottom: 1px solid var(--border);
  }
  .p-tr:last-child {
    border-bottom: 0;
  }
  .p-head {
    background: var(--panel-inset);
    font-size: 11px;
    color: var(--text-faint);
  }
  .p-tr.off input {
    opacity: 0.55;
  }
  .c {
    text-align: center;
  }
  .ops-c {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
  }
  .empty-p-box {
    padding: 34px 16px;
    border: 1px dashed var(--border-strong);
    border-radius: var(--r-md);
    text-align: center;
    color: var(--text-faint);
    font-size: var(--text-xs);
  }
  .empty-p-box p {
    margin: 0 0 5px;
    color: var(--text-dim);
    font-size: var(--text-sm);
  }

  .card {
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel);
  }
  .card-title {
    margin-bottom: 10px;
  }
  .body-card {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .body-mode-bar {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .lbl-sm {
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .body-empty {
    padding: 28px;
    text-align: center;
    border: 1px dashed var(--border);
    border-radius: var(--r-md);
  }
  .body-empty p {
    margin: 0 0 10px;
    color: var(--text-dim);
  }
  .be-btns {
    display: flex;
    justify-content: center;
    gap: 8px;
  }
  .json-schema-tools {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .foot-note {
    margin: 0;
    font-size: 11px;
    color: var(--text-faint);
  }
  .form-fields-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .f-grid {
    display: grid;
    grid-template-columns: minmax(130px, 1fr) 130px minmax(150px, 1.4fr) 56px 64px;
    align-items: center;
    gap: 8px;
    padding: 4px 0;
  }
  .fh2 {
    font-size: 11px;
    color: var(--text-faint);
  }
  .plain-tip {
    margin: 0;
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .raw-sample-box {
    height: 280px;
    display: flex;
    flex-direction: column;
  }

  .resp-layout {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 208px minmax(0, 1fr);
  }
  .ex-side {
    min-height: 0;
    display: flex;
    flex-direction: column;
    border-right: 1px solid var(--border);
    background: var(--panel-inset);
  }
  .ex-side-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 34px;
    padding: 0 8px 0 12px;
    font-size: 11.5px;
    font-weight: var(--weight-medium);
    color: var(--text-dim);
    border-bottom: 1px solid var(--border);
  }
  .ex-side-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 5px;
  }
  .ex-item {
    display: flex;
    align-items: center;
    gap: 7px;
    width: 100%;
    padding: 6px 8px;
    margin-bottom: 2px;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }
  .ex-item:hover {
    background: var(--hover);
  }
  .ex-item.active {
    background: var(--accent-soft);
  }
  .ex-code {
    flex-shrink: 0;
    font-size: 11px;
    font-weight: 600;
  }
  .c-ok { color: var(--ok); }
  .c-warn { color: var(--warn); }
  .c-err { color: var(--danger); }
  .ex-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-xs);
  }
  .ex-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--warn);
    flex-shrink: 0;
  }
  .ex-empty {
    margin: 12px 8px;
    font-size: var(--text-xs);
    color: var(--text-faint);
    text-align: center;
  }
  .ex-side-foot {
    padding: 8px;
    border-top: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .w-full {
    width: 100%;
    justify-content: center;
  }
  .preset-row {
    display: flex;
    justify-content: space-between;
    gap: 2px;
  }
  .mini-link-btn {
    padding: 2px 3px;
    border: 0;
    background: none;
    color: var(--text-faint);
    font-size: 10.5px;
    cursor: pointer;
  }
  .mini-link-btn:hover {
    color: var(--accent-ink);
  }

  .ex-main {
    min-height: 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .ex-guide-box {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-faint);
    font-size: var(--text-sm);
  }
  .ex-meta-bar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 8px 12px 5px;
  }
  .ex-name-in {
    width: 210px;
  }
  .ex-code-in {
    width: 76px;
  }
  .ex-import-bar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 0 12px 8px;
    border-bottom: 1px solid var(--border);
    flex-wrap: wrap;
  }
  .ex-dirty-hint {
    font-size: 11px;
    color: var(--warn);
  }
  .ex-panes {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 0.85fr) minmax(0, 1.25fr);
  }
  .ex-pane {
    min-height: 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    border-right: 1px solid var(--border);
  }
  .ex-pane:last-child {
    border-right: 0;
  }
  .ep-head {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    min-height: 36px;
    padding: 4px 10px;
    flex-wrap: wrap;
  }
  .ep-title {
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .ep-acts {
    display: inline-flex;
    gap: 4px;
    white-space: nowrap;
  }
  .ep-body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    padding: 0 10px 10px;
  }
  .ste-host :global(.ste) {
    flex: 1;
    height: auto !important;
  }

  .form-grid {
    display: grid;
    grid-template-columns: 96px minmax(0, 1fr);
    gap: 10px 12px;
    align-items: start;
  }
  .lbl {
    font-size: var(--text-xs);
    color: var(--text-dim);
    padding-top: 6px;
  }
  .hint {
    margin: 5px 0 0;
    font-size: 11px;
    color: var(--text-faint);
  }
  .md-edit {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 12px;
  }
  .desc-area {
    min-height: 260px;
    resize: vertical;
  }
  .md-preview {
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    padding: 10px 12px;
    background: var(--panel-inset);
    max-height: 320px;
    overflow-y: auto;
  }
  .md-preview-label {
    font-size: 10.5px;
    color: var(--text-faint);
    margin-bottom: 8px;
  }
  @media (max-width: 1180px) {
    .ex-panes {
      grid-template-columns: 1fr;
      overflow-y: auto;
    }
    .ex-pane {
      min-height: 320px;
      border-right: 0;
      border-bottom: 1px solid var(--border);
    }
  }
  .mref-banner {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    padding: 7px 11px;
    margin-bottom: 8px;
    border-radius: var(--r-md);
    border: 1px solid rgba(var(--accent-rgb), 0.32);
    background: rgba(var(--accent-rgb), 0.06);
    color: var(--accent-ink);
    font-size: var(--text-xs);
  }
  .mref-banner.missing {
    border-color: rgba(251, 191, 36, 0.35);
    background: rgba(251, 191, 36, 0.07);
    color: var(--warn);
  }
  .mrb-txt strong {
    color: var(--text-strong);
    font-weight: var(--weight-semibold);
  }
  .mrb-uri {
    font-size: 11px;
    color: var(--text-dim);
    background: var(--surface-1);
    padding: 1px 6px;
    border-radius: var(--r-xs);
  }
  .mref-banner .grow {
    flex: 1;
  }
  .ex-ref-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 8px;
    border-radius: 10px;
    font-size: 11px;
    color: var(--accent-ink);
    background: var(--accent-soft);
    border: 1px solid rgba(var(--accent-rgb), 0.3);
  }
  .ex-ro-body {
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: 8px 10px;
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel-inset);
    color: var(--text-code);
    font-size: calc(12.5px * var(--font-scale));
    line-height: 1.6;
    white-space: pre-wrap;
    word-break: break-word;
  }
</style>
