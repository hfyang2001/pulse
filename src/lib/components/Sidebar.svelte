<script lang="ts">
  import { app, type DragItem, type DropTargetInfo, type DropZone } from "../store.svelte";
  import ContextMenu from "./ContextMenu.svelte";
  import type { MenuItem } from "./ContextMenu.svelte";
  import Highlight from "./Highlight.svelte";
  import Icon from "./Icon.svelte";
  import VirtualList from "./VirtualList.svelte";
  import { methodSlug } from "../format";
  import { buildRows, moveTargets, type TreeRow } from "../tree";
  import { api, errorText } from "../api";
  import type {
  DataModel, ApiSpec, Folder, TestCase } from "../types";

  const ROW_H = 46;
  const INDENT = 16;
  const BASE = 10;
  /** 每一层缩进引导线的横坐标（相对行盒子左边缘），按深度预计算。 */
  const GUIDES: number[][] = Array.from({ length: 24 }, (_, d) =>
    Array.from({ length: d }, (_, k) => BASE + k * INDENT + 7),
  );

  let query = $state("");
  let searchEl = $state<HTMLInputElement | null>(null);
  const rows = $derived(buildRows(app.folders, app.interfaces, app.collapsedIds, query, app.projectCases, app.expandedCaseIfaces));
  const caseCountMap = $derived.by(() => {
    const m = new Map<string, number>();
    for (const c of app.projectCases) m.set(c.interfaceId, (m.get(c.interfaceId) ?? 0) + 1);
    return m;
  });
  const expandedIfaceIds = $derived(
    new Set(rows.filter((r) => r.kind === "case" || r.kind === "newCase").map((r) => r.iface.id)),
  );
  const rowByKey = $derived(new Map(rows.map((r) => [r.key, r])));
  const filtering = $derived(query.trim().length > 0);
  const anyCollapsed = $derived(app.folders.some((f) => !!app.collapsedIds[f.id]));
  const allCollapsed = $derived(app.folders.length > 0 && app.folders.every((f) => !!app.collapsedIds[f.id]));

  // pointer-driven drag state (HTML5 drag-and-drop is unreliable inside WebView2)
  let dragging = $state<DragItem | null>(null);
  let dropKey = $state<string | null>(null);
  let dropZone = $state<DropZone | null>(null);
  let press: { item: DragItem; x: number; y: number } | null = null;
  let justDragged = false;
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);

  function dragOf(row: TreeRow): DragItem | null {
    if (row.kind === "folder") return { kind: "folder", id: row.folder.id, parentId: row.folder.parentId ?? null };
    if (row.kind === "iface") return { kind: "iface", id: row.iface.id, parentId: row.iface.folderId ?? null };
    return null;
  }

  function startPress(e: PointerEvent, row: TreeRow) {
    if (e.button !== 0) return;
    const item = dragOf(row);
    if (!item) return; // 用例行与新建用例行不参与拖拽排序
    press = { item, x: e.clientX, y: e.clientY };
  }

  function startDrag(item: DragItem) {
    dragging = item;
    menu = null;
  }

  function updateDrop(x: number, y: number) {
    const drag = dragging;
    if (!drag) return;
    const el = document.elementFromPoint(x, y);
    const wrap = el instanceof Element ? (el.closest("[data-drop-key]") as HTMLElement | null) : null;
    if (!wrap) {
      dropKey = null;
      dropZone = null;
      return;
    }
    const key = wrap.getAttribute("data-drop-key") || "";
    const row = rowByKey.get(key);
    if (!row) {
      dropKey = null;
      dropZone = null;
      return;
    }
    const targetId = row.kind === "folder" ? row.folder.id : row.iface.id;
    if (drag.kind === row.kind && drag.id === targetId) {
      dropKey = null;
      dropZone = null;
      return;
    }
    const rect = wrap.getBoundingClientRect();
    const ratio = (y - rect.top) / Math.max(1, rect.height);
    let zone: DropZone;
    if (row.kind === "folder" && ratio > 0.28 && ratio < 0.72) zone = "into";
    else zone = ratio < 0.5 ? "before" : "after";
    if (dropKey !== key || dropZone !== zone) {
      dropKey = key;
      dropZone = zone;
    }
  }

  function onPointerMove(e: PointerEvent) {
    if (!press) return;
    if (!dragging) {
      if (Math.hypot(e.clientX - press.x, e.clientY - press.y) < 5) return;
      startDrag(press.item);
    }
    e.preventDefault();
    updateDrop(e.clientX, e.clientY);
  }

  function onPointerUp() {
    if (!press && !dragging) return;
    const drag = dragging;
    const key = dropKey;
    const zone = dropZone;
    press = null;
    dragging = null;
    dropKey = null;
    dropZone = null;
    if (!drag) return;
    justDragged = true;
    window.setTimeout(() => {
      justDragged = false;
    }, 120);
    if (!key || !zone) return;
    const row = rowByKey.get(key);
    if (!row) return;
    const target: DropTargetInfo =
      row.kind === "folder"
        ? { kind: "folder", id: row.folder.id, parentId: row.folder.parentId ?? null }
        : { kind: "iface", id: row.iface.id, parentId: row.iface.folderId ?? null };
    void app.dropOnNode(drag, target, zone);
  }

  function cancelPress() {
    press = null;
    dragging = null;
    dropKey = null;
    dropZone = null;
  }

  $effect(() => {
    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", onPointerUp);
    window.addEventListener("pointercancel", cancelPress);
    return () => {
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", onPointerUp);
      window.removeEventListener("pointercancel", cancelPress);
    };
  });

  function folderMenu(f: Folder): MenuItem[] {
    const targets: MenuItem[] = [
      { label: "项目根目录", disabled: (f.parentId ?? null) === null, action: () => app.moveFolderTo(f.id, null) },
    ];
    for (const t of moveTargets(app.folders, f.id)) {
      targets.push({ label: t.label, disabled: (f.parentId ?? null) === t.id, action: () => app.moveFolderTo(f.id, t.id) });
    }
    return [
      { label: "新建接口", icon: "plus", group: "create", action: () => app.createInterface(f.id) },
      {
        label: "新建子目录",
        icon: "folderPlus",
        group: "create",
        action: () => {
          app.promptState = { kind: "newFolder", parentId: f.id };
        },
      },
      {
        label: "重命名",
        icon: "edit",
        group: "edit",
        action: () => {
          app.promptState = { kind: "renameFolder", id: f.id, initial: f.name };
        },
      },
      { label: "移动到", icon: "folder", group: "edit", children: targets },
      { label: "目录鉴权与脚本…", icon: "sliders", group: "edit", action: () => app.openFolderConfig(f) },
      {
        label: "删除目录",
        icon: "trash",
        danger: true,
        group: "danger",
        action: () => {
          app.folderDeleteTarget = f;
        },
      },
    ];
  }

  function ifaceMenu(s: ApiSpec): MenuItem[] {
    const targets: MenuItem[] = [
      { label: "项目根目录", disabled: (s.folderId ?? null) === null, action: () => app.moveInterfaceTo(s.id, null) },
    ];
    for (const t of moveTargets(app.folders)) {
      targets.push({ label: t.label, disabled: (s.folderId ?? null) === t.id, action: () => app.moveInterfaceTo(s.id, t.id) });
    }
    return [
      { label: "打开", icon: "edit", shortcut: "Enter", group: "open", action: () => app.selectInterface(s.id) },
      { label: "新建测试用例", icon: "flask", group: "create", action: () => app.openNewCaseTab(s.id) },
      { label: "复制接口", icon: "copy", group: "edit", action: () => app.duplicateInterface(s.id) },
      { label: "移动到", icon: "folder", group: "edit", children: targets },
      { label: "删除接口", icon: "trash", danger: true, group: "danger", action: () => app.deleteInterface(s.id) },
    ];
  }

  function caseMenu(tc: TestCase): MenuItem[] {
    return [
      { label: "打开为用例 Tab", icon: "flask", group: "open", action: () => void app.openCaseTabById(tc.id, tc.interfaceId) },
      { label: "在测试中心编辑", icon: "edit", group: "open", action: () => app.openCaseInTestCenter(tc.interfaceId, tc.id) },
      { label: "运行此用例", icon: "play", group: "open", action: () => void runCaseById(tc.id) },
      { label: "删除用例", icon: "trash", danger: true, group: "danger", action: () => void app.deleteCaseEverywhere(tc.id) },
    ];
  }

  function modelNodeMenu(m: DataModel): MenuItem[] {
    return [
      { label: "打开模型 Tab", icon: "database", group: "open", action: () => app.openModelTab(m) },
      { label: "新建数据模型", icon: "plus", group: "open", action: () => app.openModelTab() },
      { label: "删除数据模型", icon: "trash", danger: true, group: "danger", action: () => void app.deleteModelById(m.id) },
    ];
  }

  let modelsExpanded = $state(true);

  async function runCaseById(caseId: string) {
    try {
      const res = await api.runCase(caseId, app.activeEnvId ?? null);
      app.toast(`用例执行${res.ok ? "通过" : "未通过"}（状态码 ${res.status ?? "-"}）`, res.ok ? "ok" : "err");
    } catch (e) {
      app.toast("运行用例失败：" + errorText(e), "err");
    }
  }

  function openMenu(e: MouseEvent, row: TreeRow) {
    e.preventDefault();
    e.stopPropagation();
    const items =
      row.kind === "folder"
        ? folderMenu(row.folder)
        : row.kind === "case"
          ? caseMenu(row.testCase)
          : ifaceMenu(row.iface);
    menu = { x: e.clientX, y: e.clientY, items };
  }

  function onFolderClick(row: Extract<TreeRow, { kind: "folder" }>) {
    if (justDragged) return;
    if (!filtering && row.hasChildren) app.toggleFolder(row.folder.id);
  }

  function onIfaceClick(spec: ApiSpec) {
    if (justDragged) return;
    void app.selectInterface(spec.id);
  }

  function clearSearch() {
    query = "";
    searchEl?.focus();
  }

  function onSearchKey(e: KeyboardEvent) {
    if (e.key === "Escape" && query) {
      e.preventDefault();
      e.stopPropagation();
      query = "";
    }
  }

  /** 按 / 快速聚焦侧边栏搜索框（正在输入或已有弹层时忽略）。 */
  function onSearchHotkey(e: KeyboardEvent) {
    if (e.key !== "/" || e.ctrlKey || e.metaKey || e.altKey || e.defaultPrevented) return;
    if (app.paletteOpen || app.modal || app.promptState || app.saveDialog || app.confirmClose || app.folderDeleteTarget) return;
    const t = e.target;
    if (t instanceof HTMLElement && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.tagName === "SELECT" || t.isContentEditable)) {
      return;
    }
    e.preventDefault();
    searchEl?.focus();
    searchEl?.select();
  }
