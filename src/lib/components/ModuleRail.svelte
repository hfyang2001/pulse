<script lang="ts">
  import { app, type ModuleId } from "../store.svelte";
  import Icon from "./Icon.svelte";

  const ITEMS: Array<{ id: ModuleId; label: string; icon: string; hint: string }> = [
    { id: "overview", label: "概览", icon: "grid", hint: "项目概览与快捷入口" },
    { id: "api", label: "接口", icon: "folder", hint: "接口管理与调试" },
    { id: "realtime", label: "实时", icon: "zap", hint: "SSE / WebSocket 实时调试" },
    { id: "test", label: "测试", icon: "flask", hint: "用例 / 测试计划 / 报告" },
    { id: "selftest", label: "自测报告", icon: "clipboardCheck", hint: "提测自测报告：分类 / 优先级 / 步骤预期与实际结果 / 截图与 HTML 导出" },
    { id: "mock", label: "Mock", icon: "server", hint: "本地 Mock 服务" },
    { id: "models", label: "模型", icon: "database", hint: "数据模型与公共响应" },
    { id: "tools", label: "工具", icon: "wrench", hint: "实用工具：JSON 容错修复格式化 / XML 转换 / MyBatis 日志解析" },
  ];
  const SETTINGS: { id: ModuleId; label: string; icon: string; hint: string } = {
    id: "settings",
    label: "设置",
    icon: "sliders",
    hint: "请求 / 网络与代理 / 数据与备份",
  };
</script>

{#snippet navBtn(it: { id: ModuleId; label: string; icon: string; hint: string })}
  <button
    type="button"
    class={["rail-btn", { active: app.module === it.id }]}
    onclick={() => app.setModule(it.id)}
    title={it.hint}
    aria-label={it.label}
    aria-current={app.module === it.id ? "page" : undefined}
  >
    <span class="rail-ico"><Icon name={it.icon} size={18} /></span>
    <span class="rail-label">{it.label}</span>
  </button>
{/snippet}

<nav class="rail" aria-label="模块导航">
  <button
    type="button"
    class="brand-mark"
    onclick={() => app.setModule("overview")}
    title="Pulse · 返回概览"
    aria-label="Pulse 概览"
  >
    <svg viewBox="0 0 24 24" width="21" height="21" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <path d="M2.5 12.5h4l3-7 4.5 14 3-8 2 3h2.5" />
    </svg>
  </button>
  <div class="rail-sep" aria-hidden="true"></div>
  {#each ITEMS as it (it.id)}
    {@render navBtn(it)}
  {/each}
  <div class="rail-grow"></div>
  {@render navBtn(SETTINGS)}
</nav>

<style>
  .rail {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
    width: 62px;
    padding: 10px 6px 8px;
    background: var(--panel);
    border-right: 1px solid var(--border);
    border-radius: 0;
  }
  .brand-mark {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 34px;
    height: 34px;
    margin-bottom: 4px;
    padding: 0;
    border: 0;
    border-radius: 8px;
    background: var(--accent);
    color: var(--accent-contrast);
    cursor: pointer;
    transition: background var(--dur-1) var(--ease), transform var(--dur-1) var(--ease);
  }
  .brand-mark:hover {
    background: var(--accent-hover);
  }
  .brand-mark:active {
    transform: scale(0.95);
  }
  .rail-sep {
    width: 26px;
    height: 1px;
    margin-bottom: 5px;
    background: var(--border);
  }
  .rail-grow {
    flex: 1;
    min-height: 8px;
  }
  .rail-btn {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 3px;
    width: 100%;
    height: 48px;
    padding: 0;
    border: 0;
    border-radius: var(--r-md);
    background: transparent;
    color: var(--text-faint);
    cursor: pointer;
    transition: background var(--dur-1) var(--ease), color var(--dur-1) var(--ease);
  }
  .rail-btn::before {
    content: "";
    position: absolute;
    left: -6px;
    top: 11px;
    bottom: 11px;
    width: 2.5px;
    border-radius: 0 2px 2px 0;
    background: var(--accent);
    opacity: 0;
    transition: opacity var(--dur-1) var(--ease);
  }
  .rail-btn:hover {
    background: var(--hover);
    color: var(--text);
  }
  .rail-btn.active {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }
  .rail-btn.active::before {
    opacity: 1;
  }
  .rail-ico {
    display: inline-flex;
  }
  .rail-label {
    font-size: 10.5px;
    white-space: nowrap;
    font-weight: var(--weight-medium);
    letter-spacing: 0.02em;
    line-height: 1;
  }
  .rail-btn.active .rail-label {
    font-weight: var(--weight-semibold);
  }
</style>
