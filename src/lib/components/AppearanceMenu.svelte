<script lang="ts">
  import { onDestroy } from "svelte";
  import { app, type AccentName } from "../store.svelte";
  import Icon from "./Icon.svelte";

  let open = $state(false);
  let closing = $state(false);
  let rootEl = $state<HTMLDivElement | null>(null);
  let closeTimer: number | null = null;

  const ACCENTS: Array<{ id: AccentName; label: string; color: string }> = [
    { id: "iris", label: "鸢尾蓝", color: "#5b6cff" },
    { id: "cyan", label: "青蓝", color: "#109db8" },
    { id: "emerald", label: "翡翠绿", color: "#0ea472" },
    { id: "amber", label: "琥珀金", color: "#d97706" },
    { id: "rose", label: "玫瑰粉", color: "#e14b8b" },
  ];
  const currentAccent = $derived(ACCENTS.find((a) => a.id === app.accent) ?? null);

  onDestroy(() => {
    if (closeTimer !== null) window.clearTimeout(closeTimer);
  });

  function show() {
    if (closeTimer !== null) {
      window.clearTimeout(closeTimer);
      closeTimer = null;
    }
    closing = false;
    open = true;
  }

  function hide() {
    if (!open || closing) return;
    closing = true;
    closeTimer = window.setTimeout(() => {
      closeTimer = null;
      open = false;
      closing = false;
    }, 130);
  }

  function toggle() {
    if (open && !closing) hide();
    else show();
  }

  $effect(() => {
    if (!open) return;
    const onPointer = (e: PointerEvent) => {
      if (rootEl && e.target instanceof Node && rootEl.contains(e.target)) return;
      hide();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") hide();
    };
    window.addEventListener("pointerdown", onPointer, true);
    window.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("pointerdown", onPointer, true);
      window.removeEventListener("keydown", onKey, true);
    };
  });
</script>

