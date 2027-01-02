<script lang="ts">
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import { fmtBytes } from "../format";
  import { interfaceStatusLabel, methodSlug, statusTone } from "../format";
  import { renderMarkdown } from "../markdown";
  import type { CommonResponse, DataModel, ResponseExample } from "../types";
  import Icon from "./Icon.svelte";
  import Select from "./Select.svelte";
  import { exampleJson } from "../schemaExample";
  import { flattenSchema, parseRootSchema } from "../schemaTree";

  const draft = $derived(app.draft!);
  const params = $derived(draft.params.filter((p) => p.key.trim() !== ""));
  const headers = $derived(draft.headers.filter((p) => p.key.trim() !== ""));
  const fields = $derived(draft.bodyFields.filter((f) => f.key.trim() !== ""));
  const statusLabel = $derived(interfaceStatusLabel(draft.status));

  const statusToneClass = $derived.by(() => {
    switch (draft.status) {
      case "released":
        return "s-ok";
      case "deprecated":
        return "s-server";
      case "developing":
      case "testing":
        return "s-client";
      case "design":
        return "s-redirect";
      default:
        return "s-idle";
    }
  });

  function baseName(p: string): string {
    const parts = p.split(/[\\/]/);
    return parts[parts.length - 1] || p;
  }

  const authSummary = $derived.by(() => {
    const a = draft.auth;
    switch (a.kind) {
      case "bearer":
        return "Bearer Token（自动附加 Authorization 请求头）";
      case "basic":
        return "Basic Auth（用户名：" + (a.username || "未填写") + "）";
      case "apiKey":
        return "API Key：" + (a.apiKey || "X-API-Key") + "（写入" + (a.apiKeyIn === "query" ? "查询参数" : "请求头") + "）";
      case "digest":
        return "Digest Auth（收到 401 挑战后自动摘要重试）";
      case "oauth2":
        return "OAuth 2.0（" + a.grantType + "）";
      case "hmac":
        return "HMAC 签名（" + a.hmacAlgorithm.toUpperCase() + "）";
      default:
        return "无认证";
    }
  });

  const bodyTitle = $derived.by(() => {
    switch (draft.bodyType) {
      case "none":
        return "无请求体";
      case "raw":
        return "Raw · " + draft.bodyRawLang.toUpperCase() + " · " + fmtBytes(draft.body.length);
      case "formData":
        return "form-data · " + fields.length + " 个字段";
      case "urlencoded":
        return "x-www-form-urlencoded · " + fields.length + " 个字段";
      case "binary":
        return "二进制文件" + (draft.bodyFile ? "：" + draft.bodyFile : "（未选择文件）");
      case "graphql":
        return "GraphQL 请求";
      default:
        return draft.bodyType;
    }
  });

  const descHtml = $derived(draft.description.trim() ? renderMarkdown(draft.description) : "");

  const designQueryMap = $derived(new Map((draft.designParams?.query ?? []).filter((p) => p.key.trim()).map((p) => [p.key.trim(), p])));
  const designHeaderMap = $derived(new Map((draft.designParams?.headers ?? []).filter((p) => p.key.trim()).map((p) => [p.key.trim(), p])));
  const pathParamsList = $derived((draft.designParams?.path ?? []).filter((p) => p.key.trim()));
  const bodySchemaRows = $derived.by(() => {
    const bs = draft.designParams?.bodySchema ?? "";
    if (!bs.trim() || draft.bodyType !== "raw") return [];
    try {
      return flattenSchema(parseRootSchema(bs));
    } catch {
      return [];
    }
  });

  // ===================== 响应示例 =====================
  interface ExRow {
    id: string;
    name: string;
    statusCode: number;
    contentType: string;
    body: string;
    schemaJson: string;
    /** 引用的公共响应 ID（非空时状态码 / 报文只读并随公共响应同步） */
    commonRef: string;
    expanded: boolean;
    dirty: boolean;
    saving: boolean;
  }

  interface ModelDraft {
    id: string;
    name: string;
    description: string;
    schemaJson: string;
    saving: boolean;
  }

  interface RespDraft {
    id: string;
    name: string;
    statusCode: number;
    contentType: string;
    body: string;
    saving: boolean;
  }

  function toExRow(e: ResponseExample): ExRow {
    return {
      id: e.id,
      name: e.name ?? "",
      statusCode: e.statusCode ?? 200,
      contentType: e.contentType ?? "application/json",
      body: e.body ?? "",
      schemaJson: e.schemaJson ?? "",
      commonRef: e.commonRef ?? "",
      expanded: false,
      dirty: false,
      saving: false,
    };
  }

  function commonNameOf(id: string): string {
    if (!id) return "";
    return app.commonResponses.find((r) => r.id === id)?.name ?? "";
  }

  const realIfaceId = $derived(app.activeTab?.kind === "interface" ? draft.interfaceId : "");

  let loadedIfaceId = "";
  let examples = $state<ExRow[]>([]);
  let exLoading = $state(false);
  let exError = $state<string | null>(null);

  // 从数据模型生成 / 从公共响应导入（选择后立即应用并复位，便于重复选择同一项）
  let modelPick = $state("");
  let respPick = $state("");

  const modelOptions = $derived(app.dataModels.map((m) => ({ value: m.id, label: m.name, hint: "生成示例" })));
  const commonOptions = $derived(app.commonResponses.map((r) => ({ value: r.id, label: r.name, hint: String(r.statusCode) })));

  function applyModel(row: ExRow, id: string) {
    modelPick = "";
    const m = app.dataModels.find((x) => x.id === id);
    if (!m) return;
    try {
      row.body = exampleJson(m.schemaJson || "{}");
    } catch {
      app.toast(`数据模型「${m.name}」的 Schema 不是合法 JSON`, "err");
      return;
    }
    row.contentType = "application/json";
    if (!row.name.trim() || /^响应示例 \d+$/.test(row.name.trim())) row.name = m.name + " 示例";
    row.dirty = true;
    app.toast(`已按数据模型「${m.name}」生成示例`, "ok");
  }

  function applyCommon(row: ExRow, id: string) {
    respPick = "";
    const r = app.commonResponses.find((x) => x.id === id);
    if (!r) return;
    // 绑定引用：之后公共响应修改会级联同步到此响应示例
    row.commonRef = r.id;
    if (!row.name.trim() || /^响应示例 \d+$/.test(row.name.trim())) row.name = r.name;
    row.statusCode = r.statusCode;
    row.contentType = r.contentType;
    row.body = r.body;
    row.dirty = true;
    app.toast(`已引用公共响应「${r.name}」：保存后状态码与报文随公共响应自动同步`, "ok");
    void saveExample(row);
  }

  function unbindCommon(row: ExRow) {
    row.commonRef = "";
    row.dirty = true;
    void saveExample(row).then(() => app.toast("已解除公共响应引用，当前报文保留为本地快照", "ok"));
  }

  async function loadExamples(id: string) {
    exLoading = true;
    exError = null;
    try {
      const list = await api.listResponseExamples(id);
      if (loadedIfaceId !== id) return;
      examples = (list ?? []).map(toExRow);
    } catch (e) {
      if (loadedIfaceId === id) exError = errorText(e);
    } finally {
      if (loadedIfaceId === id) exLoading = false;
    }
  }

  $effect(() => {
    const id = realIfaceId;
    if (id === loadedIfaceId) return;
    loadedIfaceId = id;
    examples = [];
    exError = null;
    if (!id) {
      exLoading = false;
      return;
    }
    void loadExamples(id);
  });

  function retryExamples() {
    if (realIfaceId) void loadExamples(realIfaceId);
  }

  function addExample() {
    examples = [
      ...examples,
      {
        id: "",
        name: "响应示例 " + (examples.length + 1),
        statusCode: 200,
        contentType: "application/json",
        body: "{\n  \n}",
        schemaJson: "",
        commonRef: "",
        expanded: true,
        dirty: true,
        saving: false,
      },
    ];
  }

  // 公共响应被编辑 / 级联同步后，若当前示例无未保存修改则重新拉取最新内容
  let lastDocsVer = 0;
  $effect(() => {
    const ver = app.docsVersion;
    const id = realIfaceId;
    if (ver !== lastDocsVer) {
      lastDocsVer = ver;
      if (id && loadedIfaceId === id && !examples.some((e) => e.dirty)) void loadExamples(id);
    }
  });

  async function saveExample(row: ExRow) {
    if (row.saving) return;
    if (!realIfaceId) {
      app.toast("保存接口后可添加响应示例", "err");
      return;
    }
    if (!row.name.trim()) {
      app.toast("响应示例名称不能为空", "err");
      return;
    }
    row.saving = true;
    const code = Number(row.statusCode);
    const payload: ResponseExample = {
      id: row.id,
      projectId: app.activeProjectId ?? draft.projectId,
      interfaceId: realIfaceId,
      name: row.name.trim(),
      statusCode: Number.isFinite(code) && code > 0 ? Math.round(code) : 200,
      contentType: row.contentType.trim() || "application/json",
      body: row.body,
      schemaJson: row.schemaJson,
      commonRef: row.commonRef || "",
      createdAt: 0,
      updatedAt: 0,
    };
    try {
      const saved = await api.saveResponseExample(payload);
      row.id = saved.id;
      row.name = saved.name;
      row.statusCode = saved.statusCode;
      row.contentType = saved.contentType;
      row.body = saved.body ?? row.body;
      row.schemaJson = saved.schemaJson ?? row.schemaJson;
      row.commonRef = saved.commonRef ?? row.commonRef;
      row.dirty = false;
      app.toast(row.commonRef ? "响应示例已保存（已引用公共响应）" : "响应示例已保存", "ok");
    } catch (e) {
      app.toast("保存响应示例失败：" + errorText(e), "err");
    } finally {
      row.saving = false;
    }
  }

  async function deleteExample(row: ExRow, index: number) {
    if (row.id) {
      try {
        await api.deleteResponseExample(row.id);
        app.toast("响应示例已删除", "ok");
      } catch (e) {
        app.toast("删除响应示例失败：" + errorText(e), "err");
        return;
      }
    }
    if (examples[index] === row) examples.splice(index, 1);
    else {
      const idx = examples.findIndex((x) => x === row);
      if (idx >= 0) examples.splice(idx, 1);
    }
  }

  function formatExample(row: ExRow) {
    try {
      const parsed: unknown = JSON.parse(row.body);
      row.body = JSON.stringify(parsed, null, 2);
      row.dirty = true;
    } catch {
      app.toast("响应体不是合法的 JSON，无法美化", "err");
    }
  }

  // ===================== 数据模型（项目级） =====================
  let modelsOpen = $state(true);
  let modelsExpanded = $state<Record<string, boolean>>({});
  let modelDraft = $state<ModelDraft | null>(null);

  function startNewModel() {
    modelDraft = {
      id: "",
      name: "",
      description: "",
      schemaJson: '{\n  "type": "object",\n  "properties": {}\n}',
      saving: false,
    };
  }

  function editModel(m: DataModel) {
    modelDraft = {
      id: m.id,
      name: m.name,
      description: m.description ?? "",
      schemaJson: m.schemaJson ?? "",
      saving: false,
    };
  }

  async function saveModel() {
    const d = modelDraft;
    const pid = app.activeProjectId;
    if (!d || d.saving) return;
    if (!pid) {
      app.toast("请先选择项目", "err");
      return;
    }
    if (!d.name.trim()) {
      app.toast("数据模型名称不能为空", "err");
      return;
    }
    if (d.schemaJson.trim()) {
      try {
        JSON.parse(d.schemaJson);
      } catch {
        app.toast("JSON Schema 不是合法的 JSON", "err");
        return;
      }
    }
    d.saving = true;
    const payload: DataModel = {
      id: d.id,
      projectId: pid,
      name: d.name.trim(),
      description: d.description.trim(),
      schemaJson: d.schemaJson,
      createdAt: 0,
      updatedAt: 0,
    };
    try {
      const saved = await api.saveDataModel(payload);
      await app.refreshModelCascadeInUi(saved.id);
      modelDraft = null;
      app.toast("数据模型已保存", "ok");
    } catch (e) {
      app.toast("保存数据模型失败：" + errorText(e), "err");
      d.saving = false;
    }
  }

  async function removeModel(m: DataModel) {
    try {
      await api.deleteDataModel(m.id);
      if (modelDraft?.id === m.id) modelDraft = null;
      await app.refreshModelCascadeInUi();
      app.toast("数据模型已删除", "ok");
    } catch (e) {
      app.toast("删除数据模型失败：" + errorText(e), "err");
    }
  }

  function toggleModel(id: string) {
    modelsExpanded = { ...modelsExpanded, [id]: !modelsExpanded[id] };
  }

  // ===================== 公共响应（项目级） =====================
  let respOpen = $state(true);
  let respExpanded = $state<Record<string, boolean>>({});
  let respDraft = $state<RespDraft | null>(null);

  function startNewResp() {
    respDraft = {
      id: "",
      name: "",
      statusCode: 200,
      contentType: "application/json",
      body: "{\n  \n}",
      saving: false,
    };
  }

  function editResp(r: CommonResponse) {
    respDraft = {
      id: r.id,
      name: r.name,
      statusCode: r.statusCode ?? 200,
      contentType: r.contentType ?? "application/json",
      body: r.body ?? "",
      saving: false,
    };
  }

  async function saveResp() {
    const d = respDraft;
    const pid = app.activeProjectId;
    if (!d || d.saving) return;
    if (!pid) {
      app.toast("请先选择项目", "err");
      return;
    }
    if (!d.name.trim()) {
      app.toast("公共响应名称不能为空", "err");
      return;
    }
    d.saving = true;
    const code = Number(d.statusCode);
    const payload: CommonResponse = {
      id: d.id,
      projectId: pid,
      name: d.name.trim(),
      statusCode: Number.isFinite(code) && code > 0 ? Math.round(code) : 200,
      contentType: d.contentType.trim() || "application/json",
      body: d.body,
      createdAt: 0,
      updatedAt: 0,
    };
    try {
      await api.saveCommonResponse(payload);
      await app.loadDocsData();
      respDraft = null;
      app.toast("公共响应已保存", "ok");
    } catch (e) {
      app.toast("保存公共响应失败：" + errorText(e), "err");
      d.saving = false;
    }
  }

  async function removeResp(r: CommonResponse) {
    try {
      await api.deleteCommonResponse(r.id);
      if (respDraft?.id === r.id) respDraft = null;
      await app.loadDocsData();
      app.toast("公共响应已删除", "ok");
    } catch (e) {
      app.toast("删除公共响应失败：" + errorText(e), "err");
    }
  }

  function toggleResp(id: string) {
    respExpanded = { ...respExpanded, [id]: !respExpanded[id] };
  }

