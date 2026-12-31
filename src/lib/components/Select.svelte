<script lang="ts" module>
  export interface SelectOption {
    value: string;
    label: string;
    /** 右侧次要信息（数量、说明等） */
    hint?: string;
    /** Icon 名称 */
    icon?: string;
    /** 标签颜色类，例如 m-get / m-post / s-ok */
    tone?: string;
    disabled?: boolean;
    group?: string;
  }
</script>

<script lang="ts">
  import { onDestroy, tick } from "svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    value: string;
    options: SelectOption[];
    onchange?: (value: string) => void;
    placeholder?: string;
    size?: "sm" | "md" | "lg";
    variant?: "default" | "ghost" | "method";
    /** true 总是显示搜索框；"auto" 选项 ≥ 8 个时显示；false 不显示 */
    searchable?: boolean | "auto";
    disabled?: boolean;
    align?: "start" | "end";
    /** 触发器宽度（CSS 长度），例如 148px */
    width?: string;
    /** 弹出层最小宽度（px），默认与触发器等宽 */
    minWidth?: number;
    ariaLabel?: string;
    /** 触发器 id，便于 <label for> 关联 */
    id?: string;
    class?: string;
  }

  let {
    value = $bindable(""),
    options = [],
    onchange,
    placeholder = "请选择",
    size = "md",
    variant = "default",
    searchable = "auto",
    disabled = false,
    align = "start",
    width,
    minWidth = 0,
    ariaLabel,
    id,
    class: className = "",
  }: Props = $props();

  let open = $state(false);
  let active = $state(-1);
  let query = $state("");
  let triggerEl = $state<HTMLButtonElement | undefined>();
  let popEl = $state<HTMLDivElement | undefined>();
  let searchEl = $state<HTMLInputElement | undefined>();
  let pos = $state({ top: 0, bottom: 0, left: 0, width: 0, maxH: 320, above: false });

  let typeBuf = "";
  let typeTimer = 0;

  const current = $derived(options.find((o) => o.value === value));
  const showSearch = $derived(searchable === true || (searchable === "auto" && options.length >= 8));
  const visible = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return options;
    return options.filter(
      (o) =>
        o.label.toLowerCase().includes(q) ||
        o.value.toLowerCase().includes(q) ||
        (o.hint ?? "").toLowerCase().includes(q),
    );
  });

  /** 该下标是否为新分组的首项（用于渲染分组标题）。 */
  function groupStart(i: number): boolean {
    const g = visible[i]?.group ?? "";
    if (!g) return false;
    const prev = visible[i - 1]?.group ?? "";
    return g !== prev;
  }

  function portal(node: HTMLElement) {
    document.body.appendChild(node);
    return () => node.remove();
  }

  function measure() {
    if (!triggerEl) return;
    const r = triggerEl.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const gap = 6;
    const margin = 8;
    const width = Math.max(r.width, minWidth);
    const wantH = Math.min(340, visible.length * 31 + (showSearch ? 40 : 0) + 14);
    const spaceBelow = vh - r.bottom - gap - margin;
    const spaceAbove = r.top - gap - margin;
    const above = spaceBelow < Math.min(wantH, 220) && spaceAbove > spaceBelow;
    const maxH = Math.max(150, Math.min(340, above ? spaceAbove : spaceBelow));
    let left = align === "end" ? r.right - width : r.left;
    left = Math.max(margin, Math.min(left, vw - width - margin));
    pos = { top: r.bottom + gap, bottom: vh - r.top + gap, left, width, maxH, above };
  }

  function onWindowScroll() {
    if (!open || !triggerEl) return;
    const r = triggerEl.getBoundingClientRect();
    if (r.bottom < 0 || r.top > window.innerHeight) {
      closeMenu(false);
      return;
    }
    measure();
  }

  function onPointerDown(e: PointerEvent) {
    if (!open) return;
    const t = e.target as Node;
    if (triggerEl?.contains(t) || popEl?.contains(t)) return;
    closeMenu(false);
  }

  function bind() {
    window.addEventListener("resize", measure);
    window.addEventListener("scroll", onWindowScroll, true);
    document.addEventListener("pointerdown", onPointerDown, true);
  }

  function unbind() {
    window.removeEventListener("resize", measure);
    window.removeEventListener("scroll", onWindowScroll, true);
    document.removeEventListener("pointerdown", onPointerDown, true);
  }

  async function openMenu() {
    if (disabled || open) return;
    open = true;
    query = "";
    active = Math.max(
      0,
      options.findIndex((o) => o.value === value),
    );
    await tick();
    measure();
    bind();
    if (showSearch) searchEl?.focus();
    else triggerEl?.focus();
    await tick();
    scrollActiveIntoView();
  }

  function closeMenu(refocus = true) {
    if (!open) return;
    open = false;
    unbind();
    if (refocus) triggerEl?.focus();
  }

  function scrollActiveIntoView() {
    const el = popEl?.querySelector<HTMLElement>('[data-active="true"]');
    el?.scrollIntoView({ block: "nearest" });
  }

  function move(step: number) {
    const n = visible.length;
    if (n === 0) return;
    let i = active;
    for (let guard = 0; guard < n; guard++) {
      i = (i + step + n) % n;
      if (!visible[i].disabled) break;
    }
    active = i;
    scrollActiveIntoView();
  }

  function pick(opt: SelectOption) {
    if (opt.disabled) return;
    if (opt.value !== value) {
      value = opt.value;
      onchange?.(opt.value);
    }
    closeMenu(true);
  }

  function typeahead(ch: string) {
    window.clearTimeout(typeTimer);
    typeBuf += ch.toLowerCase();
    typeTimer = window.setTimeout(() => (typeBuf = ""), 600);
    const idx = visible.findIndex((o) => !o.disabled && o.label.toLowerCase().startsWith(typeBuf));
    if (idx >= 0) {
      active = idx;
      scrollActiveIntoView();
    }
  }

  function onKey(e: KeyboardEvent) {
    if (disabled) return;
    if (!open) {
      if (e.key === "ArrowDown" || e.key === "ArrowUp" || e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        e.stopPropagation();
        void openMenu();
      }
      return;
    }
    switch (e.key) {
      case "Escape":
        e.preventDefault();
        e.stopPropagation();
        closeMenu(true);
        break;
      case "ArrowDown":
        e.preventDefault();
        move(1);
        break;
      case "ArrowUp":
        e.preventDefault();
        move(-1);
        break;
      case "Home":
        e.preventDefault();
        active = 0;
        scrollActiveIntoView();
        break;
      case "End":
        e.preventDefault();
        active = Math.max(0, visible.length - 1);
        scrollActiveIntoView();
        break;
      case "Enter":
        e.preventDefault();
        e.stopPropagation();
        if (visible[active]) pick(visible[active]);
        break;
      case " ":
        if (showSearch) return;
        e.preventDefault();
        if (visible[active]) pick(visible[active]);
        break;
      case "Tab":
        closeMenu(false);
        break;
      default:
        if (!showSearch && e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
          typeahead(e.key);
        }
    }
  }

  onDestroy(() => {
    unbind();
    window.clearTimeout(typeTimer);
  });
