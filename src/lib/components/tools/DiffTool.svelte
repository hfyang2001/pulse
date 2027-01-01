<script lang="ts">
  import Icon from "../Icon.svelte";
  import { diffText, type DiffRow } from "../../toolkit/textTools";
  import { getToolState, copyToolText, pasteToolText } from "./toolState.svelte";
  import { parseLenientJson } from "../../jsonFix";

  const s = getToolState("text-diff", () => ({
    a: `server:\n  port: 8080\n  host: 0.0.0.0\napp:\n  env: sit\n  timeout: 3000\n  debug: true\nfeature:\n  enabled: true`,
    b: `server:\n  port: 8912\n  host: 0.0.0.0\napp:\n  env: uat\n  timeout: 5000\n  retry: 3\nfeature:\n  enabled: true`,
    jsonMode: false,
    collapseSame: true,
    expandedFolds: {} as Record<string, boolean>,
  }));

  function tryFormatJson(t: string): string {
    if (!t.trim()) return t;
    try { return JSON.stringify(JSON.parse(t), null, 2); } catch { /* fallback */ }
    try {
      const v = parseLenientJson(t).value;
      return JSON.stringify(v, null, 2);
    } catch { return t; }
  }

  const diffRes = $derived(diffText(s.jsonMode ? tryFormatJson(s.a) : s.a, s.jsonMode ? tryFormatJson(s.b) : s.b));

  type DisplayItem = { kind: "row"; row: DiffRow; key: string } | { kind: "fold"; count: number; id: string; rows: DiffRow[] };

  const displayItems = $derived.by((): DisplayItem[] => {
    if (!s.collapseSame) return diffRes.rows.map((r, i) => ({ kind: "row" as const, row: r, key: "r" + i }));
    const out: DisplayItem[] = [];
    const rows = diffRes.rows;
    let i = 0;
    while (i < rows.length) {
      if (rows[i].type !== "same") {
        out.push({ kind: "row", row: rows[i], key: "r" + i });
        i++;
        continue;
      }
      let j = i;
      while (j < rows.length && rows[j].type === "same") j++;
      const len = j - i;
      if (len <= 8) {
        for (let k = i; k < j; k++) out.push({ kind: "row", row: rows[k], key: "r" + k });
      } else {
        for (let k = i; k < i + 3; k++) out.push({ kind: "row", row: rows[k], key: "r" + k });
        const id = `${i}-${j}`;
        const hidden = rows.slice(i + 3, j - 3);
        if (s.expandedFolds[id]) {
          for (let k = i + 3; k < j - 3; k++) out.push({ kind: "row", row: rows[k], key: "r" + k });
        } else {
          out.push({ kind: "fold", count: hidden.length, id, rows: hidden });
        }
        for (let k = j - 3; k < j; k++) out.push({ kind: "row", row: rows[k], key: "r" + k });
      }
      i = j;
    }
    return out;
  });

  function buildRightText(): string {
    return diffRes.rows.filter((r) => r.type !== "del").map((r) => r.text).join("\n");
  }
</script>

