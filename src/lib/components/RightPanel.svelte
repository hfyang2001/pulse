<script lang="ts">
  import { app } from "../store.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import Select, { type SelectOption } from "./Select.svelte";
  import VirtualList from "./VirtualList.svelte";
  import { copyText, fmtBytes, fmtClock, fmtMs, methodSlug, statusTone } from "../format";
  import type { Favorite, HistoryItem } from "../types";

  let confirmClear = $state(false);
  /** 历史记录「本次实际发送」快照弹窗 */
  let resolvedView = $state<HistoryItem | null>(null);
  let query = $state("");
  let method = $state("");
  let statusFilter = $state("all");
  let timeFilter = $state("all");
  let favGroup = $state("默认");
  let keywordTimer: number | null = null;

  // 与 store.historyFilter 保持同步（切换项目时 store 会重置筛选）
  $effect(() => {
    const f = app.historyFilter;
    query = f.keyword;
    method = f.method;
    statusFilter = f.statusKey;
    timeFilter = f.timeKey;
  });

  const METHODS = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

  const METHOD_OPTIONS: SelectOption[] = [
    { value: "", label: "全部方法", icon: "list" },
    ...METHODS.map((m) => ({ value: m, label: m, tone: methodSlug(m) })),
  ];

  const STATUS_OPTIONS: SelectOption[] = [
    { value: "all", label: "全部状态", icon: "list" },
    { value: "ok", label: "成功 2xx", tone: "s-ok", hint: "2xx" },
    { value: "redirect", label: "重定向 3xx", tone: "s-redirect", hint: "3xx" },
    { value: "client", label: "客户端错误 4xx", tone: "s-client", hint: "4xx" },
    { value: "server", label: "服务端错误 5xx", tone: "s-server", hint: "5xx" },
    { value: "error", label: "请求失败", tone: "s-idle", hint: "ERR" },
  ];

  const TIME_OPTIONS: SelectOption[] = [
    { value: "all", label: "全部时间", icon: "clock" },
    { value: "1h", label: "近 1 小时" },
    { value: "today", label: "今天" },
    { value: "7d", label: "近 7 天" },
    { value: "30d", label: "近 30 天" },
  ];

  const hasFilter = $derived(
    app.historyFilter.keyword.trim() !== "" ||
      app.historyFilter.method !== "" ||
      app.historyFilter.statusKey !== "all" ||
      app.historyFilter.timeKey !== "all",
  );

  // 关键字输入做 240ms 防抖，避免每敲一个字都查一次数据库
  function onKeywordInput(value: string) {
    query = value;
    if (keywordTimer !== null) window.clearTimeout(keywordTimer);
    keywordTimer = window.setTimeout(() => {
      keywordTimer = null;
      void app.setHistoryFilter({ keyword: query });
    }, 240);
  }

  function onKeywordEvent(e: Event) {
    const el = e.currentTarget as HTMLInputElement;
    onKeywordInput(el.value);
  }

  function clearFilter() {
    if (keywordTimer !== null) window.clearTimeout(keywordTimer);
    query = "";
    method = "";
    statusFilter = "all";
    timeFilter = "all";
    void app.setHistoryFilter({ keyword: "", method: "", statusKey: "all", timeKey: "all" });
  }

  async function onClear() {
    if (confirmClear) {
      confirmClear = false;
      await app.clearHistory();
    } else {
      confirmClear = true;
    }
  }

  // 收藏按分组聚合（分组名排序，组内保持最新在前）
  const favGroups = $derived.by(() => {
    const map = new Map<string, Favorite[]>();
    for (const f of app.favorites) {
      const g = f.groupName || "默认";
      if (!map.has(g)) map.set(g, []);
      map.get(g)!.push(f);
    }
    return [...map.entries()]
      .sort((a, b) => a[0].localeCompare(b[0], "zh-CN"))
      .map(([name, items]) => ({ name, items }));
  });

  async function copyResolvedBody() {
    const rv = resolvedView?.resolved;
    if (!rv) return;
    if (rv.bodyBinary || !rv.body) {
      app.toast(rv.bodyBinary ? "二进制请求体不支持复制文本" : "本次请求没有请求体", "err");
      return;
    }
    if (await copyText(rv.body)) app.toast(rv.bodyTruncated ? "已复制请求体（截断内容）" : "已复制请求体", "ok");
    else app.toast("复制失败：剪贴板不可用", "err");
  }

  const resolvedSnapshot = $derived(resolvedView?.resolved ?? null);
