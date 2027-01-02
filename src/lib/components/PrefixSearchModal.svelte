<script lang="ts">
  import { onMount } from "svelte";
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";
  import { app } from "../store.svelte";
  import {
    buildPrefixCandidates,
    searchPrefixCandidates,
    tokenizePrefixQuery,
    toggleKeywordInQuery,
    type PrefixCandidate,
  } from "../prefixSearch";

  interface Props {
    tabKey: string;
    currentPrefix: string;
    currentOverride: string;
    currentPath: string;
    onclose: () => void;
  }
  let { tabKey, currentPrefix, currentOverride, currentPath, onclose }: Props = $props();

  let query = $state("");
  let activeIdx = $state(0);
  let customUrl = $state("");
  let busy = $state(false);
  let inputEl: HTMLInputElement | null = $state(null);
  let listEl: HTMLDivElement | null = $state(null);

  onMount(() => {
    setTimeout(() => inputEl?.focus(), 60);
  });

  const candidates = $derived(
    buildPrefixCandidates({
      envs: app.environments,
      stack: app.envStack,
      globalVars: app.variables,
    }),
  );

  const allMatches = $derived(searchPrefixCandidates(candidates, query, app.activeEnvId ?? undefined));
  const visible = $derived(allMatches.slice(0, 80));
  $effect(() => {
    query;
    activeIdx = 0;
  });

  const tokens = $derived(tokenizePrefixQuery(query));

  const quickChips = $derived.by(() => {
    const chips: string[] = [];
    const add = (v: string) => {
      const t = v.trim();
      if (t && !chips.some((x) => x.toLowerCase() === t.toLowerCase())) chips.push(t);
    };
    for (const e of app.baseEnvs) add(e.name);
    add("网关");
    add("直连");
    add("边车");
    for (const r of app.envStack.servicePorts ?? []) {
      if (r.label?.trim()) add(r.label.trim());
      const firstKw = (r.matchText || "").split(/[,，、\s]+/)[0]?.trim();
      if (firstKw) add(firstKw);
    }
    if (app.envStack.gatewayPort?.trim()) add(app.envStack.gatewayPort.trim());
    for (const r of app.envStack.servicePorts ?? []) if (r.port?.trim()) add(r.port.trim());
    return chips.slice(0, 22);
  });

  function hasToken(t: string): boolean {
    return tokens.some((x) => x.toLowerCase() === t.toLowerCase());
  }

  function isPinnedBase(c: PrefixCandidate): boolean {
    return currentOverride.trim().replace(/\/+$/, "") === c.baseUrl;
  }

  function scrollActiveIntoView() {
    setTimeout(() => {
      listEl?.querySelector(`.pr-row[data-idx="${activeIdx}"]`)?.scrollIntoView({ block: "nearest" });
    }, 0);
  }

  async function pickCandidate(c: PrefixCandidate) {
    if (busy) return;
    busy = true;
    try {
      const ok = await app.applyPrefixUrlToCurrent(c.baseUrl, tabKey);
      if (ok) onclose();
    } finally {
      busy = false;
    }
  }

  async function applyGlobal(c: PrefixCandidate) {
    if (busy) return;
    busy = true;
    try {
      await app.applyGlobalPrefixTarget(c.envId, c.channelId, tabKey);
      onclose();
    } finally {
      busy = false;
    }
  }

  async function applyCustom() {
    const v = customUrl.trim().replace(/\/+$/, "");
    if (!v || busy) return;
    busy = true;
    try {
      const ok = await app.applyPrefixUrlToCurrent(v, tabKey);
      if (ok) onclose();
    } finally {
      busy = false;
    }
  }

  async function resetOverride() {
    if (busy) return;
    busy = true;
    try {
      await app.clearPrefixUrlOverride(tabKey);
      onclose();
    } finally {
      busy = false;
    }
  }

  function onInputKeydown(e: KeyboardEvent) {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      if (visible.length) {
        activeIdx = (activeIdx + 1) % visible.length;
        scrollActiveIntoView();
      }
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      if (visible.length) {
        activeIdx = (activeIdx - 1 + visible.length) % visible.length;
        scrollActiveIntoView();
      }
    } else if (e.key === "Enter") {
      e.preventDefault();
      const m = visible[activeIdx];
      if (m) void pickCandidate(m.candidate);
      else if (/^https?:\/\//i.test(query.trim())) void applyUrlText(query.trim());
    }
  }

  async function applyUrlText(url: string) {
    if (busy) return;
    busy = true;
    try {
      const ok = await app.applyPrefixUrlToCurrent(url, tabKey);
      if (ok) onclose();
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="搜索并指定前置 URL" width={820} {onclose}>
  <div class="ps-wrap" data-testid="prefix-search-modal">
    <div class="ps-cur">
      <span class="ps-cur-lbl">当前生效前缀</span>
      <code class="ps-cur-val mono" title={currentPrefix}>{currentPrefix || "（未设置）"}</code>
      {#if currentOverride.trim()}
        <span class="ps-pin-badge"><Icon name="pin" size={11} /> 已单独指定</span>
        <button type="button" class="btn btn-subtle btn-sm" data-testid="clear-prefix-override-btn" onclick={() => void resetOverride()}>
          恢复跟随环境/通道
        </button>
      {/if}
    </div>

    <div class="ps-input-box">
      <Icon name="search" size={16} />
      <input
        bind:this={inputEl}
        class="ps-input mono"
        data-testid="prefix-search-input"
        bind:value={query}
        onkeydown={onInputKeydown}
        placeholder="输入关键词，如：sit 订单 或 sit，8918（空格 / 逗号分隔，多个词需同时满足）"
        spellcheck="false"
        autocomplete="off"
      />
      {#if query}
        <button type="button" class="icon-btn sm" onclick={() => { query = ""; inputEl?.focus(); }} aria-label="清空搜索" title="清空搜索">
          <Icon name="close" size={13} />
        </button>
      {/if}
    </div>

    <div class="ps-chips-row" aria-label="快捷关键词">
      <span class="ps-chips-lbl">快捷点选：</span>
      <div class="ps-chips">
        {#each quickChips as chip (chip)}
          <button type="button" class={["ps-chip", { on: hasToken(chip) }]} onclick={() => { query = toggleKeywordInQuery(query, chip); inputEl?.focus(); }}>
            {chip}
          </button>
        {/each}
      </div>
    </div>

    <div class="ps-meta-line">
      <span>
        {#if query.trim()}
          找到 <strong>{allMatches.length}</strong> 个同时匹配这些关键词的前置地址{allMatches.length > visible.length ? `（显示前 ${visible.length} 个）` : ""}
        {:else}
          全部可用前置地址（共 {candidates.length} 个，当前环境排在最前）
        {/if}
      </span>
      <span class="ps-tip">回车选中 · 点「全局」可切换整个项目环境</span>
    </div>

    <div class="ps-list" bind:this={listEl} role="listbox" aria-label="匹配的前置 URL 列表">
      {#each visible as item, i (item.candidate.id)}
        <div
          class={["pr-row", { active: i === activeIdx, pinned: isPinnedBase(item.candidate) }]}
          data-idx={i}
          role="option"
          tabindex={-1}
          aria-selected={i === activeIdx}
          onmouseenter={() => (activeIdx = i)}
        >
          <button type="button" class="pr-pick" data-testid="prefix-candidate-item" onclick={() => void pickCandidate(item.candidate)} disabled={busy}>
            <div class="pr-line1">
              <span class="pr-env">{item.candidate.envName}</span>
              <span class={["pr-ch", item.candidate.channelId]}>{item.candidate.channelLabel}</span>
              <strong class="pr-svc">{item.candidate.serviceLabel}</strong>
              {#if item.candidate.ipFilterText}<span class="pr-ipf" title="该服务规则限定了 IP 条件">限 IP {item.candidate.ipFilterText}</span>{/if}
              {#if isPinnedBase(item.candidate)}<span class="pr-now"><Icon name="check" size={11} /> 当前已指定</span>{/if}
            </div>
            <div class="pr-url mono" title={item.candidate.baseUrl + currentPath}>
              <span class="pr-u-base">{item.candidate.baseUrl}</span><span class="pr-u-path">{currentPath}</span>
            </div>
            <div class="pr-meta">
              <span>IP {item.candidate.host}</span>
              <span class="dot-sep">·</span>
              <span>端口 {item.candidate.port}</span>
              {#if item.candidate.keywordsText}
                <span class="dot-sep">·</span>
                <span class="pr-kws">{item.candidate.keywordsText.slice(0, 54)}</span>
              {/if}
            </div>
          </button>
          <button
            type="button"
            class="btn btn-ghost btn-sm pr-global"
            data-testid="prefix-apply-global-btn"
            title="全局切换项目环境为该环境、请求入口为该通道（所有跟随默认的接口一起生效）"
            onclick={() => void applyGlobal(item.candidate)}
            disabled={busy}
          >
            <Icon name="globe" size={12} /> 全局
          </button>
        </div>
      {:else}
        <div class="ps-empty" data-testid="prefix-search-empty">
          <Icon name="info" size={18} />
          <div>
            <strong>没有找到同时满足这些关键词的前置地址</strong>
            <p>试试减少一个关键词，或检查空格/逗号分隔的词是否分别属于不同环境（例如「SIT 库存B」要求该 URL 同时属于 SIT 且匹配库存B）。</p>
            {#if /^https?:\/\//i.test(query.trim())}
              <button type="button" class="btn btn-primary btn-sm" onclick={() => void applyUrlText(query.trim())}>
                直接使用「{query.trim()}」作为当前前置地址
              </button>
            {/if}
          </div>
        </div>
      {/each}
    </div>

    <form class="ps-custom-bar" onsubmit={(e) => { e.preventDefault(); void applyCustom(); }}>
      <Icon name="link" size={13} />
      <input
        class="input input-sm mono"
        bind:value={customUrl}
        data-testid="prefix-custom-input"
        placeholder={'也可以直接粘贴一个前置 URL，如 http://192.168.1.10:8918（支持 {{host}} 变量）'}
        aria-label="手动输入前置 URL"
        spellcheck="false"
      />
      <button type="submit" class="btn btn-subtle btn-sm" data-testid="prefix-custom-apply-btn" disabled={!customUrl.trim() || busy}>使用此地址</button>
    </form>
  </div>
</Modal>

<style>
  .ps-wrap {
    display: flex;
    flex-direction: column;
    gap: 10px;
    max-height: calc(100vh - 190px);
    min-height: 420px;
  }
  .ps-cur {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 10px;
    border-radius: 8px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    font-size: 12px;
    flex-wrap: wrap;
  }
  .ps-cur-lbl {
    color: var(--text-dim);
    flex-shrink: 0;
  }
  .ps-cur-val {
    flex: 1;
    min-width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text);
    font-weight: 600;
  }
  .ps-pin-badge {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    padding: 2px 7px;
    border-radius: 999px;
    background: rgba(229, 174, 56, 0.14);
    color: var(--warn);
    white-space: nowrap;
  }
  .ps-input-box {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 40px;
    padding: 0 11px;
    border-radius: 9px;
    border: 1.5px solid var(--accent-border);
    background: var(--panel-inset);
    color: var(--accent-ink);
  }
  .ps-input {
    flex: 1;
    min-width: 0;
    border: none;
    outline: none;
    background: transparent;
    color: var(--text);
    font-size: 13.5px;
    height: 100%;
  }
  .ps-chips-row {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    font-size: 11.5px;
  }
  .ps-chips-lbl {
    color: var(--text-faint);
    padding-top: 4px;
    white-space: nowrap;
  }
  .ps-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }
  .ps-chip {
    height: 24px;
    padding: 0 9px;
    border-radius: 999px;
    border: 1px solid var(--border);
    background: var(--surface-1);
    color: var(--text-dim);
    font-size: 11.5px;
    cursor: pointer;
    transition: all 0.12s ease;
  }
  .ps-chip:hover {
    border-color: var(--accent-border);
    color: var(--text);
  }
  .ps-chip.on {
    background: var(--accent-soft);
    border-color: var(--accent-border);
    color: var(--accent-ink);
  }
  .ps-meta-line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 11.5px;
    color: var(--text-dim);
  }
  .ps-tip {
    color: var(--text-faint);
  }
  .ps-list {
    flex: 1;
    min-height: 140px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-right: 2px;
  }
  .pr-row {
    display: flex;
    align-items: stretch;
    gap: 6px;
    border: 1px solid var(--border);
    border-radius: 9px;
    background: var(--surface-1);
    padding: 0 8px 0 0;
    transition: border-color 0.12s ease, background 0.12s ease;
  }
  .pr-row.active {
    border-color: var(--accent-border);
    background: var(--accent-soft);
  }
  .pr-row.pinned {
    border-left: 3px solid var(--ok);
  }
  .pr-pick {
    flex: 1;
    min-width: 0;
    text-align: left;
    border: none;
    background: transparent;
    padding: 9px 0 9px 12px;
    cursor: pointer;
    color: var(--text);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .pr-line1 {
    display: flex;
    align-items: center;
    gap: 7px;
    flex-wrap: wrap;
  }
  .pr-env {
    font-size: 11px;
    font-weight: 600;
    padding: 1px 7px;
    border-radius: 5px;
    background: rgba(56, 189, 248, 0.14);
    color: var(--accent-2);
  }
  .pr-ch {
    font-size: 10.5px;
    padding: 1px 6px;
    border-radius: 5px;
    background: var(--surface-2);
    color: var(--text-dim);
    border: 1px solid var(--border);
  }
  .pr-ch.gateway {
    color: #38bdf8;
  }
  .pr-ch.direct {
    color: #2ec48d;
  }
  .pr-ch.sidecar {
    color: #f472b6;
  }
  /* 亮色主题：通道标识改用深色阶，避免浅底低对比 */
  :global([data-theme="light"]) .pr-ch.gateway { color: #0369a1; }
  :global([data-theme="light"]) .pr-ch.direct { color: #047857; }
  :global([data-theme="light"]) .pr-ch.sidecar { color: #be123c; }
  .pr-svc {
    font-size: 12.5px;
    font-weight: 600;
  }
  .pr-ipf {
    font-size: 10.5px;
    color: var(--warn);
  }
  .pr-now {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    font-size: 11px;
    color: var(--ok);
  }
  .pr-url {
    font-size: 13px;
    word-break: break-all;
  }
  .pr-u-base {
    color: var(--text);
    font-weight: 700;
  }
  .pr-u-path {
    color: var(--text-faint);
  }
  .pr-meta {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
    color: var(--text-faint);
    overflow: hidden;
    white-space: nowrap;
  }
  .pr-kws {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .dot-sep {
    opacity: 0.6;
  }
  .pr-global {
    align-self: center;
    flex-shrink: 0;
    font-size: 11px;
    padding: 0 8px;
  }
  .ps-empty {
    display: flex;
    gap: 10px;
    padding: 22px 14px;
    border: 1px dashed var(--border);
    border-radius: 9px;
    color: var(--text-dim);
    font-size: 12.5px;
    line-height: 1.6;
  }
  .ps-empty p {
    margin: 4px 0 10px;
    color: var(--text-faint);
    font-size: 12px;
  }
  .ps-custom-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-top: 4px;
    border-top: 1px solid var(--border);
    color: var(--text-faint);
  }
  .ps-custom-bar input {
    flex: 1;
    min-width: 0;
  }
  .mono {
    font-family: var(--font-mono, ui-monospace, SFMono-Regular, Consolas, monospace);
  }
</style>
