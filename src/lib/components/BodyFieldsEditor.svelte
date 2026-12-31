<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import type { BodyField } from "../types";
  import Icon from "./Icon.svelte";
  import Select, { type SelectOption } from "./Select.svelte";

  interface Props {
    rows: BodyField[];
    mode: "formData" | "urlencoded";
  }
  let { rows, mode }: Props = $props();

  const KIND_OPTIONS: SelectOption[] = [
    { value: "text", label: "文本", icon: "doc" },
    { value: "file", label: "文件", icon: "file" },
  ];

  function addRow() {
    rows.push({ key: "", value: "", kind: "text", files: [], enabled: true });
  }
  function removeRow(i: number) {
    rows.splice(i, 1);
  }
  async function pickFiles(i: number) {
    try {
      const picked = await open({ multiple: true, title: "选择上传文件" });
      if (!picked) return;
      const list = Array.isArray(picked) ? picked : [picked];
      const row = rows[i];
      if (!row) return;
      row.files = [...new Set([...row.files, ...list])];
      row.kind = "file";
    } catch {
      /* dialog cancelled */
    }
  }
  function clearFiles(i: number) {
    const row = rows[i];
    if (row) row.files = [];
  }
  function setKind(i: number, kind: string) {
    const row = rows[i];
    if (!row) return;
    row.kind = kind;
    if (kind === "text") row.files = [];
  }
  function basename(p: string): string {
    const parts = p.split(/[\\/]/);
    return parts[parts.length - 1] || p;
  }
</script>