</script>

<svelte:window onkeydown={onSearchHotkey} />

{#snippet treeRow(item: TreeRow)}
  <div class="wrap" role="presentation" data-drop-key={item.kind === "case" || item.kind === "newCase" ? "" : item.key}>
    {#if (item.kind === "folder" || item.kind === "iface") && dropKey === item.key && dropZone === "before"}<span class="drop-line top"></span>{/if}
    {#if (item.kind === "folder" || item.kind === "iface") && dropKey === item.key && dropZone === "after"}<span class="drop-line bottom"></span>{/if}
    {#if item.kind === "folder"}
      <div
        class={[
          "row",
          "folder-row",
          {
            dragging: dragging?.kind === "folder" && dragging.id === item.folder.id,
            over: dropKey === item.key && dropZone === "into",
          },
        ]}
        style="padding-left: {BASE + item.depth * INDENT}px"
        role="button"
        tabindex="0"
        onpointerdown={(e) => startPress(e, item)}
        onclick={() => onFolderClick(item)}
        oncontextmenu={(e) => openMenu(e, item)}
        onkeydown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            if (!filtering && item.hasChildren) app.toggleFolder(item.folder.id);
          }
        }}
        title={item.folder.name}
      >
        {#each GUIDES[item.depth] ?? [] as g (g)}
          <span class="guide" style="left: {g}px"></span>
        {/each}
        <span class="chev">
          {#if item.hasChildren}
            <Icon name={item.collapsed ? "chevronRight" : "chevronDown"} size={13} />
          {:else}
            <span class="chev-dot"></span>
          {/if}
        </span>
        <span class="fold-ico">
          <Icon name={item.hasChildren && !item.collapsed ? "folderOpen" : "folder"} size={15} />
        </span>
        <span class="fname"><Highlight text={item.folder.name} query={query} /></span>
        <span class={["pill", "num", "fcount", { zero: item.childCount === 0 }]}>{item.childCount}</span>
      </div>
    {:else if item.kind === "iface"}
      <div
        class={[
          "row",
          "iface-row",
          {
            active: app.draft?.interfaceId === item.iface.id,
            dragging: dragging?.kind === "iface" && dragging.id === item.iface.id,
          },
        ]}
        style="padding-left: {BASE + item.depth * INDENT}px"
        role="button"
        tabindex="0"
        onpointerdown={(e) => startPress(e, item)}
        onclick={() => onIfaceClick(item.iface)}
        oncontextmenu={(e) => openMenu(e, item)}
        onkeydown={(e) => {
          if (e.key === "Enter") void app.selectInterface(item.iface.id);
        }}
        title={item.iface.name}
      >
        {#each GUIDES[item.depth] ?? [] as g (g)}
          <span class="guide" style="left: {g}px"></span>
        {/each}
        <button
          type="button"
          class={["ic-chev", { open: expandedIfaceIds.has(item.iface.id) }]}
          onclick={(e) => {
            e.stopPropagation();
            if (!filtering) app.toggleIfaceCases(item.iface.id);
          }}
          onpointerdown={(e) => e.stopPropagation()}
          title={expandedIfaceIds.has(item.iface.id) ? "折叠该接口下的测试用例" : "展开该接口下的测试用例"}
          aria-label="展开或折叠接口用例"
        >
          <Icon name={expandedIfaceIds.has(item.iface.id) ? "chevronDown" : "chevronRight"} size={12} />
        </button>
        <span class={["method", methodSlug(item.iface.method)]}>{item.iface.method}</span>
        <div class="meta">
          <span class="name"><Highlight text={item.iface.name} query={query} /></span>
          <span class={["url", "mono", { empty: !item.iface.url }]}>
            <Highlight text={item.iface.url || "未设置 URL"} query={query} />
          </span>
        </div>
        {#if (caseCountMap.get(item.iface.id) ?? 0) > 0}
          <span class="ic-count mono" title="该接口下有 {(caseCountMap.get(item.iface.id) ?? 0)} 条测试用例">{caseCountMap.get(item.iface.id) ?? 0}</span>
        {/if}
        <button
          type="button"
          class="ic-add-case"
          onclick={(e) => {
            e.stopPropagation();
            app.openNewCaseTab(item.iface.id);
          }}
          onpointerdown={(e) => e.stopPropagation()}
          title="在此接口下新建用例"
          aria-label="在此接口下新建用例"
        >
          <Icon name="plus" size={12} />
        </button>
      </div>
    {:else if item.kind === "case"}
      <div
        class={["row", "case-row"]}
        style="padding-left: {BASE + item.depth * INDENT + 8}px"
        role="button"
        tabindex="0"
        onclick={() => void app.openCaseTabById(item.testCase.id, item.iface.id)}
        oncontextmenu={(e) => openMenu(e, item)}
        onkeydown={(e) => {
          if (e.key === "Enter") void app.openCaseTabById(item.testCase.id, item.iface.id);
        }}
        title={`${item.iface.name} · 用例：${item.testCase.name}${(item.testCase.tags?.length || item.testCase.channel) ? "（标签：" + (item.testCase.tags?.length ? item.testCase.tags.join("、") : item.testCase.channel) + "）" : ""}`}
      >
        <span class="case-ico"><Icon name="flask" size={12} /></span>
        <span class="case-name"><Highlight text={item.testCase.name} query={query} /></span>
        {#if item.testCase.variants && item.testCase.variants.length > 0}
          <span class="case-var mono">{item.testCase.variants.length}组</span>
        {/if}
        {#if item.testCase.enabled === false}<span class="case-off">停用</span>{/if}
      </div>
    {:else}
      <button
        type="button"
        class="row case-new-row"
        style="padding-left: {BASE + item.depth * INDENT + 26}px"
        onclick={() => app.openNewCaseTab(item.iface.id)}
        title="打开该接口的未保存用例 Tab（以接口请求为模板），点保存时再命名"
      >
        <Icon name="plus" size={11} /> 新建用例
      </button>
    {/if}
  </div>
{/snippet}

<aside class="sidebar">
  <div class="head">
    <div class="title">
      <span class="title-txt">接口</span>
      <span class="pill num count">{app.interfaces.length}</span>
    </div>
    <div class="head-actions">
      {#if app.folders.length > 0}
        <button
          type="button"
          class="icon-btn sm"
          onclick={() => app.expandAllFolders()}
          disabled={filtering || !anyCollapsed}
          title="展开全部目录"
          aria-label="展开全部目录"
        >
          <Icon name="expandAll" size={14} />
        </button>
        <button
          type="button"
          class="icon-btn sm"
          onclick={() => app.collapseAllFolders()}
          disabled={filtering || allCollapsed}
          title="折叠全部目录"
          aria-label="折叠全部目录"
        >
          <Icon name="collapseAll" size={14} />
        </button>
        <span class="vsep" aria-hidden="true"></span>
      {/if}
      <button
        type="button"
        class="icon-btn sm"
        onclick={() => (app.promptState = { kind: "newFolder", parentId: null })}
        title="新建目录"
        aria-label="新建目录"
      >
        <Icon name="folderPlus" size={15} />
      </button>
      <button type="button" class="icon-btn sm add" onclick={() => app.createInterface(null)} title="新建接口" aria-label="新建接口">
        <Icon name="plus" size={15} />
      </button>
    </div>
  </div>

  <div class="search-wrap">
    <span class="search-ico"><Icon name="search" size={13} /></span>
    <input
      bind:this={searchEl}
      class="input input-sm search-input"
      placeholder="搜索接口、目录、URL 或用例"
      bind:value={query}
      spellcheck="false"
      autocomplete="off"
      aria-label="搜索接口"
      onkeydown={onSearchKey}
    />
    {#if query}
      <button type="button" class="search-clear" onclick={clearSearch} aria-label="清空搜索" title="清空搜索（Esc）">
        <Icon name="close" size={11} />
      </button>
    {:else}
      <kbd class="search-kbd" title="按 / 聚焦搜索">/</kbd>
    {/if}
  </div>

  <div class="list">
    {#if rows.length === 0}
      <div class="empty">
        <span class="empty-ico"><Icon name={filtering ? "search" : "folderOpen"} size={20} /></span>
        {#if filtering}
          <p class="empty-title">没有匹配的结果</p>
          <p class="empty-desc">没有找到与「<span class="empty-q">{query.trim()}</span>」相关的接口或目录</p>
          <button type="button" class="btn btn-sm empty-clear" onclick={clearSearch}>
            <Icon name="close" size={12} /> 清空搜索
          </button>
        {:else}
          <p class="empty-title">还没有接口</p>
          <p class="empty-desc">新建接口或目录，开始整理你的 API</p>
          <div class="empty-actions">
            <button type="button" class="btn btn-primary btn-sm btn-block" onclick={() => app.createInterface(null)}>
              <Icon name="plus" size={13} /> 新建接口
            </button>
            <button
              type="button"
              class="btn btn-sm btn-block"
              onclick={() => (app.promptState = { kind: "newFolder", parentId: null })}
            >
              <Icon name="folderPlus" size={13} /> 新建目录
            </button>
          </div>
        {/if}
      </div>
    {:else}
      <VirtualList items={rows} rowHeight={ROW_H} row={treeRow} />
    {/if}
  </div>

  <div class="dm-panel" data-testid="sidebar-models-panel">
    <div class="dm-head">
      <button
        type="button"
        class="dm-toggle"
        onclick={() => (modelsExpanded = !modelsExpanded)}
        aria-expanded={modelsExpanded}
        title={modelsExpanded ? "收起数据模型列表" : "展开数据模型列表"}
      >
        <Icon name={modelsExpanded ? "chevronDown" : "chevronRight"} size={11} />
        <Icon name="database" size={12} />
        <span class="dm-title">数据模型</span>
        <span class="pill dm-count">{app.dataModels.length}</span>
      </button>
      <button
        type="button"
        class="icon-btn sm dm-add-btn"
        onclick={() => app.openModelTab()}
        title="新建数据模型（在主标签栏打开可视化模型编辑器）"
        aria-label="新建数据模型"
      >
        <Icon name="plus" size={13} />
      </button>
    </div>
    {#if modelsExpanded}
      <div class="dm-list">
        {#each app.dataModels as m (m.id)}
          <div
            class={["dm-row", { active: app.activeTabKey === "model:" + m.id }]}
            role="button"
            tabindex="0"
            onclick={() => app.openModelTab(m)}
            onkeydown={(e) => { if (e.key === "Enter") app.openModelTab(m); }}
            oncontextmenu={(e) => { e.preventDefault(); menu = { x: e.clientX, y: e.clientY, items: modelNodeMenu(m) }; }}
            title={`${m.name}${m.description ? "：" + m.description : ""}（点击在主标签栏打开模型编辑器）`}
          >
            <Icon name="database" size={11} />
            <span class="dm-name">{m.name}</span>
          </div>
        {/each}
        <button type="button" class="dm-new-row" data-testid="sidebar-new-model-btn" onclick={() => app.openModelTab()}>
          <Icon name="plus" size={11} /> 新建数据模型
        </button>
      </div>
    {/if}
  </div>
</aside>

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} items={menu.items} onclose={() => (menu = null)} />
{/if}

<style>
  .sidebar {
    width: 258px;
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
    background: var(--panel);
    border-right: 1px solid var(--border);
    border-radius: 0;
  }

  /* ---------- header ---------- */
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    height: 42px;
    padding: 0 8px 0 14px;
    border-bottom: 1px solid var(--border-subtle, var(--border));
    flex-shrink: 0;
  }
  .title {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
  }
  .title-txt {
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
    letter-spacing: 0.01em;
    color: var(--text-strong);
  }
  .count {
    height: 18px;
    min-width: 20px;
    padding: 0 5px;
    background: var(--surface-2);
    color: var(--text-dim);
  }
  .head-actions {
    display: flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
  }
  .vsep {
    width: 1px;
    height: 14px;
    margin: 0 3px;
    background: var(--border);
    flex-shrink: 0;
  }
  .add {
    color: var(--accent-ink);
  }
  .add:hover {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }

  /* ---------- search ---------- */
  .search-wrap {
    position: relative;
    display: flex;
    align-items: center;
    margin: 10px 10px 8px;
  }
  .search-ico {
    position: absolute;
    left: 9px;
    top: 50%;
    transform: translateY(-50%);
    display: inline-flex;
    pointer-events: none;
    color: var(--text-faint);
  }
  .search-wrap:focus-within .search-ico {
    color: var(--accent-ink);
  }
  .search-input {
    padding-left: 28px;
    padding-right: 28px;
  }
  .search-kbd {
    position: absolute;
    right: 6px;
    top: 50%;
    transform: translateY(-50%);
    height: 17px;
    min-width: 17px;
    padding: 0 4px;
    font-size: 10.5px;
    pointer-events: none;
  }
  .search-wrap:focus-within .search-kbd {
    opacity: 0;
  }
  .search-clear {
    position: absolute;
    right: 5px;
    top: 50%;
    transform: translateY(-50%);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 19px;
    height: 19px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--surface-3);
    color: var(--text-dim);
    cursor: pointer;
  }
  .search-clear:hover {
    color: var(--text-strong);
  }

  /* ---------- list & empty ---------- */
  .list {
    flex: 1;
    min-height: 0;
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 44px 20px 0;
    text-align: center;
  }
  .empty-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 42px;
    height: 42px;
    margin-bottom: 6px;
    border-radius: var(--r-lg);
    background: var(--surface-2);
    color: var(--text-faint);
  }
  .empty-title {
    margin: 0;
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
    color: var(--text);
  }
  .empty-desc {
    margin: 0;
    max-width: 210px;
    font-size: var(--text-sm);
    line-height: var(--lh-base);
    color: var(--text-faint);
    word-break: break-word;
  }
  .empty-q {
    font-family: var(--mono);
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .empty-clear {
    margin-top: 10px;
  }
  .empty-actions {
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: 100%;
    max-width: 176px;
    margin-top: 10px;
  }

  /* ---------- tree rows ---------- */
  .wrap {
    position: relative;
    height: 100%;
  }
  .row {
    position: relative;
    display: flex;
    align-items: center;
    height: 42px;
    margin: 2px 6px;
    border-radius: var(--r-md);
    cursor: pointer;
    outline: none;
    user-select: none;
    touch-action: none;
    transition: background var(--dur-1) var(--ease);
  }
  .guide {
    position: absolute;
    top: -4px;
    bottom: -4px;
    width: 1px;
    background: var(--border-subtle, var(--border));
    opacity: 0.7;
    pointer-events: none;
  }
  .row:focus-visible {
    box-shadow: var(--ring);
  }
  .row.dragging {
    opacity: 0.4;
  }

  .folder-row {
    height: 30px;
    margin: 8px 6px;
    gap: 5px;
    padding-right: 8px;
    color: var(--text-dim);
  }
  .folder-row:hover {
    background: var(--hover);
    color: var(--text);
  }
  .folder-row.over {
    background: var(--accent-soft);
    box-shadow: inset 0 0 0 1px var(--accent-border);
    color: var(--text-strong);
  }
  .chev {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 14px;
    height: 14px;
    flex-shrink: 0;
    color: var(--text-faint);
  }
  .chev-dot {
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: var(--text-faint);
    opacity: 0.45;
  }
  .fold-ico {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--text-faint);
  }
  .fname {
    flex: 1;
    min-width: 0;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: inherit;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .fcount {
    flex-shrink: 0;
    font-size: 10.5px;
  }
  .fcount.zero {
    opacity: 0.45;
  }

  .iface-row {
    gap: 9px;
    padding-right: 10px;
  }
  .iface-row:hover {
    background: var(--hover);
  }
  .iface-row.active {
    background: var(--accent-soft);
  }
  .iface-row.active:hover {
    background: rgba(var(--accent-rgb), 0.18);
  }
  .iface-row.active::before {
    content: "";
    position: absolute;
    left: 0;
    top: 9px;
    bottom: 9px;
    width: 2.5px;
    border-radius: 0 2px 2px 0;
    background: var(--accent);
  }

  .method {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: flex-start;
    width: 44px;
    font-family: var(--mono);
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.02em;
    line-height: 1;
    background: none;
    border: 0;
  }
  .meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .name {
    font-size: var(--text-base);
    font-weight: var(--weight-medium);
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .iface-row.active .name {
    color: var(--text-strong);
  }
  .url {
    font-size: 10.5px;
    line-height: 1.3;
    color: var(--text-faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .url.empty {
    font-style: italic;
    opacity: 0.7;
  }

  :global([data-theme="light"]) .row :global(mark) {
    background: rgba(250, 204, 21, 0.38);
    color: #78350f;
  }

  .drop-line {
    position: absolute;
    left: 12px;
    right: 12px;
    height: 2px;
    background: var(--accent);
    z-index: 2;
    pointer-events: none;
  }
  .drop-line.top {
    top: 1px;
  }
  .drop-line.bottom {
    bottom: 1px;
  }
  .ic-chev {
    width: 18px;
    height: 20px;
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    margin-left: -3px;
    border: 0;
    border-radius: 3px;
    background: transparent;
    color: var(--text-faint);
    cursor: pointer;
  }
  .ic-chev:hover {
    color: var(--text-strong);
    background: var(--surface-2);
  }
  .iface-row .method {
    width: 40px;
  }
  .ic-count {
    flex-shrink: 0;
    font-size: 10px;
    color: var(--text-faint);
    padding: 0 2px;
  }
  .ic-add-case {
    width: 22px;
    height: 22px;
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: 3px;
    background: transparent;
    color: var(--text-dim);
    cursor: pointer;
    padding: 0;
    opacity: 0;
    pointer-events: none;
  }
  .iface-row:hover .ic-add-case,
  .ic-add-case:focus-visible {
    opacity: 1;
    pointer-events: auto;
  }
  .ic-add-case:hover {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }

  .case-row {
    height: 32px;
    margin: 7px 6px;
    gap: 6px;
    padding-right: 9px;
    border-radius: var(--r-sm);
  }
  .case-row:hover {
    background: var(--hover);
  }
  .case-ico {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--text-faint);
  }
  .case-row:hover .case-ico {
    color: var(--accent-ink);
  }
  .case-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-sm);
    color: var(--text-dim);
  }
  .case-row:hover .case-name {
    color: var(--text-strong);
  }
  .case-var {
    flex-shrink: 0;
    font-size: 10px;
    color: var(--text-faint);
  }
  .case-off {
    font-size: 10px;
    color: var(--warn);
    flex-shrink: 0;
  }
  .case-new-row {
    height: 28px;
    margin: 9px 6px;
    display: flex;
    align-items: center;
    gap: 5px;
    padding-right: 8px;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text-faint);
    font-size: var(--text-xs);
    cursor: pointer;
    text-align: left;
  }
  .case-new-row:hover {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }

  .dm-panel {
    flex-shrink: 0;
    border-top: 1px solid var(--border);
    background: var(--panel);
    max-height: 220px;
    display: flex;
    flex-direction: column;
  }
  .dm-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 32px;
    padding: 0 8px 0 12px;
    flex-shrink: 0;
  }
  .dm-toggle {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 100%;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    cursor: pointer;
    flex: 1;
    text-align: left;
  }
  .dm-toggle:hover { color: var(--text); }
  .dm-title { color: var(--text-strong); }
  .dm-count { font-size: 10px; margin-left: 2px; }
  .dm-list {
    overflow-y: auto;
    padding: 0 6px 6px;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .dm-row {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 27px;
    padding: 0 8px;
    border-radius: var(--r-sm, 6px);
    color: #8b5cf6;
    font-size: var(--text-xs);
    cursor: pointer;
  }
  :global([data-theme="light"]) .dm-row {
    color: #6d28d9;
  }
  .dm-row:hover { background: var(--hover); }
  .dm-row.active { background: rgba(139, 92, 246, 0.13); }
  .dm-name {
    color: var(--text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dm-new-row {
    display: flex;
    align-items: center;
    gap: 5px;
    height: 26px;
    padding: 0 8px;
    margin-top: 2px;
    border: 0;
    background: transparent;
    color: var(--text-faint);
    font-size: var(--text-xs);
    cursor: pointer;
    border-radius: var(--r-sm, 6px);
  }
  .dm-new-row:hover {
    color: var(--accent-ink);
    background: rgba(var(--accent-rgb), 0.07);
  }
</style>
