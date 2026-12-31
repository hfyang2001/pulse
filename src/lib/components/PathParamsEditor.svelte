<script lang="ts">
  import { untrack } from "svelte";
  import { findPathParams, pathPart, substitutePathParams } from "../pathParams";
  import Icon from "./Icon.svelte";

  interface Props {
    url: string;
    onUrl: (next: string) => void;
  }
  let { url, onUrl }: Props = $props();

  interface PathRow {
    name: string;
    value: string;
  }

  let rows = $state<PathRow[]>([]);
  let template = "";
  let lastWritten = "";

  function valuesOf(list: PathRow[]): Record<string, string> {
    const out: Record<string, string> = {};
    for (const r of list) out[r.name] = r.value;
    return out;
  }

  // Re-derive rows whenever the URL changes from outside (typing, history restore, interface switch).
  $effect(() => {
    const current = url;
    if (current === lastWritten) return;
    untrack(() => {
      if (template && rows.length > 0) {
        const filledPath = pathPart(substitutePathParams(template, valuesOf(rows)));
        // Query-string edits keep the same path: preserve the filled rows.
        if (pathPart(current) === filledPath) {
          lastWritten = current;
          return;
        }
      }
      const samePath = pathPart(current) === pathPart(template);
      const prev = samePath ? new Map(rows.map((r) => [r.name, r.value])) : new Map<string, string>();
      template = current;
      lastWritten = current;
      const next: PathRow[] = [];
      const seen = new Set<string>();
      for (const hit of findPathParams(current)) {
        if (seen.has(hit.name)) continue;
        seen.add(hit.name);
        next.push({ name: hit.name, value: prev.get(hit.name) ?? "" });
      }
      rows = next;
    });
  });

  function write(values: Record<string, string>) {
    const next = substitutePathParams(template, values);
    if (next !== url) {
      lastWritten = next;
      onUrl(next);
    }
  }

  function setValue(name: string, value: string) {
    for (const r of rows) if (r.name === name) r.value = value;
    write(valuesOf(rows));
  }

  function clearAll() {
    for (const r of rows) r.value = "";
    write(valuesOf(rows));
  }
</script>

{#if rows.length > 0}
  <div class="path-params">
    <div class="pp-head">
      <span class="pp-title"><Icon name="route" size={13} /> Path 参数</span>
      <span class="pill num" title="路径参数数量">{rows.length}</span>
      <span class="pp-tip hint">
        占位符 <code>{"{param}"}</code> / <code>{":param"}</code>，值经 URL 编码后写回 URL；与 <code>{"{{变量}}"}</code> 互不影响
      </span>
      <button
        class="btn btn-ghost btn-sm pp-reset"
        onclick={clearAll}
        disabled={rows.every((r) => !r.value)}
        title="清空全部 Path 参数值"
      >
        <Icon name="refresh" size={12} /> 重置
      </button>
    </div>
    <div class="pp-grid">
      {#each rows as row (row.name)}
        <label class="pp-row">
          <span class="pp-name" title={"占位符：" + row.name}>{row.name}</span>
          <input
            class="input input-sm pp-input mono"
            value={row.value}
            oninput={(e) => setValue(row.name, e.currentTarget.value)}
            placeholder="参数值"
            spellcheck="false"
            autocomplete="off"
          />
        </label>
      {/each}
    </div>
  </div>
{/if}

<style>
  .path-params {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    padding: 8px 10px 10px;
    border-radius: var(--r-lg);
    border: 1px solid rgba(var(--accent-rgb), 0.24);
    background: rgba(var(--accent-rgb), 0.055);
    box-shadow: inset 0 1px 0 rgba(var(--tint), 0.04);
  }
  .pp-head {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-width: 0;
  }
  .pp-title {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    flex-shrink: 0;
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-tight);
    color: var(--accent-ink);
  }
  .pp-tip {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pp-tip code {
    font-family: var(--mono);
    font-size: var(--text-xs);
    padding: 1px 5px;
    border-radius: var(--r-xs);
    border: 1px solid var(--border);
    background: var(--surface-2);
    color: var(--ink-1);
  }
  .pp-reset {
    flex-shrink: 0;
    height: 28px;
    padding: 0 9px;
    gap: 5px;
  }
  .pp-reset:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }
  .pp-reset:disabled:hover {
    background: transparent;
    color: var(--text-dim);
  }
  .pp-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(238px, 1fr));
    gap: 6px 8px;
  }
  .pp-row {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    padding: 2px;
    border-radius: var(--r-sm);
    transition: background var(--dur-1) var(--ease);
  }
  .pp-row:hover {
    background: rgba(var(--tint), 0.03);
  }
  .pp-name {
    flex-shrink: 0;
    max-width: 128px;
    height: 24px;
    padding: 0 7px;
    border-radius: var(--r-xs);
    border: 1px solid rgba(var(--accent-rgb), 0.24);
    background: rgba(var(--accent-rgb), 0.14);
    color: var(--accent-ink);
    font-family: var(--mono);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    line-height: 22px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pp-input {
    flex: 1;
    min-width: 0;
    height: 28px;
    font-size: var(--text-sm);
  }
  .pp-input::placeholder {
    font-family: var(--font);
  }
</style>
