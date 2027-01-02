<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";
  import { fmtBytes, fmtMs, methodSlug, statusTone } from "../format";
  import type { RunItemResult, RunProgress } from "../types";

  let results = $state<RunItemResult[]>([]);
  let progress = $state<RunProgress | null>(null);
  let running = $state(true);
  let error = $state<string | null>(null);
  let unlisten: UnlistenFn | undefined;
  let destroyed = false;

  async function run() {
    if (!app.activeProjectId || running) return;
    running = true;
    error = null;
    results = [];
    progress = null;
    try {
      const res = await api.runCollection({
        projectId: app.activeProjectId,
        envId: app.activeEnvId,
        interfaceIds: [],
      });
      if (!destroyed) results = res;
    } catch (e) {
      if (!destroyed) error = errorText(e);
    } finally {
      if (!destroyed) running = false;
    }
  }

  onMount(async () => {
    unlisten = await listen<RunProgress>("pulse://run-progress", (event) => {
      progress = event.payload;
      results = [...results, event.payload.item];
    });
    try {
      const res = await api.runCollection({
        projectId: app.activeProjectId!,
        envId: app.activeEnvId,
        interfaceIds: [],
      });
      if (!destroyed) results = res;
    } catch (e) {
      if (!destroyed) error = errorText(e);
    } finally {
      if (!destroyed) running = false;
    }
  });

  onDestroy(() => {
    destroyed = true;
    unlisten?.();
  });

  const total = $derived(progress?.total ?? results.length);
  const done = $derived(progress?.done ?? results.length);
  const okCount = $derived(results.filter((r) => r.ok).length);
  const failCount = $derived(results.length - okCount);
  const percent = $derived(total > 0 ? Math.min(100, Math.round((done / total) * 100)) : 0);
  const sumMs = $derived(results.reduce((acc, r) => acc + r.totalMs, 0));
</script>

