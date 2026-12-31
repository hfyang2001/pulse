<script lang="ts">
  import { untrack } from "svelte";
  import { fade, scale } from "svelte/transition";
  import { cubicIn, cubicOut } from "svelte/easing";
  import { app } from "../store.svelte";
  import Icon from "./Icon.svelte";
  import TestCaseEditor from "./TestCaseEditor.svelte";
  import ScenarioPanel from "./ScenarioPanel.svelte";
  import TestPlanPanel from "./TestPlanPanel.svelte";
  import DatasetPanel from "./DatasetPanel.svelte";
  import SchedulePanel from "./SchedulePanel.svelte";
  import ScriptLibraryPanel from "./ScriptLibraryPanel.svelte";
  import TestReportsPanel from "./TestReportsPanel.svelte";

  type TabKey = "cases" | "scenarios" | "plan" | "datasets" | "schedules" | "scripts" | "reports";

  interface Props {
    onclose: () => void;
    initialTab?: TabKey;
    /** 作为「测试」模块页内联渲染（无遮罩、撑满容器、Esc 不关闭）。 */
    inline?: boolean;
  }
  let { onclose, initialTab = "cases", inline = false }: Props = $props();

  const startTab = untrack(() => initialTab);
  let tab = $state<TabKey>(startTab);
  let visited = $state<Record<TabKey, boolean>>({
    cases: startTab === "cases",
    scenarios: startTab === "scenarios",
    plan: startTab === "plan",
    datasets: startTab === "datasets",
    schedules: startTab === "schedules",
    scripts: startTab === "scripts",
    reports: startTab === "reports",
  });

  const TABS: Array<{ id: TabKey; label: string; icon: string; hint: string }> = [
    { id: "cases", label: "用例", icon: "check", hint: "编写与调试用例" },
    { id: "scenarios", label: "场景", icon: "route", hint: "多步骤编排与变量传递" },
    { id: "plan", label: "计划", icon: "play", hint: "批量执行接口与用例" },
    { id: "datasets", label: "数据", icon: "database", hint: "数据驱动的测试数据集" },
    { id: "schedules", label: "定时", icon: "timer", hint: "定时运行与 CI 接入" },
    { id: "scripts", label: "脚本库", icon: "code", hint: "公共脚本与工具函数" },
    { id: "reports", label: "报告", icon: "doc", hint: "查看历史执行结果" },
  ];

  function selectTab(t: TabKey) {
    tab = t;
    visited[t] = true;
  }

  let lastFocusTs = 0;
  $effect(() => {
    const f = app.caseFocus;
    if (f && f.ts !== lastFocusTs) {
      lastFocusTs = f.ts;
      selectTab("cases");
    }
  });

  function onKey(e: KeyboardEvent) {
    if (inline) return;
    if (e.key === "Escape") {
      e.stopPropagation();
      onclose();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div
  class={["backdrop", { inline }]}
  role="presentation"
  transition:fade={{ duration: 160, easing: cubicOut }}
  onclick={(e) => {
    if (!inline && e.target === e.currentTarget) onclose();
  }}
>
  <div
    class={["tc-dialog", "glass-strong", { inline }]}
    role="dialog"
    aria-modal={!inline}
    aria-label="测试中心"
    in:scale={{ duration: 220, start: 0.97, opacity: 0, easing: cubicOut }}
    out:scale={{ duration: 140, start: 0.98, opacity: 0, easing: cubicIn }}
  >
    <header class="tc-head">
      <div class="title">
        <div class="title-text">
          <h3>测试中心</h3>
        </div>
      </div>
      <div class="tabs" role="tablist" aria-label="测试中心页签">
        {#each TABS as t (t.id)}
          <button
            type="button"
            class={["tab", { active: tab === t.id }]}
            role="tab"
            aria-selected={tab === t.id}
            title={t.hint}
            onclick={() => selectTab(t.id)}
          >
            <span class="tab-ico"><Icon name={t.icon} size={12} /></span>
            <span class="tab-label">{t.label}</span>
          </button>
        {/each}
      </div>
      {#if !inline}
        <button type="button" class="icon-btn close-btn" onclick={onclose} aria-label="关闭测试中心" title="关闭（Esc）">
          <Icon name="close" size={15} />
        </button>
      {/if}
    </header>
    <div class="tc-body">
      {#if visited.cases}
        <div class={["pane", { hidden: tab !== "cases" }]}>
          <TestCaseEditor />
        </div>
      {/if}
      {#if visited.plan}
        <div class={["pane", { hidden: tab !== "plan" }]}>
          <TestPlanPanel />
        </div>
      {/if}
      {#if visited.scenarios}
        <div class={["pane", { hidden: tab !== "scenarios" }]}>
          <ScenarioPanel />
        </div>
      {/if}
      {#if visited.datasets}
        <div class={["pane", { hidden: tab !== "datasets" }]}>
          <DatasetPanel />
        </div>
      {/if}
      {#if visited.schedules}
        <div class={["pane", { hidden: tab !== "schedules" }]}>
          <SchedulePanel />
        </div>
      {/if}
      {#if visited.scripts}
        <div class={["pane", { hidden: tab !== "scripts" }]}>
          <ScriptLibraryPanel />
        </div>
      {/if}
      {#if visited.reports}
        <div class={["pane", { hidden: tab !== "reports" }]}>
          <TestReportsPanel />
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: var(--z-modal);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
    background: rgba(3, 6, 14, 0.62);
    /* 不在遮罩上使用 backdrop-filter：父级滤镜会让子弹层的毛玻璃失效，弹层内容会被背景透出 */
  }
  :global([data-theme="light"]) .backdrop {
    background: rgba(15, 23, 52, 0.32);
  }
  .tc-dialog {
    position: relative;
    width: min(1120px, 94vw);
    height: 86vh;
    max-height: calc(100vh - 48px);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    border-radius: var(--r-xl);
    box-shadow: var(--shadow-pop);
  }
  /* 模块页内联模式 */
  .backdrop.inline {
    position: relative;
    inset: auto;
    z-index: auto;
    display: block;
    height: 100%;
    min-height: 0;
    padding: 0;
    background: none;
  }
  .tc-dialog.inline {
    width: 100%;
    height: 100%;
    max-height: none;
    border-radius: var(--radius);
    box-shadow: none;
  }
  .tc-head {
    position: relative;
    display: flex;
    align-items: stretch;
    gap: var(--sp-6);
    flex-shrink: 0;
    height: 56px;
    padding: 0 var(--sp-5) 0 var(--sp-7);
    border-bottom: 1px solid var(--border);
  }
  .tc-head::before {
    content: "";
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 1px;
    background: linear-gradient(
      90deg,
      transparent 4%,
      rgba(var(--accent-rgb), 0.7) 34%,
      rgba(34, 211, 238, 0.55) 68%,
      transparent 96%
    );
    opacity: 0.85;
    pointer-events: none;
  }
  .title {
    display: flex;
    align-items: center;
    gap: var(--sp-5);
    flex-shrink: 0;
    min-width: 0;
  }
  .title-text {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  h3 {
    margin: 0;
    font-size: var(--text-lg);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-tight);
    line-height: var(--lh-tight);
    color: var(--text-strong);
    white-space: nowrap;
  }
  .tabs {
    display: flex;
    align-items: stretch;
    gap: var(--sp-1);
    margin-left: var(--sp-4);
    min-width: 0;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .tabs::-webkit-scrollbar {
    display: none;
  }
  .tab {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: var(--sp-3);
    height: 100%;
    padding: 0 var(--sp-5);
    border: 0;
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-base);
    font-weight: var(--weight-medium);
    white-space: nowrap;
    cursor: pointer;
    transition:
      color var(--dur-2) var(--ease),
      background var(--dur-2) var(--ease);
  }
  .tab:hover {
    color: var(--text);
    background: var(--hover);
  }
  .tab:active {
    background: var(--active);
  }
  .tab::after {
    content: "";
    position: absolute;
    left: var(--sp-5);
    right: var(--sp-5);
    bottom: -1px;
    height: 2px;
    border-radius: var(--r-full);
    background: var(--grad-line);
    box-shadow: 0 0 12px rgba(var(--accent-rgb), 0.7);
    transform: scaleX(0);
    opacity: 0;
    transition:
      transform var(--dur-3) var(--ease-out),
      opacity var(--dur-2) var(--ease);
  }
  .tab.active {
    color: var(--text-strong);
    font-weight: var(--weight-semibold);
  }
  .tab.active::after {
    transform: scaleX(1);
    opacity: 1;
  }
  .tab-ico {
    display: inline-flex;
    color: var(--text-faint);
    transition:
      color var(--dur-2) var(--ease),
      transform var(--dur-2) var(--ease-spring);
  }
  .tab:hover .tab-ico {
    color: var(--text-dim);
  }
  .tab.active .tab-ico {
    color: var(--accent-ink);
    transform: translateY(-1px);
  }
  .tab-label {
    line-height: 1;
  }
  .close-btn {
    margin-left: auto;
    align-self: center;
  }
  .tc-body {
    flex: 1;
    min-height: 0;
    overflow: hidden;
    padding: var(--sp-6) var(--sp-7) var(--sp-7);
  }
  .pane {
    height: 100%;
    min-height: 0;
    overflow: hidden;
  }
  .pane.hidden {
    display: none;
  }

  /* ---------- workbench refinement overrides ---------- */
  .tc-dialog {
    border-radius: var(--r-lg);
  }
  .tc-head {
    align-items: center;
    height: 44px;
    padding: 0 12px 0 16px;
    gap: 12px;
    overflow: hidden;
  }
  .tc-head::before {
    display: none;
  }
  .title {
    flex-shrink: 0;
  }
  h3 {
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
  }
  .tabs {
    flex: 1;
    min-width: 0;
    align-self: stretch;
    margin-left: 4px;
    gap: 0;
  }
  .tab {
    padding: 0 10px;
    gap: 5px;
    font-size: var(--text-sm);
  }
  .tab::after {
    left: 9px;
    right: 9px;
    height: 2px;
    border-radius: 0;
    background: var(--accent);
    box-shadow: none;
    transform: none;
  }
  .tab.active {
    color: var(--accent-ink);
  }
  .tab.active .tab-ico {
    color: var(--accent-ink);
    transform: none;
  }
  .close-btn {
    flex-shrink: 0;
  }
  .tc-body {
    min-width: 0;
    padding: 12px 14px 14px;
  }
  .pane {
    width: 100%;
    min-width: 0;
  }
  @media (max-width: 1100px) {
    .tab {
      padding: 0 8px;
      gap: 0;
    }
    .tab-ico {
      display: none;
    }
  }
</style>