<div class="diff-tool">
  <div class="df-bar">
    <div class="seg">
      <button type="button" class={{ active: !s.jsonMode }} onclick={() => (s.jsonMode = false)}>纯文本对比</button>
      <button type="button" class={{ active: s.jsonMode }} onclick={() => (s.jsonMode = true)}>JSON 格式化后对比</button>
    </div>
    <label class="df-check"><input type="checkbox" bind:checked={s.collapseSame} /> 折叠未变更行</label>
    <button type="button" class="btn btn-ghost btn-sm" onclick={() => { const t = s.a; s.a = s.b; s.b = t; }}>
      <Icon name="repeat" size={11} /> 交换左右
    </button>
    <span class="df-grow"></span>
    <span class="df-stat add mono">+{diffRes.added} 新增行</span>
    <span class="df-stat del mono">−{diffRes.removed} 删除行</span>
    <button type="button" class="btn btn-subtle btn-sm" onclick={() => void copyToolText(buildRightText(), "已复制右侧完整版本文本")} disabled={!diffRes.rows.length}>
      <Icon name="copy" size={11} /> 复制右侧结果
    </button>
  </div>

  <div class="df-inputs">
    <div class="df-in-col">
      <div class="df-col-head">
        <span>原文 A</span>
        <div class="df-acts">
          <button type="button" class="btn btn-ghost mini-btn" onclick={() => void pasteToolText((t) => (s.a = t))}>粘贴</button>
          <button type="button" class="btn btn-ghost mini-btn" onclick={() => (s.a = "")}>清空</button>
        </div>
      </div>
      <textarea class="df-area mono" bind:value={s.a} placeholder="粘贴原始文本或 JSON…" spellcheck="false"></textarea>
    </div>
    <div class="df-in-col">
      <div class="df-col-head">
        <span>修改后 B</span>
        <div class="df-acts">
          <button type="button" class="btn btn-ghost mini-btn" onclick={() => void pasteToolText((t) => (s.b = t))}>粘贴</button>
          <button type="button" class="btn btn-ghost mini-btn" onclick={() => (s.b = "")}>清空</button>
        </div>
      </div>
      <textarea class="df-area mono" bind:value={s.b} placeholder="粘贴修改后的文本或 JSON…" spellcheck="false"></textarea>
    </div>
  </div>

  <div class="df-result-head">
    <span>逐行差异（红色删除 · 绿色新增）</span>
    <span class="mono df-res-lines">共 {diffRes.rows.length} 行差异视图 · 未变更 {diffRes.unchanged} 行</span>
  </div>
  <div class="df-result mono">
    {#if !diffRes.rows.length}
      <div class="df-empty">输入文本后将实时显示差异</div>
    {:else if diffRes.added === 0 && diffRes.removed === 0}
      <div class="df-same-tip">✓ 两段内容完全一致（{diffRes.unchanged} 行无差异）</div>
    {:else}
      {#each displayItems as item (item.kind === "row" ? item.key : "f" + item.id)}
        {#if item.kind === "fold"}
          <button type="button" class="df-fold-row" onclick={() => (s.expandedFolds = { ...s.expandedFolds, [item.id]: true })}>
            ⋯ 已折叠 {item.count} 行未变更内容，点击展开 ⋯
          </button>
        {:else}
          <div class={["df-line", item.row.type]}>
            <span class="dl-num">{item.row.aLine ?? ""}</span>
            <span class="dl-num">{item.row.bLine ?? ""}</span>
            <span class="dl-sign">{item.row.type === "add" ? "+" : item.row.type === "del" ? "−" : " "}</span>
            <span class="dl-text">{item.row.text || " "}</span>
          </div>
        {/if}
      {/each}
    {/if}
  </div>
</div>

<style>
  .diff-tool {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--panel);
  }
  .df-bar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    padding: 7px 14px;
    border-bottom: 1px solid var(--border);
    background: var(--panel-inset);
  }
  .df-check { display: inline-flex; align-items: center; gap: 5px; font-size: var(--text-xs); color: var(--text-dim); cursor: pointer; }
  .df-check input { accent-color: var(--accent); margin: 0; }
  .df-grow { flex: 1; }
  .df-stat { font-size: 11.5px; font-weight: var(--weight-medium); padding: 2px 7px; border-radius: var(--r-xs); }
  .df-stat.add { color: var(--ok); background: rgba(46, 196, 141, 0.1); }
  .df-stat.del { color: var(--danger); background: rgba(240, 98, 110, 0.1); }

  .df-inputs {
    flex-shrink: 0;
    height: 205px;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    border-bottom: 1px solid var(--border);
  }
  .df-in-col { display: flex; flex-direction: column; min-width: 0; min-height: 0; border-right: 1px solid var(--border); }
  .df-in-col:last-child { border-right: 0; }
  .df-col-head {
    display: flex; align-items: center; justify-content: space-between;
    padding: 3px 10px 3px 14px; height: 30px;
    font-size: 11px; color: var(--text-dim); background: var(--panel); border-bottom: 1px solid var(--border);
  }
  .df-acts { display: flex; gap: 2px; }
  .mini-btn { padding: 1px 6px; font-size: 11px; height: 22px; min-height: 22px; }
  .df-area {
    flex: 1; min-height: 0; width: 100%; resize: none; border: 0;
    padding: 8px 12px; background: var(--inset); color: var(--text-code);
    font-family: var(--mono); font-size: 12px; line-height: 1.55; outline: none;
  }

  .df-result-head {
    flex-shrink: 0; display: flex; align-items: center; justify-content: space-between;
    padding: 5px 14px; font-size: 11px; font-weight: var(--weight-semibold);
    color: var(--text-dim); background: var(--panel); border-bottom: 1px solid var(--border);
  }
  .df-res-lines { font-weight: var(--weight-regular); color: var(--text-faint); }

  .df-result {
    flex: 1; min-height: 0; overflow: auto;
    background: var(--panel-inset); font-family: var(--mono); font-size: 12px; line-height: 1.6;
  }
  .df-line { display: flex; min-width: max-content; padding-right: 16px; }
  .df-line.add { background: rgba(46, 196, 141, 0.11); color: var(--text-strong); }
  .df-line.del { background: rgba(240, 98, 110, 0.11); color: var(--text-strong); }
  .df-line.same { color: var(--text-dim); }
  .dl-num {
    width: 46px; flex-shrink: 0; text-align: right; padding-right: 8px;
    font-size: 10.5px; color: var(--text-faint); background: rgba(0, 0, 0, 0.06);
    user-select: none;
  }
  .dl-sign { width: 22px; flex-shrink: 0; text-align: center; font-weight: 600; user-select: none; }
  .df-line.add .dl-sign { color: var(--ok); }
  .df-line.del .dl-sign { color: var(--danger); }
  .dl-text { white-space: pre; }
  .df-fold-row {
    width: 100%; border: 0; border-top: 1px solid var(--border); border-bottom: 1px solid var(--border);
    background: var(--surface-1); color: var(--accent-ink); font-size: 11px;
    padding: 4px 12px; cursor: pointer; text-align: center;
  }
  .df-fold-row:hover { background: var(--accent-soft); }
  .df-empty { padding: 24px; text-align: center; color: var(--text-faint); font-family: var(--font-sans, sans-serif); }
  .df-same-tip { padding: 20px; text-align: center; color: var(--ok); font-size: var(--text-sm); }
</style>
