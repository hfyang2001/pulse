<script lang="ts">
  import { app } from "../store.svelte";
  import type { TabState } from "../store.svelte";
  import type { ModelReferenceItem } from "../types";
  import { api } from "../api";
  import { modelRefUri } from "../modelRef";
  import Modal from "./Modal.svelte";
  import Select, { type SelectOption } from "./Select.svelte";
  import SchemaTreeEditor from "./SchemaTreeEditor.svelte";
  import Icon from "./Icon.svelte";
  import { mergeSchemaWithExistingMeta, parseRootSchema, schemaFromSampleJson, type JsonObj } from "../schemaTree";

  interface Props {
    tab: TabState;
  }
  let { tab }: Props = $props();

  const meta = $derived(tab.modelMeta!);
  let saving = $state(false);
  let confirmDel = $state(false);
  let genOpen = $state(false);
  let genText = $state("");
  let genSource = $state("json");
  let genMode = $state("merge");
  let refs = $state<ModelReferenceItem[]>([]);
  let refsOpen = $state(true);
  let refsLoading = $state(false);
  let refsKey = $state("");

  const refUri = $derived(modelRefUri(meta.name || "模型"));
  const reqRefCount = $derived(refs.filter((r) => r.kind === "requestBody").length);
  const exRefCount = $derived(refs.filter((r) => r.kind === "responseExample").length);

  $effect(() => {
    const mid = meta.modelId ?? "";
    const pid = app.activeProjectId ?? "";
    void app.modelCascadeVersion;
    if (!mid || !pid) {
      refs = [];
      return;
    }
    const k = `${mid}:${app.modelCascadeVersion}:${app.dataModels.length}`;
    if (k === refsKey) return;
    refsKey = k;
    refsLoading = true;
    api
      .listModelReferences(pid, mid)
      .then((list) => {
        refs = list ?? [];
      })
      .catch(() => {
        refs = [];
      })
      .finally(() => {
        refsLoading = false;
      });
  });

  async function copyRefUri() {
    try {
      await navigator.clipboard.writeText(refUri);
      app.toast(`已复制引用地址 ${refUri}`, "ok");
    } catch {
      app.toast("复制失败，可手动选中引用地址复制", "err");
    }
  }

  const SOURCE_OPTIONS: SelectOption[] = [
    { value: "json", label: "JSON 报文（示例数据反推字段结构）" },
    { value: "schema", label: "JSON Schema（直接导入 Schema 结构）" },
  ];
  const MERGE_OPTIONS: SelectOption[] = [
    { value: "merge", label: "智能合并（保留已写的中文名、说明、示例值）" },
    { value: "replace", label: "覆盖全部字段（按新报文重建）" },
  ];

  function openGenModal() {
    genText = "";
    genOpen = true;
    // 自动尝试读取剪贴板预填（用户复制好 JSON 后打开即可一键生成）
    navigator.clipboard
      .readText()
      .then((t) => {
        if (!genText.trim() && t.trim() && (t.trim().startsWith("{") || t.trim().startsWith("["))) {
          genText = t.trim();
          if (t.trim().includes('"properties"') && t.trim().includes('"type"')) genSource = "schema";
        }
      })
      .catch(() => {});
  }

  async function pasteClipboard() {
    try {
      const t = await navigator.clipboard.readText();
      if (!t.trim()) {
        app.toast("剪贴板为空，请先复制一段 JSON 或 Schema 文本", "err");
        return;
      }
      genText = t.trim();
      app.toast("已从剪贴板读取内容", "ok");
    } catch {
      app.toast("无法读取剪贴板，请直接在文本框内 Ctrl+V 粘贴", "err");
    }
  }

  function countProps(root: JsonObj): number {
    const p = root.properties;
    if (!p || typeof p !== "object" || Array.isArray(p)) return 0;
    return Object.keys(p as Record<string, unknown>).length;
  }

  function applyGenerate() {
    const text = genText.trim();
    if (!text) {
      app.toast("请先粘贴 JSON 报文或 JSON Schema 内容", "err");
      return;
    }
    let incoming: JsonObj = {};
    if (genSource === "schema") {
      try {
        const parsed = JSON.parse(text) as JsonObj;
        incoming = parseRootSchema(JSON.stringify(parsed));
      } catch (e) {
        app.toast("JSON Schema 不是合法 JSON：" + (e instanceof Error ? e.message : String(e)), "err");
        return;
      }
    } else {
      // 容错：JSON 报文可能混杂日志/前后缀，先直接解析失败时提示用工具箱修复
      let sampleText = text;
      const firstBrace = text.indexOf("{");
      const firstBracket = text.indexOf("[");
      const start = firstBrace >= 0 && (firstBracket < 0 || firstBrace < firstBracket) ? firstBrace : firstBracket;
      if (start > 0) {
        const endBrace = Math.max(text.lastIndexOf("}"), text.lastIndexOf("]"));
        if (endBrace > start) sampleText = text.slice(start, endBrace + 1);
      }
      const r = schemaFromSampleJson(sampleText);
      if (r.error || !r.schema) {
        app.toast("未能从 JSON 报文推断结构：" + (r.error || "格式错误") + "（可在「工具」页用 JSON 修复后再导入）", "err");
        return;
      }
      incoming = parseRootSchema(r.schema);
    }

    let finalRoot = incoming;
    if (genMode === "merge") {
      const oldRoot = parseRootSchema(meta.schemaJson || '{"type":"object","properties":{}}');
      finalRoot = mergeSchemaWithExistingMeta(oldRoot, incoming);
    } else if (genSource === "schema") {
      // 覆盖模式下 Schema 保持完整（含 title/description 等关键字）
      try {
        finalRoot = JSON.parse(text) as JsonObj;
      } catch {
        finalRoot = incoming;
      }
    }
    meta.schemaJson = JSON.stringify(finalRoot, null, 2);
    genOpen = false;
    app.toast(`已生成字段结构（顶层 ${countProps(finalRoot)} 个字段），点击右上角「保存」落库`, "ok");
  }

  async function saveModel() {
    if (saving) return;
    saving = true;
    try {
      await app.saveModelTab(tab.key, {
        modelId: meta.modelId,
        name: meta.name,
        description: meta.description,
        schemaJson: meta.schemaJson,
        createdAt: meta.createdAt,
      });
    } finally {
      saving = false;
    }
  }

  function onDelModel() {
    if (!meta.modelId) return;
    if (!confirmDel) {
      confirmDel = true;
      setTimeout(() => (confirmDel = false), 3500);
      return;
    }
    void app.deleteModelById(meta.modelId);
  }
