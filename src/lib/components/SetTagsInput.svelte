<script lang="ts">
  interface Props {
    value: string;
    onChange: (next: string) => void;
  }
  let { value, onChange }: Props = $props();

  let draft = $state("");
  let inputEl = $state<HTMLInputElement | undefined>();

  function parseTags(raw: string): string[] {
    const t = (raw ?? "").trim();
    if (!t) return [];
    if (t.startsWith("[")) {
      try {
        const arr = JSON.parse(t);
        if (Array.isArray(arr)) return arr.map((x) => String(x)).filter((s) => s.length > 0);
      } catch {
        /* fallback to comma split */
      }
    }
    return t.split(/[,，、\n]/).map((s) => s.trim()).filter(Boolean);
  }

  const tags = $derived(parseTags(value));

  function emit(next: string[]) {
    onChange(JSON.stringify(next));
  }

  function commitDraft() {
    const text = draft.trim();
    if (!text) {
      draft = "";
      if (inputEl) inputEl.value = "";
      return;
    }
    const parts = text.split(/[,，、\n]/).map((s) => s.trim()).filter(Boolean);
    const merged = [...tags];
    for (const p of parts) if (!merged.includes(p)) merged.push(p);
    emit(merged);
    draft = "";
    if (inputEl) inputEl.value = "";
  }

  function removeAt(i: number) {
    const next = [...tags];
    next.splice(i, 1);
    emit(next);
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Enter" || e.key === "," || e.key === "，") {
      e.preventDefault();
      commitDraft();
    } else if (e.key === "Backspace" && draft === "" && tags.length > 0) {
      e.preventDefault();
      removeAt(tags.length - 1);
    }
  }
</script>

<div class="sti-box" onclick={() => inputEl?.focus()} role="presentation" title="输入一个值后按回车添加多个元素；也可直接粘贴逗号分隔文本">
  {#each tags as tg, ti (ti + ":" + tg)}
    <span class="sti-chip">
      <span class="sti-chip-txt">{tg}</span>
      <button type="button" class="sti-x" onclick={(e) => { e.stopPropagation(); removeAt(ti); }} aria-label="移除集合元素 {tg}">×</button>
    </span>
  {/each}
  <input
    bind:this={inputEl}
    bind:value={draft}
    class="sti-in"
    onkeydown={onKey}
    onblur={commitDraft}
    placeholder={tags.length === 0 ? "输入值后回车，可添加多个" : "继续添加…"}
    aria-label="集合期望值标签输入"
    spellcheck="false"
    autocomplete="off"
  />
</div>

<style>
  .sti-box {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px;
    min-height: 28px;
    padding: 2px 6px;
    border: 1px solid var(--border);
    border-radius: var(--r-sm, 6px);
    background: var(--surface-1);
    cursor: text;
  }
  .sti-box:focus-within {
    border-color: rgba(var(--accent-rgb), 0.65);
  }
  .sti-chip {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    height: 21px;
    padding: 0 4px 0 7px;
    border-radius: 4px;
    background: rgba(var(--accent-rgb), 0.12);
    color: var(--accent-ink);
    font-size: var(--text-xs);
    font-family: var(--mono);
  }
  .sti-x {
    border: 0;
    background: none;
    color: inherit;
    cursor: pointer;
    font-size: 13px;
    line-height: 1;
    padding: 0 2px;
    opacity: 0.7;
  }
  .sti-x:hover {
    opacity: 1;
  }
  .sti-in {
    flex: 1;
    min-width: 76px;
    height: 22px;
    border: 0;
    background: transparent;
    outline: none;
    color: var(--text);
    font-size: var(--text-xs);
    font-family: var(--mono);
  }
</style>
