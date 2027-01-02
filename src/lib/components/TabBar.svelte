<script lang="ts">
  import { app, type TabState } from "../store.svelte";
  import Icon from "./Icon.svelte";
  import ContextMenu from "./ContextMenu.svelte";
  import type { MenuItem } from "./ContextMenu.svelte";
  import { methodSlug } from "../format";
  import type { Draft } from "../store.svelte";

  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);
  let stripEl = $state<HTMLDivElement | null>(null);
  let atStart = $state(true);
  let atEnd = $state(true);
  // P2-2：标签拖出为独立窗口
  let dragKey = $state<string | null>(null);
  let tearAway = $state(false);

  function onTabDragStart(e: DragEvent, key: string) {
    dragKey = key;
    tearAway = false;
    if (e.dataTransfer) {
      e.dataTransfer.effectAllowed = "move";
      e.dataTransfer.setData("text/plain", key);
    }
  }

  function onTabDrag(e: DragEvent) {
    if (!dragKey) return;
    // 拖到标签栏下方深处或窗口外，视为「拖出为新窗口」
    if (e.clientY > 96 || e.clientY <= 0 || e.clientX <= 0 || e.clientX >= window.innerWidth) {
      if (!tearAway) tearAway = true;
    }
  }

  function onTabDragEnd(e: DragEvent, key: string) {
    const tear =
      tearAway || e.clientY <= 0 || e.clientY > 96 || e.clientX <= 0 || e.clientX >= window.innerWidth;
    dragKey = null;
    tearAway = false;
    if (tear && app.tabs.length > 1) void app.popoutTab(key);
  }

  function updateOverflow() {
    const el = stripEl;
    if (!el) {
      atStart = true;
      atEnd = true;
      return;
    }
    const max = el.scrollWidth - el.clientWidth;
    atStart = el.scrollLeft <= 1;
    atEnd = max <= 1 || el.scrollLeft >= max - 1;
  }

  /** 让当前激活的标签始终完整可见（Ctrl+Tab 切换 / 新建 / 关闭时）。 */
  function revealActive() {
    const el = stripEl;
    if (!el) return;
    const active = el.querySelector<HTMLElement>(".tab.active");
    if (active) {
      const er = el.getBoundingClientRect();
      const ar = active.getBoundingClientRect();
      const pad = 18;
      if (ar.left < er.left + pad) el.scrollLeft -= er.left + pad - ar.left;
      else if (ar.right > er.right - pad) el.scrollLeft += ar.right - er.right + pad;
    }
    updateOverflow();
  }

  function onStripWheel(e: WheelEvent) {
    const el = stripEl;
    if (!el || el.scrollWidth <= el.clientWidth) return;
    if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) el.scrollLeft += e.deltaY;
  }

  $effect(() => {
    const el = stripEl;
    if (!el) return;
    updateOverflow();
    const ro = new ResizeObserver(() => updateOverflow());
    ro.observe(el);
    return () => ro.disconnect();
  });

  $effect(() => {
    void app.tabs.length;
    void app.activeTabKey;
    revealActive();
  });

  function tabTitle(t: TabState): string {
    if (t.kind === "case") {
      const cname = t.caseMeta?.name?.trim() || "未命名用例";
      const iname = app.interfaces.find((i) => i.id === t.draft.interfaceId)?.name?.trim() || t.draft.name?.trim() || "接口";
      const shortI = iname.length > 7 ? iname.slice(0, 7) + "…" : iname;
      return `${shortI} (${cname})`;
    }
    if (t.kind === "model") {
      return t.modelMeta?.name?.trim() || "新建数据模型";
    }
    const n = t.draft.name?.trim();
    if (n) return n;
    const u = t.draft.url?.trim();
    if (u && u !== "https://") return u;
    return t.kind === "quick" ? "快捷请求" : "未命名接口";
  }

  function activeDirty(t: TabState): boolean {
    return app.isTabDirtyForUi(t);
  }

  function onTabClick(key: string) {
    void app.activateTab(key);
  }

  async function onClose(e: MouseEvent, key: string) {
    e.stopPropagation();
    await app.requestCloseTab(key);
  }

  function openMenu(e: MouseEvent, t: TabState) {
    e.preventDefault();
    const others = app.tabs.filter((x) => x.key !== t.key).map((x) => x.key);
    const items: MenuItem[] = [
      {
        label: "在新窗口打开",
        icon: "box",
        group: "copy",
        action: () => void app.popoutTab(t.key),
      },
      { label: "关闭", icon: "close", shortcut: "中键", group: "close", action: () => void app.requestCloseTab(t.key) },
      {
        label: "关闭其他标签",
        icon: "close",
        group: "close",
        disabled: others.length === 0,
        action: () => void app.requestCloseTabs(others),
      },
      {
        label: "关闭全部标签",
        icon: "trash",
        group: "close",
        danger: true,
        action: () => void app.requestCloseTabs(app.tabs.map((x) => x.key)),
      },
    ];
    if (t.kind === "case") {
      items.unshift({
        label: "保存 / 命名用例",
        icon: "save",
        group: "copy",
        action: () => app.openSaveCaseDialog(t.key),
      });
    }
    if (t.kind === "interface") {
      items.push({
        label: "复制为快捷请求",
        icon: "bolt",
        group: "copy",
        action: () => {
          const snap = $state.snapshot(t.draft) as Draft;
          const seed: Partial<Draft> = { ...snap, name: `${t.draft.name || "未命名接口"} 副本` };
          void app.newQuickRequest(seed);
        },
      });
    }
    menu = { x: e.clientX, y: e.clientY, items };
  }