</script>

<button
  bind:this={triggerEl}
  {id}
  type="button"
  class={["sel", `sel-${size}`, `sel-${variant}`, current?.tone ?? "", className, { open, empty: !current }]}
  style={width ? `width:${width}` : undefined}
  {disabled}
  aria-haspopup="listbox"
  aria-expanded={open}
  aria-label={ariaLabel}
  onclick={() => (open ? closeMenu() : void openMenu())}
  onkeydown={onKey}
>
  {#if current?.icon}<Icon name={current.icon} size={14} />{/if}
  <span class={["sel-label", current?.tone ?? ""]}>{current ? current.label : placeholder}</span>
  {#if current?.hint}<span class="sel-hint">{current.hint}</span>{/if}
  <span class="sel-caret"><Icon name="chevronDown" size={13} /></span>
</button>

{#if open}
  <div
    bind:this={popEl}
    {@attach portal}
    class={["sel-pop", "ui-pop", { above: pos.above }]}
    style="left:{pos.left}px; width:{pos.width}px; max-height:{pos.maxH}px; {pos.above
      ? `bottom:${pos.bottom}px`
      : `top:${pos.top}px`}"
    role="listbox"
    aria-label={ariaLabel}
    tabindex="-1"
    onkeydown={onKey}
  >
    {#if showSearch}
      <div class="sel-search">
        <Icon name="search" size={13} />
        <input
          bind:this={searchEl}
          bind:value={query}
          placeholder="搜索…"
          spellcheck="false"
          autocomplete="off"
          oninput={() => {
            active = 0;
          }}
        />
      </div>
    {/if}
    <div class="sel-list">
      {#each visible as opt, i (opt.value + ":" + i)}
        {#if groupStart(i)}<div class="sel-group">{opt.group}</div>{/if}
        <button
          type="button"
          role="option"
          class={["sel-opt", opt.tone ?? "", { active: i === active, selected: opt.value === value, disabled: opt.disabled }]}
          aria-selected={opt.value === value}
          data-active={i === active}
          onmousedown={(e) => e.preventDefault()}
          onclick={() => pick(opt)}
          onmouseenter={() => {
            if (!opt.disabled) active = i;
          }}
        >
          {#if opt.icon}<Icon name={opt.icon} size={14} />{/if}
          <span class={["sel-opt-label", opt.tone ?? ""]}>{opt.label}</span>
          {#if opt.hint}<span class="sel-opt-hint">{opt.hint}</span>{/if}
          {#if opt.value === value}<span class="sel-check"><Icon name="check" size={13} /></span>{/if}
        </button>
      {/each}
      {#if visible.length === 0}<div class="sel-empty">无匹配项</div>{/if}
    </div>
  </div>
{/if}

<style>
  .sel {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    height: 32px;
    padding: 0 7px 0 10px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-2);
    color: var(--text);
    font-size: var(--text-base);
    font-weight: var(--weight-medium);
    text-align: left;
    white-space: nowrap;
    cursor: pointer;
    transition:
      background var(--dur-1) var(--ease),
      border-color var(--dur-1) var(--ease),
      box-shadow var(--dur-2) var(--ease),
      color var(--dur-1) var(--ease);
  }
  .sel:hover {
    border-color: var(--border-strong);
    background: var(--surface-3);
  }
  .sel.open {
    border-color: rgba(var(--accent-rgb), 0.65);
    background: var(--surface-3);
    box-shadow: var(--ring);
  }
  .sel:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .sel.empty .sel-label {
    color: var(--text-faint);
  }
  .sel-label {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sel-hint {
    flex-shrink: 0;
    font-size: var(--text-xs);
    font-weight: var(--weight-regular);
    color: var(--text-faint);
  }
  .sel-caret {
    display: inline-flex;
    margin-left: auto;
    color: var(--text-faint);
    transition: transform var(--dur-2) var(--ease), color var(--dur-1) var(--ease);
  }
  .sel.open .sel-caret {
    transform: rotate(180deg);
    color: var(--accent-ink);
  }

  .sel-sm {
    height: 28px;
    padding: 0 6px 0 8px;
    border-radius: var(--r-sm);
    font-size: var(--text-sm);
    gap: 5px;
  }
  .sel-lg {
    height: 36px;
    padding: 0 9px 0 12px;
    border-radius: var(--r-lg);
  }

  .sel-ghost {
    background: transparent;
    border-color: transparent;
  }
  .sel-ghost:hover,
  .sel-ghost.open {
    background: var(--hover);
    border-color: transparent;
    box-shadow: none;
  }

  .sel-method {
    padding-left: 9px;
    font-weight: var(--weight-bold);
    letter-spacing: 0.04em;
  }
  .sel-method .sel-caret {
    color: currentColor;
    opacity: 0.7;
  }

  .sel-pop {
    position: fixed;
    z-index: var(--z-popover);
    display: flex;
    flex-direction: column;
    padding: 5px;
    overflow: hidden;
    transform-origin: top left;
    animation: selIn 150ms var(--ease-out);
  }
  .sel-pop.above {
    transform-origin: bottom left;
    animation-name: selInUp;
  }
  @keyframes selIn {
    from {
      opacity: 0;
      transform: translateY(-5px) scale(0.98);
    }
  }
  @keyframes selInUp {
    from {
      opacity: 0;
      transform: translateY(5px) scale(0.98);
    }
  }

  .sel-search {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
    height: 30px;
    margin-bottom: 4px;
    padding: 0 8px;
    border-radius: var(--r-sm);
    border: 1px solid var(--border);
    background: var(--surface-1);
    color: var(--text-faint);
  }
  .sel-search:focus-within {
    border-color: rgba(var(--accent-rgb), 0.65);
    box-shadow: var(--ring);
  }
  .sel-search input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    color: var(--text);
    font-size: var(--text-sm);
    outline: none;
  }

  .sel-list {
    overflow-y: auto;
    overscroll-behavior: contain;
  }

  .sel-group {
    padding: 7px 8px 3px;
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    color: var(--text-faint);
  }

  .sel-opt {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 30px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text);
    font-size: var(--text-sm);
    text-align: left;
    cursor: pointer;
    transition: background 90ms var(--ease), color 90ms var(--ease);
  }
  .sel-opt.active {
    background: var(--hover);
  }
  .sel-opt.selected {
    color: var(--text-strong);
    font-weight: var(--weight-medium);
  }
  .sel-opt.selected.active {
    background: rgba(var(--accent-rgb), 0.16);
  }
  .sel-opt.disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }
  .sel-opt-label {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sel-opt-hint {
    margin-left: auto;
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .sel-check {
    display: inline-flex;
    margin-left: 6px;
    color: var(--accent-ink);
  }
  .sel-opt-hint + .sel-check {
    margin-left: 0;
  }
  .sel-empty {
    padding: 16px 8px;
    text-align: center;
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
</style>
