<script lang="ts">
  import { onDestroy } from "svelte";
  import { app } from "../store.svelte";
  import Highlight from "./Highlight.svelte";
  import Icon from "./Icon.svelte";
  import { methodSlug } from "../format";
  import type { SearchHit } from "../types";

  interface PaletteAction {
    id: string;
    label: string;
    icon: string;
    run: () => void;
  }
  type Entry = { kind: "hit"; hit: SearchHit } | { kind: "action"; action: PaletteAction };

  let query = $state("");
  let hits = $state<SearchHit[]>([]);
  let loading = $state(false);
  let cursor = $state(0);
  let closing = $state(false);
  let inputEl = $state<HTMLInputElement | null>(null);
  let resultsEl = $state<HTMLDivElement | null>(null);
  let seq = 0;
  let timer: number | null = null;
  let closeTimer: number | null = null;

  const actions: PaletteAction[] = [
    {
      id: "new-iface",
      label: "新建接口",
      icon: "plus",
      run: () => {
        app.closePalette();
        void app.createInterface(null);
      },
    },
    {
      id: "new-folder",
      label: "新建目录（根目录）",
      icon: "folderPlus",
      run: () => {
        app.closePalette();
        app.promptState = { kind: "newFolder", parentId: null };
      },
    },
    {
      id: "collapse-all",
      label: "折叠全部目录",
      icon: "collapseAll",
      run: () => {
        app.closePalette();
        app.collapseAllFolders();
      },
    },
    {
      id: "expand-all",
      label: "展开全部目录",
      icon: "expandAll",
      run: () => {
        app.closePalette();
        app.expandAllFolders();
      },
    },
    {
      id: "goto-realtime",
      label: "打开实时调试（SSE / WebSocket）",
      icon: "zap",
      run: () => {
        app.closePalette();
        app.setModule("realtime");
      },
    },
    {
      id: "goto-test",
      label: "打开测试中心",
      icon: "flask",
      run: () => {
        app.closePalette();
        app.setModule("test");
      },
    },
    {
      id: "goto-mock",
      label: "打开 Mock 服务",
      icon: "server",
      run: () => {
        app.closePalette();
        app.setModule("mock");
      },
    },
    {
      id: "goto-selftest",
      label: "打开自测报告",
      icon: "clipboardCheck",
      run: () => {
        app.closePalette();
        app.setModule("selftest");
      },
    },
    {
      id: "goto-tools",
      label: "打开工具箱",
      icon: "wrench",
      run: () => {
        app.closePalette();
        app.setModule("tools");
      },
    },
    {
      id: "goto-settings",
      label: "打开设置",
      icon: "sliders",
      run: () => {
        app.closePalette();
        app.setModule("settings");
      },
    },
    {
      id: "favorite-current",
      label: "收藏当前请求",
      icon: "star",
      run: () => {
        app.closePalette();
        void app.favoriteCurrentRequest();
      },
    },
  ];

  const q = $derived(query.trim());
  const entries = $derived.by((): Entry[] => {
    if (!q) return actions.map((a) => ({ kind: "action", action: a }));
    return hits.map((h) => ({ kind: "hit", hit: h }));
  });

  const FIELD_LABELS: Record<string, string> = {
    name: "名称",
    url: "URL",
    method: "方法",
    description: "描述",
    param: "参数",
    header: "请求头",
  };
  function fieldLabel(f: string): string {
    return FIELD_LABELS[f] ?? f;
  }
  function folderName(id: string | null): string {
    if (!id) return "";
    return app.folders.find((f) => f.id === id)?.name ?? "";
  }

  onDestroy(() => {
    if (timer !== null) window.clearTimeout(timer);
    if (closeTimer !== null) window.clearTimeout(closeTimer);
  });

  $effect(() => {
    if (inputEl) inputEl.focus();
  });

  $effect(() => {
    const text = query.trim();
    if (timer !== null) window.clearTimeout(timer);
    cursor = 0;
    if (!text) {
      hits = [];
      loading = false;
      return;
    }
    const my = ++seq;
    loading = true;
    timer = window.setTimeout(async () => {
      const res = await app.searchInterfaces(text);
      if (my !== seq) return;
      hits = res;
      loading = false;
    }, 120);
    return () => {
      if (timer !== null) window.clearTimeout(timer);
    };
  });

  /** 关闭全局搜索（先播放退出动效，再真正卸载）。 */
  function closePalette() {
    if (closing) return;
    closing = true;
    closeTimer = window.setTimeout(() => {
      closeTimer = null;
      app.closePalette();
    }, 140);
  }

  function move(delta: number) {
    if (closing) return;
    const n = entries.length;
    if (n === 0) return;
    cursor = (cursor + delta + n) % n;
    const el = resultsEl?.querySelector(".item.sel");
    el?.scrollIntoView({ block: "nearest" });
  }

  function runEntry(en: Entry) {
    if (closing) return;
    closing = true;
    closeTimer = window.setTimeout(() => {
      closeTimer = null;
      if (en.kind === "action") en.action.run();
      else app.openSearchHit(en.hit);
    }, 140);
  }

  function onKey(e: KeyboardEvent) {
    if (closing) return;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      closePalette();
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      move(1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      move(-1);
    } else if (e.key === "Enter") {
      e.preventDefault();
      const en = entries[cursor];
      if (en) runEntry(en);
    }
  }
