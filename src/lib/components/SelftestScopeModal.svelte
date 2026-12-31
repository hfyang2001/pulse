<script lang="ts">
  import { untrack } from "svelte";
  import { app } from "../store.svelte";
  import Modal from "./Modal.svelte";

  interface Props {
    selectedIds: string[];
    onClose: () => void;
    onSave: (ids: string[]) => void;
  }
  let { selectedIds, onClose, onSave }: Props = $props();

  let picked = $state<string[]>(untrack(() => [...selectedIds]));
  let query = $state("");

  const visible = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return app.interfaces.filter((i) => !q || (i.name + " " + i.method + " " + i.url).toLowerCase().includes(q));
  });

  function has(id: string): boolean {
    return picked.includes(id);
  }
  function toggle(id: string, on: boolean) {
    picked = on ? (has(id) ? picked : [...picked, id]) : picked.filter((x) => x !== id);
  }
  function folderLabel(f: string | null): string {
    if (!f) return "未分目录";
    return app.folders.find((x) => x.id === f)?.name ?? "目录";
  }
</script>

<Modal title="圈选本次变更 / 重点关注的接口" width={760} onclose={onClose}>
  <div class="sc-wrap" data-testid="scope-modal">
    <p class="sc-tip">圈选后，自测报告会自动计算这些接口是否已有对应场景/用例、最新实测是否通过；未覆盖的接口可一键补齐场景。</p>
    <div class="sc-bar">
      <input class="input input-sm sc-search" bind:value={query} placeholder="搜索接口名称、方法、URL…" aria-label="搜索圈选接口" />
      <button type="button" class="btn btn-subtle btn-sm" onclick={() => { const ids = new Set(picked); for (const s of visible) ids.add(s.id); picked = Array.from(ids); }}>全选筛选结果</button>
      <button type="button" class="btn btn-ghost btn-sm" onclick={() => (picked = [])}>清空</button>
    </div>
    <div class="sc-list">
      {#each visible as s (s.id)}
        <label class={["sc-row", { on: has(s.id) }]}>
          <input type="checkbox" checked={has(s.id)} onchange={(e) => toggle(s.id, e.currentTarget.checked)} />
          <span class="sc-method mono">{s.method}</span>
          <span class="sc-name">{s.name || s.url}</span>
          <span class="sc-url mono">{s.url}</span>
          <span class="sc-folder">{folderLabel(s.folderId)}</span>
        </label>
      {:else}
        <p class="sc-empty">没有匹配的接口</p>
      {/each}
    </div>
  </div>
  {#snippet footer()}
    <span class="sc-count">已选 {picked.length} 个接口</span>
    <button type="button" class="btn btn-ghost" onclick={onClose}>取消</button>
    <button type="button" class="btn btn-primary" data-testid="scope-save-btn" onclick={() => { onSave(picked); onClose(); }}>保存范围</button>
  {/snippet}
</Modal>

<style>
  .sc-wrap {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .sc-tip {
    margin: 0;
    font-size: 12px;
    color: var(--text-dim);
    line-height: 1.55;
  }
  .sc-bar {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .sc-search {
    flex: 1;
    min-width: 0;
  }
  .sc-list {
    max-height: 380px;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--panel-inset);
    padding: 4px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .sc-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border-radius: 6px;
    font-size: 12px;
    cursor: pointer;
  }
  .sc-row.on {
    background: var(--accent-soft);
  }
  .sc-method {
    font-size: 10.5px;
    font-weight: 700;
    color: var(--accent-2);
    width: 48px;
    flex-shrink: 0;
  }
  .sc-name {
    font-weight: 500;
    max-width: 190px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sc-url {
    flex: 1;
    min-width: 0;
    color: var(--text-faint);
    font-size: 11px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sc-folder {
    font-size: 11px;
    color: var(--text-dim);
    flex-shrink: 0;
  }
  .sc-empty {
    padding: 20px;
    text-align: center;
    color: var(--text-faint);
  }
  .sc-count {
    margin-right: auto;
    font-size: 12px;
    color: var(--text-dim);
  }
</style>
