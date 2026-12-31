<script lang="ts">
  import { api, errorText } from "../api";
  import { escapeHtml, fmtBytes } from "../format";
  import Icon from "./Icon.svelte";
  import type { ResponsePayload } from "../types";

  let { response, query = "" }: { response: ResponsePayload; query?: string } = $props();

  let text = $state("");
  let loaded = $state(0);
  let total = $state(0);
  let complete = $state(true);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let forId = "";

  const MAX_HIGHLIGHTS = 500;
  const MAX_HL_CHARS = 1_500_000;

  $effect(() => {
    const r = response;
    if (r.requestId !== forId) {
      forId = r.requestId;
      text = r.bodyPreview;
      loaded = 0;
      total = r.sizeBytes;
      complete = !r.truncated;
      loading = false;
      error = null;
    }
  });

  const loadPercent = $derived(total > 0 ? Math.min(100, Math.round((loaded / total) * 100)) : 0);

  const highlighted = $derived.by(() => {
    const q = query.trim();
    if (!q || !text) return null;
    if (text.length > MAX_HL_CHARS) return { html: escapeHtml(text), count: 0, capped: true };
    const hay = text.toLowerCase();
    const needle = q.toLowerCase();
    let from = 0;
    let count = 0;
    let out = "";
    let truncated = false;
    let idx = hay.indexOf(needle, from);
    while (idx >= 0) {
      if (count >= MAX_HIGHLIGHTS) {
        truncated = true;
        break;
      }
      out += escapeHtml(text.slice(from, idx));
      out += '<mark class="hl">' + escapeHtml(text.slice(idx, idx + needle.length)) + "</mark>";
      from = idx + needle.length;
      count++;
      idx = hay.indexOf(needle, from);
    }
    if (count === 0) return null;
    out += escapeHtml(text.slice(from));
    return { html: out, count, capped: truncated };
  });

  async function loadAll() {
    const r = response;
    if (!r.bodyRef || loading) return;
    loading = true;
    error = null;
    try {
      let offset = 0;
      let acc = "";
      for (let i = 0; i < 128; i++) {
        const chunk = await api.readBlob(r.bodyRef, offset, 1024 * 1024);
        acc += chunk.data;
        offset = chunk.nextOffset;
        loaded = offset;
        total = chunk.total;
        if (chunk.eof) break;
      }
      text = acc;
      complete = true;
    } catch (e) {
      error = errorText(e);
    } finally {
      loading = false;
    }
  }
</script>