</script>

<div
  class={["backdrop", { closing }]}
  role="presentation"
  onclick={(e) => {
    if (e.target === e.currentTarget) closePalette();
  }}
>
  <div class="palette ui-pop" role="dialog" aria-modal="true" aria-label="全局搜索">
    <div class="pinput">
      <span class="p-ico"><Icon name="search" size={15} /></span>
      <input
        bind:this={inputEl}
        bind:value={query}
        placeholder="搜索接口名称 / URL / 方法 / 描述 / 参数名…"
        spellcheck="false"
        autocomplete="off"
        aria-label="搜索接口"
        onkeydown={onKey}
      />
      {#if loading}<span class="spinner" aria-hidden="true"></span>{/if}
      <kbd class="esc">Esc</kbd>
    </div>

    <div class="results" bind:this={resultsEl}>
      {#if !q}
        <div class="grp-head">
          <span class="section-title"><Icon name="bolt" size={12} /> 快捷操作</span>
          <span class="grp-meta"><span class="num">{entries.length}</span> 项</span>
        </div>
        {#each entries as en, i (i)}
          {#if en.kind === "action"}
            <button
              type="button"
              class={["item", { sel: i === cursor }]}
              onmouseenter={() => (cursor = i)}
              onclick={() => runEntry(en)}
            >
              <span class="ico"><Icon name={en.action.icon} size={14} /></span>
              <span class="main"><span class="title">{en.action.label}</span></span>
              <span class="enter-hint"><Icon name="arrowRight" size={13} /></span>
            </button>
          {/if}
        {/each}
      {:else if entries.length === 0}
        <div class="none">
          {#if loading}
            <span class="none-ico"><span class="spinner lg" aria-hidden="true"></span></span>
            <span class="none-title">搜索中…</span>
            <span class="none-desc">正在查找与「{q}」匹配的接口</span>
          {:else}
            <span class="none-ico"><Icon name="search" size={18} /></span>
            <span class="none-title">没有找到匹配的接口</span>
            <span class="none-desc">没有与「{q}」相关的结果，试试搜索名称、URL、方法或参数名</span>
          {/if}
        </div>
      {:else}
        <div class="grp-head">
          <span class="section-title"><Icon name="list" size={12} /> 搜索结果</span>
          <span class="grp-meta"><span class="num">{entries.length}</span> 个结果 · 名称优先</span>
        </div>
        {#each entries as en, i (i)}
          {#if en.kind === "hit"}
            <button
              type="button"
              class={["item", { sel: i === cursor }]}
              onmouseenter={() => (cursor = i)}
              onclick={() => runEntry(en)}
            >
              <span class={["method", methodSlug(en.hit.method)]}>{en.hit.method}</span>
              <span class="main">
                <span class="title-line">
                  <span class="title"><Highlight text={en.hit.name} query={q} /></span>
                  <span class="field-tag">{fieldLabel(en.hit.field)}</span>
                </span>
                <span class="sub-line">
                  {#if folderName(en.hit.folderId)}
                    <span class="folder-tag"><Icon name="folder" size={11} /> {folderName(en.hit.folderId)}</span>
                  {/if}
                  <span class="snippet"><Highlight text={en.hit.snippet} query={q} /></span>
                </span>
              </span>
              <span class="enter-hint"><Icon name="arrowRight" size={13} /></span>
            </button>
          {/if}
        {/each}
      {/if}
    </div>

    <div class="pfoot">
      <span class="foot-hint"><kbd>↑</kbd><kbd>↓</kbd> 选择</span>
      <span class="foot-hint"><kbd>Enter</kbd> 打开</span>
      <span class="foot-hint"><kbd>Esc</kbd> 关闭</span>
      <span class="foot-brand"><Icon name="bolt" size={11} /> 本地搜索</span>
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: var(--z-palette);
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding: 11vh 20px 20px;
    background: rgba(3, 6, 14, 0.55);
    animation: fadeIn 160ms var(--ease);
  }
  .backdrop.closing {
    animation: fadeOut 140ms var(--ease-in) forwards;
    pointer-events: none;
  }
  :global([data-theme="light"]) .backdrop {
    background: rgba(18, 28, 60, 0.3);
  }
  @keyframes fadeIn {
    from {
      opacity: 0;
    }
  }
  @keyframes fadeOut {
    to {
      opacity: 0;
    }
  }

  .palette {
    width: 620px;
    max-width: calc(100vw - 40px);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    border-radius: var(--r-xl);
    animation: popIn var(--dur-3) var(--ease-out);
  }
  .backdrop.closing .palette {
    animation: popOut 140ms var(--ease-in) forwards;
  }
  @keyframes popIn {
    from {
      opacity: 0;
      transform: translateY(-10px) scale(0.98);
    }
  }
  @keyframes popOut {
    to {
      opacity: 0;
      transform: translateY(-6px) scale(0.985);
    }
  }

  .pinput {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 13px 14px;
    border-bottom: 1px solid var(--divider);
  }
  .p-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 30px;
    height: 30px;
    flex-shrink: 0;
    border-radius: var(--r-sm);
    background: var(--accent-soft);
    border: 1px solid var(--accent-border);
    color: var(--accent-ink);
  }
  .pinput input {
    flex: 1;
    min-width: 0;
    height: 30px;
    border: none;
    background: transparent;
    outline: none;
    color: var(--text);
    font-size: var(--text-md);
    font-weight: var(--weight-medium);
    user-select: text;
  }
  .pinput input::placeholder {
    color: var(--text-faint);
    font-weight: var(--weight-regular);
  }
  .esc {
    flex-shrink: 0;
  }
  .spinner {
    width: 13px;
    height: 13px;
    flex-shrink: 0;
    border-radius: 50%;
    border: 2px solid rgba(var(--tint), 0.16);
    border-top-color: var(--accent);
    animation: spin 0.7s linear infinite;
  }
  .spinner.lg {
    width: 18px;
    height: 18px;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .results {
    max-height: 400px;
    overflow-y: auto;
    padding: 4px 6px 8px;
    overscroll-behavior: contain;
  }
  .grp-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 8px 10px 6px;
  }
  .grp-meta {
    font-size: var(--text-2xs);
    color: var(--text-faint);
    white-space: nowrap;
  }

  .none {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 28px 16px 32px;
    text-align: center;
  }
  .none-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 42px;
    height: 42px;
    margin-bottom: 6px;
    border-radius: var(--r-lg);
    background: var(--surface-1);
    border: 1px solid var(--border);
    color: var(--text-faint);
  }
  .none-title {
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
    color: var(--text-dim);
  }
  .none-desc {
    max-width: 340px;
    font-size: var(--text-xs);
    line-height: var(--lh-base);
    color: var(--text-faint);
    word-break: break-word;
  }

  .item {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 8px 10px;
    border: 1px solid transparent;
    border-radius: var(--r-md);
    background: transparent;
    color: var(--text);
    font-family: inherit;
    text-align: left;
    cursor: pointer;
    transition: background var(--dur-1) var(--ease), border-color var(--dur-1) var(--ease);
  }
  .item.sel {
    background: rgba(var(--accent-rgb), 0.12);
    border-color: rgba(var(--accent-rgb), 0.3);
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .item:focus-visible {
    outline: 2px solid rgba(var(--accent-rgb), 0.55);
    outline-offset: -2px;
  }

  .ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    flex-shrink: 0;
    border-radius: var(--r-sm);
    background: var(--surface-2);
    border: 1px solid var(--border);
    color: var(--accent-ink);
    transition: background var(--dur-1) var(--ease), border-color var(--dur-1) var(--ease);
  }
  .item.sel .ico {
    background: var(--accent-soft);
    border-color: var(--accent-border);
  }

  .method {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 48px;
    height: 20px;
    border-radius: var(--r-xs);
    font-family: var(--mono);
    font-size: var(--text-2xs);
    font-weight: var(--weight-bold);
    letter-spacing: 0.01em;
    line-height: 1;
    background: color-mix(in srgb, currentColor 13%, transparent);
    border: 1px solid color-mix(in srgb, currentColor 26%, transparent);
  }

  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .title-line {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .title {
    min-width: 0;
    font-size: var(--text-base);
    font-weight: var(--weight-medium);
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    transition: color var(--dur-1) var(--ease);
  }
  .item.sel .title {
    color: var(--text-strong);
  }
  .field-tag {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    height: 17px;
    padding: 0 6px;
    border-radius: var(--r-xs);
    background: rgba(var(--accent-rgb), 0.1);
    border: 1px solid rgba(var(--accent-rgb), 0.2);
    color: var(--accent-ink);
    font-size: var(--text-2xs);
    font-weight: var(--weight-medium);
    line-height: 1;
  }
  .sub-line {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .folder-tag {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    flex-shrink: 0;
    max-width: 130px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--accent-ink);
  }
  .snippet {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--mono);
    font-size: var(--text-2xs);
  }

  .enter-hint {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--accent-ink);
    opacity: 0;
    transform: translateX(-3px);
    transition: opacity var(--dur-1) var(--ease), transform var(--dur-2) var(--ease);
  }
  .item.sel .enter-hint {
    opacity: 0.9;
    transform: none;
  }

  /* light theme: keep highlighted characters readable */
  :global([data-theme="light"]) .palette :global(mark) {
    background: rgba(250, 204, 21, 0.45);
    color: #713f12;
  }

  .pfoot {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 9px 14px;
    border-top: 1px solid var(--divider);
    background: var(--surface-1);
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .foot-hint {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    white-space: nowrap;
  }
  .foot-brand {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin-left: auto;
    white-space: nowrap;
  }
</style>
