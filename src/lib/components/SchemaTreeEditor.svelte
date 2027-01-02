<script lang="ts">
  import { app } from "../store.svelte";
  import {
    addChildField,
    addSiblingField,
    clone,
    flattenSchema,
    parseRootSchema,
    removeField,
    schemaFromSampleJson,
    schemaTypeOptions,
    updateField,
    type JsonObj,
  } from "../schemaTree";
  import { exampleJson } from "../schemaExample";
  import MockValueInput from "./MockValueInput.svelte";
  import Icon from "./Icon.svelte";
  import Select from "./Select.svelte";
  import CodeEditor from "./CodeEditor.svelte";

  interface Props {
    value: string;
    onChange: (next: string) => void;
    height?: string;
    variables?: string[];
    /** design 保持原接口设计列布局；model 增加「中文名(title)」列与根节点条 */
    variant?: "design" | "model";
    /** 引用数据模型时为只读（结构由模型维护），仅允许展开/折叠与预览 */
    readonly?: boolean;
  }
  let { value, onChange, height = "300px", variables = [], variant = "design", readonly = false }: Props = $props();

  let rootObj = $state<JsonObj>({ type: "object", properties: {} });
  let lastEmitted = "";
  let inited = false;
  let collapsed = $state<string[]>([]);
  let mode = $state<"tree" | "json" | "example">("tree");

  $effect(() => {
    const v = value;
    if (!inited || v !== lastEmitted) {
      inited = true;
      rootObj = parseRootSchema(v);
      lastEmitted = v;
    }
  });

  const nodes = $derived(flattenSchema(rootObj, collapsed));
  const typeOptions = schemaTypeOptions();
  const itemTypeOptions = typeOptions.filter((t) => t.value !== "array");

  function emit(next: JsonObj) {
    rootObj = next;
    const text = JSON.stringify(next, null, 2);
    lastEmitted = text;
    onChange(text);
  }

  function toggleCollapse(path: string[]) {
    const k = JSON.stringify(path);
    collapsed = collapsed.includes(k) ? collapsed.filter((x) => x !== k) : [...collapsed, k];
  }

  function doAddChild(path: string[]) {
    const next = addChildField(rootObj, path);
    collapsed = collapsed.filter((c) => c !== JSON.stringify(path));
    emit(next);
  }

  function doRemove(path: string[]) {
    emit(removeField(rootObj, path));
  }

  function doImportSampleJson() {
    // 弹出小输入提示太繁琐：优先从剪贴板读取示例 JSON 并导入，若失败给出清晰指引
    navigator.clipboard
      .readText()
      .then((text) => {
        if (!text.trim()) {
          app.toast("剪贴板为空，请先复制一段 JSON 示例再点此按钮", "err");
          return;
        }
        const r = schemaFromSampleJson(text);
        if (r.error || !r.schema) {
          app.toast("未能从剪贴板推断结构：" + (r.error || "格式错误"), "err");
          return;
        }
        const next = parseRootSchema(r.schema);
        emit(next);
        app.toast("已根据剪贴板 JSON 示例生成字段结构", "ok");
      })
      .catch(() => app.toast("读取剪贴板失败，请改用「Schema JSON」页签粘贴", "err"));
  }

  function formatSchemaJsonText(v: string) {
    try {
      const parsed = JSON.parse(v || "{}");
      emit(parsed);
      app.toast("Schema JSON 已格式化", "ok");
    } catch (e) {
      app.toast("JSON 语法有误：" + (e as Error).message, "err");
    }
  }

  // 点击「换一批」时递增，触发示例预览重新展开 {{$uuid}} 等动态变量
  let previewTick = $state(0);

  const previewText = $derived.by(() => {
    void previewTick;
    try {
      return exampleJson(JSON.stringify(rootObj));
    } catch {
      return "{}";
    }
  });

  async function copyPreview() {
    try {
      await navigator.clipboard.writeText(previewText);
      app.toast("已复制示例 JSON", "ok");
    } catch {
      app.toast("复制失败", "err");
    }
  }