<Modal title="批量运行" width={820} onclose={() => (app.modal = null)}>
  <div class="run-top">
    <div class="run-info">
      <span class="env-pill"><Icon name="globe" size={12} /> {app.activeEnv?.name ?? "未选择环境"}</span>
      <span class="desc">按当前环境变量与已保存的内容，最多 4 个并发执行项目内全部接口</span>
      <span style="flex: 1"></span>
      {#if running}<span class="running"><i></i> 运行中</span>{/if}
    </div>

    <div class="bar-row">
      <div class="bar" role="progressbar" aria-valuenow={percent} aria-valuemin="0" aria-valuemax="100">
        <div class={["fill", { done: !running, run: running }]} style="width: {percent}%"></div>
      </div>
      <span class="pct num">{percent}%</span>
    </div>

    <div class="stats">
      <div class="stat">
        <span class="stat-k">进度</span>
        <span class="stat-v num">{done} <em>/</em> {total || "…"}</span>
      </div>
      <div class="stat ok">
        <span class="stat-k">成功</span>
        <span class="stat-v num">{okCount}</span>
      </div>
      <div class="stat bad">
        <span class="stat-k">失败</span>
        <span class="stat-v num">{failCount}</span>
      </div>
      <div class="stat">
        <span class="stat-k">累计耗时</span>
        <span class="stat-v num">{fmtMs(sumMs)}</span>
      </div>
    </div>
  </div>

  {#if error}
    <div class="run-err" role="alert"><Icon name="warning" size={14} /> <span>{error}</span></div>
  {/if}

  <div class="table">
    {#if results.length === 0 && !running && !error}
      <div class="run-empty">
        <span class="empty-ico"><Icon name="layers" size={18} /></span>
        <div class="empty-title">项目内还没有可运行的接口</div>
        <div class="empty-sub">先在接口树中创建并保存接口，再回到这里批量运行。</div>
      </div>
    {:else}
      <div class="r-head">
        <span>方法</span>
        <span>接口</span>
        <span>状态</span>
        <span class="r">耗时</span>
        <span class="r">大小</span>
      </div>
      {#each results as r, i (r.interfaceId + ":" + i)}
        <div class="rrow">
          <span class={["method", methodSlug(r.method)]}>{r.method}</span>
          <span class="rname" title={r.url}>{r.name}</span>
          {#if r.error}
            <span class="rerr" title={r.error}><Icon name="warning" size={12} /> {r.error}</span>
          {:else}
            <span class="rstatus num s-{statusTone(r.status)}">{r.status}</span>
            <span class="rms mono num">{fmtMs(r.totalMs)}</span>
            <span class="rbytes mono num">{fmtBytes(r.sizeBytes)}</span>
          {/if}
        </div>
      {/each}
      {#if running && results.length === 0}
        <div class="run-empty compact">
          <span class="empty-ico"><Icon name="loader" size={18} /></span>
          <div class="empty-sub">正在派发请求…</div>
        </div>
      {/if}
    {/if}
  </div>

  {#snippet footer()}
    <button class="btn btn-ghost" onclick={() => (app.modal = null)}>关闭</button>
    <button class="btn btn-primary" onclick={run} disabled={running}>
      <Icon name="refresh" size={13} /> 重新运行
    </button>
  {/snippet}
</Modal>

<style>
  .run-top {
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
  }
  .run-info {
    display: flex;
    align-items: center;
    gap: var(--sp-5);
    flex-wrap: wrap;
  }
  .env-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    padding: 0 9px;
    border-radius: var(--r-sm);
    background: var(--accent-soft);
    border: 1px solid var(--accent-border);
    color: var(--accent-ink);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
  }
  .desc {
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .running {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    color: var(--accent-ink);
  }
  .running i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 8px rgba(var(--accent-rgb), 0.85);
    animation: pulse 1s ease-in-out infinite;
  }
  @keyframes pulse {
    50% {
      opacity: 0.25;
    }
  }
  .bar-row {
    display: flex;
    align-items: center;
    gap: var(--sp-5);
  }
  .bar {
    flex: 1;
    height: 8px;
    border-radius: var(--r-full);
    background: var(--surface-2);
    box-shadow: inset 0 1px 2px rgba(0, 0, 0, 0.18);
    overflow: hidden;
  }
  .fill {
    position: relative;
    height: 100%;
    border-radius: var(--r-full);
    background: var(--grad-line);
    box-shadow: 0 0 14px rgba(var(--accent-rgb), 0.6);
    transition: width var(--dur-3) var(--ease);
    overflow: hidden;
  }
  .fill.run::after {
    content: "";
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, transparent, rgba(255, 255, 255, 0.32), transparent);
    transform: translateX(-100%);
    animation: sheen 1.4s ease-in-out infinite;
  }
  @keyframes sheen {
    to {
      transform: translateX(100%);
    }
  }
  .fill.done {
    background: var(--accent);
    box-shadow: none;
  }
  .pct {
    min-width: 38px;
    text-align: right;
    font-family: var(--mono);
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .stats {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--sp-4);
  }
  .stat {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px 12px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-1);
  }
  .stat-k {
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    color: var(--text-faint);
  }
  .stat-v {
    font-family: var(--mono);
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    line-height: var(--lh-tight);
  }
  .stat-v em {
    font-style: normal;
    color: var(--text-faint);
    font-weight: var(--weight-regular);
  }
  .stat.ok .stat-v {
    color: var(--ok);
  }
  .stat.bad .stat-v {
    color: var(--danger);
  }
  :global([data-theme="light"]) .stat.ok .stat-v {
    color: #047857;
  }
  :global([data-theme="light"]) .stat.bad .stat-v {
    color: #be123c;
  }
  .run-err {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    margin-top: var(--sp-6);
    padding: 8px 12px;
    border-radius: var(--r-md);
    border: 1px solid rgba(251, 113, 133, 0.28);
    background: rgba(251, 113, 133, 0.09);
    color: var(--danger);
    font-size: var(--text-xs);
    line-height: var(--lh-base);
    word-break: break-word;
  }
  .run-err > :global(svg) {
    flex-shrink: 0;
    margin-top: 1px;
  }
  .table {
    margin-top: var(--sp-6);
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
    overflow: hidden;
  }
  .r-head,
  .rrow {
    display: grid;
    grid-template-columns: 56px minmax(140px, 1.1fr) 64px 80px 82px;
    align-items: center;
    gap: var(--sp-5);
    padding: 0 var(--sp-7);
  }
  .r-head {
    height: 30px;
    background: var(--surface-2);
    border-bottom: 1px solid var(--border);
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    text-transform: uppercase;
    color: var(--text-faint);
  }
  .r-head .r {
    text-align: right;
  }
  .table > .rrow:last-child {
    border-bottom: none;
  }
  .rrow {
    min-height: 38px;
    padding-top: 5px;
    padding-bottom: 5px;
    border-bottom: 1px solid var(--divider);
    font-size: var(--text-sm);
    transition: background var(--dur-1) var(--ease);
  }
  .rrow:hover {
    background: var(--hover);
  }
  .method {
    font-family: var(--mono);
    font-size: var(--text-2xs);
    font-weight: var(--weight-bold);
    letter-spacing: var(--tracking-wide);
  }
  .rname {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text);
  }
  .rstatus {
    font-family: var(--mono);
    font-weight: var(--weight-bold);
  }
  .rms,
  .rbytes {
    font-size: var(--text-xs);
    color: var(--text-dim);
    text-align: right;
    white-space: nowrap;
  }
  .rerr {
    grid-column: 3 / -1;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
    color: var(--danger);
    font-size: var(--text-xs);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .rerr > :global(svg) {
    flex-shrink: 0;
  }
  .run-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
    padding: 36px 16px;
    text-align: center;
  }
  .run-empty.compact {
    padding: 22px 16px;
  }
  .empty-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    margin-bottom: 4px;
    border-radius: var(--r-lg);
    background: var(--surface-2);
    border: 1px solid var(--border);
    color: var(--text-faint);
  }
  .empty-title {
    font-size: var(--text-base);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .empty-sub {
    font-size: var(--text-xs);
    line-height: var(--lh-loose);
    color: var(--text-faint);
  }
</style>