<div class="raw">
  {#if response.truncated && !complete}
    <div class="raw-bar">
      <span class="raw-bar-ic"><Icon name="info" size={14} /></span>
      <div class="raw-bar-text">
        <p>响应体较大（{fmtBytes(response.sizeBytes)}），当前仅展示预览片段</p>
        <span>完整内容已落盘到本地文件，可分段载入后在此查看与搜索</span>
      </div>
      <button class="btn btn-sm btn-subtle raw-load" onclick={loadAll} disabled={loading}>
        {#if loading}
          <span class="spin-ic"><Icon name="loader" size={12} /></span>
          <span class="num">加载中 {fmtBytes(loaded)} / {fmtBytes(total)}</span>
        {:else}
          <Icon name="download" size={12} />
          <span>加载完整内容</span>
        {/if}
      </button>
    </div>
    {#if loading}
      <div class="raw-progress">
        <div class="track" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={loadPercent} aria-label="响应体加载进度">
          <i style="width: {loadPercent}%"></i>
        </div>
        <span class="pct num">{loadPercent}%</span>
      </div>
    {/if}
  {/if}
  {#if error}
    <div class="raw-err">
      <span class="raw-err-ic"><Icon name="warning" size={13} /></span>
      <span>{error}</span>
    </div>
  {/if}
  {#if highlighted && (highlighted.count > 0 || highlighted.capped)}
    <div class="raw-hit">
      {#if highlighted.count > 0}
        <span class="raw-hit-ic"><Icon name="search" size={12} /></span>
        <span>匹配 <b class="num">{highlighted.count}{highlighted.capped ? "+" : ""}</b> 处</span>
        {#if highlighted.count >= MAX_HIGHLIGHTS}
          <span class="raw-hit-note">仅高亮前 500 处，可缩小关键字范围</span>
        {/if}
      {:else}
        <span class="raw-hit-ic"><Icon name="info" size={12} /></span>
        <span>文本内容过大（超过 150 万字符），已跳过搜索高亮</span>
      {/if}
    </div>
  {/if}
  {#if highlighted}
    <pre class="raw-pre selectable">{@html highlighted.html}</pre>
  {:else}
    <pre class="raw-pre selectable">{text}</pre>
  {/if}
</div>

<style>
  .raw {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .raw-bar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--sp-5);
    padding: 8px 12px 8px 14px;
    border-bottom: 1px solid var(--border);
    background: rgba(var(--accent-rgb), 0.06);
  }
  .raw-bar-ic {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    flex-shrink: 0;
    border-radius: var(--r-sm);
    border: 1px solid var(--accent-border);
    background: var(--accent-soft);
    color: var(--accent-ink);
  }
  .raw-bar-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .raw-bar-text p {
    margin: 0;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--text);
    line-height: var(--lh-tight);
  }
  .raw-bar-text span {
    font-size: var(--text-xs);
    color: var(--text-faint);
    line-height: var(--lh-tight);
  }
  .raw-load {
    flex-shrink: 0;
  }
  .spin-ic {
    display: inline-flex;
    animation: spin 0.9s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .raw-progress {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    padding: 6px 14px;
    border-bottom: 1px solid var(--divider);
    background: rgba(var(--accent-rgb), 0.035);
  }
  .raw-progress .track {
    flex: 1;
    height: 4px;
    border-radius: var(--r-full);
    background: var(--surface-3);
    overflow: hidden;
  }
  .raw-progress .track i {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--grad-line);
    transition: width var(--dur-2) var(--ease);
  }
  .raw-progress .pct {
    flex-shrink: 0;
    min-width: 34px;
    text-align: right;
    font-family: var(--mono);
    font-size: var(--text-2xs);
    color: var(--text-faint);
  }
  .raw-err {
    flex-shrink: 0;
    display: flex;
    align-items: flex-start;
    gap: 6px;
    padding: 7px 14px;
    border-bottom: 1px solid rgba(251, 113, 133, 0.2);
    background: rgba(251, 113, 133, 0.07);
    color: var(--text);
    font-size: var(--text-xs);
    line-height: var(--lh-base);
  }
  .raw-err-ic {
    display: inline-flex;
    flex-shrink: 0;
    margin-top: 1px;
    color: var(--danger);
  }
  :global([data-theme="light"]) .raw-err-ic {
    color: #be123c;
  }
  .raw-hit {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    padding: 5px 14px;
    border-bottom: 1px solid var(--border);
    background: var(--surface-1);
    color: var(--text-dim);
    font-size: var(--text-xs);
  }
  .raw-hit-ic {
    display: inline-flex;
    color: var(--text-faint);
  }
  .raw-hit b {
    color: var(--accent-ink);
    font-family: var(--mono);
    font-weight: var(--weight-semibold);
  }
  .raw-hit-note {
    color: var(--text-faint);
    font-size: var(--text-2xs);
  }
  .raw-pre {
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: 12px 14px 24px;
    overflow: auto;
    font-family: var(--mono);
    font-size: var(--text-sm);
    line-height: 1.65;
    color: var(--text-code);
    white-space: pre-wrap;
    word-break: break-word;
    tab-size: 2;
    user-select: text;
  }
  .raw-pre :global(mark.hl) {
    padding: 0 1px;
    border-radius: 3px;
    background: rgba(251, 191, 36, 0.28);
    color: var(--text-strong);
    box-shadow: inset 0 0 0 1px rgba(251, 191, 36, 0.34);
  }
</style>
