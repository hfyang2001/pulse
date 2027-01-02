<script lang="ts">
  import { tick } from "svelte";
  import type { KV } from "../types";
  import type { HeaderPreset } from "../headerPresets";
  import Icon from "./Icon.svelte";

  interface Props {
    rows: KV[];
    keyPlaceholder?: string;
    valuePlaceholder?: string;
    descriptionPlaceholder?: string;
    showDescription?: boolean;
    allowBulk?: boolean;
    /** 显示「敏感」勾选列：勾选后值默认掩码显示，导出时可剔除（用于环境变量 / 公共参数） */
    allowSecret?: boolean;
    /** 启用 Key 智能提示的预设库（如常见 Header） */
    presets?: HeaderPreset[];
    /** 启用 Value 中 {{变量}} 补全与变量值候选的可用变量名列表 */
    variables?: string[];
    onChange?: () => void;
  }
  let {
    rows,
    keyPlaceholder = "Key",
    valuePlaceholder = "Value",
    descriptionPlaceholder = "描述（可选）",
    showDescription = false,
    allowBulk = true,
    allowSecret = false,
    presets = [],
    variables = [],
    onChange,
  }: Props = $props();

  interface SuggestItem {
    label: string;
    detail: string;
    kind: "key" | "value" | "var" | "inline";
    defaultValue?: string;
  }

  let hostEl = $state<HTMLDivElement | undefined>();
  let openCell = $state<{ i: number; field: "key" | "value" } | null>(null);
  let hi = $state(0);
  let valueQueryBypass = $state(false);
  let menuEl = $state<HTMLDivElement | undefined>();
  let menuPos = $state({ left: 0, top: 0, width: 280, maxH: 224 });

  function varContext(input: HTMLInputElement | null): { start: number; typed: string; hasClose: boolean } | null {
    if (!input) return null;
    const pos = input.selectionStart ?? input.value.length;
    const before = input.value.slice(0, pos);
    const o = before.lastIndexOf("{{");
    const c = before.lastIndexOf("}}");
    if (o >= 0 && o > c) {
      const typed = before.slice(o + 2);
      if (!/[\s{}]/.test(typed)) {
        return { start: o + 2, typed, hasClose: input.value.slice(pos, pos + 2) === "}}" };
      }
    }
    return null;
  }

  function suggestionsFor(i: number, field: "key" | "value", inputEl?: HTMLInputElement | null): SuggestItem[] {
    const row = rows[i];
    if (!row) return [];
    const rowEl = rowElAt(i);
    const inp = inputEl ?? (rowEl?.querySelector(field === "key" ? ".key-input" : ".val-input") as HTMLInputElement | null);
    if (field === "key") {
      if (presets.length === 0) return [];
      const q = (row.key ?? "").trim().toLowerCase();
      const used = new Set(
        rows
          .filter((r, ri) => ri !== i && r.enabled && r.key.trim() !== "")
          .map((r) => r.key.trim().toLowerCase()),
      );
      return presets
        .filter((p) => !used.has(p.key.toLowerCase()) || p.key.toLowerCase() === q)
        .filter((p) => !q || p.key.toLowerCase().includes(q))
        .slice(0, 14)
        .map((p) => ({ label: p.key, detail: p.desc ?? "", kind: "key", defaultValue: p.value }));
    }
    // value field
    const vc = valueQueryBypass ? null : varContext(inp);
    if (vc && variables.length > 0) {
      const q = vc.typed.toLowerCase();
      return variables
        .filter((v) => !q || v.toLowerCase().includes(q))
        .slice(0, 14)
        .map((v) => ({ label: v.replace(/^\{\{|\}\}$/g, "").trim(), detail: "补全 {{变量}}", kind: "inline" as const }));
    }
    const rawVal = (row.value ?? "");
    const q = valueQueryBypass ? "" : rawVal.trim().toLowerCase();
    const out: SuggestItem[] = [];
    const seen = new Set<string>();
    const pushVal = (val: string, detail: string, kind: "value" | "var" = "value") => {
      if (!val || seen.has(val)) return;
      if (q && !val.toLowerCase().includes(q) && !(kind === "var" && rawVal.includes("{{"))) return;
      seen.add(val);
      out.push({ label: val, detail, kind });
    };
    const keyLower = (row.key ?? "").trim().toLowerCase();
    const preset = keyLower ? presets.find((p) => p.key.toLowerCase() === keyLower) : undefined;
    if (preset) {
      const vals = preset.values && preset.values.length > 0 ? preset.values : preset.value ? [preset.value] : [];
      for (const v of vals) pushVal(v, preset.key, "value");
    }
    if (variables.length > 0 && (q === "" || rawVal.includes("{{") || q.startsWith("bearer") || q.length >= 2)) {
      for (const v of variables.slice(0, 40)) {
        const bare = v.replace(/^\{\{|\}\}$/g, "").trim();
        if (bare) pushVal("{{" + bare + "}}", "变量", "var");
      }
    }
    return out.slice(0, 18);
  }

  function rowElAt(i: number): HTMLElement | null {
    if (!hostEl) return null;
    const list = hostEl.querySelectorAll(".kv-row");
    return (list[i] as HTMLElement) ?? null;
  }

  function portal(node: HTMLElement) {
    document.body.appendChild(node);
    return () => node.remove();
  }

  function openMenu(i: number, field: "key" | "value", input: HTMLInputElement, bypass = false) {
    if (field === "key" && presets.length === 0) return;
    if (field === "value" && presets.length === 0 && variables.length === 0) return;
    const r = input.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const width = Math.max(r.width, 270);
    const left = Math.max(8, Math.min(r.left, vw - width - 8));
    const spaceBelow = vh - r.bottom - 10;
    const spaceAbove = r.top - 10;
    const above = spaceBelow < 200 && spaceAbove > spaceBelow;
    const maxH = Math.max(140, Math.min(224, above ? spaceAbove - 6 : spaceBelow - 4));
    menuPos = {
      left,
      width: Math.min(width, vw - 16),
      maxH,
      top: above ? r.top - 6 - maxH : r.bottom + 4,
    };
    openCell = { i, field };
    valueQueryBypass = field === "value" ? bypass : false;
    hi = 0;
  }

  async function applySuggestion(item: SuggestItem, i: number, field: "key" | "value") {
    const row = rows[i];
    if (!row) return;
    const rowEl = rowElAt(i);
    if (item.kind === "key") {
      row.key = item.label;
      if (!(row.value ?? "").trim() && item.defaultValue) row.value = item.defaultValue;
      changed();
      await tick();
      const freshRow = rowElAt(i) ?? rowEl;
      const valInput = freshRow?.querySelector(".val-input") as HTMLInputElement | null;
      if (valInput) {
        valInput.focus();
        openMenu(i, "value", valInput, true);
      } else {
        openCell = null;
      }
      return;
    }
    if (item.kind === "inline") {
      const valInput = rowEl?.querySelector(".val-input") as HTMLInputElement | null;
      const vc = varContext(valInput);
      if (vc && valInput) {
        const pos = valInput.selectionStart ?? row.value.length;
        const after = row.value.slice(pos);
        const inserted = item.label + (vc.hasClose ? "" : "}}");
        row.value = row.value.slice(0, vc.start) + inserted + after;
        const nextCaret = vc.start + inserted.length;
        changed();
        openCell = null;
        await tick();
        valInput.focus();
        valInput.setSelectionRange(nextCaret, nextCaret);
        return;
      }
    }
    row.value = item.label;
    changed();
    openCell = null;
    const valInput = rowEl?.querySelector(".val-input") as HTMLInputElement | null;
    valInput?.focus();
  }

  function onCellKeydown(e: KeyboardEvent, i: number, field: "key" | "value") {
    const isOpen = openCell && openCell.i === i && openCell.field === field;
    const el = e.currentTarget as HTMLInputElement;
    const items = suggestionsFor(i, field, el);
    if (e.key === "ArrowDown") {
      if (!isOpen) openMenu(i, field, el);
      else if (items.length > 0) hi = (hi + 1) % items.length;
      e.preventDefault();
      return;
    }
    if (e.key === "ArrowUp") {
      if (!isOpen) openMenu(i, field, el);
      else if (items.length > 0) hi = (hi - 1 + items.length) % items.length;
      e.preventDefault();
      return;
    }
    if (e.key === "Enter" && isOpen && items.length > 0) {
      e.preventDefault();
      void applySuggestion(items[Math.min(hi, items.length - 1)], i, field);
      return;
    }
    if (e.key === "Escape" && isOpen) {
      e.preventDefault();
      e.stopPropagation();
      openCell = null;
      return;
    }
    if (e.key === "Tab") {
      openCell = null;
    }
  }

  function onWinClick(e: MouseEvent) {
    if (!openCell) return;
    if (e.target instanceof globalThis.Node) {
      if (hostEl && hostEl.contains(e.target)) return;
      if (menuEl && menuEl.contains(e.target)) return;
    }
    openCell = null;
  }

  $effect(() => {
    if (!openCell) return;
    const onScroll = () => {
      openCell = null;
    };
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("resize", onScroll);
    return () => {
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("resize", onScroll);
    };
  });

  let bulk = $state(false);
  let bulkText = $state("");

  function addRow() {
    rows.push({ key: "", value: "", enabled: true, description: "" });
    onChange?.();
  }
  function removeRow(i: number) {
    rows.splice(i, 1);
    onChange?.();
  }
  function changed() {
    onChange?.();
  }

  function startBulk() {
    bulkText = rows
      .filter((r) => r.key.trim() !== "" || r.value.trim() !== "")
      .map((r) => `${r.key}: ${r.value}`)
      .join("\n");
    bulk = true;
  }

  function cancelBulk() {
    bulk = false;
    bulkText = "";
  }

  function applyBulk() {
    const descByKey = new Map<string, string>();
    for (const r of rows) {
      const desc = (r.description ?? "").trim();
      if (r.key.trim() && desc) descByKey.set(r.key.trim(), desc);
    }
    const next: KV[] = [];
    for (const raw of bulkText.split(/\r?\n/)) {
      const line = raw.trim();
      if (!line || line.startsWith("#")) continue;
      const idx = line.search(/[:=]/);
      let key = line;
      let value = "";
      if (idx >= 0) {
        key = line.slice(0, idx).trim();
        value = line.slice(idx + 1).trim();
      }
      if (!key && !value) continue;
      next.push({ key, value, enabled: true, description: descByKey.get(key) ?? "" });
    }
    rows.splice(0, rows.length, ...next);
    bulk = false;
    bulkText = "";
    onChange?.();
  }
