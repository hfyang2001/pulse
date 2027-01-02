<script lang="ts">
  import { MOCK_GROUPS, type MockTypeDef } from "../mockData";
  import Icon from "./Icon.svelte";

  interface Props {
    value: string;
    onChange: (next: string) => void;
    placeholder?: string;
    disabled?: boolean;
    ariaLabel?: string;
    title?: string;
    /** input：普通输入框；cell：数据模型 / 字段结构表格内的无边框单元格 */
    variant?: "input" | "cell";
    inputClass?: string;
  }
  let {
    value,
    onChange,
    placeholder = "固定值或 {{$uuid}}",
    disabled = false,
    ariaLabel = "示例值",
    title = "可直接输入固定值，或点击右侧箭头选择 UUID／数值／邮箱／地址等动态变量",
    variant = "input",
    inputClass = "",
  }: Props = $props();

  let menu = $state<{ left: number; top: number; width: number; maxHeight: number } | null>(null);

  function portal(node: HTMLElement) {
    document.body.appendChild(node);
    return () => node.remove();
  }

  function toggleMenu(e: MouseEvent) {
    e.stopPropagation();
    if (menu) {
      menu = null;
      return;
    }
    const btn = e.currentTarget as HTMLElement;
    const r = btn.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const width = Math.min(320, vw - 16);
    const maxHeight = Math.min(380, Math.max(180, vh - 24));
    const spaceBelow = vh - r.bottom - 8;
    const spaceAbove = r.top - 8;
    const height = Math.min(maxHeight, 360);
    const above = spaceBelow < 240 && spaceAbove > spaceBelow;
    const left = Math.max(8, Math.min(r.right - width, vw - width - 8));
    const top = above ? Math.max(8, r.top - 6 - height) : r.bottom + 4;
    menu = { left, top, width, maxHeight };
  }

  function pick(def: MockTypeDef) {
    onChange(def.token);
    menu = null;
  }

  function closeMenu() {
    menu = null;
  }
</script>

<svelte:window onclick={closeMenu} onkeydown={(e) => { if (e.key === "Escape") closeMenu(); }} />

<div class={["mv", variant, { disabled }]}>
  <input
    class={["mv-input", variant === "cell" ? "mono" : "", inputClass]}
    value={value}
    {placeholder}
    {disabled}
    {title}
    aria-label={ariaLabel}
    spellcheck="false"
    autocomplete="off"
    oninput={(e) => onChange(e.currentTarget.value)}
  />
  {#if !disabled}
    <button
      type="button"
      class="mv-btn"
      onclick={toggleMenu}
      title="选择动态变量（UUID、数值、邮箱、地址…）"
      aria-label="选择动态变量"
      data-testid="mock-value-picker-btn"
      aria-expanded={!!menu}
    >
      <Icon name="chevronDown" size={11} />
    </button>
  {/if}
</div>

{#if menu}
  <div
    {@attach portal}
    class="mv-menu"
    aria-label="选择动态变量"
    style="left:{menu.left}px; top:{menu.top}px; width:{menu.width}px; max-height:{menu.maxHeight}px;"
  >
    <div class="mv-head">
      <span>插入动态变量</span>
      <button type="button" class="mv-close" onclick={closeMenu} aria-label="关闭动态变量菜单" title="关闭">
        <Icon name="close" size={11} />
      </button>
    </div>
    <div class="mv-scroll">
      {#each MOCK_GROUPS as g (g.label)}
        <div class="mv-group-title">{g.label}</div>
        {#each g.items as it (it.key)}
          <button type="button" class="mv-item" title={`${it.hint}（插入 ${it.token}）`} onclick={() => pick(it)}>
            <span class="mv-item-label">{it.label}</span>
            <span class="mv-item-token mono">{it.token}</span>
            <span class="mv-item-hint">{it.hint}</span>
          </button>
        {/each}
      {/each}
    </div>
    <div class="mv-foot">选择后填入动态变量（如 <code>{"{{$uuid}}"}</code>），每次生成 / 发送都会得到新值</div>
  </div>
{/if}

<style>
  .mv {
    position: relative;
    display: flex;
    align-items: center;
    gap: 2px;
    width: 100%;
    min-width: 0;
  }
  .mv-input {
    flex: 1;
    min-width: 0;
    width: 100%;
  }
  .mv.cell .mv-input {
    height: 25px;
    padding: 0 2px 0 6px;
    border: 1px solid transparent;
    border-radius: var(--r-xs);
    background: transparent;
    color: var(--text);
    font-size: 11.5px;
    outline: none;
  }
  .mv.cell .mv-input:hover {
    border-color: var(--border);
  }
  .mv.cell .mv-input:focus {
    background: var(--inset);
    border-color: var(--accent);
  }
  .mv-input:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .mv-btn {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 22px;
    padding: 0;
    border: 0;
    border-radius: var(--r-xs);
    background: transparent;
    color: var(--text-faint);
    cursor: pointer;
  }
  .mv-btn:hover {
    color: var(--accent-ink);
    background: var(--hover);
  }
  .mv-btn[aria-expanded="true"] {
    color: var(--accent-ink);
    background: var(--accent-soft);
  }
  .mv.cell .mv-btn {
    width: 18px;
    height: 22px;
  }
  .mv-menu {
    position: fixed;
    z-index: 95;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    border: 1px solid var(--border-strong);
    border-radius: var(--r-md);
    background: var(--popover-solid);
    color: var(--text);
    box-shadow: var(--shadow-pop);
    font-family: var(--font);
    font-size: var(--text-xs);
  }
  .mv-head {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 7px 10px;
    border-bottom: 1px solid var(--divider);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
  }
  .mv-close {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    padding: 0;
    border: 0;
    border-radius: var(--r-xs);
    background: transparent;
    color: var(--text-faint);
    cursor: pointer;
  }
  .mv-close:hover {
    background: var(--hover);
    color: var(--text);
  }
  .mv-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 4px 6px 6px;
  }
  .mv-group-title {
    padding: 6px 4px 3px;
    font-size: 10.5px;
    font-weight: var(--weight-semibold);
    color: var(--text-faint);
    letter-spacing: 0.03em;
  }
  .mv-item {
    display: grid;
    grid-template-columns: 76px minmax(0, 1fr);
    align-items: center;
    gap: 2px 8px;
    width: 100%;
    padding: 5px 6px;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }
  .mv-item:hover {
    background: var(--accent-soft);
  }
  .mv-item-label {
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    color: var(--text-strong);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mv-item-token {
    font-size: 11px;
    color: var(--accent-ink);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mv-item-hint {
    grid-column: 1 / -1;
    font-size: 10.5px;
    color: var(--text-faint);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mv-foot {
    flex-shrink: 0;
    padding: 6px 10px;
    border-top: 1px solid var(--divider);
    font-size: 10.5px;
    color: var(--text-faint);
    line-height: 1.5;
    background: var(--panel-inset);
  }
  .mv-foot code {
    font-family: var(--mono);
    color: var(--accent-ink);
  }
</style>
