<script lang="ts">
  import Icon from "./Icon.svelte";
  import { TOOLS, TOOL_GROUPS, DEFAULT_TOOL_ID, filterTools, type ToolId, type ToolRole } from "../toolkit/catalog";

  import EncodeToolPanel from "./tools/EncodeToolPanel.svelte";
  import CryptoToolPanel from "./tools/CryptoToolPanel.svelte";
  import JwtTool from "./tools/JwtTool.svelte";
  import TimeTool from "./tools/TimeTool.svelte";
  import CronTool from "./tools/CronTool.svelte";
  import DiffTool from "./tools/DiffTool.svelte";
  import RegexTool from "./tools/RegexTool.svelte";
  import ConfigTool from "./tools/ConfigTool.svelte";
  import SubnetTool from "./tools/SubnetTool.svelte";
  import UuidPwdTool from "./tools/UuidPwdTool.svelte";
  import JsonTool from "./tools/JsonTool.svelte";
  import XmlTool from "./tools/XmlTool.svelte";
  import MybatisTool from "./tools/MybatisTool.svelte";

  const LS_ACTIVE = "pulse.tools.active.v2";

  function initialTool(): ToolId {
    try {
      const saved = localStorage.getItem(LS_ACTIVE) as ToolId | null;
      if (saved && TOOLS.some((t) => t.id === saved)) return saved;
    } catch { /* ignore */ }
    return DEFAULT_TOOL_ID;
  }

  let activeId = $state<ToolId>(initialTool());
  let query = $state("");
  let roleFilter = $state<ToolRole | "全部">("全部");

  const activeMeta = $derived(TOOLS.find((t) => t.id === activeId) ?? TOOLS[0]);
  const filtered = $derived(filterTools(query, roleFilter));
  const filteredIds = $derived(new Set(filtered.map((t) => t.id)));
  const groupedFiltered = $derived(
    TOOL_GROUPS.map((g) => ({ group: g, items: TOOLS.filter((t) => t.group === g.id && filteredIds.has(t.id)) })).filter((x) => x.items.length > 0),
  );

  function selectTool(id: ToolId) {
    activeId = id;
    try {
      localStorage.setItem(LS_ACTIVE, id);
    } catch { /* ignore */ }
  }

  function roleBadgeClass(r: ToolRole): string {
    if (r === "后端") return "role-backend";
    if (r === "前端") return "role-frontend";
    return "role-ops";
  }

  function toolIconBgClass(id: ToolId): string {
    const t = TOOLS.find((x) => x.id === id);
    return t ? "grp-" + t.group : "";
  }
</script>