</script>

<div class="tabbar">
  <div
    class={["strip", { "fade-l": !atStart, "fade-r": !atEnd }]}
    bind:this={stripEl}
    role="tablist"
    aria-label="打开的标签"
    onscroll={updateOverflow}
    onwheel={onStripWheel}
  >
    {#each app.tabs as t (t.key)}
      <button
        type="button"
        class={["tab", { active: t.key === app.activeTabKey, quick: t.kind === "quick", tearing: dragKey === t.key && tearAway }]}
        role="tab"
        aria-selected={t.key === app.activeTabKey}
        draggable="true"
        onclick={() => onTabClick(t.key)}
        ondragstart={(e) => onTabDragStart(e, t.key)}
        ondrag={(e) => onTabDrag(e)}
        ondragend={(e) => onTabDragEnd(e, t.key)}
        onauxclick={(e) => {
          if (e.button === 1) void app.requestCloseTab(t.key);
        }}
        oncontextmenu={(e) => openMenu(e, t)}
        title={`${tabTitle(t)}（拖到标签栏外可在新窗口打开；右键菜单同）`}
      >
        {#if t.kind === "quick"}
          <span class="tmethod quick" title="快捷请求（未保存为接口）"><Icon name="bolt" size={11} /></span>
        {:else if t.kind === "case"}
          <span class="tmethod t-case" title="测试用例（带模板的接口请求）"><Icon name="flask" size={12} /></span>
        {:else if t.kind === "model"}
          <span class="tmethod t-model" title="数据模型"><Icon name="database" size={12} /></span>
        {:else}
          <span class={["tmethod", methodSlug(t.draft.method)]}>{t.draft.method}</span>
        {/if}
        <span class="tname">{tabTitle(t)}</span>
        {#if activeDirty(t)}<span class="dirty-dot" title="有未保存的修改"></span>{/if}
        <span
          class="tclose"
          role="button"
          tabindex="0"
          aria-label="关闭标签"
          title="关闭标签"
          onclick={(e) => onClose(e, t.key)}
          onkeydown={(e) => {
            if (e.key === "Enter" || e.key === " ") {
              e.preventDefault();
              e.stopPropagation();
              void app.requestCloseTab(t.key);
            }
          }}
        >
          <Icon name="close" size={11} />
        </span>
      </button>
    {/each}
  </div>
  <button type="button" class="tab-add" onclick={() => app.newQuickRequest()} title="新建快捷请求" aria-label="新建快捷请求">
    <Icon name="plus" size={14} />
  </button>

  {#if app.activeTab}
    {#if app.activeTab.kind === "interface"}
      <div class="segmented view-seg" role="tablist" aria-label="接口视图">
        <button
          type="button"
          role="tab"
          aria-selected={app.activeView === "run"}
          class={["view-btn", { active: app.activeView === "run" }]}
          onclick={() => app.setView("run")}
        >
          <Icon name="play" size={12} /> 运行
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={app.activeView === "doc"}
          class={["view-btn", { active: app.activeView === "doc" }]}
          onclick={() => app.setView("doc")}
        >
          <Icon name="doc" size={12} /> 文档
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={app.activeView === "design"}
          class={["view-btn", { active: app.activeView === "design" }]}
          onclick={() => app.setView("design")}
        >
          <Icon name="edit" size={12} /> 设计
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={app.activeView === "changes"}
          class={["view-btn", { active: app.activeView === "changes" }]}
          onclick={() => app.setView("changes")}
          title="接口变更记录：查看每次保存 / 删除的字段级差异"
        >
          <Icon name="history" size={12} /> 变更
        </button>
      </div>
    {:else if app.activeTab.kind === "case"}
      <div class="quick-hint case-hint-bar">
        <button
          type="button"
          class="btn btn-ghost btn-sm open-iface-btn"
          onclick={() => { const sp = app.interfaces.find((i) => i.id === app.activeTab?.draft?.interfaceId); if (sp) app.openInterfaceTab(sp, "run", true); }}
          title="切换到所属接口的主 Tab"
          aria-label="打开所属接口"
        >
          <Icon name="layers" size={12} /> 接口
        </button>
      </div>
    {:else if app.activeTab.kind === "model"}
      <div class="quick-hint case-hint-bar">
        <span class="model-badge-lbl"><Icon name="database" size={11} /> 数据模型</span>
      </div>
    {:else}
      <div class="quick-hint">
        <span class="qhint-txt" title="快捷请求尚未保存到接口目录">未保存</span>
        <button
          type="button"
          class="btn btn-sm save-quick"
          onclick={() => app.openSaveDialog("quick")}
          title="保存为接口（Ctrl+S）"
        >
          <Icon name="plus" size={12} /> 保存为接口
        </button>
      </div>
    {/if}
  {/if}
</div>

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} items={menu.items} onclose={() => (menu = null)} />
{/if}

<style>
  .tabbar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 4px;
    height: 38px;
    padding: 0 8px 0 0;
    background: var(--panel-inset);
    border-bottom: 1px solid var(--border);
    border-radius: 0;
    overflow: hidden;
  }
  .strip {
    --pl: 0px;
    --pr: 0px;
    align-self: stretch;
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: stretch;
    gap: 0;
    padding: 0;
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: none;
    -webkit-mask-image: linear-gradient(90deg, transparent 0, #000 var(--pl), #000 calc(100% - var(--pr)), transparent 100%);
    mask-image: linear-gradient(90deg, transparent 0, #000 var(--pl), #000 calc(100% - var(--pr)), transparent 100%);
  }
  .strip::-webkit-scrollbar {
    display: none;
  }
  .strip.fade-l {
    --pl: 22px;
  }
  .strip.fade-r {
    --pr: 22px;
  }

  .tab {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    height: 100%;
    max-width: 230px;
    min-width: 104px;
    padding: 0 7px 0 11px;
    flex-shrink: 0;
    border: 0;
    border-right: 1px solid var(--border-subtle, var(--border));
    border-radius: 0;
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-sm);
    cursor: pointer;
    transition: background var(--dur-1) var(--ease), color var(--dur-1) var(--ease);
  }
  .tab:hover {
    background: var(--hover);
    color: var(--text);
  }
  .tab.tearing {
    opacity: 0.45;
    border-style: dashed;
    border-color: var(--accent-border);
  }
  .tab.active {
    background: var(--panel);
    color: var(--text-strong);
  }
  .tab::before {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    height: 2px;
    background: var(--accent);
    opacity: 0;
    pointer-events: none;
  }
  .tab.active::before {
    opacity: 1;
  }

  .tmethod {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: flex-start;
    min-width: 30px;
    padding: 0;
    font-family: var(--mono);
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.02em;
    line-height: 1;
    background: none;
    border: 0;
  }
  .tmethod.t-case {
    min-width: 0;
    color: #a855f7;
  }
  .tmethod.t-model {
    min-width: 0;
    color: #8b5cf6;
  }
  .case-badge-lbl,
  .model-badge-lbl {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: var(--text-xs);
    color: #a855f7;
    white-space: nowrap;
  }
  .model-badge-lbl {
    color: #8b5cf6;
  }
  .case-hint-bar {
    margin-right: 8px;
  }
  .tmethod.quick {
    min-width: 0;
    color: #f59e0b;
  }
  :global([data-theme="light"]) .tmethod.quick {
    color: #b45309;
  }
  /* 亮色主题：用例 / 模型标签的紫色系改用深一档色阶，保证浅底可读 */
  :global([data-theme="light"]) .tmethod.t-case,
  :global([data-theme="light"]) .case-badge-lbl {
    color: #7e22ce;
  }
  :global([data-theme="light"]) .tmethod.t-model,
  :global([data-theme="light"]) .model-badge-lbl {
    color: #6d28d9;
  }

  .tname {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
  }
  .tab.active .tname {
    font-weight: var(--weight-semibold);
  }
  .dirty-dot {
    width: 6px;
    height: 6px;
    flex-shrink: 0;
    border-radius: 50%;
    background: var(--warn);
  }
  .tclose {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    flex-shrink: 0;
    border-radius: var(--r-xs);
    color: var(--text-dim);
    opacity: 0;
    pointer-events: none;
    transition: opacity var(--dur-1) var(--ease), background var(--dur-1) var(--ease), color var(--dur-1) var(--ease);
  }
  .tab:hover .tclose,
  .tab.active .tclose,
  .tclose:focus-visible {
    opacity: 0.75;
    pointer-events: auto;
  }
  .tclose:hover,
  .tab.active .tclose:hover {
    opacity: 1;
    background: var(--surface-2);
    color: var(--danger);
  }

  .tab-add {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 26px;
    height: 26px;
    flex-shrink: 0;
    border-radius: var(--r-sm);
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-dim);
    cursor: pointer;
    transition: background var(--dur-1) var(--ease), color var(--dur-1) var(--ease);
  }
  .tab-add:hover {
    background: var(--surface-2);
    color: var(--text-strong);
  }

  .view-seg {
    flex-shrink: 0;
    margin-left: 4px;
  }

  .quick-hint {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
    margin-left: 4px;
  }
  .qhint-txt {
    font-size: var(--text-xs);
    color: var(--warn);
    white-space: nowrap;
  }
  .save-quick {
    flex-shrink: 0;
  }
</style>