<div class="fields">
  <div class="fields-bar">
    <Icon name="info" size={12} />
    <span class="hint">
      {#if mode === "formData"}
        文本值支持 {"{{变量}}"} 替换；文件字段在发送时由 Rust 读取本机文件内容
      {:else}
        键值对将编码为 application/x-www-form-urlencoded；值支持 {"{{变量}}"} 替换
      {/if}
    </span>
  </div>

  {#if rows.length === 0}
    <div class="fields-empty">
      <span class="fields-empty-icon"><Icon name="list" size={18} /></span>
      <div class="fields-empty-text">
        <p class="fields-empty-title">暂无字段</p>
        <p class="hint">
          {mode === "formData"
            ? "添加文本字段或文件字段以构建 multipart/form-data 请求体"
            : "添加键值对以构建 application/x-www-form-urlencoded 请求体"}
        </p>
      </div>
      <button class="btn btn-subtle btn-sm" onclick={addRow}><Icon name="plus" size={13} /> 添加字段</button>
    </div>
  {:else}
    <div class="fields-table">
      <div class={["fields-head", { "with-kind": mode === "formData" }]}>
        <span class="col-en">启用</span>
        <span>KEY</span>
        <span>VALUE</span>
        {#if mode === "formData"}<span>类型</span>{/if}
        <span class="col-op">操作</span>
      </div>
      {#each rows as row, i (i)}
        <div class={["field-row", { "with-kind": mode === "formData", off: !row.enabled }]}>
          <span class="en-cell">
            <input type="checkbox" bind:checked={row.enabled} aria-label="启用该字段" title="启用该字段" />
          </span>
          <input
            class="input input-sm cell"
            placeholder="字段名"
            bind:value={row.key}
            spellcheck="false"
            autocomplete="off"
            aria-label="字段名"
          />
          {#if mode === "formData" && row.kind === "file"}
            <div class="file-cell">
              {#if row.files.length > 0}
                <div class="file-chips" title={row.files.join("\n")}>
                  {#each row.files as f, fi (f + "#" + fi)}
                    <span class="chip">
                      <Icon name="file" size={11} />
                      <span class="chip-name">{basename(f)}</span>
                      <button class="chip-x" onclick={() => row.files.splice(fi, 1)} aria-label="移除文件" title={f}>
                        <Icon name="close" size={10} />
                      </button>
                    </span>
                  {/each}
                </div>
              {:else}
                <span class="file-none">未选择文件</span>
              {/if}
              <button
                class="btn btn-ghost btn-sm pick-btn"
                onclick={() => pickFiles(i)}
                title="可多选；发送时由 Rust 读取文件内容"
              >
                <Icon name="upload" size={12} /> 选择文件
              </button>
              {#if row.files.length > 0}
                <button
                  class="icon-btn sm danger clear-files"
                  onclick={() => clearFiles(i)}
                  title="清空文件"
                  aria-label="清空文件"
                >
                  <Icon name="close" size={12} />
                </button>
              {/if}
            </div>
          {:else}
            <input
              class="input input-sm cell"
              placeholder={mode === "formData" ? "字段值（支持 {{变量}}）" : "值（支持 {{变量}}）"}
              bind:value={row.value}
              spellcheck="false"
              autocomplete="off"
              aria-label="字段值"
            />
          {/if}
          {#if mode === "formData"}
            <div class="kind-cell">
              <Select
                value={row.kind}
                options={KIND_OPTIONS}
                onchange={(v) => setKind(i, v)}
                size="sm"
                searchable={false}
                width="100%"
                minWidth={120}
                ariaLabel="字段类型"
              />
            </div>
          {/if}
          <span class="op-cell">
            <button class="icon-btn sm danger rm" onclick={() => removeRow(i)} title="删除" aria-label="删除该字段">
              <Icon name="close" size={13} />
            </button>
          </span>
        </div>
      {/each}
      <button class="add-btn" onclick={addRow}><Icon name="plus" size={13} /> 添加字段</button>
    </div>
  {/if}
</div>

<style>
  .fields {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    overflow-y: auto;
    padding-right: 2px;
    padding-bottom: 2px;
  }
  .fields-bar {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
    padding: 0 2px;
    color: var(--text-faint);
  }
  .fields-bar .hint {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .fields-table {
    flex-shrink: 0;
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel-inset);
    overflow: hidden;
  }
  .fields-head,
  .field-row {
    display: grid;
    grid-template-columns: 34px minmax(90px, 0.8fr) minmax(140px, 1.5fr) 30px;
    align-items: center;
    column-gap: var(--sp-3);
    padding: 0 8px;
  }
  .fields-head.with-kind,
  .field-row.with-kind {
    grid-template-columns: 34px minmax(80px, 0.72fr) minmax(150px, 1.4fr) 96px 30px;
  }
  .fields-head {
    height: 28px;
    background: var(--surface-1);
    border-bottom: 1px solid var(--divider);
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    text-transform: uppercase;
    color: var(--text-faint);
    white-space: nowrap;
  }
  .col-en,
  .col-op {
    text-align: center;
  }
  .field-row {
    min-height: 32px;
    padding-top: 2px;
    padding-bottom: 2px;
    border-bottom: 1px solid var(--divider);
    transition: background var(--dur-1) var(--ease);
  }
  .field-row:hover {
    background: var(--hover);
  }
  .en-cell,
  .op-cell {
    display: flex;
    align-items: center;
    justify-content: center;
    min-width: 0;
  }
  .field-row.off .cell,
  .field-row.off .file-cell,
  .field-row.off .kind-cell {
    opacity: 0.45;
  }
  .cell {
    height: 28px;
    min-width: 0;
    padding: 0 8px;
    border-color: transparent;
    background: transparent;
    box-shadow: none;
    font-family: var(--mono);
    font-size: var(--text-sm);
    color: var(--text);
  }
  .cell:hover {
    border-color: var(--border);
    background: var(--surface-1);
  }
  .cell:focus {
    border-color: rgba(var(--accent-rgb), 0.65);
    background: var(--surface-2);
    box-shadow: var(--ring);
  }
  .cell::placeholder {
    color: var(--text-faint);
    font-family: var(--font);
  }
  .kind-cell {
    min-width: 0;
  }
  .file-cell {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    min-height: 28px;
    padding: 2px 3px 2px 6px;
    border-radius: var(--r-sm);
    border: 1px solid transparent;
    transition:
      background var(--dur-1) var(--ease),
      border-color var(--dur-1) var(--ease),
      box-shadow var(--dur-2) var(--ease);
  }
  .file-cell:hover {
    border-color: var(--border);
    background: var(--surface-1);
  }
  .file-cell:focus-within {
    border-color: rgba(var(--accent-rgb), 0.65);
    background: var(--surface-2);
    box-shadow: var(--ring);
  }
  .file-chips {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    max-height: 60px;
    overflow-y: auto;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    max-width: 170px;
    height: 22px;
    padding: 0 2px 0 6px;
    border-radius: var(--r-sm);
    border: 1px solid rgba(var(--accent-rgb), 0.24);
    background: rgba(var(--accent-rgb), 0.12);
    color: var(--accent-ink);
    font-family: var(--mono);
    font-size: var(--text-xs);
    line-height: 1;
  }
  .chip-name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chip-x {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 16px;
    height: 16px;
    flex-shrink: 0;
    padding: 0;
    border: none;
    border-radius: var(--r-xs);
    background: transparent;
    color: var(--accent-ink);
    cursor: pointer;
    transition:
      background var(--dur-1) var(--ease),
      color var(--dur-1) var(--ease);
  }
  .chip-x:hover {
    background: rgba(251, 113, 133, 0.18);
    color: var(--danger);
  }
  .file-none {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .pick-btn {
    flex-shrink: 0;
    height: 24px;
    padding: 0 7px;
    gap: 4px;
    color: var(--text-dim);
  }
  .pick-btn:hover {
    color: var(--accent-ink);
    background: rgba(var(--accent-rgb), 0.1);
  }
  .clear-files {
    flex-shrink: 0;
  }
  .rm {
    opacity: 0;
    transition:
      opacity var(--dur-1) var(--ease),
      background var(--dur-1) var(--ease),
      color var(--dur-1) var(--ease);
  }
  .field-row:hover .rm,
  .field-row:focus-within .rm,
  .rm:focus-visible {
    opacity: 1;
  }
  .fields-empty {
    display: flex;
    align-items: center;
    gap: var(--sp-5);
    padding: var(--sp-7) var(--sp-6);
    border: 1px dashed var(--border-strong);
    border-radius: var(--r-md);
    background: var(--panel-inset);
  }
  .fields-empty-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 34px;
    height: 34px;
    flex-shrink: 0;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-2);
    color: var(--text-dim);
  }
  .fields-empty-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .fields-empty-title {
    margin: 0;
    font-size: var(--text-base);
    font-weight: var(--weight-medium);
    color: var(--text);
  }
  .fields-empty-text .hint {
    margin: 0;
  }
  .add-btn {
    display: flex;
    align-items: center;
    gap: 5px;
    width: 100%;
    height: 30px;
    padding: 0 10px;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    text-align: left;
    cursor: pointer;
    transition:
      color var(--dur-1) var(--ease),
      background var(--dur-1) var(--ease);
  }
  .add-btn:hover {
    color: var(--accent-ink);
    background: rgba(var(--accent-rgb), 0.07);
  }
</style>
