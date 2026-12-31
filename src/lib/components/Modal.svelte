<script lang="ts">
  import type { Snippet } from "svelte";
  import { fade, scale } from "svelte/transition";
  import { cubicIn, cubicOut } from "svelte/easing";
  import Icon from "./Icon.svelte";

  interface Props {
    title: string;
    width?: number;
    onclose: () => void;
    children: Snippet;
    footer?: Snippet;
    /** 作为模块页内联渲染（无遮罩、撑满容器、Esc 不关闭）。 */
    inline?: boolean;
  }
  let { title, width = 640, onclose, children, footer, inline = false }: Props = $props();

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
    class={["dialog", "glass-strong", { inline }]}
    style={inline ? undefined : `width: ${width}px`}
    role="dialog"
    aria-modal={!inline}
    aria-label={title}
    in:scale={{ duration: 200, start: 0.965, opacity: 0, easing: cubicOut }}
    out:scale={{ duration: 140, start: 0.97, opacity: 0, easing: cubicIn }}
  >
    <header>
      <div class="title">
        <h3>{title}</h3>
      </div>
      {#if !inline}
        <button type="button" class="icon-btn sm" onclick={onclose} aria-label="关闭" title="关闭（Esc）">
          <Icon name="close" size={15} />
        </button>
      {/if}
    </header>
    <div class="body">{@render children()}</div>
    {#if footer}<footer>{@render footer()}</footer>{/if}
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    /* 低于 --z-popover（60）：Select 下拉 portal 到 body，需显示在弹层之上 */
    z-index: calc(var(--z-popover) - 1);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 28px;
    background: rgba(3, 6, 14, 0.62);
    /* 不在遮罩上使用 backdrop-filter：父级滤镜会让子弹层的毛玻璃失效，弹层内容会被背景透出 */
  }
  :global([data-theme="light"]) .backdrop {
    background: rgba(15, 23, 52, 0.3);
  }
  .dialog {
    position: relative;
    max-width: calc(100vw - 56px);
    max-height: calc(100vh - 56px);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    border-radius: var(--r-xl);
    box-shadow: var(--shadow-pop);
  }
  /* 模块页内联模式：撑满工作区，无遮罩与阴影 */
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
  .dialog.inline {
    width: 100%;
    height: 100%;
    max-width: none;
    max-height: none;
    border-radius: var(--radius);
    box-shadow: none;
  }
  header {
    position: relative;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-6);
    padding: var(--sp-7) var(--sp-7) var(--sp-6) var(--sp-8);
    border-bottom: 1px solid var(--border);
  }
  header::before {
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
    min-width: 0;
  }
  h3 {
    margin: 0;
    font-size: var(--text-lg);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-tight);
    line-height: var(--lh-tight);
    color: var(--text-strong);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: var(--sp-7) var(--sp-8);
  }
  footer {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--sp-4);
    padding: var(--sp-6) var(--sp-8);
    border-top: 1px solid var(--border);
    background: rgba(var(--tint), 0.028);
  }

  /* ---------- workbench refinement overrides ---------- */
  .dialog {
    border-radius: var(--r-lg);
  }
  header {
    padding: 13px 16px;
  }
  header::before {
    display: none;
  }
  h3 {
    font-size: var(--text-lg);
    font-weight: var(--weight-semibold);
  }
  .body {
    padding: 14px 18px;
  }
  footer {
    padding: 11px 18px;
    background: var(--panel-inset);
  }
</style>
