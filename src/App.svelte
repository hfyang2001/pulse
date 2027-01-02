<script lang="ts">
  import { onMount } from "svelte";
  import { getVersion } from "@tauri-apps/api/app";
  let appVersion = $state("0.1.2");
  import { fade, fly } from "svelte/transition";
  import { app } from "./lib/store.svelte";
  import TopBar from "./lib/components/TopBar.svelte";
  import Sidebar from "./lib/components/Sidebar.svelte";
  import TabBar from "./lib/components/TabBar.svelte";
  import RequestPanel from "./lib/components/RequestPanel.svelte";
  import ResponsePanel from "./lib/components/ResponsePanel.svelte";
  import RightPanel from "./lib/components/RightPanel.svelte";
  import InterfaceDoc from "./lib/components/InterfaceDoc.svelte";
  import InterfaceDesign from "./lib/components/InterfaceDesign.svelte";
  import InterfaceChanges from "./lib/components/InterfaceChanges.svelte";
  import CookiesModal from "./lib/components/CookiesModal.svelte";
  import RunModal from "./lib/components/RunModal.svelte";
  import PromptModal from "./lib/components/PromptModal.svelte";
  import ProjectSettingsModal from "./lib/components/ProjectSettingsModal.svelte";
  import SettingsModal from "./lib/components/SettingsModal.svelte";
  import VariablesModal from "./lib/components/VariablesModal.svelte";
  import ImportExportModal from "./lib/components/ImportExportModal.svelte";
  import TestCenterModal from "./lib/components/TestCenterModal.svelte";
  import CaseRequestPanel from "./lib/components/CaseRequestPanel.svelte";
  import ModelTabEditor from "./lib/components/ModelTabEditor.svelte";
  import SaveCaseModal from "./lib/components/SaveCaseModal.svelte";
  import NodeSetupModal from "./lib/components/NodeSetupModal.svelte";
  import MockModal from "./lib/components/MockModal.svelte";
  import NamePromptModal from "./lib/components/NamePromptModal.svelte";
  import FolderDeleteModal from "./lib/components/FolderDeleteModal.svelte";
  import SaveAsModal from "./lib/components/SaveAsModal.svelte";
  import ConfirmModal from "./lib/components/ConfirmModal.svelte";
  import CommandPalette from "./lib/components/CommandPalette.svelte";
  import CodeModal from "./lib/components/CodeModal.svelte";
  import Icon from "./lib/components/Icon.svelte";
  import { installTooltips } from "./lib/tooltip";
  import ModuleRail from "./lib/components/ModuleRail.svelte";
  import OverviewPage from "./lib/components/OverviewPage.svelte";
  import ModelsPage from "./lib/components/ModelsPage.svelte";
  import EnvStackModal from "./lib/components/EnvStackModal.svelte";
  import SelfTestPage from "./lib/components/SelfTestPage.svelte";
  import ToolsPage from "./lib/components/ToolsPage.svelte";
  import FolderConfigModal from "./lib/components/FolderConfigModal.svelte";
  import RealtimePage from "./lib/components/RealtimePage.svelte";
  import { comboFromEvent } from "./lib/shortcuts";

  let dragKind = $state<"rows" | "cols" | "right" | null>(null);

  onMount(() => {
    void getVersion().then((v) => { appVersion = v; }).catch(() => {});
    app.init();
    const beforeUnload = () => app.persistTabs();
    window.addEventListener("beforeunload", beforeUnload);
    const removeTooltips = installTooltips();
    return () => {
      window.removeEventListener("beforeunload", beforeUnload);
      removeTooltips();
    };
  });

  $effect(() => {
    if (!app.ready) return;
    void app.activeTabKey;
    for (const t of app.tabs) {
      if (t.kind === "quick" || t.kind === "case") void JSON.stringify($state.snapshot(t.draft));
      if (t.caseMeta) void JSON.stringify($state.snapshot(t.caseMeta));
      if (t.modelMeta) void JSON.stringify($state.snapshot(t.modelMeta));
    }
    app.schedulePersistTabs();
  });

  function onKeydown(e: KeyboardEvent) {
    const combo = comboFromEvent(e);
    if (!combo) return;
    const s = app.shortcuts;
    // 命令面板打开时只响应「打开/关闭命令面板」这一项，其余按键交给面板搜索框
    if (s.palette && combo === s.palette) {
      e.preventDefault();
      if (app.paletteOpen) app.closePalette();
      else app.openPalette();
      return;
    }
    if (app.paletteOpen) return;
    if (s.send && combo === s.send) {
      e.preventDefault();
      app.send();
      return;
    }
    if (s.save && combo === s.save) {
      e.preventDefault();
      if (app.activeTab?.kind === "case") void app.saveCaseTabDirect(app.activeTab.key);
      else void app.saveDraft(true);
      return;
    }
    if (s.cycleTabPrev && combo === s.cycleTabPrev) {
      e.preventDefault();
      app.cycleTab(-1);
      return;
    }
    if (s.cycleTab && combo === s.cycleTab) {
      e.preventDefault();
      app.cycleTab(e.shiftKey ? -1 : 1);
      return;
    }
    if (s.newQuick && combo === s.newQuick) {
      e.preventDefault();
      void app.newQuickRequest();
      return;
    }
    if (s.closeTab && combo === s.closeTab) {
      e.preventDefault();
      if (app.activeTabKey) void app.requestCloseTab(app.activeTabKey);
      return;
    }
    if (s.openSettings && combo === s.openSettings) {
      e.preventDefault();
      app.setModule("settings");
      return;
    }
    if (s.openRealtime && combo === s.openRealtime) {
      e.preventDefault();
      app.setModule("realtime");
    }
  }

  function startDragRows(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    const startY = e.clientY;
    const startH = app.reqBodyHeight;
    dragKind = "rows";
    const move = (ev: PointerEvent) => app.setReqBodyHeight(startH + (ev.clientY - startY));
    const up = () => {
      dragKind = null;
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  function startDragCols(e: PointerEvent) {
    if (e.button !== 0) return;
    const splitEl = (e.currentTarget as HTMLElement).parentElement;
    if (!splitEl) return;
    e.preventDefault();
    const rect = splitEl.getBoundingClientRect();
    dragKind = "cols";
    const move = (ev: PointerEvent) => app.setReqShare((ev.clientX - rect.left) / Math.max(1, rect.width));
    const up = () => {
      dragKind = null;
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  function startDragRight(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    const startX = e.clientX;
    const startW = app.rightWidth;
    dragKind = "right";
    const move = (ev: PointerEvent) => app.setRightWidth(startW - (ev.clientX - startX));
    const up = () => {
      dragKind = null;
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div class="app">
  <div class="ambient" aria-hidden="true">
    <div class="blob b1"></div>
    <div class="blob b2"></div>
    <div class="blob b3"></div>
    <div class="blob b4"></div>
    <div class="vignette"></div>
  </div>

  {#if !app.ready}
    <div class="splash">
      <div class="splash-logo"><Icon name="bolt" size={26} /></div>
      <div class="splash-name">Pulse</div>
      <div class="splash-sub">正在唤醒本地引擎…</div>
    </div>
  {:else}
    <TopBar />
    <div class="workspace">
      <ModuleRail />
      {#if app.module === "api"}
      <Sidebar />
      <main class="center">
        {#if app.tabs.length > 0}<TabBar />{/if}
        {#if app.activeTab?.kind === "model"}
          <ModelTabEditor tab={app.activeTab} />
        {:else if app.draft && app.activeTab}
          {#if app.activeTab.kind === "interface" && app.activeView === "doc"}
            <InterfaceDoc />
          {:else if app.activeTab.kind === "interface" && app.activeView === "design"}
            <InterfaceDesign />
          {:else if app.activeTab.kind === "interface" && app.activeView === "changes"}
            <InterfaceChanges />
          {:else if app.splitMode === "none"}
            <div class="single-pane">
              <div class="pane-switch segmented" role="tablist" aria-label="单面板切换">
                <button
                  role="tab"
                  aria-selected={app.singlePane === "req"}
                  class={{ active: app.singlePane === "req" }}
                  onclick={() => app.setSinglePane("req")}
                >
                  <Icon name="edit" size={13} /> 请求
                </button>
                <button
                  role="tab"
                  aria-selected={app.singlePane === "resp"}
                  class={{ active: app.singlePane === "resp" }}
                  onclick={() => app.setSinglePane("resp")}
                >
                  <Icon name="eye" size={13} /> 响应
                  {#if app.response || app.sending}<span class="ps-dot"></span>{/if}
                </button>
              </div>
              {#if app.singlePane === "req"}{#if app.activeTab.kind === "case"}<CaseRequestPanel tab={app.activeTab} />{:else}<RequestPanel />{/if}{:else}<ResponsePanel />{/if}
            </div>
          {:else if app.splitMode === "cols"}
            <div class="split-cols">
              <div class="col-req" style="width: {(app.reqShare * 100).toFixed(2)}%">{#if app.activeTab.kind === "case"}<CaseRequestPanel tab={app.activeTab} />{:else}<RequestPanel />{/if}</div>
              <div
                class={["splitter-v", { active: dragKind === "cols" }]}
                role="separator"
                aria-orientation="vertical"
                title="拖动调整左右比例（双击重置）"
                onpointerdown={startDragCols}
                ondblclick={() => app.setReqShare(0.42)}
              ></div>
              <div class="col-resp"><ResponsePanel /></div>
            </div>
          {:else}
            <div class="split-rows" style="--tab-body-h: {app.reqBodyHeight}px">
              {#if app.activeTab.kind === "case"}<CaseRequestPanel tab={app.activeTab} />{:else}<RequestPanel />{/if}
              <div
                class={["splitter-h", { active: dragKind === "rows" }]}
                role="separator"
                aria-orientation="horizontal"
                title="拖动调整请求区高度（双击重置）"
                onpointerdown={startDragRows}
                ondblclick={() => app.setReqBodyHeight(210)}
              ></div>
              <ResponsePanel />
            </div>
          {/if}
        {:else}
          <div class="no-iface glass">
            <div class="no-iface-icon"><Icon name="folder" size={26} /></div>
            <h2>开始构建你的第一个接口</h2>
            <p>项目已就绪。创建一个接口、发起快捷请求，或从 <code>.pulse</code> 文件导入已有项目。</p>
            <div class="no-iface-actions">
              <button class="btn btn-primary" onclick={() => app.createInterface()}>
                <Icon name="plus" size={14} /> 新建接口
              </button>
              <button class="btn" onclick={() => app.newQuickRequest()}>
                <Icon name="bolt" size={14} /> 快捷请求
              </button>
            </div>
          </div>
        {/if}
      </main>
      {#if app.rightOpen}
        <div class="right-holder">
          <div
            class={["splitter-r", { active: dragKind === "right" }]}
            role="separator"
            aria-orientation="vertical"
            title="拖动调整右侧栏宽度（双击重置）"
            onpointerdown={startDragRight}
            ondblclick={() => app.setRightWidth(312)}
          ></div>
          <RightPanel />
        </div>
      {/if}
      {:else if app.module === "overview"}
        <OverviewPage />
      {:else if app.module === "realtime"}
        <div class="module-page"><RealtimePage /></div>
      {:else if app.module === "test"}
        <div class="module-page"><TestCenterModal inline onclose={() => app.setModule("api")} /></div>
      {:else if app.module === "mock"}
        <div class="module-page"><MockModal inline onclose={() => app.setModule("api")} /></div>
      {:else if app.module === "selftest"}
        <div class="module-page"><SelfTestPage /></div>
      {:else if app.module === "tools"}
        <div class="module-page"><ToolsPage /></div>
      {:else if app.module === "models"}
        <div class="module-page"><ModelsPage /></div>
      {:else if app.module === "settings"}
        <div class="module-page"><SettingsModal inline /></div>
      {/if}
    </div>
    <footer class="statusbar">
      <span class="sb-item"><i class="led"></i> 本地模式 · 数据仅存于本机</span>
      {#if app.popoutKey}<span class="sb-item">独立窗口</span>{/if}
      <span class="sb-item">SQLite · WAL</span>
      <span class="sb-item">{app.interfaces.length} 个接口</span>
      <span class="sb-item">{app.environments.length} 个环境</span>
      <span class="sb-item">{app.cookies.length} 条 Cookie</span>
      <span class="sb-grow"></span>
      <span class="sb-item mono-hint">{app.shortcutFor("send") || "—"} 发送</span>
      <span class="sb-item mono-hint">{app.shortcutFor("palette") || "—"} 搜索</span>
      <span class="sb-item mono-hint">{app.shortcutFor("cycleTab") || "—"} 切换标签</span>
      <span class="sb-item brand-foot">Pulse v{appVersion}</span>
    </footer>
  {/if}

  {#if app.modal === "env"}<EnvStackModal initialTab="overview" />{/if}
  {#if app.modal === "envStack"}
    <EnvStackModal initialTab={app.envModalFocus === "vars" ? "edit" : app.envModalFocus === "ports" ? "ports" : "overview"} />
  {/if}
  {#if app.modal === "cookies"}<CookiesModal />{/if}
  {#if app.modal === "run"}<RunModal />{/if}
  {#if app.modal === "newProject"}<PromptModal />{/if}
  {#if app.modal === "projectSettings"}<ProjectSettingsModal />{/if}
  {#if app.modal === "settings"}<SettingsModal />{/if}
  {#if app.modal === "variables"}<VariablesModal />{/if}
  {#if app.modal === "folderConfig"}<FolderConfigModal />{/if}
  {#if app.modal === "importExport"}<ImportExportModal />{/if}
  {#if app.modal === "testCenter"}<TestCenterModal onclose={() => (app.modal = null)} />{/if}
  {#if app.modal === "mock"}<MockModal onclose={() => (app.modal = null)} />{/if}
  {#if app.promptState}<NamePromptModal />{/if}
  {#if app.folderDeleteTarget}<FolderDeleteModal />{/if}
  {#if app.saveCaseDialog}<SaveCaseModal />{/if}
  {#if app.nodeGuideOpen}<NodeSetupModal />{/if}
  {#if app.saveDialog}<SaveAsModal />{/if}
  {#if app.confirmClose}<ConfirmModal />{/if}
  {#if app.paletteOpen}<CommandPalette />{/if}
  {#if app.modal === "code"}<CodeModal />{/if}

  {#if app.toasts.length > 0}
    <div class="toasts" aria-live="polite">
      {#each app.toasts as t (t.id)}
        <div
          class={["toast", "glass-strong", { err: t.kind === "err" }]}
          in:fly={{ y: 10, duration: 200 }}
          out:fade={{ duration: 140 }}
        >
          <span class="toast-icon"><Icon name={t.kind === "err" ? "xCircle" : "checkCircle"} size={15} /></span>
          <span class="toast-text">{t.text}</span>
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .app {
    position: relative;
    height: 100vh;
    display: flex;
    flex-direction: column;
    gap: 0;
    padding: 0;
    overflow: hidden;
    background: var(--bg);
  }
  .ambient {
    display: none;
  }
  .blob {
    position: absolute;
    border-radius: 50%;
    filter: blur(84px);
    will-change: transform;
  }
  .b1 {
    width: 680px;
    height: 680px;
    left: -200px;
    top: -300px;
    background: radial-gradient(circle at 38% 38%, #7c4dff 0%, rgba(124, 77, 255, 0) 68%);
    opacity: 0.72;
    animation: drift1 36s ease-in-out infinite alternate;
  }
  .b2 {
    width: 640px;
    height: 640px;
    right: -180px;
    top: -200px;
    background: radial-gradient(circle at 50% 50%, #0ea5e9 0%, rgba(14, 165, 233, 0) 66%);
    opacity: 0.52;
    animation: drift2 44s ease-in-out infinite alternate;
  }
  .b3 {
    width: 720px;
    height: 600px;
    left: 26%;
    bottom: -360px;
    background: radial-gradient(circle at 50% 50%, #ec4899 0%, rgba(236, 72, 153, 0) 66%);
    opacity: 0.36;
    animation: drift3 52s ease-in-out infinite alternate;
  }
  .b4 {
    width: 520px;
    height: 440px;
    left: 34%;
    top: -140px;
    background: radial-gradient(circle at 50% 50%, #3b82f6 0%, rgba(59, 130, 246, 0) 66%);
    opacity: 0.34;
    animation: drift4 48s ease-in-out infinite alternate;
  }
  .vignette {
    position: absolute;
    inset: 0;
    background: radial-gradient(ellipse at 50% 0%, transparent 40%, rgba(3, 5, 12, 0.55) 100%),
      linear-gradient(180deg, rgba(255, 255, 255, 0.02), transparent 30%);
  }
  :global([data-theme="light"]) .ambient {
    background: var(--bg-ambient);
  }
  :global([data-theme="light"]) .b1 { opacity: 0.3; }
  :global([data-theme="light"]) .b2 { opacity: 0.24; }
  :global([data-theme="light"]) .b3 { opacity: 0.16; }
  :global([data-theme="light"]) .b4 { opacity: 0.15; }
  :global([data-theme="light"]) .vignette {
    background: radial-gradient(ellipse at 50% 0%, transparent 55%, rgba(80, 100, 170, 0.16) 100%),
      linear-gradient(180deg, rgba(255, 255, 255, 0.35), transparent 35%);
  }
  @keyframes drift1 {
    to { transform: translate3d(120px, 80px, 0) scale(1.12); }
  }
  @keyframes drift2 {
    to { transform: translate3d(-140px, 120px, 0) scale(1.08); }
  }
  @keyframes drift3 {
    to { transform: translate3d(90px, -120px, 0) scale(1.15); }
  }
  @keyframes drift4 {
    to { transform: translate3d(-110px, 70px, 0) scale(1.12); }
  }
  @media (prefers-reduced-motion: reduce) {
    .blob { animation: none; }
  }
  .app > :global(.topbar) {
    position: relative;
    z-index: 30;
  }
  .workspace,
  .statusbar {
    position: relative;
    z-index: 1;
  }
  .workspace {
    flex: 1;
    min-height: 0;
    display: flex;
    gap: 0;
    overflow: hidden;
  }
  .module-page {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    overflow: hidden;
    background: var(--panel);
  }
  .module-page > :global(.backdrop.inline) {
    flex: 1;
    min-width: 0;
    height: 100%;
  }
  .module-page :global(.tc-dialog.inline),
  .module-page :global(.dialog.inline),
  .module-page :global(.mk-dialog.inline),
  .module-page :global(.mp) {
    border-radius: 0 !important;
    border: 0 !important;
    box-shadow: none !important;
  }
  .center {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 0;
    background: var(--panel);
  }
  .split-rows {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 0;
  }
  .split-rows > :global(.resp) {
    flex: 1;
    min-height: 0;
  }
  .split-cols {
    flex: 1;
    min-height: 0;
    display: flex;
    gap: 0;
  }
  .col-req {
    flex-shrink: 0;
    min-width: 0;
    min-height: 0;
    display: flex;
  }
  .col-req :global(.req) {
    height: 100%;
    flex: 1;
    min-height: 0;
    min-width: 0;
  }
  .col-req :global(.tab-body) {
    height: auto;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .col-req :global(.tab-body.body-mode) {
    overflow: hidden;
  }
  .col-resp {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
  }
  .col-resp :global(.resp) {
    flex: 1;
    min-width: 0;
  }
  .single-pane {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px;
  }
  .single-pane :global(.req),
  .single-pane :global(.resp) {
    flex: 1;
    min-height: 0;
  }
  .single-pane :global(.tab-body) {
    height: auto;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .single-pane :global(.tab-body.body-mode) {
    overflow: hidden;
  }
  .pane-switch {
    align-self: flex-start;
    flex-shrink: 0;
  }
  .pane-switch :global(button) {
    height: 26px;
    padding: 0 12px;
    font-size: var(--text-sm);
  }
  .ps-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--ok);
    box-shadow: 0 0 6px var(--ok);
  }
  .splitter-h {
    position: relative;
    flex-shrink: 0;
    height: 5px;
    cursor: row-resize;
    z-index: 12;
    border-top: 1px solid var(--border);
    background: var(--panel);
    transition: background 0.12s, border-color 0.12s;
  }
  .splitter-h:hover,
  .splitter-h.active {
    background: rgba(var(--accent-rgb), 0.18);
    border-top-color: var(--accent);
  }
  .splitter-v {
    position: relative;
    flex-shrink: 0;
    width: 5px;
    cursor: col-resize;
    z-index: 12;
    border-left: 1px solid var(--border);
    background: var(--panel);
    transition: background 0.12s, border-color 0.12s;
  }
  .splitter-v:hover,
  .splitter-v.active {
    background: rgba(var(--accent-rgb), 0.18);
    border-left-color: var(--accent);
  }
  .right-holder {
    position: relative;
    display: flex;
    flex-shrink: 0;
    min-height: 0;
  }
  .splitter-r {
    position: absolute;
    left: -4px;
    top: 0;
    bottom: 0;
    width: 8px;
    cursor: col-resize;
    z-index: 15;
  }
  .splitter-r::after {
    content: "";
    position: absolute;
    left: 3px;
    top: 0;
    bottom: 0;
    width: 2px;
    background: transparent;
    transition: background 0.12s;
  }
  .splitter-r:hover::after,
  .splitter-r.active::after {
    background: var(--accent);
  }
  .no-iface {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    padding: 30px;
    text-align: center;
  }
  .no-iface h2 {
    margin: 6px 0 0;
    font-size: calc(17px * var(--font-scale));
    font-weight: 600;
    letter-spacing: 0.01em;
  }
  .no-iface p {
    max-width: 430px;
    margin: 0 0 8px;
    font-size: calc(12.5px * var(--font-scale));
    line-height: 1.7;
    color: var(--text-dim);
  }
  .no-iface code {
    font-family: var(--mono);
    font-size: calc(11.5px * var(--font-scale));
    padding: 1px 5px;
    border-radius: 5px;
    background: rgba(var(--tint), 0.08);
  }
  .no-iface-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .no-iface-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 58px;
    height: 58px;
    border-radius: 18px;
    color: var(--accent-ink);
    background: var(--grad-soft);
    border: 1px solid rgba(var(--tint), 0.1);
    box-shadow: 0 10px 34px rgba(70, 80, 200, 0.3);
  }
  .statusbar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 0;
    height: 25px;
    padding: 0 10px;
    font-size: var(--text-xs);
    color: var(--text-faint);
    background: var(--panel);
    border-top: 1px solid var(--border);
    white-space: nowrap;
    overflow: hidden;
  }
  .mono-hint {
    font-family: var(--mono);
    font-size: var(--text-2xs);
  }
  .sb-item {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 0 9px;
    border-right: 1px solid var(--divider);
  }
  .sb-item:first-child {
    padding-left: 2px;
  }
  .sb-item:nth-last-child(2) {
    border-right: 0;
  }
  .sb-item :global(kbd) {
    height: 15px;
    min-width: 15px;
    padding: 0 4px;
    font-size: 9.5px;
  }
  .led {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--ok);
  }
  .sb-grow {
    flex: 1;
  }
  .brand-foot {
    padding-right: 2px;
    border-right: 0;
    color: var(--text-dim);
    letter-spacing: var(--tracking-wide);
  }
  .splash {
    position: relative;
    z-index: 1;
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
  }
  .splash-logo {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 62px;
    height: 62px;
    border-radius: 20px;
    color: var(--ink-1);
    background: var(--grad-soft);
    border: 1px solid rgba(var(--tint), 0.14);
    box-shadow: 0 16px 50px rgba(80, 90, 220, 0.4);
    animation: breathe 1.8s ease-in-out infinite;
  }
  .splash-name {
    font-size: calc(20px * var(--font-scale));
    font-weight: 700;
    letter-spacing: 0.04em;
  }
  .splash-sub {
    font-size: calc(12px * var(--font-scale));
    color: var(--text-faint);
  }
  @keyframes breathe {
    50% { transform: scale(1.06); }
  }
  .toasts {
    position: fixed;
    right: 22px;
    bottom: 42px;
    z-index: 80;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 8px;
    pointer-events: none;
  }
  .toast {
    display: flex;
    align-items: center;
    gap: 10px;
    max-width: 460px;
    padding: 9px 14px 9px 10px;
    border-radius: var(--r-lg);
    font-size: var(--text-sm);
    line-height: var(--lh-base);
    color: var(--text);
  }
  .toast-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    flex-shrink: 0;
    border-radius: var(--r-full);
    background: rgba(52, 211, 153, 0.16);
    color: var(--ok);
  }
  .toast.err {
    border-color: rgba(251, 113, 133, 0.4);
  }
  .toast.err .toast-icon {
    background: rgba(251, 113, 133, 0.16);
    color: var(--danger);
  }
  .toast-text {
    min-width: 0;
    overflow-wrap: anywhere;
  }
</style>