</script>

<div class={["ste", { ro: readonly }]} style="height: {height}">
  <div class="ste-bar">
    <div class="seg">
      <button type="button" class={["seg-b", { on: mode === "tree" }]} onclick={() => (mode = "tree")}>
        <Icon name="list" size={11} /> 字段结构
      </button>
      <button type="button" class={["seg-b", { on: mode === "json" }]} onclick={() => (mode = "json")}>
        <Icon name="code" size={11} /> Schema JSON
      </button>
      <button type="button" class={["seg-b", { on: mode === "example" }]} onclick={() => (mode = "example")}>
        <Icon name="eye" size={11} /> 示例预览
      </button>
    </div>
    <span class="sp"></span>
    {#if readonly}
      <span class="ro-tip"><Icon name="lock" size={11} /> 跟随模型只读</span>
    {:else if mode === "tree"}
      <button type="button" class="btn btn-ghost btn-sm" onclick={doImportSampleJson} title="把剪贴板中的示例 JSON 自动转成字段类型结构（支持容错 JSON）"> 示例导入</button>
      <button
        type="button"
        class="btn btn-subtle btn-sm"
        onclick={() => emit(addChildField(rootObj, []))}
      >
        <Icon name="plus" size={11} /> 添加字段
      </button>
    {:else if mode === "json"}
      <button type="button" class="btn btn-ghost btn-sm" onclick={() => formatSchemaJsonText(value)}>格式化</button>
    {/if}
  </div>

  <div class="ste-body">
    {#if mode === "tree"}
      <div class="tree-scroll">
        {#if variant === "model"}
          <div class="root-banner">
            <span class="rb-tag">根节点</span>
            <span class="rb-type mono">{rootObj.type === "array" ? "array" : "object"}</span>
            <span class="rb-tip">左侧小三角展开嵌套对象/数组字段；「Mock / 示例」可直接输入固定值，或点右侧箭头选择 UUID、数值、邮箱、地址等动态变量（写入 example，预览时随机生成）</span>
          </div>
        {/if}
        {#if nodes.length === 0}
          <div class="empty-tree">
            <p>暂无字段定义</p>
            <span>点击右上「添加一级字段」逐行设计，或先写好示例报文后一键生成字段结构</span>
          </div>
        {:else}
          <div class={["t-grid", "t-head", { mgrid: variant === "model" }]}>
            <span>字段名</span>
            <span>类型</span>
            <span class="c">必填</span>
            <span>{variant === "model" ? "Mock / 示例" : "示例值"}</span>
            {#if variant === "model"}<span>中文名</span>{/if}
            <span>说明</span>
            <span class="c">操作</span>
          </div>
          {#each nodes as node, i (i)}
            <div class={["t-grid", "t-row", { mgrid: variant === "model" }]}>
              <div class="c-name" style="padding-left: {node.depth * 16}px">
                {#if node.childCount > 0 || node.type === "object" || node.type === "array"}
                  <button type="button" class="tw-btn" onclick={() => toggleCollapse(node.path)} title={node.collapsed ? "展开子字段" : "折叠子字段"} aria-label={node.collapsed ? "展开子字段" : "折叠子字段"}>
                    <Icon name={node.collapsed ? "chevronRight" : "chevronDown"} size={11} />
                  </button>
                {:else}
                  <span class="tw-dot"></span>
                {/if}
                <input
                  class="cell-in mono"
                  value={node.key}
                  disabled={!node.nameEditable}
                  placeholder="字段名"
                  aria-label="字段名"
                  oninput={(e) => emit(updateField(rootObj, node.path, { name: e.currentTarget.value }))}
                />
              </div>
              <div class="c-type">
                <div class="type-wrap">
                  <Select
                    variant={variant === "model" ? "ghost" : "default"}
                    value={node.type}
                    options={typeOptions}
                    width={node.type === "array" ? "62px" : "100%"}
                    size="sm"
                    searchable={false}
                    ariaLabel="字段类型"
                    onchange={(v) => emit(updateField(rootObj, node.path, { type: v }))}
                  />
                  {#if node.type === "array"}
                    <span class="arr-lt">&lt;</span>
                    <Select
                      variant={variant === "model" ? "ghost" : "default"}
                      value={node.itemType}
                      options={itemTypeOptions}
                      width="66px"
                      size="sm"
                      searchable={false}
                      ariaLabel="数组元素类型"
                      onchange={(v) => emit(updateField(rootObj, node.path, { itemType: v }))}
                    />
                    <span class="arr-lt">&gt;</span>
                  {/if}
                </div>
              </div>
              <div class="c">
                {#if variant === "model"}
                  {#if node.requiredEditable}
                    <button
                      type="button"
                      class={["req-star", { on: node.required }]}
                      onclick={() => emit(updateField(rootObj, node.path, { required: !node.required }))}
                      title={node.required ? "必填（点击取消必填）" : "非必填（点击设为必填）"}
                      aria-label="字段必填切换"
                      aria-pressed={node.required}
                    >*</button>
                  {:else}
                    <span class="req-dash">—</span>
                  {/if}
                {:else if node.requiredEditable}
                  <input
                    type="checkbox"
                    checked={node.required}
                    title="是否必填（写入 JSON Schema 的 required 数组）"
                    aria-label="字段必填"
                    onchange={(e) => emit(updateField(rootObj, node.path, { required: e.currentTarget.checked }))}
                  />
                {/if}
              </div>
              <div>
                {#if node.type === "object" || node.type === "array"}
                  <input class="cell-in mono" value="" placeholder="—" disabled aria-label="示例值" />
                {:else}
                  <MockValueInput
                    value={node.example}
                    onChange={(v) => emit(updateField(rootObj, node.path, { example: v }))}
                    placeholder={variant === "model" ? "固定值 / 点击选择 Mock 变量" : "示例值 / 点击选择动态变量"}
                    disabled={readonly}
                    variant="cell"
                    ariaLabel={`${node.key} 示例值`}
                    title={variant === "model"
                      ? "可直接输入固定字符串，或点击右侧箭头选择 UUID、数值、邮箱、地址等动态变量（存入字段 Schema 的 example，预览 / 自动生成时随机解析）"
                      : "可直接输入固定值，或点击右侧箭头选择动态变量"}
                  />
                {/if}
              </div>
              {#if variant === "model"}
                <div>
                  <input
                    class="cell-in cn-in"
                    value={node.title}
                    placeholder="中文名"
                    aria-label="字段中文名"
                    title="字段中文名称（对应 JSON Schema 的 title 属性）"
                    oninput={(e) => emit(updateField(rootObj, node.path, { title: e.currentTarget.value }))}
                  />
                </div>
              {/if}
              <div>
                <input
                  class="cell-in"
                  value={node.description}
                  placeholder="字段说明…"
                  aria-label="字段说明"
                  oninput={(e) => emit(updateField(rootObj, node.path, { description: e.currentTarget.value }))}
                />
              </div>
              <div class="c ops">
                {#if node.canAddChild}
                  <button type="button" class="op-btn" onclick={() => doAddChild(node.path)} title={node.type === "array" ? "为数组元素对象添加子字段" : "添加子字段"} aria-label="添加子字段">
                    <Icon name="plus" size={11} />
                  </button>
                {/if}
                <button type="button" class="op-btn" onclick={() => emit(addSiblingField(rootObj, node.path))} title="在下方插入同级字段" aria-label="添加同级字段">
                  <Icon name="copy" size={10} />
                </button>
                <button type="button" class="op-btn danger" onclick={() => doRemove(node.path)} title="删除该字段" aria-label="删除字段">
                  <Icon name="close" size={11} />
                </button>
              </div>
            </div>
          {/each}
        {/if}
      </div>
    {:else if mode === "json"}
      <div class="json-edit">
        <CodeEditor lang="json" value={value} {variables} onChange={(v) => onChange(v)} />
      </div>
    {:else}
      <div class="example-view">
        <div class="ev-bar">
          <span>根据当前 JSON Schema 实时生成的示例报文（<code>{"{{$uuid}}"}</code> 等动态变量每次预览随机生成）</span>
          <div class="ev-actions">
            <button type="button" class="btn btn-ghost btn-sm" onclick={() => (previewTick += 1)} title="重新随机生成动态变量">
              <Icon name="refresh" size={11} /> 换一批
            </button>
            <button type="button" class="btn btn-ghost btn-sm" onclick={copyPreview}><Icon name="copy" size={11} /> 复制示例</button>
          </div>
        </div>
        <pre class="mono ev-pre">{previewText}</pre>
      </div>
    {/if}
  </div>
</div>

<style>
  .ste {
    display: flex;
    flex-direction: column;
    min-height: 0;
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel-inset);
    overflow: hidden;
  }
  .ro-tip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    color: var(--accent-ink);
  }
  .ste.ro .t-row .cell-in,
  .ste.ro .t-row .type-wrap,
  .ste.ro .t-row input[type="checkbox"],
  .ste.ro .t-row .req-star,
  .ste.ro .t-row .ops,
  .ste.ro .json-edit {
    pointer-events: none;
  }
  .ste.ro .t-row .ops {
    visibility: hidden;
  }
  .ste-bar {
    flex-shrink: 0;
    overflow-x: auto;
    scrollbar-width: none;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 36px;
    padding: 0 8px;
    border-bottom: 1px solid var(--border);
    background: var(--surface-1);
  }
  .seg {
    display: inline-flex;
    gap: 2px;
    padding: 2px;
    border-radius: var(--r-sm);
    background: var(--panel-inset);
    border: 1px solid var(--border);
  }
  .seg-b {
    white-space: nowrap;
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 21px;
    padding: 0 8px;
    border: 0;
    border-radius: 3px;
    background: transparent;
    color: var(--text-dim);
    font-size: 11px;
    cursor: pointer;
  }
  .seg-b.on {
    background: var(--panel);
    color: var(--accent-ink);
    font-weight: 500;
  }
  .sp {
    flex: 1;
  }
  .ste-body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .tree-scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }
  .t-grid {
    min-width: 580px;
    display: grid;
    grid-template-columns: minmax(170px, 1.35fr) 140px 42px minmax(110px, 1fr) minmax(130px, 1.2fr) 84px;
    align-items: center;
    gap: 6px;
    padding: 3px 8px;
    border-bottom: 1px solid var(--border);
  }
  .t-head {
    position: sticky;
    top: 0;
    z-index: 5;
    height: 28px;
    background: var(--panel-inset);
    font-size: 10.5px;
    color: var(--text-faint);
  }
  .t-row:hover {
    background: rgba(var(--accent-rgb), 0.04);
  }
  .c {
    text-align: center;
  }
  .c-name {
    display: flex;
    align-items: center;
    gap: 3px;
    min-width: 0;
  }
  .tw-btn {
    width: 18px;
    height: 20px;
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: 0;
    background: transparent;
    color: var(--text-faint);
    cursor: pointer;
    padding: 0;
  }
  .tw-btn:hover {
    color: var(--accent-ink);
  }
  .tw-dot {
    width: 18px;
    flex-shrink: 0;
    text-align: center;
  }
  .tw-dot::after {
    content: "";
    display: inline-block;
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: var(--text-faint);
    opacity: 0.5;
    vertical-align: middle;
  }
  .type-wrap {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .arr-lt {
    font-size: 10px;
    color: var(--text-faint);
  }
  .cell-in {
    width: 100%;
    height: 25px;
    padding: 0 6px;
    border: 1px solid transparent;
    border-radius: var(--r-xs);
    background: transparent;
    color: var(--text);
    font-size: 11.5px;
    outline: none;
  }
  .cell-in:hover {
    border-color: var(--border);
  }
  .cell-in:focus {
    background: var(--inset);
    border-color: var(--accent);
  }
  .cell-in:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .ops {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 2px;
  }
  .op-btn {
    width: 22px;
    height: 22px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: 3px;
    background: transparent;
    color: var(--text-faint);
    cursor: pointer;
    padding: 0;
  }
  .op-btn:hover {
    background: var(--surface-2);
    color: var(--accent-ink);
  }
  .op-btn.danger:hover {
    color: var(--danger);
  }
  .empty-tree {
    padding: 30px 16px;
    text-align: center;
    color: var(--text-faint);
    font-size: var(--text-xs);
  }
  .empty-tree p {
    margin: 0 0 6px;
    color: var(--text-dim);
    font-weight: 500;
  }
  .json-edit {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    border: 0;
  }
  .example-view {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .ev-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 6px 10px;
    font-size: 11px;
    color: var(--text-faint);
  }
  .ev-actions {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }
  .ev-pre {
    flex: 1;
    margin: 0;
    overflow: auto;
    padding: 8px 12px;
    background: var(--inset);
    font-size: 12px;
    line-height: 1.55;
    color: var(--text-code);
  }
  .ste-bar > .btn,
  .ste-bar :global(.btn) {
    white-space: nowrap;
    flex-shrink: 0;
  }

  .t-grid.mgrid {
    grid-template-columns: minmax(150px, 1.25fr) 140px 36px minmax(92px, 0.9fr) minmax(86px, 0.8fr) minmax(110px, 1.1fr) 84px;
  }
  .root-banner {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 10px;
    border-bottom: 1px solid var(--border);
    background: rgba(var(--accent-rgb), 0.04);
  }
  .rb-tag {
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--accent-ink);
    background: rgba(var(--accent-rgb), 0.14);
    padding: 2px 8px;
    border-radius: 4px;
  }
  .rb-type {
    font-size: var(--text-xs);
    color: var(--accent-ink);
    font-weight: 600;
  }
  .rb-tip {
    font-size: 11px;
    color: var(--text-faint);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cn-in {
    font-family: var(--font);
  }
  .ste:has(.mgrid) .t-row .cell-in {
    background: transparent !important;
    border-color: transparent !important;
    box-shadow: none;
  }
  .ste:has(.mgrid) .t-row .cell-in:hover {
    background: rgba(var(--tint), 0.04) !important;
  }
  .ste:has(.mgrid) .t-row .cell-in:focus {
    background: var(--surface-2) !important;
    border-color: rgba(var(--accent-rgb), 0.55) !important;
  }
  .ste:has(.mgrid) .t-row:hover {
    background: rgba(var(--accent-rgb), 0.035);
  }
  .ste:has(.mgrid) .type-wrap :global(.sel),
  .ste:has(.mgrid) .type-wrap :global(button) {
    background: transparent !important;
    border-color: transparent !important;
    box-shadow: none !important;
  }
  .req-star {
    width: 22px;
    height: 22px;
    border-radius: 50%;
    border: 0;
    background: transparent;
    font-size: 18px;
    line-height: 1;
    font-weight: 700;
    color: rgba(148, 163, 184, 0.45);
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding-bottom: 4px;
  }
  .req-star:hover {
    background: rgba(239, 68, 68, 0.1);
    color: var(--danger);
  }
  .req-star.on {
    color: var(--danger);
  }
  .req-dash {
    color: var(--text-faint);
    font-size: 11px;
  }
</style>
