<script lang="ts">
  import { onMount } from "svelte";
  import { app } from "../store.svelte";
  import { SHORTCUT_DEFS, comboFromEvent, comboDisplay } from "../shortcuts";
  import Icon from "./Icon.svelte";

  let recording = $state<string | null>(null);
  let conflictHint = $state("");

  function startRecord(id: string) {
    recording = id;
    conflictHint = "";
  }

  function onCapture(e: KeyboardEvent) {
    if (!recording) return;
    // 录制期间截获所有按键，避免触发已有全局快捷键
    e.preventDefault();
    e.stopImmediatePropagation();
    if (e.key === "Escape" && !e.ctrlKey && !e.altKey && !e.metaKey) {
      recording = null;
      return;
    }
    if ((e.key === "Backspace" || e.key === "Delete") && !e.ctrlKey && !e.altKey && !e.metaKey) {
      app.setShortcut(recording, "");
      app.toast("已清除该快捷键", "ok");
      recording = null;
      return;
    }
    const combo = comboFromEvent(e);
    if (!combo) return; // 仅按了修饰键：继续等待
    const current = recording;
    const prevOwner = SHORTCUT_DEFS.find((d) => d.id !== current && app.shortcuts[d.id] === combo);
    app.setShortcut(current, combo);
    conflictHint = prevOwner ? `「${combo}」原先绑定在「${prevOwner.label}」，已自动交换` : "";
    app.toast("快捷键已更新：" + combo, "ok");
    recording = null;
  }

  onMount(() => {
    window.addEventListener("keydown", onCapture, true);
    return () => window.removeEventListener("keydown", onCapture, true);
  });
</script>

<div class="sc-wrap">
  <div class="note-card">
    <Icon name="info" size={14} />
    <span>
      点击「录制」后直接按下新的组合键（需包含 Ctrl / Alt / Meta，功能键 F1–F12 除外）；按 <code>Esc</code> 取消，按 <code>Backspace</code> 清除。
      修改立即生效并保存在本机；若与其它动作冲突会自动交换。状态栏会实时显示当前绑定。
    </span>
  </div>

  {#if conflictHint}
    <div class="conflict"><Icon name="info" size={13} /> <span>{conflictHint}</span></div>
  {/if}

  <div class="group">
    <div class="section-title"><Icon name="zap" size={13} /> 全局快捷键</div>
    {#each SHORTCUT_DEFS as def (def.id)}
      <div class="sc-row">
        <div class="sc-meta">
          <span class="sc-label">{def.label}</span>
          <span class="sc-hint">{def.hint}</span>
        </div>
        <button
          type="button"
          class={["sc-combo", { recording: recording === def.id, empty: !app.shortcuts[def.id] }]}
          onclick={() => startRecord(def.id)}
          title="点击后按下新快捷键；Backspace 清除"
          aria-label={`修改「${def.label}」快捷键`}
        >
          {#if recording === def.id}
            <span class="rec-dot"></span> 请按新组合键…
          {:else}
            {comboDisplay(app.shortcutFor(def.id))}
          {/if}
        </button>
        <button
          type="button"
          class="icon-btn sm"
          onclick={() => {
            recording = null;
            conflictHint = "";
            app.resetShortcut(def.id);
          }}
          disabled={app.shortcutFor(def.id) === def.defaultKey}
          title={`恢复默认（${def.defaultKey}）`}
          aria-label={`恢复「${def.label}」默认快捷键`}
        >
          <Icon name="refresh" size={12} />
        </button>
      </div>
    {/each}
  </div>

  <div class="sc-foot">
    <span class="hint">当前共 {SHORTCUT_DEFS.length} 个可自定义动作；其余界面提示（如按钮上的快捷键角标）不随修改变化。</span>
    <button
      type="button"
      class="btn btn-ghost btn-sm"
      onclick={() => {
        recording = null;
        conflictHint = "";
        app.resetAllShortcuts();
        app.toast("已恢复全部默认快捷键", "ok");
      }}
    >
      <Icon name="refresh" size={12} /> 全部恢复默认
    </button>
  </div>
</div>

<style>
  .sc-wrap {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .note-card {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    padding: 8px 10px;
    border-radius: var(--r-lg);
    border: 1px solid rgba(var(--accent-rgb), 0.2);
    background: var(--accent-soft);
    color: var(--text-dim);
    font-size: var(--text-xs);
    line-height: var(--lh-base);
  }
  .note-card > :global(svg) {
    flex-shrink: 0;
    margin-top: 2px;
    color: var(--accent-ink);
  }
  .note-card code {
    font-family: var(--mono);
    font-size: var(--text-2xs);
    padding: 1px 4px;
    border-radius: var(--r-xs);
    background: var(--surface-2);
    border: 1px solid var(--border);
  }
  .conflict {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    border-radius: var(--r-md);
    border: 1px solid rgba(251, 191, 36, 0.3);
    background: rgba(251, 191, 36, 0.08);
    color: var(--warn, var(--warning));
    font-size: var(--text-xs);
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
    background: var(--surface-1);
  }
  .section-title {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    margin-bottom: 2px;
  }
  .sc-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 0;
    border-top: 1px solid var(--divider);
  }
  .sc-row:first-of-type {
    border-top: none;
  }
  .sc-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .sc-label {
    font-size: var(--text-sm);
    color: var(--text);
  }
  .sc-hint {
    font-size: var(--text-2xs);
    color: var(--text-faint);
  }
  .sc-combo {
    min-width: 128px;
    height: 28px;
    padding: 0 10px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-2);
    color: var(--text);
    font-family: var(--mono);
    font-size: var(--text-xs);
    cursor: pointer;
    white-space: nowrap;
    transition:
      border-color var(--dur-1) var(--ease),
      background var(--dur-1) var(--ease);
  }
  .sc-combo:hover {
    border-color: var(--accent-border);
  }
  .sc-combo.empty {
    color: var(--text-faint);
  }
  .sc-combo.recording {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent-ink);
  }
  .rec-dot {
    display: inline-block;
    width: 6px;
    height: 6px;
    margin-right: 4px;
    border-radius: 50%;
    background: var(--danger);
    vertical-align: middle;
    animation: rec-blink 1s steps(2, start) infinite;
  }
  @keyframes rec-blink {
    to {
      opacity: 0.25;
    }
  }
  .sc-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }
  .hint {
    margin: 0;
    font-size: var(--text-xs);
    color: var(--text-faint);
    line-height: var(--lh-loose);
  }
</style>