</script>

<section class="doc surface">
  <div class="doc-bar">
    <span class="badge {methodSlug(draft.method)}">{draft.method}</span>
    <span class="doc-title">{draft.name || "未命名接口"}</span>
    <span class={["status-chip", statusToneClass]}>{statusLabel}</span>
    <span class="doc-grow"></span>
    <button class="btn btn-ghost" onclick={() => app.setView("design")}>
      <Icon name="edit" size={13} /> 编辑信息
    </button>
    <button class="btn btn-primary" onclick={() => app.setView("run")}>
      <Icon name="send" size={13} /> 去运行
    </button>
  </div>
  <div class="doc-scroll">
    <div class="doc-hero">
      <div class="doc-url mono selectable">
        <span class="url-ico"><Icon name="link" size={13} /></span>
        <span class="url-text">{draft.url || "（未填写 URL）"}</span>
      </div>
      <div class="doc-meta">
        {#if draft.owner}<span class="meta-item"><Icon name="user" size={12} /> 负责人 <b>{draft.owner}</b></span>{/if}
        {#each draft.tags as t (t)}<span class="tag accent">#{t}</span>{/each}
        {#if !draft.owner && draft.tags.length === 0}<span class="meta-empty">尚未填写负责人与标签</span>{/if}
      </div>
    </div>

    {#if descHtml}
      <article class="md">{@html descHtml}</article>
    {:else}
      <div class="empty-note-box">
        <Icon name="doc" size={14} />
        <span>暂无接口说明。可在「设计」页签填写描述，支持 Markdown（标题、列表、代码块、链接等）。</span>
      </div>
    {/if}

    <section class="block">
      <div class="block-head">
        <h3>Query 参数</h3>
        <span class="pill">{params.length}</span>
      </div>
      {#if params.length === 0}
        <div class="block-empty">无查询参数</div>
      {:else}
        <div class="tbl">
          <div class="t-head"><span>名称</span><span>示例值</span><span>说明</span></div>
          {#each params as p (p.key + "|" + p.value)}
            <div class={["t-row", { off: !p.enabled }]}>
              <span class="mono k">{p.key}{#if designQueryMap.get(p.key.trim())}<small class="dp-badge">{designQueryMap.get(p.key.trim())!.paramType}{designQueryMap.get(p.key.trim())!.required ? " · 必填" : ""}</small>{/if}</span>
              <span class="mono v selectable">{p.value || designQueryMap.get(p.key.trim())?.example || ""}</span>
              <span class="d">{p.description || "—"}</span>
            </div>
          {/each}
        </div>
      {/if}
    </section>

    {#if pathParamsList.length > 0}
      <section class="block">
        <div class="block-head">
          <h3>Path 参数</h3>
          <span class="pill">{pathParamsList.length}</span>
        </div>
        <div class="tbl">
          <div class="t-head"><span>名称</span><span>示例值</span><span>说明</span></div>
          {#each pathParamsList as p (p.key)}
            <div class="t-row">
              <span class="mono k">{p.key}<small class="dp-badge">{p.paramType}{p.required ? " · 必填" : ""}</small></span>
              <span class="mono v selectable">{p.example || "—"}</span>
              <span class="d">{p.description || "—"}</span>
            </div>
          {/each}
        </div>
      </section>
    {/if}

    <section class="block">
      <div class="block-head">
        <h3>请求头</h3>
        <span class="pill">{headers.length}</span>
      </div>
      {#if headers.length === 0}
        <div class="block-empty">无自定义请求头</div>
      {:else}
        <div class="tbl">
          <div class="t-head"><span>名称</span><span>值</span><span>说明</span></div>
          {#each headers as h (h.key + "|" + h.value)}
            <div class={["t-row", { off: !h.enabled }]}>
              <span class="mono k">{h.key}{#if designHeaderMap.get(h.key.trim())}<small class="dp-badge">{designHeaderMap.get(h.key.trim())!.paramType}{designHeaderMap.get(h.key.trim())!.required ? " · 必填" : ""}</small>{/if}</span>
              <span class="mono v selectable">{h.value || designHeaderMap.get(h.key.trim())?.example || ""}</span>
              <span class="d">{h.description || "—"}</span>
            </div>
          {/each}
        </div>
      {/if}
    </section>

    <section class="block">
      <div class="block-head">
        <h3>认证</h3>
      </div>
      <div class="plain-card">
        <Icon name="lock" size={13} />
        <span>{authSummary}</span>
      </div>
    </section>

    <section class="block">
      <div class="block-head">
        <h3>请求体</h3>
      </div>
      <p class="plain">{bodyTitle}</p>
      {#if draft.bodyType === "raw" && draft.body.trim()}
        <pre class="body-pre mono selectable">{draft.body.length > 6000 ? draft.body.slice(0, 6000) + "\n…" : draft.body}</pre>
      {:else if (draft.bodyType === "formData" || draft.bodyType === "urlencoded") && fields.length > 0}
        <div class="tbl">
          <div class="t-head"><span>字段</span><span>值</span><span>类型</span></div>
          {#each fields as f (f.key)}
            <div class="t-row">
              <span class="mono k">{f.key}</span>
              <span class="mono v selectable">{f.kind === "file" ? f.files.map((x) => baseName(x)).join(", ") || "（未选择文件）" : f.value}</span>
              <span class="d">{f.kind === "file" ? "文件" : "文本"}</span>
            </div>
          {/each}
        </div>
      {:else if draft.bodyType === "graphql"}
        <pre class="body-pre mono selectable">{draft.body || "（空 Query）"}</pre>
        {#if draft.graphqlVariables.trim()}<pre class="body-pre mono selectable">{"// Variables\n" + draft.graphqlVariables}</pre>{/if}
      {/if}
    </section>

    {#if bodySchemaRows.length > 0}
      <section class="block">
        <div class="block-head">
          <h3>请求体数据结构</h3>
          <span class="pill">{bodySchemaRows.length} 个字段</span>
        </div>
        <div class="schema-tbl">
          <div class="st-h"><span>字段名</span><span>类型</span><span>必填</span><span>示例值</span><span>说明</span></div>
          {#each bodySchemaRows as f, i (i)}
            <div class="st-r">
              <span class="mono st-k" style="padding-left: {f.depth * 14}px">{f.key}</span>
              <span class="mono st-t">{f.type}{f.type === "array" ? "<" + f.itemType + ">" : ""}</span>
              <span class="st-rq">{f.required ? "是" : "否"}</span>
              <span class="mono st-v">{f.example || "—"}</span>
              <span class="st-d">{f.description || "—"}</span>
            </div>
          {/each}
        </div>
      </section>
    {/if}

    <section class="block">
      <div class="block-head">
        <h3>响应示例</h3>
        <span class="pill">{examples.length}</span>
        <span class="grow"></span>
        <button class="btn btn-subtle btn-sm" onclick={addExample} disabled={!realIfaceId}>
          <Icon name="plus" size={13} /> 新增示例
        </button>
      </div>
      {#if !realIfaceId}
        <div class="block-empty">保存接口后可添加响应示例。</div>
      {:else if exLoading && examples.length === 0}
        <div class="block-empty">正在加载响应示例…</div>
      {:else if exError}
        <div class="doc-err" role="alert">
          <span><Icon name="warning" size={14} /> 加载响应示例失败：{exError}</span>
          <button class="btn btn-ghost btn-sm" onclick={retryExamples}><Icon name="refresh" size={13} /> 重试</button>
        </div>
      {:else if examples.length === 0}
        <div class="block-empty">暂无响应示例。点击「新增示例」记录成功 / 错误等典型响应，便于文档查阅。</div>
      {:else}
        <div class="ex-list">
          {#each examples as row, i (row.id || "new-" + i)}
            <div class={["ex-card", { open: row.expanded }]}>
              <div class="ex-head">
                <button class="ex-toggle" onclick={() => (row.expanded = !row.expanded)} aria-expanded={row.expanded}>
                  <span class="chev"><Icon name={row.expanded ? "chevronDown" : "chevronRight"} size={13} /></span>
                  <span class={["ex-status num", "s-" + statusTone(row.statusCode)]}>{row.statusCode}</span>
                  <span class="ex-name">{row.name || "未命名示例"}</span>
                  <span class="ex-ct mono">{row.contentType}</span>
                  {#if row.commonRef}<span class="ex-schema-tag">引用公共响应{#if commonNameOf(row.commonRef)}：{commonNameOf(row.commonRef)}{/if}</span>{/if}
                  {#if row.schemaJson}<span class="ex-schema-tag">含字段结构</span>{/if}
                  {#if row.dirty}<span class="ex-dirty">未保存</span>{/if}
                </button>
                <button class="icon-btn sm danger" onclick={() => deleteExample(row, i)} title="删除示例" aria-label="删除响应示例">
                  <Icon name="trash" size={13} />
                </button>
              </div>
              {#if row.expanded}
                <div class="ex-body">
                  <div class="ex-fields">
                    <label>
                      <span>名称</span>
                      <input class="input" value={row.name} oninput={(e) => { row.name = e.currentTarget.value; row.dirty = true; }} placeholder="如：成功响应" />
                    </label>
                    <label>
                      <span>状态码</span>
                      <input class="input mono" type="number" value={row.statusCode} disabled={!!row.commonRef} title={row.commonRef ? "由引用的公共响应维护状态码" : ""} oninput={(e) => { row.statusCode = Number(e.currentTarget.value) || 200; row.dirty = true; }} />
                    </label>
                    <label>
                      <span>Content-Type</span>
                      <input class="input mono" value={row.contentType} disabled={!!row.commonRef} title={row.commonRef ? "由引用的公共响应维护" : ""} oninput={(e) => { row.contentType = e.currentTarget.value; row.dirty = true; }} placeholder="application/json" spellcheck="false" />
                    </label>
                  </div>
                  <textarea
                    class="input mono ex-area"
                    rows="7"
                    value={row.body}
                    readonly={!!row.commonRef}
                    title={row.commonRef ? "由引用的公共响应维护报文；解除引用后可自由编辑" : ""}
                    oninput={(e) => { row.body = e.currentTarget.value; row.dirty = true; }}
                    placeholder="响应体示例（JSON / 文本）"
                    spellcheck="false"
                    aria-label="响应示例 Body"
                  ></textarea>
                  {#if row.commonRef}
                    <div class="common-ref-row">
                      <span class="common-ref-chip">
                        <Icon name="link" size={11} />
                        {commonNameOf(row.commonRef) ? `引用公共响应：${commonNameOf(row.commonRef)}（状态码 / Content-Type / 报文自动同步）` : "引用的公共响应已删除，当前为本地快照"}
                      </span>
                      <button type="button" class="btn btn-ghost btn-sm" onclick={() => app.setModule("models")}>编辑公共响应</button>
                      <button type="button" class="btn btn-ghost btn-sm" onclick={() => unbindCommon(row)}>解除引用</button>
                    </div>
                  {/if}
                  {#if row.schemaJson.trim()}
                    <details class="ex-schema-details">
                      <summary>查看字段数据结构定义（{flattenSchema(parseRootSchema(row.schemaJson)).length} 个字段）</summary>
                      <div class="schema-tbl">
                        {#each flattenSchema(parseRootSchema(row.schemaJson)) as f, fi (fi)}
                          <div class="st-r">
                            <span class="mono st-k" style="padding-left: {f.depth * 14}px">{f.key}</span>
                            <span class="mono st-t">{f.type}</span>
                            <span class="st-rq">{f.required ? "必填" : "可选"}</span>
                            <span class="mono st-v">{f.example || "—"}</span>
                            <span class="st-d">{f.description || "—"}</span>
                          </div>
                        {/each}
                      </div>
                    </details>
                  {/if}
                  <div class="ex-actions">
                    <Select
                      value={modelPick}
                      options={modelOptions}
                      onchange={(v) => applyModel(row, v)}
                      size="sm"
                      width="150px"
                      searchable={false}
                      placeholder="从数据模型生成"
                      ariaLabel="从数据模型生成示例"
                    />
                    <Select
                      value={respPick}
                      options={commonOptions}
                      onchange={(v) => applyCommon(row, v)}
                      size="sm"
                      width="150px"
                      searchable={false}
                      placeholder="引用公共响应…"
                      ariaLabel="引用公共响应"
                    />
                    <button class="btn btn-ghost btn-sm" onclick={() => formatExample(row)}>
                      <Icon name="wand" size={13} /> 美化 JSON
                    </button>
                    <span class="grow"></span>
                    <button class="btn btn-primary btn-sm" onclick={() => saveExample(row)} disabled={row.saving || !row.dirty}>
                      <Icon name="save" size={13} /> {row.saving ? "保存中…" : "保存示例"}
                    </button>
                  </div>
                  {#if row.body.trim()}
                    <pre class="body-pre mono selectable">{row.body}</pre>
                  {/if}
                </div>
              {/if}
            </div>
          {/each}
        </div>
      {/if}
    </section>

    <section class="block">
      <button class="sec-toggle" onclick={() => (modelsOpen = !modelsOpen)} aria-expanded={modelsOpen}>
        <span class="chev"><Icon name={modelsOpen ? "chevronDown" : "chevronRight"} size={13} /></span>
        <h3>数据模型（项目级 JSON Schema）</h3>
        <span class="pill">{app.dataModels.length}</span>
      </button>
      {#if modelsOpen}
        <div class="sec-body">
          <div class="sec-tools">
            <button class="btn btn-subtle btn-sm" onclick={startNewModel}><Icon name="plus" size={13} /> 新建数据模型</button>
          </div>
          {#if modelDraft}
            <div class="edit-card">
              <div class="edit-grid two">
                <label>
                  <span>名称</span>
                  <input class="input" value={modelDraft.name} oninput={(e) => { if (modelDraft) modelDraft.name = e.currentTarget.value; }} placeholder="如：User" />
                </label>
                <label>
                  <span>描述</span>
                  <input class="input" value={modelDraft.description} oninput={(e) => { if (modelDraft) modelDraft.description = e.currentTarget.value; }} placeholder="用途说明（可选）" />
                </label>
              </div>
              <label class="edit-full">
                <span>JSON Schema</span>
                <textarea class="input mono ex-area" rows="6" value={modelDraft.schemaJson} oninput={(e) => { if (modelDraft) modelDraft.schemaJson = e.currentTarget.value; }} spellcheck="false" aria-label="JSON Schema"></textarea>
              </label>
              <div class="ex-actions">
                <button class="btn btn-ghost btn-sm" onclick={() => (modelDraft = null)}>取消</button>
                <span class="grow"></span>
                <button class="btn btn-primary btn-sm" onclick={saveModel} disabled={modelDraft.saving}>
                  <Icon name="save" size={13} /> {modelDraft.saving ? "保存中…" : "保存模型"}
                </button>
              </div>
            </div>
          {/if}
          {#if app.dataModels.length === 0}
            <div class="block-empty">暂无数据模型。可在本页新建 JSON Schema 供文档参考。</div>
          {:else}
            <div class="ref-list">
              {#each app.dataModels as m (m.id)}
                <div class={["ref-item", { open: !!modelsExpanded[m.id] }]}>
                  <div class="ref-head">
                    <button class="ref-toggle" onclick={() => toggleModel(m.id)} aria-expanded={!!modelsExpanded[m.id]}>
                      <span class="chev"><Icon name={modelsExpanded[m.id] ? "chevronDown" : "chevronRight"} size={13} /></span>
                      <span class="ref-ico"><Icon name="box" size={13} /></span>
                      <span class="ref-name">{m.name}</span>
                      {#if m.description}<span class="ref-desc">{m.description}</span>{/if}
                    </button>
                    <span class="ref-act">
                      <button class="icon-btn sm" onclick={() => editModel(m)} title="编辑数据模型" aria-label="编辑数据模型"><Icon name="edit" size={13} /></button>
                      <button class="icon-btn sm danger" onclick={() => removeModel(m)} title="删除数据模型" aria-label="删除数据模型"><Icon name="trash" size={13} /></button>
                    </span>
                  </div>
                  {#if modelsExpanded[m.id]}
                    <pre class="body-pre mono selectable">{m.schemaJson || "{}"}</pre>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
    </section>

    <section class="block">
      <button class="sec-toggle" onclick={() => (respOpen = !respOpen)} aria-expanded={respOpen}>
        <span class="chev"><Icon name={respOpen ? "chevronDown" : "chevronRight"} size={13} /></span>
        <h3>公共响应（项目级）</h3>
        <span class="pill">{app.commonResponses.length}</span>
      </button>
      {#if respOpen}
        <div class="sec-body">
          <div class="sec-tools">
            <button class="btn btn-subtle btn-sm" onclick={startNewResp}><Icon name="plus" size={13} /> 新建公共响应</button>
          </div>
          {#if respDraft}
            <div class="edit-card">
              <div class="edit-grid">
                <label>
                  <span>名称</span>
                  <input class="input" value={respDraft.name} oninput={(e) => { if (respDraft) respDraft.name = e.currentTarget.value; }} placeholder="如：通用分页响应" />
                </label>
                <label>
                  <span>状态码</span>
                  <input class="input mono" type="number" value={respDraft.statusCode} oninput={(e) => { if (respDraft) respDraft.statusCode = Number(e.currentTarget.value) || 200; }} />
                </label>
                <label>
                  <span>Content-Type</span>
                  <input class="input mono" value={respDraft.contentType} oninput={(e) => { if (respDraft) respDraft.contentType = e.currentTarget.value; }} placeholder="application/json" spellcheck="false" />
                </label>
              </div>
              <label class="edit-full">
                <span>响应体 Body</span>
                <textarea class="input mono ex-area" rows="6" value={respDraft.body} oninput={(e) => { if (respDraft) respDraft.body = e.currentTarget.value; }} spellcheck="false" aria-label="公共响应 Body"></textarea>
              </label>
              <div class="ex-actions">
                <button class="btn btn-ghost btn-sm" onclick={() => (respDraft = null)}>取消</button>
                <span class="grow"></span>
                <button class="btn btn-primary btn-sm" onclick={saveResp} disabled={respDraft.saving}>
                  <Icon name="save" size={13} /> {respDraft.saving ? "保存中…" : "保存公共响应"}
                </button>
              </div>
            </div>
          {/if}
          {#if app.commonResponses.length === 0}
            <div class="block-empty">暂无公共响应。可新建通用的响应结构，供文档查阅与复用。</div>
          {:else}
            <div class="ref-list">
              {#each app.commonResponses as r (r.id)}
                <div class={["ref-item", { open: !!respExpanded[r.id] }]}>
                  <div class="ref-head">
                    <button class="ref-toggle" onclick={() => toggleResp(r.id)} aria-expanded={!!respExpanded[r.id]}>
                      <span class="chev"><Icon name={respExpanded[r.id] ? "chevronDown" : "chevronRight"} size={13} /></span>
                      <span class={["ex-status num", "s-" + statusTone(r.statusCode)]}>{r.statusCode}</span>
                      <span class="ref-name">{r.name}</span>
                      <span class="ex-ct mono">{r.contentType}</span>
                    </button>
                    <span class="ref-act">
                      <button class="icon-btn sm" onclick={() => editResp(r)} title="编辑公共响应" aria-label="编辑公共响应"><Icon name="edit" size={13} /></button>
                      <button class="icon-btn sm danger" onclick={() => removeResp(r)} title="删除公共响应" aria-label="删除公共响应"><Icon name="trash" size={13} /></button>
                    </span>
                  </div>
                  {#if respExpanded[r.id]}
                    <pre class="body-pre mono selectable">{r.body || "（空响应体）"}</pre>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
    </section>

  </div>
</section>

<style>
  .doc {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .doc-bar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--sp-5);
    flex-wrap: wrap;
    padding: var(--sp-5) var(--sp-7);
    border-bottom: 1px solid var(--border);
  }
  .badge {
    font-family: var(--mono);
    font-size: var(--text-xs);
    font-weight: var(--weight-bold);
    letter-spacing: var(--tracking-wide);
    padding: 3px 9px;
    border-radius: var(--r-sm);
    background: var(--surface-2);
    border: 1px solid var(--border);
    flex-shrink: 0;
  }
  .doc-title {
    font-size: var(--text-lg);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-tight);
    color: var(--text-strong);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 44%;
  }
  .status-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 22px;
    padding: 0 8px;
    border-radius: var(--r-sm);
    border: 1px solid var(--border);
    background: var(--surface-1);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    flex-shrink: 0;
  }
  .status-chip.s-ok {
    border-color: rgba(52, 211, 153, 0.3);
    background: rgba(52, 211, 153, 0.12);
  }
  .status-chip.s-client {
    border-color: rgba(251, 191, 36, 0.3);
    background: rgba(251, 191, 36, 0.12);
  }
  .status-chip.s-server {
    border-color: rgba(251, 113, 133, 0.3);
    background: rgba(251, 113, 133, 0.1);
  }
  .status-chip.s-redirect {
    border-color: rgba(56, 189, 248, 0.3);
    background: rgba(56, 189, 248, 0.1);
  }
  .doc-grow {
    flex: 1;
  }
  .doc-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: var(--sp-7) var(--sp-8) var(--sp-10);
  }
  .doc-hero {
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
  }
  .doc-url {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-4);
    padding: 9px 11px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--inset);
    color: var(--syn-cyan-soft);
    font-size: var(--text-sm);
    line-height: var(--lh-base);
    user-select: text;
  }
  .url-ico {
    display: inline-flex;
    margin-top: 2px;
    flex-shrink: 0;
    color: var(--text-faint);
  }
  .url-text {
    min-width: 0;
    word-break: break-all;
  }
  .doc-meta {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    flex-wrap: wrap;
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .meta-item {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .meta-item b {
    color: var(--text);
    font-weight: var(--weight-semibold);
  }
  .meta-empty {
    color: var(--text-faint);
  }
  .empty-note-box {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-4);
    margin-top: var(--sp-6);
    padding: var(--sp-6);
    border-radius: var(--r-lg);
    border: 1px dashed var(--border);
    background: var(--surface-1);
    color: var(--text-faint);
    font-size: var(--text-sm);
    line-height: var(--lh-loose);
  }
  .empty-note-box > :global(svg) {
    flex-shrink: 0;
    margin-top: 2px;
  }
  .block {
    margin-top: var(--sp-9);
  }
  .block-head {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    min-height: 28px;
    margin-bottom: var(--sp-5);
    padding-bottom: var(--sp-3);
    border-bottom: 1px solid var(--divider);
  }
  h3 {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-4);
    margin: 0;
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
    letter-spacing: 0.01em;
    color: var(--text-strong);
  }
  .block-head h3::before {
    content: "";
    width: 3px;
    height: 12px;
    border-radius: 2px;
    background: var(--grad-line-v);
  }
  .grow {
    flex: 1;
  }
  .block-empty {
    padding: var(--sp-7) var(--sp-6);
    border-radius: var(--r-lg);
    border: 1px dashed var(--border);
    background: var(--surface-1);
    text-align: center;
    font-size: var(--text-xs);
    line-height: var(--lh-loose);
    color: var(--text-faint);
  }
  .plain {
    margin: 0;
    font-size: var(--text-sm);
    line-height: var(--lh-base);
    color: var(--text-dim);
  }
  .plain-card {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-4);
    padding: 9px 12px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-1);
    font-size: var(--text-sm);
    line-height: var(--lh-base);
    color: var(--text-dim);
  }
  .plain-card > :global(svg) {
    flex-shrink: 0;
    margin-top: 2px;
    color: var(--text-faint);
  }
  .tbl {
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
    overflow: hidden;
  }
  .t-head,
  .t-row {
    display: grid;
    grid-template-columns: minmax(120px, 0.9fr) minmax(140px, 1.4fr) minmax(100px, 1fr);
    gap: var(--sp-5);
    align-items: baseline;
  }
  .t-head {
    height: 30px;
    padding: 8px 12px 0;
    background: var(--surface-2);
    border-bottom: 1px solid var(--border);
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    text-transform: uppercase;
    color: var(--text-faint);
  }
  .t-row {
    padding: 8px 12px;
    border-bottom: 1px solid var(--divider);
    font-size: var(--text-sm);
    line-height: var(--lh-base);
    transition: background var(--dur-1) var(--ease);
  }
  .t-row:last-child {
    border-bottom: none;
  }
  .t-row:hover {
    background: var(--hover);
  }
  .t-row.off {
    opacity: 0.5;
  }
  .t-row.off .k,
  .t-row.off .v {
    text-decoration: line-through;
  }
  .k {
    color: var(--syn-key);
    word-break: break-all;
  }
  .v {
    color: var(--text-code);
    word-break: break-all;
    user-select: text;
  }
  .d {
    color: var(--text-dim);
    word-break: break-word;
  }
  .body-pre {
    margin: var(--sp-5) 0 0;
    padding: var(--sp-5) var(--sp-6);
    max-height: 320px;
    overflow: auto;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--inset);
    color: var(--text-code);
    font-size: var(--text-sm);
    line-height: 1.65;
    white-space: pre-wrap;
    word-break: break-word;
    user-select: text;
  }
  .md {
    margin-top: var(--sp-6);
    padding: var(--sp-7) var(--sp-8);
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
    color: var(--text-code);
    font-size: var(--text-base);
    line-height: var(--lh-loose);
    user-select: text;
    overflow-wrap: anywhere;
  }
  .md :global(> :first-child) {
    margin-top: 0;
  }
  .md :global(> :last-child) {
    margin-bottom: 0;
  }
  .md :global(h1),
  .md :global(h2),
  .md :global(h3),
  .md :global(h4),
  .md :global(h5),
  .md :global(h6) {
    margin: 1.2em 0 0.45em;
    color: var(--text-strong);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-tight);
    line-height: var(--lh-tight);
  }
  .md :global(h1) {
    font-size: 1.55em;
    padding-bottom: 0.28em;
    border-bottom: 1px solid var(--divider);
  }
  .md :global(h2) {
    font-size: 1.3em;
  }
  .md :global(h3) {
    font-size: 1.12em;
  }
  .md :global(h4) {
    font-size: 1em;
    color: var(--text);
  }
  .md :global(h5),
  .md :global(h6) {
    font-size: 0.92em;
    color: var(--text-dim);
  }
  .md :global(p) {
    margin: 0.58em 0;
  }
  .md :global(strong) {
    color: var(--text-strong);
    font-weight: var(--weight-semibold);
  }
  .md :global(del) {
    color: var(--text-faint);
  }
  .md :global(ul),
  .md :global(ol) {
    margin: 0.55em 0;
    padding-left: 1.5em;
  }
  .md :global(ul) {
    list-style: disc;
  }
  .md :global(ol) {
    list-style: decimal;
  }
  .md :global(li) {
    margin: 0.26em 0;
    padding-left: 0.15em;
  }
  .md :global(li::marker) {
    color: var(--text-faint);
  }
  .md :global(code) {
    padding: 1px 5px;
    border-radius: var(--r-xs);
    background: rgba(var(--tint), 0.08);
    border: 1px solid var(--divider);
    font-family: var(--mono);
    font-size: 0.88em;
    color: var(--accent-ink);
  }
  .md :global(pre.md-code) {
    margin: 0.85em 0;
    padding: 11px 13px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--inset-2);
    overflow-x: auto;
  }
  .md :global(pre.md-code code) {
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-code);
    font-size: 0.9em;
    line-height: 1.65;
  }
  .md :global(blockquote) {
    margin: 0.85em 0;
    padding: 6px 13px;
    border-left: 3px solid rgba(var(--accent-rgb), 0.55);
    background: rgba(var(--accent-rgb), 0.07);
    border-radius: 0 var(--r-md) var(--r-md) 0;
    color: var(--text-dim);
  }
  .md :global(blockquote p) {
    margin: 0.25em 0;
  }
  .md :global(a) {
    color: var(--accent-ink);
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .md :global(hr) {
    margin: 1.15em 0;
    border: none;
    border-top: 1px solid var(--border);
  }
  .md :global(table) {
    width: 100%;
    margin: 0.85em 0;
    border-collapse: collapse;
    font-size: 0.94em;
  }
  .md :global(th),
  .md :global(td) {
    padding: 6px 10px;
    border: 1px solid var(--border);
    text-align: left;
    vertical-align: top;
  }
  .md :global(th) {
    background: var(--surface-2);
    color: var(--text-dim);
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
  }
  .btn-sm {
    height: 26px;
    padding: 0 9px;
    font-size: var(--text-xs);
  }
  .doc-err {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    padding: 8px 10px;
    border-radius: var(--r-md);
    border: 1px solid rgba(251, 113, 133, 0.28);
    background: rgba(251, 113, 133, 0.09);
    color: var(--danger);
    font-size: var(--text-xs);
    line-height: var(--lh-base);
  }
  .doc-err span {
    display: inline-flex;
    align-items: flex-start;
    gap: 5px;
    flex: 1;
    min-width: 0;
    word-break: break-word;
  }
  .doc-err span > :global(svg) {
    flex-shrink: 0;
    margin-top: 1px;
  }
  .ex-list {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
  }
  .ex-card {
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
    overflow: hidden;
    transition: border-color var(--dur-2) var(--ease), box-shadow var(--dur-2) var(--ease);
  }
  .ex-card:hover {
    border-color: var(--border-strong);
  }
  .ex-card.open {
    border-color: rgba(var(--accent-rgb), 0.34);
    box-shadow: 0 0 0 1px rgba(var(--accent-rgb), 0.1);
  }
  .ex-head {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    padding: 4px 8px 4px 4px;
  }
  .ex-toggle {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    height: 34px;
    padding: 0 8px;
    border: none;
    border-radius: var(--r-md);
    background: transparent;
    color: var(--text);
    font-size: var(--text-sm);
    text-align: left;
    cursor: pointer;
    transition: background var(--dur-1) var(--ease);
  }
  .ex-toggle:hover {
    background: var(--hover);
  }
  .chev {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--text-faint);
    transition: color var(--dur-1) var(--ease);
  }
  .ex-toggle:hover .chev,
  .sec-toggle:hover .chev,
  .ref-toggle:hover .chev {
    color: var(--text);
  }
  .ex-status {
    flex-shrink: 0;
    padding: 2px 7px;
    border-radius: var(--r-xs);
    background: var(--surface-2);
    font-family: var(--mono);
    font-size: var(--text-xs);
    font-weight: var(--weight-bold);
    line-height: 1.35;
  }
  .ex-status.s-ok {
    background: rgba(52, 211, 153, 0.13);
  }
  .ex-status.s-redirect {
    background: rgba(56, 189, 248, 0.12);
  }
  .ex-status.s-client {
    background: rgba(251, 191, 36, 0.13);
  }
  .ex-status.s-server {
    background: rgba(251, 113, 133, 0.12);
  }
  .ex-name {
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ex-ct {
    color: var(--text-faint);
    font-size: var(--text-xs);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ex-dirty {
    flex-shrink: 0;
    padding: 1px 7px;
    border-radius: var(--r-full);
    background: rgba(251, 191, 36, 0.14);
    border: 1px solid rgba(251, 191, 36, 0.26);
    color: var(--warn);
    font-size: var(--text-2xs);
    font-weight: var(--weight-medium);
  }
  .ex-body {
    padding: var(--sp-5) var(--sp-6) var(--sp-6);
    border-top: 1px solid var(--border);
    background: rgba(var(--tint), 0.015);
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
  }
  .ex-body .body-pre {
    margin: 0;
  }
  .ex-fields {
    display: grid;
    grid-template-columns: minmax(130px, 1fr) 110px minmax(150px, 1.1fr);
    gap: var(--sp-5);
  }
  .ex-fields label,
  .edit-grid label,
  .edit-full {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .ex-fields label span,
  .edit-grid label span,
  .edit-full span {
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .ex-fields .input,
  .edit-grid .input {
    height: 30px;
    font-size: var(--text-sm);
  }
  .ex-area {
    width: 100%;
    min-height: 110px;
    resize: vertical;
    font-size: var(--text-sm);
    line-height: 1.6;
  }
  .ex-actions {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
  }
  .sec-toggle {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-4);
    width: 100%;
    padding: 0 0 var(--sp-3);
    margin-bottom: var(--sp-5);
    border: none;
    border-bottom: 1px solid var(--divider);
    background: transparent;
    color: var(--text);
    cursor: pointer;
    text-align: left;
  }
  .sec-toggle h3::before {
    content: "";
    width: 3px;
    height: 12px;
    border-radius: 2px;
    background: var(--grad-line-v);
  }
  .sec-body {
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
  }
  .sec-tools {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
  }
  .edit-card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
    padding: var(--sp-6);
    border-radius: var(--r-lg);
    border: 1px solid var(--accent-border);
    background: rgba(var(--accent-rgb), 0.05);
    box-shadow: 0 0 0 1px rgba(var(--accent-rgb), 0.08);
  }
  .edit-grid {
    display: grid;
    grid-template-columns: minmax(120px, 1fr) 110px minmax(150px, 1.2fr);
    gap: var(--sp-5);
  }
  .edit-grid.two {
    grid-template-columns: minmax(140px, 0.8fr) minmax(160px, 1.2fr);
  }
  .ref-list {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
  }
  .ref-item {
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
    overflow: hidden;
    transition: border-color var(--dur-2) var(--ease);
  }
  .ref-item:hover {
    border-color: var(--border-strong);
  }
  .ref-item.open {
    border-color: rgba(var(--accent-rgb), 0.3);
  }
  .ref-item .body-pre {
    margin: 0 var(--sp-6) var(--sp-6);
  }
  .ref-head {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    padding: 4px 8px 4px 4px;
  }
  .ref-toggle {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    height: 34px;
    padding: 0 8px;
    border: none;
    border-radius: var(--r-md);
    background: transparent;
    color: var(--text);
    font-size: var(--text-sm);
    text-align: left;
    cursor: pointer;
    transition: background var(--dur-1) var(--ease);
  }
  .ref-toggle:hover {
    background: var(--hover);
  }
  .ref-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    flex-shrink: 0;
    border-radius: var(--r-sm);
    background: var(--surface-2);
    border: 1px solid var(--border);
    color: var(--text-faint);
  }
  .ref-name {
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    flex-shrink: 0;
    max-width: 45%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ref-desc {
    color: var(--text-faint);
    font-size: var(--text-xs);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ref-act {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
  }
  .dp-badge {
    margin-left: 6px;
    font-size: 10px;
    font-weight: 400;
    color: var(--text-faint);
    background: var(--surface-2);
    padding: 1px 5px;
    border-radius: 3px;
  }
  .schema-tbl {
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    overflow: hidden;
    margin-top: 6px;
  }
  .st-h, .st-r {
    display: grid;
    grid-template-columns: minmax(140px, 1.4fr) 105px 52px minmax(100px, 1fr) minmax(120px, 1.3fr);
    align-items: center;
    gap: 8px;
    padding: 5px 10px;
    font-size: 11.5px;
    border-bottom: 1px solid var(--border-subtle, var(--border));
  }
  .st-h {
    background: var(--panel-inset);
    color: var(--text-faint);
    font-size: 11px;
  }
  .st-r:last-child { border-bottom: 0; }
  .st-k { color: var(--text-strong); }
  .st-t { color: var(--accent-ink); font-size: 11px; }
  .st-rq { color: var(--text-dim); font-size: 11px; }
  .st-v { color: var(--text-dim); font-size: 11px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .st-d { color: var(--text-faint); font-size: 11px; }
  .ex-schema-tag {
    font-size: 10px;
    color: var(--accent-ink);
    background: var(--accent-soft);
    padding: 1px 5px;
    border-radius: 3px;
  }
  .ex-schema-details {
    margin-top: 6px;
    font-size: 11.5px;
    color: var(--text-dim);
  }
  .ex-schema-details summary {
    cursor: pointer;
    padding: 4px 0;
  }
  .common-ref-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }
  .common-ref-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 8px;
    border-radius: 10px;
    font-size: 11px;
    color: var(--accent-ink);
    background: var(--accent-soft);
    border: 1px solid var(--accent-border);
  }
</style>