</script>

<div class="mte" data-testid="model-tab-editor">
  <div class="mt-head">
    <div class="mt-name-wrap">
      <input
        class="mt-name-in"
        bind:value={meta.name}
        placeholder="数据模型名称，建议使用代码模型名称或同义词"
        maxlength="80"
        spellcheck="false"
        aria-label="数据模型名称"
      />
      <span class={["mt-state", { dirty: app.dirty }]}>{app.dirty ? "未保存" : "已保存"}</span>
    </div>
    <div class="mt-actions">
      <button type="button" class="btn btn-primary btn-sm mt-save-btn" data-testid="save-model-btn" onclick={() => void saveModel()} disabled={saving}>
        <Icon name="save" size={13} /> {saving ? "保存中…" : "保 存"}
      </button>
      {#if meta.modelId}
        <button type="button" class={["btn btn-ghost btn-sm", { "danger-txt": confirmDel }]} onclick={onDelModel} title="删除此数据模型（引用它的接口和参考响应会自动解除引用并保留字段快照）">
          <Icon name="trash" size={12} /> {confirmDel ? "确认删除" : "删除模型"}
        </button>
      {/if}
    </div>
  </div>

  <div class="mt-sub">
    <span class="share-badge" title="数据模型保存在当前项目内，项目内所有接口设计共享可用"><Icon name="globe" size={11} /> 项目内共享</span>
    <input
      class="mt-desc-in"
      bind:value={meta.description}
      placeholder="模型说明（可选，如：统一授信响应包装体）"
      spellcheck="false"
      aria-label="数据模型说明"
    />
    <button type="button" class="ref-uri-chip mono" data-testid="model-ref-uri-chip" onclick={() => void copyRefUri()} title="数据模型引用地址（$ref）。点击复制；在接口设计的「引用数据模型」中选择本模型即建立关联">
      <Icon name="link" size={11} /> {refUri}
    </button>
    <button type="button" class="btn btn-subtle btn-sm" data-testid="gen-from-json-btn" onclick={openGenModal} title="粘贴 JSON 示例报文或 JSON Schema 自动生成字段结构树">
      <Icon name="wand" size={12} /> 通过 JSON 生成
    </button>
  </div>

  <div class="mt-refs" data-testid="model-refs-panel">
    <button type="button" class="mtr-head" onclick={() => (refsOpen = !refsOpen)} aria-expanded={refsOpen}>
      <Icon name={refsOpen ? "chevronDown" : "chevronRight"} size={12} />
      <Icon name="database" size={12} />
      <span>引用与自动同步</span>
      {#if meta.modelId}
        <span class="mtr-badge">{reqRefCount} 个接口 Body · {exRefCount} 个参考响应</span>
      {:else}
        <span class="mtr-badge muted">保存模型后即可在接口中引用</span>
      {/if}
    </button>
    {#if refsOpen}
      <div class="mtr-body">
        <p class="mtr-tip">在接口「设计 → Body / 参考响应 → 引用数据模型」中选择本模型后，<strong>保存模型会自动级联更新所有引用位置</strong>（接口运行 Body 只补齐新增字段，不覆盖已填值）。</p>
        {#if meta.modelId && refs.length > 0}
          <div class="mtr-list">
            {#each refs as r (r.kind + ":" + r.interfaceId + ":" + r.exampleId)}
              <button type="button" class="mtr-item" data-testid="model-ref-item" onclick={() => app.openModelReference(r)} title="点击跳转到引用位置">
                <Icon name={r.kind === "requestBody" ? "braces" : "file"} size={12} />
                <span class="mtr-name">{r.name}</span>
                <span class="mtr-kind">{r.kind === "requestBody" ? "请求体" : "响应"}</span>
              </button>
            {/each}
          </div>
        {:else if meta.modelId && refsLoading}
          <div class="mtr-empty">正在查询引用位置…</div>
        {:else if meta.modelId}
          <div class="mtr-empty">暂无接口引用此模型。去任意接口的「设计」页选择「引用数据模型」即可建立关联。</div>
        {/if}
      </div>
    {/if}
  </div>

  <div class="mt-tree">
    <SchemaTreeEditor
      variant="model"
      value={meta.schemaJson}
      onChange={(v) => (meta.schemaJson = v)}
      height="100%"
    />
  </div>
</div>

{#if genOpen}
  <Modal title="通过 JSON / Schema 生成字段结构" width={760} onclose={() => (genOpen = false)}>
    <div class="gen-body">
      <div class="gen-opts">
        <div class="go-field">
          <span class="go-lbl">来源格式</span>
          <Select value={genSource} options={SOURCE_OPTIONS} onchange={(v) => (genSource = v)} width="290px" searchable={false} ariaLabel="来源格式" />
        </div>
        <div class="go-field">
          <span class="go-lbl">写入方式</span>
          <Select value={genMode} options={MERGE_OPTIONS} onchange={(v) => (genMode = v)} width="300px" searchable={false} ariaLabel="写入方式" />
        </div>
        <button type="button" class="btn btn-ghost btn-sm clip-btn" onclick={() => void pasteClipboard()}>
          <Icon name="copy" size={12} /> 从剪贴板读取
        </button>
      </div>
      <textarea
        class="input mono gen-ta"
        bind:value={genText}
        rows="13"
        placeholder={genSource === "json"
          ? '粘贴示例 JSON 报文，例如：\n{\n  "code": "0000",\n  "data": { "userId": 1001, "userName": "张三", "tags": ["新车"] }\n}\n打开弹窗时会自动预读剪贴板中的 JSON。'
          : '粘贴标准 JSON Schema JSON 文本：\n{\n  "type": "object",\n  "properties": { "code": { "type": "string", "title": "状态码" } }\n}'}
        spellcheck="false"
        aria-label="生成结构源文本"
      ></textarea>
      <p class="gen-tip">提示：智能合并模式会保留当前表格里已经填写的中文名（title）、说明（description）和示例/Mock 值，仅补充新报文中出现的字段；原有已勾选必填项也会保留。</p>
    </div>
    {#snippet footer()}
      <button type="button" class="btn btn-ghost" onclick={() => (genOpen = false)}>取消</button>
      <button type="button" class="btn btn-primary" onclick={applyGenerate} disabled={!genText.trim()}>
        <Icon name="check" size={13} /> 确 定
      </button>
    {/snippet}
  </Modal>
{/if}

<style>
  .mte {
    flex: 1;
    min-height: 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    background: var(--surface-1);
    border-top: 0;
  }
  .mt-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 14px 6px;
    flex-shrink: 0;
  }
  .mt-name-wrap {
    display: flex;
    align-items: center;
    gap: 10px;
    flex: 1;
    min-width: 0;
  }
  .mt-name-in {
    flex: 1;
    min-width: 0;
    height: 32px;
    border: 1px solid transparent;
    border-radius: var(--r-sm, 6px);
    background: transparent;
    color: var(--text-strong);
    font-size: 17px;
    font-weight: var(--weight-semibold);
    padding: 0 8px;
    outline: none;
  }
  .mt-name-in:hover {
    background: var(--surface-2);
  }
  .mt-name-in:focus {
    background: var(--surface-2);
    border-color: rgba(var(--accent-rgb), 0.55);
  }
  .mt-name-in::placeholder {
    font-weight: var(--weight-regular);
    font-size: 15px;
    color: var(--text-faint);
  }
  .mt-state {
    flex-shrink: 0;
    font-size: 11px;
    color: var(--text-faint);
  }
  .mt-state.dirty {
    color: var(--warn);
  }
  .mt-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }
  .mt-save-btn {
    min-width: 86px;
  }
  .danger-txt {
    color: var(--danger);
  }
  .mt-sub {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 14px 10px;
    flex-shrink: 0;
    flex-wrap: wrap;
  }
  .share-badge {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    color: var(--text-dim);
    background: var(--surface-2);
    padding: 3px 8px;
    border-radius: 10px;
    flex-shrink: 0;
  }
  .mt-desc-in {
    flex: 1;
    min-width: 200px;
    height: 28px;
    border: 0;
    background: transparent;
    color: var(--text);
    font-size: var(--text-xs);
    outline: none;
  }
  .mt-desc-in::placeholder {
    color: var(--text-faint);
  }
  .ref-uri-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 26px;
    padding: 0 9px;
    border-radius: 13px;
    border: 1px solid rgba(var(--accent-rgb), 0.3);
    background: var(--accent-soft);
    color: var(--accent-ink);
    font-size: 11px;
    cursor: pointer;
    white-space: nowrap;
  }
  .ref-uri-chip:hover {
    border-color: rgba(var(--accent-rgb), 0.6);
  }
  .mt-refs {
    flex-shrink: 0;
    margin: 0 14px 8px;
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel-inset);
    overflow: hidden;
  }
  .mtr-head {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    height: 30px;
    padding: 0 10px;
    border: 0;
    background: var(--surface-1);
    color: var(--text);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    cursor: pointer;
  }
  .mtr-badge {
    margin-left: 6px;
    font-size: 11px;
    font-weight: normal;
    color: var(--accent-ink);
  }
  .mtr-badge.muted {
    color: var(--text-faint);
  }
  .mtr-body {
    padding: 6px 10px 9px;
    border-top: 1px solid var(--border);
  }
  .mtr-tip {
    margin: 2px 0 6px;
    font-size: 11px;
    line-height: 1.55;
    color: var(--text-dim);
  }
  .mtr-list {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    max-height: 74px;
    overflow-y: auto;
  }
  .mtr-item {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 25px;
    padding: 0 8px;
    border: 1px solid var(--border);
    border-radius: var(--r-sm, 6px);
    background: var(--surface-1);
    color: var(--text);
    font-size: 11px;
    cursor: pointer;
  }
  .mtr-item:hover {
    border-color: rgba(var(--accent-rgb), 0.5);
    color: var(--accent-ink);
  }
  .mtr-kind {
    color: var(--text-faint);
    font-size: 10px;
  }
  .mtr-empty {
    font-size: 11px;
    color: var(--text-faint);
    padding: 2px 0;
  }
  .mt-tree {
    flex: 1;
    min-height: 0;
    padding: 0 14px 12px;
    display: flex;
    flex-direction: column;
  }
  .mt-tree :global(.ste) {
    flex: 1;
    min-height: 0;
  }
  .gen-body {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .gen-opts {
    display: flex;
    align-items: flex-end;
    flex-wrap: wrap;
    gap: 12px;
  }
  .go-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .go-lbl {
    font-size: 11px;
    color: var(--text-faint);
  }
  .clip-btn {
    margin-left: auto;
  }
  .gen-ta {
    font-size: var(--text-xs);
    resize: vertical;
  }
  .gen-tip {
    margin: 0;
    font-size: 11px;
    color: var(--text-faint);
    line-height: 1.6;
  }
</style>