<div class="tk-shell">
  <!-- 左侧工具导航 -->
  <aside class="tk-sidebar" aria-label="工具箱导航">
    <div class="tk-side-head">
      <div class="tk-search">
        <Icon name="search" size={13} />
        <input
          class="tk-search-in"
          bind:value={query}
          placeholder={"搜索 " + TOOLS.length + " 个工具…"}
          aria-label="搜索工具"
          spellcheck="false"
          onkeydown={(e) => { if (e.key === "Escape") query = ""; }}
        />
        {#if query}
          <button type="button" class="tk-search-clear" onclick={() => (query = "")} aria-label="清空搜索"><Icon name="close" size={11} /></button>
        {/if}
      </div>

      <div class="tk-roles" role="group" aria-label="按适用角色筛选">
        {#each (["全部", "后端", "前端", "运维"] as const) as r (r)}
          <button type="button" class={["tk-role-btn", { active: roleFilter === r }]} onclick={() => (roleFilter = r)}>{r}</button>
        {/each}
      </div>
    </div>

    <div class="tk-nav-scroll">
      {#if query.trim() || roleFilter !== "全部"}
        <div class="tk-filter-summary">
          <span>筛选出 {filtered.length} 个工具</span>
          {#if query || roleFilter !== "全部"}
            <button type="button" onclick={() => { query = ""; roleFilter = "全部"; }}>重置</button>
          {/if}
        </div>
      {/if}

      {#each groupedFiltered as grp (grp.group.id)}
                  <div class="tk-group">
            <div class="tk-group-title">
              <span>{grp.group.name}</span>
              <span class="tk-g-count mono">{grp.items.length}</span>
            </div>
            {#each grp.items as t (t.id)}
              <button
                type="button"
                class={["tk-item", { active: activeId === t.id }]}
                data-tool-id={t.id}
                onclick={() => selectTool(t.id)}
                title={t.desc}
              >
                <span class={["tk-ic", toolIconBgClass(t.id)]}><Icon name={t.icon} size={13} /></span>
                <span class="tk-name">{t.name}</span>
              </button>
            {/each}
          </div>
      {/each}

      {#if filtered.length === 0}
        <div class="tk-empty-search">
          <p>没有找到匹配的工具</p>
          <span>试试搜索 base64、jwt、时间、diff、ip 或清除角色筛选</span>
        </div>
      {/if}
    </div>

    <div class="tk-side-foot">
      <span><span class="tk-online-dot"></span>{TOOLS.length} 个纯本地工具</span>
      <span class="mono">v2</span>
    </div>
  </aside>

  <!-- 右侧工具主区 -->
  <div class="tk-main">
    <header class="tk-head">
      <div class="tk-head-left">
        <span class={["tk-head-icon", toolIconBgClass(activeMeta.id)]}><Icon name={activeMeta.icon} size={16} /></span>
        <div class="tk-head-title-box">
          <div class="tk-head-name-row">
            <h3 class="tk-head-name">{activeMeta.name}</h3>
            <div class="tk-role-badges">
              {#each activeMeta.roles as r (r)}<span class={["tk-role-badge", roleBadgeClass(r)]}>{r}</span>{/each}
            </div>
          </div>
          <p class="tk-head-desc" title={activeMeta.desc}>{activeMeta.desc}</p>
        </div>
      </div>
      <div class="tk-local-badge" title="所有计算都在本机浏览器引擎内完成，不会向任何服务器发送你粘贴的数据">
        <Icon name="shield" size={12} /> <span>纯本地计算 · 敏感数据不外传</span>
      </div>
    </header>

    <div class="tk-body">
      {#if activeId === "base64" || activeId === "url" || activeId === "hex" || activeId === "unicode" || activeId === "html-entity" || activeId === "gzip"}
        <EncodeToolPanel toolId={activeId} />
      {:else if activeId === "hash" || activeId === "aes"}
        <CryptoToolPanel toolId={activeId} />
      {:else if activeId === "jwt"}
        <JwtTool />
      {:else if activeId === "timestamp"}
        <TimeTool />
      {:else if activeId === "cron"}
        <CronTool />
      {:else if activeId === "diff"}
        <DiffTool />
      {:else if activeId === "regex"}
        <RegexTool />
      {:else if activeId === "query-header" || activeId === "props-yaml"}
        <ConfigTool toolId={activeId} />
      {:else if activeId === "subnet"}
        <SubnetTool />
      {:else if activeId === "uuid-pwd"}
        <UuidPwdTool />
      {:else if activeId === "json"}
        <JsonTool />
      {:else if activeId === "xml"}
        <XmlTool />
      {:else if activeId === "mybatis"}
        <MybatisTool />
      {/if}
    </div>
  </div>
</div>

<style>
  .tk-shell {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    background: var(--panel);
  }

  /* ===== 左侧导航 ===== */
  .tk-sidebar {
    width: 220px;
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    border-right: 1px solid var(--border);
    background: var(--panel);
    min-height: 0;
  }
  .tk-side-head {
    flex-shrink: 0;
    padding: 8px 10px 7px;
    border-bottom: 1px solid var(--border);
    background: var(--panel);
  }
  .tk-search {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 8px;
    border: 1px solid var(--border-strong);
    border-radius: var(--r-md);
    background: var(--inset);
    color: var(--text-faint);
  }
  .tk-search:focus-within { border-color: var(--accent); box-shadow: var(--ring); }
  .tk-search-in {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    color: var(--text-strong);
    font-size: 12px;
    outline: none;
  }
  .tk-search-in::placeholder { color: var(--text-faint); }
  .tk-search-clear {
    border: 0; background: transparent; color: var(--text-faint);
    cursor: pointer; display: inline-flex; padding: 2px;
  }

  .tk-roles {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 3px;
    margin-top: 8px;
    padding: 2px;
    border-radius: var(--r-md);
    background: var(--surface-1);
  }
  .tk-role-btn {
    border: 0;
    background: transparent;
    color: var(--text-dim);
    font-size: 11.5px;
    height: 24px;
    border-radius: var(--r-sm);
    cursor: pointer;
  }
  .tk-role-btn:hover { color: var(--text-strong); }
  .tk-role-btn.active { background: var(--panel); color: var(--accent-ink); font-weight: var(--weight-medium); box-shadow: 0 1px 3px rgba(0, 0, 0, 0.12); }

  .tk-nav-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 6px 6px 12px;
  }
  .tk-filter-summary {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 4px 8px 6px;
    font-size: 11px;
    color: var(--text-dim);
  }
  .tk-filter-summary button { border: 0; background: transparent; color: var(--accent-ink); font-size: 11px; cursor: pointer; }

  .tk-group { margin-bottom: 3px; }
  .tk-group-title {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 4px 10px 2px;
    font-size: 11px;
    font-weight: var(--weight-medium);
    color: var(--text-faint);
    letter-spacing: 0.3px;
  }
  .tk-g-count { margin-left: auto; font-size: 10px; opacity: 0.8; }

  .tk-item {
    position: relative;
    width: 100%;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 3.5px 10px;
    border: 0;
    border-radius: var(--r-md);
    background: transparent;
    color: var(--text-dim);
    font-size: 12.5px;
    text-align: left;
    cursor: pointer;
    margin-bottom: 1px;
  }
  .tk-item:hover { background: var(--surface-1); color: var(--text-strong); }
  .tk-item.active {
    background: var(--accent-soft);
    color: var(--accent-ink);
    font-weight: var(--weight-semibold);
  }
  .tk-item.active::before {
    content: "";
    position: absolute;
    left: 0;
    top: 7px;
    bottom: 7px;
    width: 2px;
    border-radius: 2px;
    background: var(--accent);
  }

  .tk-ic, .tk-head-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }
  .tk-ic { width: 20px; height: 20px; color: var(--text-faint); }
  .tk-item.active .tk-ic { color: var(--accent-ink); }

  .grp-encode { color: #38bdf8; }
  .grp-crypto { color: #c084fc; }
  .grp-time { color: #fbbf24; }
  .grp-text { color: #34d399; }
  .grp-ops { color: #fb7185; }
  /* 亮色主题：工具分组图标的霓虹色改为深色阶，避免浅底低对比 */
  :global([data-theme="light"]) .grp-encode { color: #0369a1; }
  :global([data-theme="light"]) .grp-crypto { color: #7e22ce; }
  :global([data-theme="light"]) .grp-time { color: #b45309; }
  :global([data-theme="light"]) .grp-text { color: #047857; }
  :global([data-theme="light"]) .grp-ops { color: #be123c; }

  .tk-name { flex: 1; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

  .tk-empty-search { padding: 24px 14px; text-align: center; color: var(--text-faint); }
  .tk-empty-search p { margin: 0 0 6px; font-size: var(--text-sm); color: var(--text-dim); }
  .tk-empty-search span { font-size: 11px; line-height: 1.6; }

  .tk-side-foot {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 7px 12px;
    border-top: 1px solid var(--border);
    font-size: 11px;
    color: var(--text-faint);
    background: var(--panel);
  }
  .tk-side-foot > span:first-child { display: inline-flex; align-items: center; gap: 6px; }
  .tk-online-dot { width: 6px; height: 6px; border-radius: 50%; background: var(--ok); display: inline-block; }

  /* ===== 右侧主区 ===== */
  .tk-main {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .tk-head {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    min-height: 54px;
    padding: 7px 16px;
    border-bottom: 1px solid var(--border);
    background: var(--panel);
  }
  .tk-head-left { display: flex; align-items: center; gap: 10px; min-width: 0; flex: 1; }
  .tk-head-icon {
    width: 34px;
    height: 34px;
    border-radius: var(--r-md);
    background: var(--accent-soft);
    flex-shrink: 0;
  }
  .tk-head-title-box { min-width: 0; flex: 1; }
  .tk-head-name-row { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .tk-head-name { margin: 0; font-size: var(--text-md); font-weight: var(--weight-bold); color: var(--text-strong); }
  .tk-role-badges { display: flex; gap: 4px; }
  .tk-role-badge { font-size: 10px; padding: 1px 6px; border-radius: var(--r-xs); font-weight: var(--weight-regular); }
  .role-backend { background: rgba(56, 189, 248, 0.12); color: #38bdf8; }
  .role-frontend { background: rgba(52, 211, 153, 0.12); color: #10b981; }
  .role-ops { background: rgba(251, 191, 36, 0.12); color: #d97706; }
  :global(html[data-theme="light"]) .role-backend { color: #0369a1; }
  :global(html[data-theme="light"]) .role-frontend { color: #047857; }
  :global(html[data-theme="light"]) .role-ops { color: #b45309; }

  .tk-head-desc {
    margin: 2px 0 0;
    font-size: 11.5px;
    color: var(--text-faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .tk-local-badge {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 9px;
    border-radius: var(--r-full);
    background: rgba(46, 196, 141, 0.1);
    color: var(--ok);
    font-size: 11px;
    white-space: nowrap;
  }

  .tk-body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--panel);
    overflow: hidden;
  }
</style>