<div class="appearance" bind:this={rootEl}>
  <button
    type="button"
    class={["icon-btn", { active: open && !closing }]}
    onclick={toggle}
    title="外观设置（主题 / 主题色 / 字号）"
    aria-label="外观设置"
    aria-expanded={open}
    aria-haspopup="dialog"
  >
    <Icon name="palette" />
  </button>
  {#if open}
    <div class={["pop", "ui-pop", { closing }]} role="dialog" aria-label="外观设置">
      <div class="sec">
        <div class="section-title">主题</div>
        <div class="segmented seg" role="group" aria-label="主题">
          <button
            type="button"
            class={["seg-btn", { active: app.theme === "system" }]}
            aria-pressed={app.theme === "system"}
            onclick={() => app.setTheme("system")}
          >
            <Icon name="monitor" size={13} /> 系统
          </button>
          <button
            type="button"
            class={["seg-btn", { active: app.theme === "light" }]}
            aria-pressed={app.theme === "light"}
            onclick={() => app.setTheme("light")}
          >
            <Icon name="sun" size={13} /> 亮色
          </button>
          <button
            type="button"
            class={["seg-btn", { active: app.theme === "dark" }]}
            aria-pressed={app.theme === "dark"}
            onclick={() => app.setTheme("dark")}
          >
            <Icon name="moon" size={13} /> 暗色
          </button>
        </div>
      </div>

      <div class="sec">
        <div class="section-title">
          主题色
          {#if currentAccent}<span class="sec-val">{currentAccent.label}</span>{/if}
        </div>
        <div class="swatches" role="group" aria-label="主题色">
          {#each ACCENTS as a (a.id)}
            <button
              type="button"
              class={["swatch", { active: app.accent === a.id }]}
              style="--sw: {a.color}"
              onclick={() => app.setAccent(a.id)}
              title={a.label}
              aria-label={a.label}
              aria-pressed={app.accent === a.id}
            >
              {#if app.accent === a.id}<Icon name="check" size={12} stroke={2.4} />{/if}
            </button>
          {/each}
        </div>
      </div>

      <div class="sec">
        <div class="section-title">字号</div>
        <div class="segmented seg" role="group" aria-label="字号">
          <button
            type="button"
            class={["seg-btn", { active: app.fontSize === "sm" }]}
            aria-pressed={app.fontSize === "sm"}
            onclick={() => app.setFontSize("sm")}
          >
            小
          </button>
          <button
            type="button"
            class={["seg-btn", { active: app.fontSize === "md" }]}
            aria-pressed={app.fontSize === "md"}
            onclick={() => app.setFontSize("md")}
          >
            标准
          </button>
          <button
            type="button"
            class={["seg-btn", { active: app.fontSize === "lg" }]}
            aria-pressed={app.fontSize === "lg"}
            onclick={() => app.setFontSize("lg")}
          >
            大
          </button>
        </div>
      </div>

      <p class="hint tip">
        <Icon name="info" size={12} />
        <span>外观仅保存在本机浏览器存储，离线可用。</span>
      </p>
    </div>
  {/if}
</div>

<style>
  .appearance {
    position: relative;
    display: inline-flex;
  }
  .pop {
    position: absolute;
    top: calc(100% + 10px);
    right: 0;
    z-index: var(--z-popover);
    width: 284px;
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    transform-origin: top right;
    animation: popIn var(--dur-3) var(--ease-out);
  }
  .pop.closing {
    animation: popOut var(--dur-2) var(--ease-in) forwards;
    pointer-events: none;
  }
  @keyframes popIn {
    from {
      opacity: 0;
      transform: translateY(-6px) scale(0.97);
    }
  }
  @keyframes popOut {
    to {
      opacity: 0;
      transform: translateY(-4px) scale(0.98);
    }
  }

  .sec {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .section-title {
    justify-content: flex-start;
    width: 100%;
  }
  .sec-val {
    margin-left: auto;
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    letter-spacing: 0;
    color: var(--text-dim);
  }

  .seg {
    display: flex;
    width: 100%;
    padding: 3px;
    border-radius: var(--r-md);
  }
  .seg > button {
    flex: 1;
    min-width: 0;
    justify-content: center;
    height: 26px;
    padding: 0 6px;
  }

  .swatches {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 2px 4px;
  }
  .swatch {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 26px;
    height: 26px;
    padding: 0;
    flex-shrink: 0;
    border: 0;
    border-radius: 50%;
    background: var(--sw);
    color: rgba(8, 12, 26, 0.85);
    cursor: pointer;
    box-shadow:
      inset 0 0 0 1px rgba(255, 255, 255, 0.26),
      inset 0 1px 0 rgba(255, 255, 255, 0.4),
      var(--shadow-xs);
    transition: transform var(--dur-2) var(--ease-spring), box-shadow var(--dur-2) var(--ease);
  }
  .swatch::after {
    content: "";
    position: absolute;
    inset: -4px;
    border-radius: 50%;
    border: 2px solid var(--sw);
    opacity: 0;
    transform: scale(0.78);
    pointer-events: none;
    transition: opacity var(--dur-2) var(--ease), transform var(--dur-2) var(--ease-spring);
  }
  .swatch:hover {
    transform: translateY(-1px) scale(1.06);
  }
  .swatch:active {
    transform: scale(0.94);
  }
  .swatch.active {
    box-shadow:
      inset 0 0 0 1px rgba(255, 255, 255, 0.3),
      inset 0 1px 0 rgba(255, 255, 255, 0.46),
      0 2px 8px rgba(0, 0, 0, 0.24);
  }
  .swatch.active::after {
    opacity: 1;
    transform: scale(1);
  }
  .swatch:focus-visible {
    outline: 2px solid rgba(var(--accent-rgb), 0.55);
    outline-offset: 4px;
  }

  .tip {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    margin: 0;
    padding-top: 10px;
    border-top: 1px solid var(--divider);
    font-size: var(--text-2xs);
    line-height: var(--lh-base);
    color: var(--text-faint);
  }
  .tip :global(svg) {
    flex-shrink: 0;
    margin-top: 1px;
  }
</style>