</script>

{#snippet historyRow(item: HistoryItem)}
  <div
    class="hrow"
    role="button"
    tabindex="0"
    onclick={() => app.restoreHistory(item)}
    onkeydown={(e) => {
      if (e.key === "Enter") app.restoreHistory(item);
    }}
    title="点击在新快捷标签中载入该请求"
  >
    <div class="line top">
      <span class={["m-badge", methodSlug(item.method)]}>{item.method}</span>
      <span class="hname">{item.name || item.url}</span>
      <span class={["st-chip", "s-" + statusTone(item.status)]}>
        <i></i>
        <b class="num">{item.status ?? "ERR"}</b>
      </span>
    </div>
    <div class="line url mono"><span>{item.url}</span></div>
    <div class="line meta">
      <span class="m-time num">{fmtMs(item.totalMs)}</span>
      <span class="m-size num">{fmtBytes(item.sizeBytes)}</span>
      <span class="m-clock num">{fmtClock(item.createdAt)}</span>
    </div>
    <span class="hacts">
      <button
        class="act"
        onclick={(e) => {
          e.stopPropagation();
          void app.resendHistory(item);
        }}
        onkeydown={(e) => e.stopPropagation()}
        title="重发"
        aria-label="重发历史请求"
      >
        <Icon name="resend" size={12} />
      </button>
      <button
        class="act"
        onclick={(e) => {
          e.stopPropagation();
          void app.copyHistoryCurl(item);
        }}
        onkeydown={(e) => e.stopPropagation()}
        title="复制 cURL"
        aria-label="复制历史 cURL"
      >
        <Icon name="terminal" size={12} />
      </button>
      <button
        class="act"
        onclick={(e) => {
          e.stopPropagation();
          app.openSaveDialog("history", item);
        }}
        onkeydown={(e) => e.stopPropagation()}
        title="另存为接口"
        aria-label="历史另存为接口"
      >
        <Icon name="saveAs" size={12} />
      </button>
      <button
        class="act"
        onclick={(e) => {
          e.stopPropagation();
          void app.favoriteHistory(item);
        }}
        onkeydown={(e) => e.stopPropagation()}
        title="收藏该历史请求"
        aria-label="收藏历史请求"
      >
        <Icon name="star" size={12} />
      </button>
      {#if item.resolved}
        <button
          class="act"
          onclick={(e) => {
            e.stopPropagation();
            resolvedView = item;
          }}
          onkeydown={(e) => e.stopPropagation()}
          title="查看本次实际发送（动态变量已解析为真实值）"
          aria-label="查看本次实际发送"
        >
          <Icon name="eye" size={12} />
        </button>
      {/if}
      <button
        class="act danger"
        onclick={(e) => {
          e.stopPropagation();
          void app.deleteHistoryItem(item.id);
        }}
        onkeydown={(e) => e.stopPropagation()}
        title="删除记录"
        aria-label="删除记录"
      >
        <Icon name="close" size={12} />
      </button>
    </span>
  </div>
{/snippet}

<aside class="right" style="width: {app.rightWidth}px">
  <div class="tabs" role="tablist" aria-label="右侧面板视图">
    <button
      role="tab"
      aria-selected={app.rightTab === "history"}
      class={["tab", { active: app.rightTab === "history" }]}
      onclick={() => (app.rightTab = "history")}
    >
      <Icon name="history" size={13} />
      <span>历史</span>
      <span class="pill">{hasFilter ? `${app.history.length}/${app.historyTotal}` : app.historyTotal}</span>
    </button>
    <button
      role="tab"
      aria-selected={app.rightTab === "favorites"}
      class={["tab", { active: app.rightTab === "favorites" }]}
      onclick={() => (app.rightTab = "favorites")}
    >
      <Icon name="star" size={13} />
      <span>收藏</span>
      {#if app.favorites.length > 0}<span class="pill">{app.favorites.length}</span>{/if}
    </button>
    <button
      role="tab"
      aria-selected={app.rightTab === "docs"}
      class={["tab", { active: app.rightTab === "docs" }]}
      onclick={() => (app.rightTab = "docs")}
    >
      <Icon name="doc" size={13} />
      <span>文档</span>
    </button>
    <span class="spacer"></span>
    {#if app.rightTab === "history" && (app.historyTotal > 0 || hasFilter)}
      <button
        class={["clear-btn", { confirm: confirmClear }]}
        onclick={onClear}
        onmouseleave={() => (confirmClear = false)}
        title={hasFilter ? "清空当前筛选结果" : "清空当前项目全部历史记录"}
        aria-label="清空历史记录"
      >
        <Icon name={confirmClear ? "warning" : "trash"} size={12} />
        <span>{confirmClear ? "确认清空？" : hasFilter ? "清筛选" : "清空"}</span>
      </button>
    {/if}
  </div>

  {#if app.rightTab === "history"}
    {#if app.historyTotal > 0 || hasFilter}
      <div class="filters">
        <div class="fsearch">
          <span class="fsearch-ic"><Icon name="search" size={13} /></span>
          <input
            value={query}
            oninput={onKeywordEvent}
            placeholder="搜索名称 / URL / 状态码（服务端）"
            spellcheck="false"
            autocomplete="off"
            aria-label="筛选历史关键字"
          />
          {#if query}
            <button class="fclear" onclick={() => onKeywordInput("")} aria-label="清空筛选关键字" title="清空关键字">
              <Icon name="close" size={10} />
            </button>
          {/if}
        </div>
        <div class="frow">
          <div class="fsel">
            <Select
              value={method}
              options={METHOD_OPTIONS}
              onchange={(v) => void app.setHistoryFilter({ method: v })}
              size="sm"
              searchable={false}
              width="100%"
              ariaLabel="按方法筛选"
            />
          </div>
          <div class="fsel">
            <Select
              value={statusFilter}
              options={STATUS_OPTIONS}
              onchange={(v) => void app.setHistoryFilter({ statusKey: v })}
              size="sm"
              searchable={false}
              width="100%"
              ariaLabel="按状态筛选"
            />
          </div>
        </div>
        <div class="frow">
          <div class="fsel">
            <Select
              value={timeFilter}
              options={TIME_OPTIONS}
              onchange={(v) => void app.setHistoryFilter({ timeKey: v })}
              size="sm"
              searchable={false}
              width="100%"
              ariaLabel="按时间范围筛选"
            />
          </div>
          {#if hasFilter}
            <button class="btn btn-ghost btn-sm freset" onclick={clearFilter} title="清除全部筛选条件">
              <Icon name="refresh" size={12} /> 重置
            </button>
          {/if}
        </div>
      </div>
    {/if}
    <div class="content">
      {#if app.history.length === 0}
        {#if hasFilter}
          <div class="empty">
            <div class="empty-ic"><Icon name="filter" size={20} /></div>
            <p>没有符合条件的历史记录</p>
            <span>尝试调整关键字、状态或时间范围</span>
            <button class="btn btn-subtle btn-sm" onclick={clearFilter}>
              <Icon name="refresh" size={12} /> 清除筛选
            </button>
          </div>
        {:else}
          <div class="empty">
            <div class="empty-ic"><Icon name="history" size={22} /></div>
            <p>暂无请求历史</p>
            <span>发送请求后会自动记录在这里，可随时回溯、重发、收藏或另存为接口</span>
          </div>
        {/if}
      {:else}
        <VirtualList items={app.history} rowHeight={74} row={historyRow} class="divided" />
      {/if}
    </div>
    {#if app.historyHasMore}
      <button class="more-btn" onclick={() => void app.loadMoreHistory()} disabled={app.historyLoading}>
        {#if app.historyLoading}
          <Icon name="loader" size={12} /> 加载中…
        {:else}
          <Icon name="chevronDown" size={12} /> 加载更多（已显示 {app.history.length} / {app.historyTotal}）
        {/if}
      </button>
    {/if}
  {:else if app.rightTab === "favorites"}
    <div class="fav-bar">
      <input class="input fav-group" bind:value={favGroup} placeholder="分组名" aria-label="收藏分组名" spellcheck="false" />
      <button
        class="btn btn-subtle btn-sm"
        onclick={() => void app.favoriteCurrentRequest(favGroup || "默认")}
        disabled={!app.draft}
        title="把当前请求保存到收藏"
      >
        <Icon name="star" size={12} /> 收藏当前请求
      </button>
    </div>
    <div class="content fav-scroll">
      {#if app.favorites.length === 0}
        <div class="empty">
          <div class="empty-ic"><Icon name="star" size={22} /></div>
          <p>暂无收藏</p>
          <span>把常用请求或历史记录收藏到这里，按分组管理并一键载入</span>
        </div>
      {:else}
        {#each favGroups as group (group.name)}
          <div class="fav-group-block">
            <div class="fav-group-head">
              <Icon name="folder" size={12} />
              <span>{group.name}</span>
              <b>{group.items.length}</b>
            </div>
            {#each group.items as fav (fav.id)}
              <div
                class="fav-row"
                role="button"
                tabindex="0"
                onclick={() => void app.openFavorite(fav)}
                onkeydown={(e) => {
                  if (e.key === "Enter") void app.openFavorite(fav);
                }}
                title="点击载入收藏"
              >
                {#if fav.method}<span class={["m-badge", methodSlug(fav.method)]}>{fav.method}</span>{/if}
                <span class="fav-name">{fav.name || fav.url || "未命名收藏"}</span>
                <button
                  class="act danger"
                  onclick={(e) => {
                    e.stopPropagation();
                    void app.deleteFavorite(fav.id);
                  }}
                  onkeydown={(e) => e.stopPropagation()}
                  title="删除收藏"
                  aria-label="删除收藏"
                >
                  <Icon name="close" size={12} />
                </button>
              </div>
              {#if fav.url}<div class="fav-url mono">{fav.url}</div>{/if}
            {/each}
          </div>
        {/each}
      {/if}
    </div>
  {:else}
    <div class="docs">
      {#if app.draft}
        <div class="doc-head">
          <span class="doc-ic"><Icon name="doc" size={13} /></span>
          <span class="doc-title">{app.draft.name || "未命名接口"}</span>
        </div>
        <textarea
          class="input doc-area"
          placeholder="写下接口说明、业务规则、调用注意事项…（随接口一起保存，支持 Markdown 语法；「文档」视图可只读渲染）"
          bind:value={app.draft.description}
          spellcheck="false"
        ></textarea>
        <p class="doc-tip">
          <span class="doc-tip-ic"><Icon name="info" size={12} /></span>
          <span>描述会随接口保存，并可在标签栏切换「文档」查看渲染结果。</span>
        </p>
      {:else}
        <div class="empty">
          <div class="empty-ic"><Icon name="doc" size={22} /></div>
          <p>未选中接口</p>
          <span>在左侧选择一个接口后即可编辑接口文档</span>
        </div>
      {/if}
    </div>
  {/if}
</aside>

{#if resolvedView && resolvedSnapshot}
  <Modal title="本次实际发送" width={760} onclose={() => (resolvedView = null)}>
    <div class="rv">
      <p class="rv-hint">
        <Icon name="info" size={12} />
        <span>以下为发送瞬间解析后的真实内容（动态变量已替换为本次的值）。历史记录仍保留原始模板，重发或复制 cURL 会重新生成动态值。</span>
      </p>
      <div class="rv-block">
        <div class="rv-label">{resolvedView.method} · 实际请求地址</div>
        <div class="rv-mono rv-url">{resolvedSnapshot.url || resolvedView.url}</div>
        {#if resolvedSnapshot.finalUrl && resolvedSnapshot.url && resolvedSnapshot.finalUrl !== resolvedSnapshot.url}
          <div class="rv-label">重定向后最终地址</div>
          <div class="rv-mono rv-url">{resolvedSnapshot.finalUrl}</div>
        {/if}
      </div>
      <div class="rv-block">
        <div class="rv-label">
          实际请求头（{resolvedSnapshot.headers.length}）
          <span class="rv-tag">Authorization / Cookie / Token 等敏感头已脱敏</span>
        </div>
        {#if resolvedSnapshot.headers.length === 0}
          <div class="rv-empty">（无请求头）</div>
        {:else}
          <div class="rv-heads">
            {#each resolvedSnapshot.headers as h (h.key + "|" + h.value)}
              <div class="rv-head"><span class="rv-mono rv-hk">{h.key}</span><span class="rv-mono rv-hv">{h.value}</span></div>
            {/each}
          </div>
        {/if}
      </div>
      <div class="rv-block">
        <div class="rv-label">实际请求体{resolvedSnapshot.bodySize > 0 ? `（${fmtBytes(resolvedSnapshot.bodySize)}）` : ""}</div>
        {#if resolvedSnapshot.bodyBinary}
          <div class="rv-empty">（二进制请求体，{fmtBytes(resolvedSnapshot.bodySize)}，不显示内容）</div>
        {:else if resolvedSnapshot.body}
          <pre class="rv-body rv-mono">{resolvedSnapshot.body}</pre>
          {#if resolvedSnapshot.bodyTruncated}
            <div class="rv-note">请求体较大，仅保存前 {resolvedSnapshot.body.length} 个字符（共 {fmtBytes(resolvedSnapshot.bodySize)}）</div>
          {/if}
        {:else}
          <div class="rv-empty">（无请求体）</div>
        {/if}
      </div>
    </div>
    {#snippet footer()}
      <button class="btn btn-sm btn-ghost" onclick={copyResolvedBody} disabled={resolvedSnapshot.bodyBinary || !resolvedSnapshot.body}>
        <Icon name="copy" size={12} /> 复制请求体
      </button>
      <button class="btn btn-sm btn-primary" onclick={() => (resolvedView = null)}>关闭</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .right {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
  }
  .tabs {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 4px 6px 0;
    border-bottom: 1px solid var(--border);
  }
  .tab {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 34px;
    padding: 0 10px;
    border: none;
    border-radius: var(--r-md) var(--r-md) 0 0;
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    white-space: nowrap;
    cursor: pointer;
    transition: color var(--dur-1) var(--ease), background var(--dur-1) var(--ease);
  }
  .tab::after {
    content: "";
    position: absolute;
    left: 8px;
    right: 8px;
    bottom: -1px;
    height: 2px;
    border-radius: 2px;
    background: var(--grad-line);
    box-shadow: 0 0 12px rgba(var(--accent-rgb), 0.8);
    opacity: 0;
    transform: scaleX(0.4);
    transition: opacity var(--dur-2) var(--ease), transform var(--dur-3) var(--ease-spring);
  }
  .tab:hover {
    background: var(--hover);
    color: var(--text);
  }
  .tab.active {
    color: var(--ink-1);
  }
  .tab.active::after {
    opacity: 1;
    transform: scaleX(1);
  }
  .tab.active .pill {
    background: rgba(var(--accent-rgb), 0.22);
    color: var(--accent-ink);
  }
  .tab .pill {
    pointer-events: none;
  }
  .spacer {
    flex: 1;
  }
  .clear-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 24px;
    padding: 0 7px;
    border-radius: var(--r-sm);
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-faint);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    white-space: nowrap;
    cursor: pointer;
    transition:
      color var(--dur-1) var(--ease),
      background var(--dur-1) var(--ease),
      border-color var(--dur-1) var(--ease);
  }
  .clear-btn:hover {
    color: var(--danger);
    background: rgba(251, 113, 133, 0.1);
    border-color: rgba(251, 113, 133, 0.24);
  }
  .clear-btn.confirm {
    color: var(--danger);
    background: rgba(251, 113, 133, 0.14);
    border-color: rgba(251, 113, 133, 0.42);
  }
  :global([data-theme="light"]) .clear-btn:hover,
  :global([data-theme="light"]) .clear-btn.confirm {
    color: #be123c;
  }
  .filters {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-4) var(--sp-5);
    border-bottom: 1px solid var(--border);
    background: rgba(var(--tint), 0.012);
  }
  .fsearch {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    height: 30px;
    padding: 0 8px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-1);
    color: var(--text-faint);
    transition:
      border-color var(--dur-1) var(--ease),
      box-shadow var(--dur-2) var(--ease),
      background var(--dur-1) var(--ease);
  }
  .fsearch:hover {
    border-color: var(--border-strong);
  }
  .fsearch:focus-within {
    border-color: rgba(var(--accent-rgb), 0.6);
    background: var(--surface-2);
    box-shadow: var(--ring);
  }
  .fsearch-ic {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--text-faint);
  }
  .fsearch input {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0;
    border: none;
    background: transparent;
    outline: none;
    color: var(--text);
    font-size: var(--text-sm);
    user-select: text;
  }
  .fsearch input::placeholder {
    color: var(--text-faint);
  }
  .fclear {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    padding: 0;
    border: none;
    border-radius: var(--r-full);
    background: var(--surface-3);
    color: var(--text-dim);
    cursor: pointer;
    flex-shrink: 0;
    transition: background var(--dur-1) var(--ease), color var(--dur-1) var(--ease);
  }
  .fclear:hover {
    background: rgba(var(--accent-rgb), 0.2);
    color: var(--accent-ink);
  }
  .frow {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
  }
  .fsel {
    flex: 1 1 0;
    min-width: 0;
  }
  .freset {
    flex-shrink: 0;
  }
  .content {
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 44px 20px 0;
    text-align: center;
    color: var(--text-faint);
  }
  .empty-ic {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 44px;
    margin-bottom: 4px;
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
    color: var(--text-faint);
  }
  .empty p {
    margin: 0;
    font-size: var(--text-base);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .empty span {
    max-width: 230px;
    font-size: var(--text-xs);
    line-height: var(--lh-base);
    color: var(--text-faint);
  }
  .empty .btn {
    margin-top: 8px;
  }
  .hrow {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 3px;
    height: 100%;
    padding: 7px 12px;
    overflow: hidden;
    cursor: pointer;
    outline: none;
    transition: background var(--dur-1) var(--ease), box-shadow var(--dur-1) var(--ease);
  }
  .hrow:hover {
    background: rgba(var(--accent-rgb), 0.055);
    box-shadow: inset 2px 0 0 rgba(var(--accent-rgb), 0.65);
  }
  .hrow:focus-visible {
    background: var(--hover);
    box-shadow: inset 2px 0 0 rgba(var(--accent-rgb), 0.65);
  }
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    flex-shrink: 0;
  }
  .line.top {
    height: 20px;
  }
  .m-badge {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 42px;
    height: 19px;
    padding: 0 6px;
    flex-shrink: 0;
    font-family: var(--mono);
    font-size: var(--text-2xs);
    font-weight: var(--weight-bold);
    letter-spacing: 0.05em;
    border-radius: var(--r-xs);
    border: 1px solid var(--border);
    background: var(--surface-2);
  }
  .m-badge.m-get {
    background: rgba(52, 211, 153, 0.12);
    border-color: rgba(52, 211, 153, 0.28);
  }
  .m-badge.m-post {
    background: rgba(251, 191, 36, 0.12);
    border-color: rgba(251, 191, 36, 0.28);
  }
  .m-badge.m-put {
    background: rgba(56, 189, 248, 0.12);
    border-color: rgba(56, 189, 248, 0.28);
  }
  .m-badge.m-patch {
    background: rgba(192, 132, 252, 0.12);
    border-color: rgba(192, 132, 252, 0.28);
  }
  .m-badge.m-delete {
    background: rgba(251, 113, 133, 0.12);
    border-color: rgba(251, 113, 133, 0.28);
  }
  .m-badge.m-head,
  .m-badge.m-options {
    background: rgba(148, 163, 184, 0.12);
    border-color: rgba(148, 163, 184, 0.26);
  }
  .hname {
    flex: 1;
    min-width: 0;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    letter-spacing: var(--tracking-tight);
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    transition: color var(--dur-1) var(--ease);
  }
  .hrow:hover .hname {
    color: var(--text-strong);
  }
  .st-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 19px;
    padding: 0 6px;
    flex-shrink: 0;
    border-radius: var(--r-xs);
    border: 1px solid transparent;
    background: var(--surface-2);
    font-family: var(--mono);
    font-size: var(--text-2xs);
    line-height: 1;
  }
  .st-chip i {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: currentColor;
    flex-shrink: 0;
  }
  .st-chip b {
    font-weight: var(--weight-bold);
  }
  .st-chip.s-ok {
    background: rgba(52, 211, 153, 0.11);
    border-color: rgba(52, 211, 153, 0.28);
  }
  .st-chip.s-redirect {
    background: rgba(56, 189, 248, 0.11);
    border-color: rgba(56, 189, 248, 0.28);
  }
  .st-chip.s-client {
    background: rgba(251, 191, 36, 0.11);
    border-color: rgba(251, 191, 36, 0.28);
  }
  .st-chip.s-server {
    background: rgba(251, 113, 133, 0.11);
    border-color: rgba(251, 113, 133, 0.28);
  }
  .st-chip.s-idle {
    background: var(--surface-2);
    border-color: var(--border);
    color: var(--text-dim);
  }
  .line.url {
    height: 16px;
    font-size: var(--text-2xs);
    color: var(--text-faint);
  }
  .line.url span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .line.meta {
    height: 18px;
    justify-content: flex-end;
    gap: 10px;
    font-family: var(--mono);
    font-size: var(--text-2xs);
    color: var(--text-faint);
    font-variant-numeric: tabular-nums;
  }
  .m-time,
  .m-size,
  .m-clock {
    white-space: nowrap;
  }
  .m-time {
    min-width: 48px;
    text-align: right;
  }
  .m-size {
    min-width: 46px;
    text-align: right;
  }
  .m-clock {
    min-width: 52px;
    text-align: right;
  }
  .hacts {
    position: absolute;
    right: 8px;
    top: 25px;
    display: inline-flex;
    align-items: center;
    gap: 1px;
    padding: 2px;
    border-radius: var(--r-md);
    background: var(--popover-solid);
    border: 1px solid var(--border-strong);
    box-shadow: var(--shadow-sm);
    opacity: 0;
    transform: translateY(2px) scale(0.97);
    transform-origin: right center;
    pointer-events: none;
    transition: opacity var(--dur-1) var(--ease), transform var(--dur-2) var(--ease);
  }
  .hrow:hover .hacts,
  .hrow:focus-within .hacts {
    opacity: 1;
    transform: none;
    pointer-events: auto;
  }
  .act {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 23px;
    height: 20px;
    padding: 0;
    border: none;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text-dim);
    cursor: pointer;
    transition: background var(--dur-1) var(--ease), color var(--dur-1) var(--ease);
  }
  .act:hover {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }
  .act.danger:hover {
    background: rgba(251, 113, 133, 0.14);
    color: var(--danger);
  }
  :global([data-theme="light"]) .act.danger:hover {
    color: #be123c;
  }
  .docs {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    height: 100%;
    min-height: 0;
    padding: var(--sp-6);
  }
  .doc-head {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .doc-ic {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--accent-ink);
  }
  .doc-title {
    min-width: 0;
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    color: var(--text-dim);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .doc-area {
    flex: 1;
    resize: none;
    height: auto;
    font-size: var(--text-sm);
    line-height: 1.65;
  }
  .doc-tip {
    display: flex;
    align-items: flex-start;
    gap: 5px;
    margin: 0;
    font-size: var(--text-2xs);
    line-height: 1.5;
    color: var(--text-faint);
  }
  .doc-tip-ic {
    display: inline-flex;
    flex-shrink: 0;
    margin-top: 1px;
    color: var(--text-faint);
  }

  /* ---------- workbench refinement overrides ---------- */
  .right {
    background: var(--panel);
    border-left: 1px solid var(--border);
    border-top: 0;
    border-right: 0;
    border-bottom: 0;
    border-radius: 0;
    box-shadow: none;
  }
  .tabs {
    height: 38px;
    padding: 0 8px;
    gap: 2px;
  }
  .tab {
    height: 100%;
    padding: 0 10px;
  }
  .tab::after {
    left: 8px;
    right: 8px;
    height: 2px;
    border-radius: 0;
    background: var(--accent);
    box-shadow: none;
    transform: none;
  }
  .tab.active {
    color: var(--accent-ink);
  }

  /* ---------- badge & status refinement ---------- */
  .hrow {
    gap: 3px;
    padding: 8px 12px 7px;
  }
  .hrow:hover,
  .hrow:focus-visible {
    background: var(--hover);
    box-shadow: none;
  }
  .m-badge {
    justify-content: flex-start;
    min-width: 44px;
    width: 44px;
    height: auto;
    padding: 0;
    border: 0 !important;
    background: none !important;
    font-size: 10.5px;
    font-weight: 700;
  }
  .st-chip {
    height: auto;
    padding: 0;
    border: 0 !important;
    background: none !important;
    font-size: 11px;
  }
  .st-chip i {
    display: none;
  }
  .st-chip b {
    font-weight: 600;
  }
  .filters {
    padding: 8px 10px 8px;
    border-bottom: 1px solid var(--border);
    background: transparent;
  }
  .empty-ic {
    background: var(--surface-2) !important;
    border-color: var(--border) !important;
    box-shadow: none !important;
    color: var(--text-faint) !important;
  }

  /* ---------- history pagination & favorites (P1-5) ---------- */
  .more-btn {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    height: 32px;
    margin: 0;
    border: 0;
    border-top: 1px solid var(--border);
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-xs);
    cursor: pointer;
    transition: background var(--dur-1) var(--ease), color var(--dur-1) var(--ease);
  }
  .more-btn:hover:not(:disabled) {
    background: var(--hover);
    color: var(--text);
  }
  .more-btn:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .fav-bar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px 10px;
    border-bottom: 1px solid var(--border);
  }
  .fav-group {
    flex: 1;
    min-width: 0;
    height: 28px;
    padding: 0 8px;
    font-size: var(--text-xs);
  }
  .fav-scroll {
    overflow-y: auto;
    padding: 4px 0 12px;
  }
  .fav-group-block {
    padding: 4px 0 2px;
  }
  .fav-group-head {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 6px 12px 4px;
    color: var(--text-faint);
    font-size: var(--text-2xs);
    font-weight: 600;
    letter-spacing: 0.02em;
  }
  .fav-group-head b {
    margin-left: auto;
    font-weight: 500;
    font-family: var(--mono);
  }
  .fav-row {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 28px;
    padding: 0 8px 0 12px;
    cursor: pointer;
    outline: none;
    transition: background var(--dur-1) var(--ease);
  }
  .fav-row:hover,
  .fav-row:focus-visible {
    background: var(--hover);
  }
  .fav-row .m-badge {
    flex-shrink: 0;
  }
  .fav-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-sm);
    color: var(--text);
  }
  .fav-row .act {
    flex-shrink: 0;
    opacity: 0.55;
  }
  .fav-row:hover .act {
    opacity: 1;
  }
  .fav-url {
    margin: -2px 12px 4px 62px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-2xs);
    color: var(--text-faint);
  }

  /* ---------- 历史记录「本次实际发送」弹窗 ---------- */
  .rv {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .rv-hint {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    margin: 0;
    padding: 8px 10px;
    border-radius: var(--r-sm);
    border: 1px solid var(--border);
    background: var(--panel-inset);
    font-size: var(--text-2xs);
    line-height: 1.55;
    color: var(--text-dim);
  }
  .rv-hint :global(svg) {
    flex-shrink: 0;
    margin-top: 2px;
    color: var(--accent-ink);
  }
  .rv-block {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .rv-label {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    color: var(--text-faint);
  }
  .rv-tag {
    padding: 1px 6px;
    border-radius: var(--r-xs);
    background: var(--surface-2);
    font-weight: 400;
    letter-spacing: 0;
    color: var(--text-faint);
  }
  .rv-mono {
    font-family: var(--mono);
  }
  .rv-url {
    padding: 7px 10px;
    border-radius: var(--r-sm);
    border: 1px solid var(--border);
    background: var(--surface-1);
    font-size: var(--text-sm);
    color: var(--syn-cyan-soft);
    word-break: break-all;
    user-select: text;
  }
  .rv-heads {
    border-radius: var(--r-sm);
    border: 1px solid var(--border);
    background: var(--surface-1);
    overflow: hidden;
  }
  .rv-head {
    display: grid;
    grid-template-columns: minmax(110px, 210px) minmax(0, 1fr);
    gap: 10px;
    padding: 5px 9px;
    font-size: var(--text-sm);
    line-height: 1.5;
  }
  .rv-head + .rv-head {
    border-top: 1px solid var(--border);
  }
  .rv-hk {
    color: var(--syn-violet-soft, var(--text-dim));
    word-break: break-all;
  }
  .rv-hv {
    color: var(--text);
    word-break: break-all;
    user-select: text;
  }
  .rv-body {
    margin: 0;
    padding: 9px 10px;
    max-height: 300px;
    overflow: auto;
    border-radius: var(--r-sm);
    border: 1px solid var(--border);
    background: var(--surface-1);
    font-size: var(--text-sm);
    line-height: 1.55;
    color: var(--text);
    white-space: pre-wrap;
    word-break: break-word;
    user-select: text;
  }
  .rv-note {
    font-size: var(--text-2xs);
    color: var(--text-faint);
  }
  .rv-empty {
    padding: 7px 10px;
    border-radius: var(--r-sm);
    border: 1px dashed var(--border);
    font-size: var(--text-sm);
    color: var(--text-faint);
  }
</style>
