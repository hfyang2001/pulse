<script lang="ts" module>
  export interface MenuItem {
    label: string;
    icon?: string;
    danger?: boolean;
    disabled?: boolean;
    /** 右侧快捷键 / 操作提示，例如 Enter、Ctrl+W */
    shortcut?: string;
    /** 相邻项分组名变化时自动绘制分隔线 */
    group?: string;
    children?: MenuItem[];
    action?: () => void | Promise<void>;
  }
</script>

<script lang="ts">
  import { onDestroy } from "svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    x: number;
    y: number;
    items: MenuItem[];
    onclose: () => void;
  }
  let { x, y, items, onclose }: Props = $props();

  let el = $state<HTMLDivElement | null>(null);
  let pos = $state<{ left: number; top: number } | null>(null);
  let expanded = $state<number | null>(null);
  let closing = $state(false);
  let closeTimer: number | null = null;

  $effect(() => {
    void expanded;
    void items;
    const node = el;
    if (!node) return;
    const r = node.getBoundingClientRect();
    pos = {
      left: Math.max(8, Math.min(x, window.innerWidth - r.width - 8)),
      top: Math.max(8, Math.min(y, window.innerHeight - r.height - 8)),
    };
  });

  $effect(() => {
    const onPointer = (e: PointerEvent) => {
      if (el && e.target instanceof Node && el.contains(e.target)) return;
      requestClose();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        requestClose();
      }
    };
    const close = () => requestClose();
    window.addEventListener("pointerdown", onPointer, true);
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("blur", close);
    window.addEventListener("resize", close);
    window.addEventListener("wheel", close, { capture: true, passive: true });
    return () => {
      window.removeEventListener("pointerdown", onPointer, true);
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("blur", close);
      window.removeEventListener("resize", close);
      window.removeEventListener("wheel", close, true);
    };
  });

  onDestroy(() => {
    if (closeTimer !== null) window.clearTimeout(closeTimer);
  });

  function requestClose() {
    if (closing) return;
    closing = true;
    closeTimer = window.setTimeout(() => {
      closeTimer = null;
      onclose();
    }, 130);
  }

  function run(item: MenuItem) {
    if (item.disabled || closing) return;
    closing = true;
    closeTimer = window.setTimeout(() => {
      closeTimer = null;
      onclose();
      void item.action?.();
    }, 130);
  }

  function needDividerAt(list: MenuItem[], i: number): boolean {
    if (i === 0) return false;
    const cur = list[i];
    const prev = list[i - 1];
    if (!cur || !prev) return false;
    return !!cur.group && cur.group !== prev.group;
  }

  function childDivider(parent: MenuItem, j: number): boolean {
    return parent.children ? needDividerAt(parent.children, j) : false;
  }
</script>

<div
  class={["ctx", "ui-pop", { closing }]}
  bind:this={el}
  style="left: {pos ? pos.left : x}px; top: {pos ? pos.top : y}px"
  role="menu"