</script>

<div class="kv" bind:this={hostEl}>
  {#if allowBulk || showDescription}
    <div class="kv-bar">
      <span class="hint kv-hint">
        {#if bulk}
          每行一条 key: value，支持 : 或 = 分隔，以 # 开头的行会被忽略
        {:else if showDescription}
          描述仅用于文档说明，不随请求发送
        {/if}
      </span>
      {#if allowBulk}
        {#if bulk}
          <button class="btn btn-ghost btn-sm" onclick={cancelBulk}>取消</button>
          <button class="btn btn-subtle btn-sm" onclick={applyBulk}><Icon name="check" size={12} /> 完成</button>
        {:else}
          <button class="btn btn-ghost btn-sm" onclick={startBulk}><Icon name="edit" size={12} /> 批量编辑</button>
        {/if}
      {/if}
    </div>
  {/if}

  {#if bulk}
    <div class="bulk-wrap">
      <textarea
        class="input bulk-area mono"
        bind:value={bulkText}
        placeholder={"每行一条 key: value\n可用 : 或 = 分隔\n以 # 开头的行会被忽略"}
        spellcheck="false"
        aria-label="批量编辑键值"
      ></textarea>
      <p class="hint bulk-tip">完成时将替换当前全部条目（启用状态重置为开启，同名条目保留描述）。</p>
    </div>
  {:else if rows.length === 0}
    <div class="kv-empty">
      <span class="kv-empty-icon"><Icon name="list" size={18} /></span>
      <div class="kv-empty-text">
        <p class="kv-empty-title">暂无条目</p>
        <p class="hint">添加键值对后将在此以表格展示，可逐行启用、编辑或删除</p>
      </div>
      <button class="btn btn-subtle btn-sm" onclick={addRow}><Icon name="plus" size={13} /> 添加一行</button>
    </div>
  {:else}
    <div class="kv-table">
      <div class={["kv-head", { withdesc: showDescription, withsecret: allowSecret }]}>
        <span class="col-en">启用</span>
        <span>KEY</span>
        <span>VALUE</span>
        {#if showDescription}<span>描述</span>{/if}
        {#if allowSecret}<span class="col-en" title="敏感值：掩码显示，导出时可剔除">敏感</span>{/if}
        <span class="col-op">操作</span>
      </div>
      {#each rows as row, i (i)}
        <div class={["kv-row", { off: !row.enabled, withdesc: showDescription, withsecret: allowSecret, "menu-open": Boolean(openCell && openCell.i === i) }]}>
          <span class="en-cell">
            <input
              type="checkbox"
              bind:checked={row.enabled}
              onchange={changed}
              aria-label="启用该条目"
              title="启用该条目"
            />
          </span>
          <div class="cell-box">
            <input
              class="input input-sm cell key-input"
              placeholder={keyPlaceholder}
              bind:value={row.key}
              oninput={() => {
                changed();
                openCell = { i, field: "key" };
                hi = 0;
              }}
              onfocus={(e) => openMenu(i, "key", e.currentTarget)}
              onkeydown={(e) => onCellKeydown(e, i, "key")}
              spellcheck="false"
              autocomplete="off"
              aria-label="键"
            />
            {#if openCell && openCell.i === i && openCell.field === "key" && suggestionsFor(i, "key").length > 0}
              {@render menu(suggestionsFor(i, "key"), i, "key")}
            {/if}
          </div>
          <div class="cell-box">
            <input
              class="input input-sm cell val-input"
              type={allowSecret && row.secret ? "password" : "text"}
              placeholder={valuePlaceholder}
              bind:value={row.value}
              oninput={() => {
                changed();
                valueQueryBypass = false;
                openCell = { i, field: "value" };
                hi = 0;
              }}
              onfocus={(e) => openMenu(i, "value", e.currentTarget)}
              onkeydown={(e) => onCellKeydown(e, i, "value")}
              spellcheck="false"
              autocomplete="off"
              aria-label="值"
            />
            {#if openCell && openCell.i === i && openCell.field === "value" && suggestionsFor(i, "value").length > 0}
              {@render menu(suggestionsFor(i, "value"), i, "value")}
            {/if}
          </div>
          {#if showDescription}
            <input
              class="input input-sm cell desc"
              placeholder={descriptionPlaceholder}
              value={row.description ?? ""}
              oninput={(e) => {
                row.description = e.currentTarget.value;
                changed();
              }}
              spellcheck="false"
              autocomplete="off"
              aria-label="描述"
            />
          {/if}
          {#if allowSecret}
            <span class="en-cell">
              <input
                type="checkbox"
                checked={!!row.secret}
                onchange={(e) => {
                  row.secret = e.currentTarget.checked;
                  changed();
                }}
                aria-label="敏感值"
                title="敏感值：掩码显示，导出时可剔除"
              />
            </span>
          {/if}
          <span class="op-cell">
            <button class="icon-btn sm danger rm" onclick={() => removeRow(i)} title="删除" aria-label="删除该条目">
              <Icon name="close" size={13} />
            </button>
          </span>
        </div>
      {/each}
      <button class="add-btn" onclick={addRow}><Icon name="plus" size={13} /> 添加一行</button>
    </div>
  {/if}
</div>

<svelte:window onclick={onWinClick} />

{#snippet menu(items: SuggestItem[], i: number, field: "key" | "value")}
  <div
    {@attach portal}
    bind:this={menuEl}
    class="sug-menu"
    role="presentation"
    style="left:{menuPos.left}px; top:{menuPos.top}px; width:{menuPos.width}px; max-height:{menuPos.maxH}px;"
    onpointerdown={(e) => e.preventDefault()}
  >
    {#each items as item, k (item.label)}
      <button
        type="button"
        class={["sug-item", { active: k === Math.min(hi, items.length - 1) }]}
        onclick={() => void applySuggestion(item, i, field)}
      >
        <span class="sug-label mono">{item.label}</span>
        {#if item.detail}<span class="sug-detail">{item.detail}</span>{/if}
      </button>
    {/each}
    <div class="sug-foot">↑↓ 选择 · Enter 确认 · Esc 关闭</div>
  </div>
{/snippet}

<style>
  .kv {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .kv-bar {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-height: 26px;
    padding: 0 2px;
  }
  .kv-hint {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .kv-table {
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel-inset);
    overflow: visible;
  }
  .kv-head,
  .kv-row {
    display: grid;
    grid-template-columns: 30px minmax(88px, 0.9fr) minmax(110px, 1.5fr) 28px;
    align-items: center;
    column-gap: var(--sp-3);
    padding: 0 8px;
  }
  .kv-head.withdesc,
  .kv-row.withdesc {
    grid-template-columns: 30px minmax(78px, 0.85fr) minmax(100px, 1.4fr) minmax(70px, 0.8fr) 28px;
  }
  .kv-head.withsecret,
  .kv-row.withsecret {
    grid-template-columns: 30px minmax(88px, 0.9fr) minmax(110px, 1.5fr) 34px 28px;
  }
  .kv-head.withdesc.withsecret,
  .kv-row.withdesc.withsecret {
    grid-template-columns: 30px minmax(78px, 0.85fr) minmax(100px, 1.4fr) minmax(70px, 0.8fr) 34px 28px;
  }
  .kv-head {
    height: 28px;
    background: var(--surface-1);
    border-bottom: 1px solid var(--divider);
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    text-transform: uppercase;
    color: var(--text-faint);
    white-space: nowrap;
  }
  .col-en,
  .col-op {
    text-align: center;
  }
  .kv-row {
    position: relative;
    min-height: 32px;
    padding-top: 2px;
    padding-bottom: 2px;
    border-bottom: 1px solid var(--divider);
    transition: background var(--dur-1) var(--ease);
  }
  .kv-row:hover {
    background: var(--hover);
  }
  .en-cell,
  .op-cell {
    display: flex;
    align-items: center;
    justify-content: center;
    min-width: 0;
  }
  .kv-row.off .cell {
    opacity: 0.42;
  }
  .kv-row.off .cell:not(.desc) {
    text-decoration: line-through;
  }
  .kv-row.off .cell:focus {
    opacity: 1;
  }
  .cell {
    height: 28px;
    min-width: 0;
    padding: 0 8px;
    border-color: transparent;
    background: transparent;
    box-shadow: none;
    font-family: var(--mono);
    font-size: var(--text-sm);
    color: var(--text);
  }
  .cell:hover {
    border-color: var(--border);
    background: var(--surface-1);
  }
  .cell:focus {
    border-color: rgba(var(--accent-rgb), 0.65);
    background: var(--surface-2);
    box-shadow: var(--ring);
  }
  .cell.desc {
    font-family: var(--font);
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .cell::placeholder {
    color: var(--text-faint);
    font-family: var(--font);
  }
  .rm {
    opacity: 0;
    transition:
      opacity var(--dur-1) var(--ease),
      background var(--dur-1) var(--ease),
      color var(--dur-1) var(--ease);
  }
  .kv-row:hover .rm,
  .kv-row:focus-within .rm,
  .rm:focus-visible {
    opacity: 1;
  }
  .kv-empty {
    display: flex;
    align-items: center;
    gap: var(--sp-5);
    padding: var(--sp-7) var(--sp-6);
    border: 1px dashed var(--border-strong);
    border-radius: var(--r-md);
    background: var(--panel-inset);
  }
  .kv-empty-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 34px;
    height: 34px;
    flex-shrink: 0;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-2);
    color: var(--text-dim);
  }
  .kv-empty-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .kv-empty-title {
    margin: 0;
    font-size: var(--text-base);
    font-weight: var(--weight-medium);
    color: var(--text);
  }
  .kv-empty-text .hint {
    margin: 0;
  }
  .add-btn {
    display: flex;
    align-items: center;
    gap: 5px;
    width: 100%;
    height: 30px;
    padding: 0 10px;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    text-align: left;
    cursor: pointer;
    transition:
      color var(--dur-1) var(--ease),
      background var(--dur-1) var(--ease);
  }
  .add-btn:hover {
    color: var(--accent-ink);
    background: rgba(var(--accent-rgb), 0.07);
  }
  .bulk-wrap {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .bulk-area {
    min-height: 128px;
    padding: 8px 10px;
    border-radius: var(--r-md);
    background: var(--inset);
    font-family: var(--mono);
    font-size: var(--text-sm);
    line-height: 1.6;
    resize: vertical;
  }
  .bulk-tip {
    margin: 0;
  }
  .kv-head {
    border-radius: var(--r-md) var(--r-md) 0 0;
  }
  .kv-row.menu-open {
    z-index: 20;
  }
  .cell-box {
    position: relative;
    min-width: 0;
    display: flex;
    align-items: center;
  }
  .cell-box .cell {
    width: 100%;
  }
  .sug-menu {
    position: fixed;
    max-width: min(380px, 78vw);
    overflow-y: auto;
    z-index: 40;
    padding: 4px;
    border-radius: var(--r-md);
    border: 1px solid var(--border-strong);
    background: var(--popover);
    box-shadow: var(--shadow-lg);
  }
  .sug-item {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 5px 8px;
    border: 0;
    border-radius: var(--r-xs);
    background: transparent;
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }
  .sug-item:hover,
  .sug-item.active {
    background: var(--accent-soft);
    color: var(--text-strong);
  }
  .sug-label {
    flex-shrink: 0;
    max-width: 60%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-sm);
    color: inherit;
  }
  .sug-detail {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 11px;
    color: var(--text-faint);
    text-align: right;
  }
  .sug-foot {
    margin-top: 3px;
    padding: 4px 8px 2px;
    border-top: 1px solid var(--border);
    font-size: 10px;
    color: var(--text-faint);
  }
</style>
