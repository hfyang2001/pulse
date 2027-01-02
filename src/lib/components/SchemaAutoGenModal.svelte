<script lang="ts">
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";
  import {
    SCHEMA_GEN_MODES,
    exampleJson,
    loadSchemaGenMode,
    saveSchemaGenMode,
    type SchemaGenerateMode,
  } from "../schemaExample";

  interface Props {
    schemaText: string;
    onClose: () => void;
    onApply: (json: string, mode: SchemaGenerateMode) => void;
  }
  let { schemaText, onClose, onApply }: Props = $props();

  let mode = $state<SchemaGenerateMode>(loadSchemaGenMode());
  let refreshTick = $state(0);

  const result = $derived.by(() => {
    void refreshTick;
    const src = schemaText.trim();
    if (!src) return { ok: false, text: "", error: "当前还没有可用的字段结构，请先在「设计」中定义请求 Body 字段。" };
    try {
      return { ok: true, text: exampleJson(src, mode), error: "" };
    } catch (e) {
      return { ok: false, text: "", error: "字段结构不是合法的 JSON Schema：" + (e instanceof Error ? e.message : String(e)) };
    }
  });

  function apply() {
    if (!result.ok) return;
    saveSchemaGenMode(mode);
    onApply(result.text, mode);
  }
</script>

<Modal title="自动生成设置" width={760} onclose={onClose}>
  <div class="ag-wrap" data-testid="schema-auto-gen-modal">
    <p class="ag-desc">根据当前 Body 字段结构自动生成一份请求数据并填入「运行 Body」，选择生成策略：</p>

    <div class="ag-modes" role="radiogroup" aria-label="自动生成策略">
      {#each SCHEMA_GEN_MODES as m (m.id)}
        <button
          type="button"
          role="radio"
          aria-checked={mode === m.id}
          class={["ag-mode", { active: mode === m.id }]}
          onclick={() => (mode = m.id)}
          data-testid={`schema-gen-mode-${m.id}`}
        >
          <span class="ag-radio" aria-hidden="true">{#if mode === m.id}<span class="ag-dot"></span>{/if}</span>
          <span class="ag-mode-body">
            <span class="ag-mode-label">{m.label}</span>
            <span class="ag-mode-desc">{m.desc}</span>
          </span>
        </button>
      {/each}
    </div>

    <div class="ag-preview">
      <div class="ag-preview-head">
        <span class="ag-preview-title"><Icon name="braces" size={12} /> 生成预览</span>
        <button type="button" class="btn btn-ghost btn-sm" onclick={() => (refreshTick += 1)} title="重新随机生成动态变量">
          <Icon name="refresh" size={11} /> 换一批
        </button>
      </div>
      {#if result.ok}
        <pre class="ag-code mono selectable" data-testid="schema-auto-gen-preview">{result.text}</pre>
      {:else}
        <p class="ag-err" role="alert"><Icon name="warning" size={13} /> {result.error}</p>
      {/if}
    </div>
    <p class="ag-tip">包含 <code>{"{{$uuid}}"}</code>、<code>{"{{$email}}"}</code> 等动态变量的字段会在生成 / 每次「换一批」时得到新随机值；填回 Body 后发送请求仍会按当前设置重新解析动态值。</p>
  </div>

  {#snippet footer()}
    <button type="button" class="btn btn-ghost" onclick={onClose}>取消</button>
    <button type="button" class="btn btn-primary" data-testid="schema-auto-gen-apply" disabled={!result.ok} onclick={apply}>
      <Icon name="wand" size={13} /> 生成并填入运行 Body
    </button>
  {/snippet}
</Modal>

<style>
  .ag-wrap {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .ag-desc {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--text-dim);
    line-height: var(--lh-base);
  }
  .ag-modes {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .ag-mode {
    display: flex;
    align-items: flex-start;
    gap: 9px;
    width: 100%;
    padding: 9px 11px;
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--surface-1);
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }
  .ag-mode:hover {
    border-color: var(--border-strong);
    background: var(--panel);
  }
  .ag-mode.active {
    border-color: var(--accent);
    background: var(--accent-soft);
  }
  .ag-radio {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 15px;
    height: 15px;
    margin-top: 1px;
    border-radius: 50%;
    border: 1.5px solid var(--border-strong);
    background: var(--panel);
  }
  .ag-mode.active .ag-radio {
    border-color: var(--accent);
  }
  .ag-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent);
  }
  .ag-mode-body {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .ag-mode-label {
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
  }
  .ag-mode-desc {
    font-size: var(--text-xs);
    color: var(--text-dim);
    line-height: var(--lh-base);
  }
  .ag-preview {
    display: flex;
    flex-direction: column;
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel-inset);
    overflow: hidden;
  }
  .ag-preview-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 6px 10px;
    border-bottom: 1px solid var(--divider);
  }
  .ag-preview-title {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--text-dim);
  }
  .ag-code {
    margin: 0;
    padding: 10px 12px;
    max-height: 240px;
    overflow: auto;
    font-family: var(--mono);
    font-size: 12px;
    line-height: 1.55;
    color: var(--text-code);
    white-space: pre;
  }
  .ag-err {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 14px 12px;
    font-size: var(--text-sm);
    color: var(--danger);
  }
  .ag-tip {
    margin: 0;
    font-size: 11px;
    color: var(--text-faint);
    line-height: var(--lh-base);
  }
  .ag-tip code {
    font-family: var(--mono);
    color: var(--accent-ink);
  }
</style>