>
  {#each items as item, i (i)}
    {#if needDividerAt(items, i)}<div class="sep" role="separator"></div>{/if}
    {#if item.children && item.children.length > 0}
      <button
        type="button"
        class={["mi", { open: expanded === i }]}
        role="menuitem"
        aria-haspopup="menu"
        aria-expanded={expanded === i}
        disabled={item.disabled}
        onclick={(e) => {
          e.stopPropagation();
          expanded = expanded === i ? null : i;
        }}
      >
        {#if item.icon}<span class="mi-ico"><Icon name={item.icon} size={14} /></span>{:else}<span class="mi-ico"></span>{/if}
        <span class="label">{item.label}</span>
        <span class="arrow"><Icon name="chevronRight" size={12} /></span>
      </button>
      {#if expanded === i}
        <div class="sub" role="group">
          {#each item.children as child, j (j)}
            {#if childDivider(item, j)}<div class="sep sub-sep" role="separator"></div>{/if}
            <button
              type="button"
              class={["mi", "sub-mi", { danger: child.danger }]}
              disabled={child.disabled}
              role="menuitem"
              onclick={() => run(child)}
            >
              {#if child.icon}<span class="mi-ico sm"><Icon name={child.icon} size={13} /></span>{:else}<span class="mi-ico sm"></span>{/if}
              <span class="label">{child.label}</span>
              {#if child.disabled}<span class="cur-tag">当前</span>{/if}
              {#if child.shortcut}<kbd class="sc">{child.shortcut}</kbd>{/if}
            </button>
          {/each}
        </div>
      {/if}
    {:else}
      <button
        type="button"
        class={["mi", { danger: item.danger }]}
        disabled={item.disabled}
        role="menuitem"
        onclick={() => run(item)}
      >
        {#if item.icon}<span class="mi-ico"><Icon name={item.icon} size={14} /></span>{:else}<span class="mi-ico"></span>{/if}
        <span class="label">{item.label}</span>
        {#if item.shortcut}<kbd class="sc">{item.shortcut}</kbd>{/if}
      </button>
    {/if}
  {/each}
</div>

<style>
  .ctx {
    position: fixed;
    z-index: var(--z-popover);
    min-width: 196px;
    max-width: 300px;
    padding: 5px;
    border-radius: var(--r-lg);
    transform-origin: top left;
    animation: ctxIn var(--dur-2) var(--ease-out);
    user-select: none;
  }
  .ctx.closing {
    animation: ctxOut var(--dur-1) var(--ease-in) forwards;
    pointer-events: none;
  }
  @keyframes ctxIn {
    from {
      opacity: 0;
      transform: translateY(-5px) scale(0.96);
    }
  }
  @keyframes ctxOut {
    to {
      opacity: 0;
      transform: translateY(-3px) scale(0.98);
    }
  }

  .mi {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 32px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text);
    font-family: inherit;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    line-height: 1;
    text-align: left;
    white-space: nowrap;
    cursor: pointer;
    transition: background var(--dur-1) var(--ease), color var(--dur-1) var(--ease);
  }
  .mi:hover:not(:disabled) {
    background: rgba(var(--accent-rgb), 0.14);
    color: var(--text-strong);
  }
  .mi:active:not(:disabled) {
    background: rgba(var(--accent-rgb), 0.2);
  }
  .mi:focus-visible {
    outline: 2px solid rgba(var(--accent-rgb), 0.55);
    outline-offset: -1px;
  }
  .mi:disabled {
    opacity: 0.42;
    cursor: default;
  }
  .mi.open {
    background: rgba(var(--accent-rgb), 0.12);
    color: var(--text-strong);
  }
  .mi.danger {
    color: var(--danger);
  }
  .mi.danger:hover:not(:disabled),
  .mi.danger:active:not(:disabled) {
    background: rgba(251, 113, 133, 0.14);
    color: var(--danger);
  }
  :global([data-theme="light"]) .mi.danger {
    color: #be123c;
  }
  :global([data-theme="light"]) .mi.danger:hover:not(:disabled),
  :global([data-theme="light"]) .mi.danger:active:not(:disabled) {
    background: rgba(225, 29, 72, 0.1);
    color: #9f1239;
  }

  .mi-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 16px;
    height: 16px;
    flex-shrink: 0;
    color: var(--text-dim);
    transition: color var(--dur-1) var(--ease);
  }
  .mi-ico.sm {
    width: 14px;
    height: 14px;
  }
  .mi:hover:not(:disabled) .mi-ico,
  .mi.open .mi-ico {
    color: var(--accent-ink);
  }
  .mi.danger .mi-ico {
    color: inherit;
  }

  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .sc {
    flex-shrink: 0;
    margin-left: 8px;
    color: var(--text-faint);
  }
  .mi:hover:not(:disabled) .sc {
    color: var(--text-dim);
  }

  .arrow {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--text-faint);
    transition: transform var(--dur-2) var(--ease), color var(--dur-1) var(--ease);
  }
  .mi:hover:not(:disabled) .arrow,
  .mi.open .arrow {
    color: var(--accent-ink);
  }
  .mi.open .arrow {
    transform: rotate(90deg);
  }

  .sep {
    height: 1px;
    margin: 4px 6px;
    background: var(--divider);
  }
  .sep.sub-sep {
    margin: 3px 4px;
  }

  .sub {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin: 2px 2px 4px 12px;
    padding-left: 6px;
    border-left: 1px solid var(--border-strong);
    max-height: 240px;
    overflow-y: auto;
    overscroll-behavior: contain;
  }
  .sub-mi {
    height: 28px;
    padding: 0 8px;
    font-weight: var(--weight-regular);
    color: var(--text-dim);
  }
  .sub-mi:hover:not(:disabled) {
    color: var(--text);
  }
  .cur-tag {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    height: 17px;
    padding: 0 5px;
    border-radius: var(--r-xs);
    background: var(--surface-2);
    border: 1px solid var(--border);
    color: var(--text-faint);
    font-size: var(--text-2xs);
    font-weight: var(--weight-medium);
    line-height: 1;
  }
</style>
