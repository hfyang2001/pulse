<script lang="ts">
  interface Props {
    tags: string[];
    suggestions?: string[];
    placeholder?: string;
    max?: number;
    ariaLabel?: string;
  }
  let {
    tags,
    suggestions = [],
    placeholder = "输入标签后回车，或点击候选标签（如：比亚迪、吉利、长城汽车）",
    max = 30,
    ariaLabel = "标签输入",
  }: Props = $props();

  let draft = $state("");
  let inputEl = $state<HTMLInputElement | undefined>();

  function addOne(raw: string) {
    const t = raw.trim();
    if (!t) return false;
    if (tags.includes(t) || tags.length >= max) return false;
    tags.push(t);
    return true;
  }

  function commitDraft() {
    const text = draft.trim();
    if (!text) return;
    for (const part of text.split(/[,，、\n]+/)) addOne(part);
    draft = "";
    if (inputEl) inputEl.value = "";
  }

  function removeAt(i: number) {
    tags.splice(i, 1);
  }

  function toggleTag(t: string) {
    const idx = tags.indexOf(t);
    if (idx >= 0) tags.splice(idx, 1);
    else addOne(t);
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Enter" || e.key === "," || e.key === "，") {
      e.preventDefault();
      commitDraft();
    } else if (e.key === "Backspace" && draft === "" && tags.length > 0) {
      e.preventDefault();
      tags.pop();
    }
  }

  const restSuggestions = $derived(suggestions.filter((s) => s && !tags.includes(s)).slice(0, 12));
</script>

<div class="ti-wrap">
  <div class="ti-box" onclick={() => inputEl?.focus()} role="presentation">
    {#each tags as t, i (t + ":" + i)}
      <span class="ti-chip">
        <span class="ti-chip-txt">{t}</span>
        <button type="button" class="ti-x" onclick={(e) => { e.stopPropagation(); removeAt(i); }} aria-label="移除标签 {t}" title="移除标签">×</button>
      </span>
    {/each}
    <input
      bind:this={inputEl}
      class="ti-in"
      bind:value={draft}
      onkeydown={onKey}
      onblur={commitDraft}
      {placeholder}
      aria-label={ariaLabel}
      spellcheck="false"
      autocomplete="off"
    />
  </div>
  {#if restSuggestions.length > 0}
    <div class="ti-sugs">
      <span class="ti-sug-lbl">常用标签</span>
      {#each restSuggestions as s (s)}
        <button type="button" class="ti-sug" onclick={() => toggleTag(s)} title="点击添加标签">+ {s}</button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .ti-wrap {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .ti-box {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
    min-height: 32px;
    padding: 3px 8px;
    border: 1px solid var(--border);
    border-radius: var(--r-sm, 6px);
    background: var(--surface-1);
    cursor: text;
  }
  .ti-box:focus-within {
    border-color: rgba(var(--accent-rgb), 0.65);
  }
  .ti-chip {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    height: 23px;
    padding: 0 5px 0 8px;
    border-radius: 4px;
    background: rgba(var(--accent-rgb), 0.12);
    color: var(--accent-ink);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    max-width: 180px;
  }
  .ti-chip-txt {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ti-x {
    border: 0;
    background: none;
    color: inherit;
    font-size: 14px;
    line-height: 1;
    padding: 0 2px;
    cursor: pointer;
    opacity: 0.65;
  }
  .ti-x:hover {
    opacity: 1;
  }
  .ti-in {
    flex: 1;
    min-width: 160px;
    height: 24px;
    border: 0;
    outline: none;
    background: transparent;
    color: var(--text);
    font-size: var(--text-sm);
  }
  .ti-sugs {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
  }
  .ti-sug-lbl {
    font-size: 11px;
    color: var(--text-faint);
    margin-right: 2px;
  }
  .ti-sug {
    height: 21px;
    padding: 0 7px;
    border: 1px dashed var(--border-strong);
    border-radius: 4px;
    background: transparent;
    color: var(--text-dim);
    font-size: 11px;
    cursor: pointer;
  }
  .ti-sug:hover {
    color: var(--accent-ink);
    border-color: rgba(var(--accent-rgb), 0.5);
    background: rgba(var(--accent-rgb), 0.06);
  }
</style>
