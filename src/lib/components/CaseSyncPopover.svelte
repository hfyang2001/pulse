<script lang="ts">
  import type { SyncCaseOptions } from "../types";
  import { portal } from "../portal";
  import Icon from "./Icon.svelte";

  interface Props {
    open: boolean;
    anchor: HTMLElement | null;
    busy?: boolean;
    onClose: () => void;
    onConfirm: (options: SyncCaseOptions) => void;
  }
  let { open, anchor, busy = false, onClose, onConfirm }: Props = $props();

  let opts = $state<SyncCaseOptions>({
    syncUrl: true,
    syncMethod: false,
    syncParams: true,
    syncHeaders: true,
    syncBody: true,
    pruneMissing: true,
  });
  let cardEl = $state<HTMLDivElement | undefined>();
  let pos = $state({ left: 0, top: 0 });

  $effect(() => {
    if (!open || !anchor) return;
    const r = anchor.getBoundingClientRect();
    const width = 310;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const left = Math.max(10, Math.min(r.right - width, vw - width - 10));
    const estH = 360;
    const below = r.bottom + 6;
    const top = below + estH > vh - 10 ? Math.max(10, r.top - estH - 6) : below;
    pos = { left, top };
  });

  function confirmSync() {
    onConfirm({ ...$state.snapshot(opts) });
  }

  function onDocDown(e: MouseEvent) {
    if (!open) return;
    const t = e.target;
    if (!(t instanceof Node)) return;
    if (cardEl?.contains(t) || anchor?.contains(t)) return;
    onClose();
  }

  function onWinKey(e: KeyboardEvent) {
    if (!open) return;
    if (e.key === "Escape") {
      e.stopPropagation();
      onClose();
    }
  }
</script>

<svelte:window onmousedown={onDocDown} onkeydown={onWinKey} />

{#if open}
  <div
    bind:this={cardEl}
    class="csp-card"
    style={`left:${pos.left}px;top:${pos.top}px`}
    role="dialog"
    aria-label="同步内容"
    {@attach portal}
  >
    <div class="csp-head">
      <div>
        <div class="csp-title">同步接口定义到用例</div>
        <div class="csp-sub">同步参数名与结构，保留用例已填的参数值</div>
      </div>
      <button type="button" class="icon-btn sm" onclick={onClose} aria-label="关闭同步弹层"><Icon name="close" size={14} /></button>
    </div>

    <div class="csp-list">
      <label class="csp-item">
        <input type="checkbox" bind:checked={opts.syncParams} />
        <span class="csp-lbl">Params <small>查询参数 key 与新增参数默认值</small></span>
      </label>
      <label class="csp-item">
        <input type="checkbox" bind:checked={opts.syncHeaders} />
        <span class="csp-lbl">Headers <small>请求头 key 与接口默认值</small></span>
      </label>
      <label class="csp-item">
        <input type="checkbox" bind:checked={opts.syncBody} />
        <span class="csp-lbl">Body <small>按接口 Body / 接口设计 Schema 补齐字段</small></span>
      </label>
      <label class="csp-item">
        <input type="checkbox" bind:checked={opts.syncUrl} />
        <span class="csp-lbl">URL <small>接口路径与查询串同步</small></span>
      </label>
      <label class="csp-item">
        <input type="checkbox" bind:checked={opts.syncMethod} />
        <span class="csp-lbl">Method <small>请求方法（默认不勾，避免误改自定义方法）</small></span>
      </label>
    </div>

    <div class="csp-divider"></div>
    <label class="csp-prune">
      <input type="checkbox" bind:checked={opts.pruneMissing} />
      <span>移除接口中已删除的参数名与字段</span>
    </label>

    <div class="csp-foot">
      <button type="button" class="btn btn-ghost btn-sm" onclick={onClose} disabled={busy}>取消</button>
      <button type="button" class="btn btn-primary btn-sm" onclick={confirmSync} disabled={busy}>
        <Icon name="refresh" size={12} /> {busy ? "同步中…" : "立即同步"}
      </button>
    </div>
  </div>
{/if}

<style>
  .csp-card {
    position: fixed;
    z-index: 1600;
    width: 310px;
    border: 1px solid var(--border-strong);
    border-radius: var(--r-md);
    background: var(--surface-2, var(--panel));
    box-shadow: var(--shadow-pop, 0 16px 40px rgba(0, 0, 0, 0.35));
    color: var(--text);
    overflow: hidden;
  }
  .csp-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    padding: 12px 12px 8px 14px;
    border-bottom: 1px solid var(--divider);
  }
  .csp-title {
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
  }
  .csp-sub {
    margin-top: 2px;
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .csp-list {
    display: flex;
    flex-direction: column;
    padding: 8px 10px 2px;
    gap: 2px;
  }
  .csp-item {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 6px;
    border-radius: var(--r-sm, 6px);
    cursor: pointer;
  }
  .csp-item:hover {
    background: var(--hover);
  }
  .csp-lbl {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    flex: 1;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
  }
  .csp-lbl small {
    font-weight: normal;
    font-size: 11px;
    color: var(--text-faint);
    max-width: 195px;
    text-align: right;
  }
  .csp-divider {
    height: 1px;
    background: var(--divider);
    margin: 6px 12px;
  }
  .csp-prune {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 16px 8px;
    font-size: var(--text-xs);
    color: var(--text-dim);
    cursor: pointer;
  }
  .csp-foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 8px 12px 10px;
    background: var(--panel-inset);
    border-top: 1px solid var(--divider);
  }
</style>
