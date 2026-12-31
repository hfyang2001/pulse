<script lang="ts">
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import { copyText } from "../format";
  import Icon from "./Icon.svelte";
  import VirtualList from "./VirtualList.svelte";
  import type { JsonNode } from "../types";

  interface Row {
    node: JsonNode;
    depth: number;
    expanded: boolean;
    loading: boolean;
    path: string;
    isIndex: boolean;
  }

  interface RevealTarget {
    nodeId: number;
    ancestors: number[];
    seq: number;
  }

  let {
    docId,
    note = null,
    reveal = null,
  }: { docId: string; note?: string | null; reveal?: RevealTarget | null } = $props();

  let rows = $state<Row[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let bodyTruncated = $state(false);
  let loadedCount = $state(0);
  let expandingAll = $state(false);
  let scrollIndex = $state<number | null>(null);
  let scrollSeq = $state(0);
  let highlightId = $state<number | null>(null);
  let inspect = $state<Row | null>(null);

  let rootIsArray = false;
  let expanded = new Set<number>();
  let childCache = new Map<number, JsonNode[]>();
  let revealSeq = 0;
  let hlTimer: number | null = null;

  const MAX_EXPAND_ALL = 800;
  const LONG_VALUE_CHARS = 80;

  function isContainer(n: JsonNode): boolean {
    return n.kind === "object" || n.kind === "array";
  }

  function isIndexKey(key: string): boolean {
    return /^[0-9]+$/.test(key);
  }

  function isJsIdent(key: string): boolean {
    return /^[A-Za-z_$][A-Za-z0-9_$]*$/.test(key);
  }

  function bracketKey(key: string): string {
    return "['" + key.replace(/\\/g, "\\\\").replace(/'/g, "\\'") + "']";
  }

  function topPath(arrayRoot: boolean, key: string): string {
    return arrayRoot ? "$[" + key + "]" : "$." + key;
  }

  function childPath(parentPath: string, parentKind: string, key: string): string {
    if (parentKind === "array") return parentPath + "[" + key + "]";
    if (isJsIdent(key)) return parentPath + "." + key;
    return parentPath + bracketKey(key);
  }

  function makeRows(nodes: JsonNode[], depth: number, parentPath: string | null, parentKind: string): Row[] {
    return nodes.map((n) => {
      const arrayParent = parentKind === "array";
      return {
        node: n,
        depth,
        expanded: false,
        loading: false,
        path: parentPath === null ? topPath(rootIsArray, n.key) : childPath(parentPath, parentKind, n.key),
        isIndex: parentPath === null ? rootIsArray : arrayParent,
      };
    });
  }

  function guides(depth: number): number[] {
    const out: number[] = [];
    for (let i = 0; i < depth; i++) out.push(i);
    return out;
  }

  function isLongValue(row: Row): boolean {
    if (isContainer(row.node)) return false;
    const p = row.node.preview || "";
    return p.length > LONG_VALUE_CHARS || p.includes("\n") || !!row.node.truncated;
  }

  $effect(() => {
    const id = docId;
    let cancelled = false;
    rows = [];
    loading = true;
    error = null;
    bodyTruncated = false;
    loadedCount = 0;
    rootIsArray = false;
    expanded = new Set<number>();
    childCache = new Map<number, JsonNode[]>();
    revealSeq = 0;
    highlightId = null;
    scrollIndex = null;
    inspect = null;
    api
      .jsonRoot(id)
      .then((nodes) => {
        if (cancelled) return;
        rootIsArray = nodes.length > 0 && nodes.every((n, i) => n.key === String(i));
        rows = makeRows(nodes, 0, null, rootIsArray ? "array" : "object");
        loadedCount = nodes.length;
        loading = false;
      })
      .catch((e) => {
        if (cancelled) return;
        error = errorText(e);
        loading = false;
      });
    return () => {
      cancelled = true;
      if (hlTimer !== null) {
        clearTimeout(hlTimer);
        hlTimer = null;
      }
    };
  });

  async function expandAt(index: number): Promise<boolean> {
    const row = rows[index];
    if (!row || !isContainer(row.node)) return false;
    const n = row.node;
    if (n.childrenCount === 0) return false;
    if (expanded.has(n.id)) return true;
    expanded.add(n.id);
    let kids = childCache.get(n.id);
    if (!kids) {
      rows[index] = { ...row, loading: true };
      try {
        kids = await api.jsonChildren(docId, n.id);
        childCache.set(n.id, kids);
      } catch (e) {
        error = errorText(e);
        expanded.delete(n.id);
        const i2 = rows.findIndex((r) => r.node.id === n.id);
        if (i2 >= 0) rows[i2] = { ...rows[i2], loading: false };
        return false;
      }
    }
    const cur = rows.findIndex((r) => r.node.id === n.id);
    if (cur < 0) return false;
    if (rows[cur].expanded) return true;
    const parentRow = rows[cur];
    const depth = parentRow.depth + 1;
    rows[cur] = { ...parentRow, expanded: true, loading: false };
    const additions = makeRows(kids ?? [], depth, parentRow.path, n.kind);
    rows.splice(cur + 1, 0, ...additions);
    loadedCount += additions.length;
    if ((kids ?? []).some((k) => k.truncated)) bodyTruncated = true;
    return true;
  }

  function collapseAt(index: number) {
    const row = rows[index];
    if (!row) return;
    const n = row.node;
    if (!expanded.has(n.id)) return;
    expanded.delete(n.id);
    let end = index + 1;
    while (end < rows.length && rows[end].depth > row.depth) end++;
    rows.splice(index + 1, end - index - 1);
    rows[index] = { ...row, expanded: false, loading: false };
  }

  async function toggle(index: number) {
    const row = rows[index];
    if (!row || !isContainer(row.node) || row.node.childrenCount === 0) return;
    if (expanded.has(row.node.id)) collapseAt(index);
    else await expandAt(index);
  }

  function collapseAll() {
    expanded = new Set<number>();
    rows = rows.filter((r) => r.depth === 0).map((r) => ({ ...r, expanded: false, loading: false }));
    highlightId = null;
    inspect = null;
  }

  async function expandAll() {
    if (expandingAll) return;
    expandingAll = true;
    try {
      let guard = 0;
      while (rows.length < MAX_EXPAND_ALL && guard < 400) {
        const idx = rows.findIndex(
          (r) => isContainer(r.node) && r.node.childrenCount > 0 && !r.expanded && !r.loading,
        );
        if (idx < 0) break;
        await expandAt(idx);
        guard++;
      }
    } finally {
      expandingAll = false;
    }
  }

  async function revealTo(target: RevealTarget) {
    for (const anc of target.ancestors) {
      const idx = rows.findIndex((r) => r.node.id === anc);
      if (idx < 0) continue;
      if (!rows[idx].expanded) await expandAt(idx);
    }
    const idx = rows.findIndex((r) => r.node.id === target.nodeId);
    if (idx < 0) return;
    scrollIndex = idx;
    scrollSeq += 1;
    highlightId = target.nodeId;
    if (hlTimer !== null) clearTimeout(hlTimer);
    hlTimer = window.setTimeout(() => {
      highlightId = null;
      hlTimer = null;
    }, 2400);
  }

  $effect(() => {
    const rv = reveal;
    const isLoading = loading;
    void rows.length;
    if (!rv || isLoading || rv.seq === revealSeq) return;
    revealSeq = rv.seq;
    void revealTo(rv);
  });

  async function copyVal(row: Row) {
    if (await copyText(row.node.preview)) app.toast("已复制值", "ok");
    else app.toast("复制失败：剪贴板不可用", "err");
  }

  async function copyPath(row: Row) {
    if (await copyText(row.path)) app.toast("已复制路径 " + row.path, "ok");
    else app.toast("复制失败：剪贴板不可用", "err");
  }

  function openInspect(row: Row) {
    inspect = row;
  }

  function copyInspect() {
    if (inspect) void copyVal(inspect);
  }
</script>

{#snippet jsonRow(row: Row, index: number)}
  <div
    class={["jrow", { hl: highlightId === row.node.id }]}
    style="padding-left: {12 + row.depth * 16}px"
    role="button"
    tabindex="0"
    data-node={row.node.id}
    data-path={row.path}
    onclick={() => toggle(index)}
    onkeydown={(e) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        toggle(index);
      }
    }}
  >
    {#each guides(row.depth) as g (g)}
      <span class="guide" style="left: {19 + g * 16}px" aria-hidden="true"></span>
    {/each}
    <span class={["chev", { open: row.expanded }]}>
      {#if isContainer(row.node) && row.node.childrenCount > 0}
        <Icon name="chevronRight" size={12} stroke={2.2} />
      {/if}
    </span>
    {#if row.node.key !== ""}
      <span class={["key", { index: row.isIndex || isIndexKey(row.node.key) }]} title={row.path}>{row.node.key}</span><span class="colon">:</span>
    {/if}
    {#if isContainer(row.node)}
      <span class="brace">{row.node.kind === "object" ? "{" : "["}</span>
      {#if row.expanded}
        <span class="summary">{row.loading ? "加载中…" : ""}</span>
        <span class="ellipsis">…</span>
        <span class="brace">{row.node.kind === "object" ? "}" : "]"}</span>
      {:else if row.loading}
        <span class="summary">加载中…</span>
      {:else}
        <span class="summary">{row.node.kind === "object" ? row.node.totalChildren + " 个字段" : row.node.totalChildren + " 项"}</span>
        <span class="brace">{row.node.kind === "object" ? "}" : "]"}</span>
      {/if}
    {:else if row.node.kind === "string"}
      <span class={["v-string", { long: isLongValue(row) }]} title={isLongValue(row) ? "值过长，可通过右侧操作查看完整值" : undefined}>"{row.node.preview}"</span>
    {:else if row.node.kind === "number"}
      <span class="v-number">{row.node.preview}</span>
    {:else if row.node.kind === "bool"}
      <span class="v-bool">{row.node.preview}</span>
    {:else}
      <span class="v-null">{row.node.preview || "null"}</span>
    {/if}
    {#if row.node.truncated}<span class="cut">已截断</span>{/if}
    <span class="jacts">
      {#if isLongValue(row)}
        <button
          class="jact"
          title="查看完整值"
          aria-label="查看完整值"
          onclick={(e) => {
            e.stopPropagation();
            openInspect(row);
          }}
          onkeydown={(e) => e.stopPropagation()}
        >
          <Icon name="expand" size={11} />
        </button>
      {/if}
      {#if isContainer(row.node) && row.node.childrenCount > 0}
        <button
          class="jact"
          title={row.expanded ? "折叠节点" : "展开节点"}
          aria-label={row.expanded ? "折叠节点" : "展开节点"}
          onclick={(e) => {
            e.stopPropagation();
            void toggle(index);
          }}
          onkeydown={(e) => e.stopPropagation()}
        >
          <Icon name={row.expanded ? "chevronDown" : "chevronRight"} size={11} />
        </button>
      {/if}
      {#if !isContainer(row.node)}
        <button
          class="jact"
          title="复制值"
          aria-label="复制值"
          onclick={(e) => {
            e.stopPropagation();
            void copyVal(row);
          }}
          onkeydown={(e) => e.stopPropagation()}
        >
          <Icon name="copy" size={11} />
        </button>
      {/if}
      <button
        class="jact"
        title={"复制路径 " + row.path}
        aria-label="复制路径"
        onclick={(e) => {
          e.stopPropagation();
          void copyPath(row);
        }}
        onkeydown={(e) => e.stopPropagation()}
      >
        <Icon name="link" size={11} />
      </button>
    </span>
  </div>
{/snippet}

<div class="tree">
  <div class="tree-bar">
    <span class="tag accent jtag"><Icon name="braces" size={11} /> JSON</span>
    <span class="info">已载入 <b class="num">{loadedCount}</b> 个节点 · 按需展开，解析与索引均在 Rust 侧完成</span>
    {#if rows.length > 0}
      <button class="btn btn-ghost btn-sm" onclick={expandAll} disabled={expandingAll || rows.length >= MAX_EXPAND_ALL} title="展开全部节点（最多 800 个）">
        <Icon name="expandAll" size={12} />
        <span>{expandingAll ? "展开中…" : "展开全部"}</span>
      </button>
      <button class="btn btn-ghost btn-sm" onclick={collapseAll} title="折叠全部节点">
        <Icon name="collapseAll" size={12} />
        <span>全部折叠</span>
      </button>
    {/if}
  </div>
  {#if note}
    <div class="note">
      <span class="note-ic"><Icon name="info" size={13} /></span>
      <span>{note}</span>
    </div>
  {/if}
  {#if error && rows.length > 0}
    <div class="tree-err">
      <span class="tree-err-ic"><Icon name="warning" size={13} /></span>
      <span>{error}</span>
    </div>
  {/if}
  <div class="tree-body">
    {#if loading}
      <div class="tree-loading" aria-label="正在载入 JSON 树">
        {#each [0, 1, 2, 3, 4, 5] as n (n)}
          <div class="sk-row" style="padding-left: {14 + (n % 3) * 16}px">
            <span class="skeleton sk-chev"></span>
            <span class="skeleton sk-key" style="width: {64 + ((n * 37) % 70)}px"></span>
            <span class="skeleton sk-val" style="width: {90 + ((n * 53) % 140)}px"></span>
          </div>
        {/each}
      </div>
    {:else if rows.length === 0}
      <div class="tree-blank">
        <div class={["blank-ic", { err: !!error }]}>
          <Icon name={error ? "warning" : "braces"} size={20} />
        </div>
        <p>{error ? "无法解析 JSON" : note ? "已回退到原始视图" : "空对象或空数组"}</p>
        {#if error}
          <span class="blank-err selectable">{error}</span>
        {:else}
          <span>{note ? "当前内容无法构建 JSON 树，请在「原始」视图中查看完整内容" : "该 JSON 不包含任何可展示的键值"}</span>
        {/if}
      </div>
    {:else}
      <VirtualList items={rows} rowHeight={24} row={jsonRow} scrollToIndex={scrollIndex} scrollSeq={scrollSeq} />
    {/if}
  </div>
  {#if bodyTruncated}
    <div class="cut-bar">
      <span class="cut-ic"><Icon name="warning" size={13} /></span>
      <span>部分节点超出 60,000 个节点的上限，未全部展开；完整数据请切换到「原始」视图</span>
    </div>
  {/if}
  {#if inspect}
    <div class="val-pop ui-pop" role="dialog" aria-label="节点完整值">
      <div class="vp-head">
        <span class="vp-kind">{inspect.node.kind}</span>
        <span class="vp-path mono truncate" title={inspect.path}>{inspect.path}</span>
        <button class="icon-btn sm" onclick={() => (inspect = null)} title="关闭" aria-label="关闭值预览">
          <Icon name="close" size={12} />
        </button>
      </div>
      <pre class="vp-body mono selectable">{inspect.node.preview}</pre>
      <div class="vp-foot">
        <span class="vp-hint">
          <span class="vp-hint-ic"><Icon name="info" size={11} /></span>
          {#if inspect.node.truncated}
            值过长，此处仅展示前段内容，完整内容请查看「原始」视图
          {:else}
            共 {inspect.node.preview.length} 个字符
          {/if}
        </span>
        <button class="btn btn-sm btn-subtle" onclick={copyInspect}>
          <Icon name="copy" size={12} /> 复制值
        </button>
      </div>
    </div>
  {/if}
</div>

<style>
  .tree {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .tree-bar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px 6px 12px;
    border-bottom: 1px solid var(--border);
    background: rgba(var(--tint), 0.015);
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .jtag {
    flex-shrink: 0;
    gap: 4px;
  }
  .info {
    flex: 1;
    min-width: 0;
    color: var(--text-faint);
    font-size: var(--text-xs);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .info b {
    color: var(--text-dim);
    font-family: var(--mono);
    font-weight: var(--weight-semibold);
  }
  .tree-bar .btn {
    flex-shrink: 0;
  }
  .note {
    flex-shrink: 0;
    display: flex;
    align-items: flex-start;
    gap: 6px;
    padding: 6px 14px;
    border-bottom: 1px solid var(--border);
    background: var(--surface-1);
    color: var(--text-dim);
    font-size: var(--text-xs);
    line-height: var(--lh-base);
  }
  .note-ic {
    display: inline-flex;
    flex-shrink: 0;
    margin-top: 1px;
    color: var(--text-faint);
  }
  .tree-err {
    flex-shrink: 0;
    display: flex;
    align-items: flex-start;
    gap: 6px;
    padding: 6px 14px;
    border-bottom: 1px solid rgba(251, 113, 133, 0.2);
    background: rgba(251, 113, 133, 0.07);
    color: var(--text);
    font-size: var(--text-xs);
    line-height: var(--lh-base);
  }
  .tree-err-ic {
    display: inline-flex;
    flex-shrink: 0;
    margin-top: 1px;
    color: var(--danger);
  }
  :global([data-theme="light"]) .tree-err-ic {
    color: #be123c;
  }
  .tree-body {
    flex: 1;
    min-height: 0;
  }
  .tree-loading {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 0;
  }
  .sk-row {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 18px;
    padding-right: 12px;
  }
  .sk-chev {
    width: 10px;
    height: 10px;
    border-radius: 3px;
    flex-shrink: 0;
  }
  .sk-key {
    height: 10px;
    flex-shrink: 0;
    max-width: 40%;
  }
  .sk-val {
    height: 10px;
    flex-shrink: 1;
    min-width: 0;
  }
  .tree-blank {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 36px 20px;
    text-align: center;
    color: var(--text-faint);
    font-size: var(--text-sm);
  }
  .blank-ic {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 44px;
    margin-bottom: 2px;
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--grad-soft);
    color: var(--accent-ink);
  }
  .blank-ic.err {
    background: rgba(251, 113, 133, 0.1);
    border-color: rgba(251, 113, 133, 0.28);
    color: var(--danger);
  }
  :global([data-theme="light"]) .blank-ic.err {
    color: #be123c;
  }
  .tree-blank p {
    margin: 0;
    font-size: var(--text-base);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .tree-blank span {
    max-width: 360px;
    font-size: var(--text-xs);
    line-height: var(--lh-base);
  }
  .blank-err {
    color: var(--danger);
    font-family: var(--mono);
    word-break: break-all;
  }
  :global([data-theme="light"]) .blank-err {
    color: #be123c;
  }
  .cut-bar {
    flex-shrink: 0;
    display: flex;
    align-items: flex-start;
    gap: 6px;
    padding: 6px 14px;
    border-top: 1px solid rgba(251, 191, 36, 0.2);
    background: rgba(251, 191, 36, 0.08);
    color: var(--text);
    font-size: var(--text-xs);
    line-height: var(--lh-base);
  }
  .cut-ic {
    display: inline-flex;
    flex-shrink: 0;
    margin-top: 1px;
    color: var(--warn);
  }
  :global([data-theme="light"]) .cut-ic {
    color: #b45309;
  }
  .jrow {
    position: relative;
    display: flex;
    align-items: center;
    gap: 4px;
    height: 24px;
    padding-right: 8px;
    font-family: var(--mono);
    font-size: var(--text-sm);
    line-height: 1;
    white-space: nowrap;
    overflow: hidden;
    cursor: pointer;
    outline: none;
    transition: background var(--dur-1) var(--ease);
  }
  .jrow:hover {
    background: var(--hover);
  }
  .jrow:hover .guide {
    background: var(--border);
  }
  .jrow:focus-visible {
    background: rgba(var(--accent-rgb), 0.1);
    box-shadow: inset 2px 0 0 rgba(var(--accent-rgb), 0.55);
  }
  .jrow.hl {
    background: linear-gradient(90deg, rgba(var(--accent-rgb), 0.24), rgba(var(--accent-rgb), 0.06));
    box-shadow: inset 3px 0 0 var(--accent), inset 0 0 0 1px rgba(var(--accent-rgb), 0.26);
    animation: hlPulse var(--dur-4) var(--ease);
  }
  @keyframes hlPulse {
    from {
      filter: brightness(1.4);
    }
    to {
      filter: none;
    }
  }
  .guide {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 1px;
    background: var(--divider);
    pointer-events: none;
    transition: background var(--dur-1) var(--ease);
  }
  .chev {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 14px;
    height: 14px;
    flex-shrink: 0;
    color: var(--text-faint);
    transition: transform var(--dur-2) var(--ease-spring), color var(--dur-1) var(--ease);
  }
  .chev.open {
    transform: rotate(90deg);
    color: var(--accent-ink);
  }
  .key {
    color: var(--syn-key);
    flex-shrink: 0;
    max-width: 46%;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .key.index {
    color: var(--syn-prop);
    opacity: 0.85;
  }
  .colon {
    margin-right: 2px;
    color: var(--syn-punct);
    flex-shrink: 0;
  }
  .brace {
    color: var(--syn-brace);
    flex-shrink: 0;
  }
  .summary {
    color: var(--syn-comment);
    font-size: var(--text-2xs);
    font-family: var(--font);
    flex-shrink: 0;
  }
  .ellipsis {
    color: var(--syn-punct);
    flex-shrink: 0;
  }
  .v-string {
    color: var(--syn-string);
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .v-string.long {
    mask-image: linear-gradient(90deg, #000 86%, transparent);
    -webkit-mask-image: linear-gradient(90deg, #000 86%, transparent);
  }
  .v-number {
    color: var(--syn-number);
    flex-shrink: 0;
  }
  .v-bool {
    color: var(--syn-bool);
    font-weight: var(--weight-medium);
    flex-shrink: 0;
  }
  .v-null {
    color: var(--syn-punct);
    font-style: italic;
    flex-shrink: 0;
  }
  .cut {
    display: inline-flex;
    align-items: center;
    height: 16px;
    margin-left: 6px;
    padding: 0 5px;
    border-radius: var(--r-xs);
    border: 1px solid rgba(251, 191, 36, 0.3);
    background: rgba(251, 191, 36, 0.1);
    color: var(--syn-escape);
    font-family: var(--font);
    font-size: var(--text-2xs);
    font-weight: var(--weight-medium);
    flex-shrink: 0;
  }
  .jacts {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
    padding-left: 8px;
    opacity: 0;
    transform: translateX(4px);
    transition: opacity var(--dur-1) var(--ease), transform var(--dur-2) var(--ease);
  }
  .jrow:hover .jacts,
  .jrow:focus-within .jacts {
    opacity: 1;
    transform: none;
  }
  .jact {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 18px;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: var(--r-xs);
    background: var(--surface-2);
    color: var(--text-dim);
    cursor: pointer;
    transition:
      background var(--dur-1) var(--ease),
      color var(--dur-1) var(--ease),
      border-color var(--dur-1) var(--ease);
  }
  .jact:hover {
    background: var(--accent-soft);
    border-color: var(--accent-border);
    color: var(--accent-ink);
  }
  .val-pop {
    position: absolute;
    left: 12px;
    right: 12px;
    bottom: 12px;
    z-index: 5;
    display: flex;
    flex-direction: column;
    max-width: 560px;
    max-height: 62%;
    margin-left: auto;
    overflow: hidden;
    background: var(--popover);
    animation: popIn var(--dur-2) var(--ease-out);
  }
  @keyframes popIn {
    from {
      opacity: 0;
      transform: translateY(6px) scale(0.985);
    }
  }
  .vp-head {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 8px 8px 12px;
    border-bottom: 1px solid var(--divider);
  }
  .vp-kind {
    flex-shrink: 0;
    padding: 1px 6px;
    border-radius: var(--r-xs);
    border: 1px solid var(--accent-border);
    background: var(--accent-soft);
    color: var(--accent-ink);
    font-family: var(--mono);
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: 0.03em;
  }
  .vp-path {
    flex: 1;
    min-width: 0;
    color: var(--syn-key);
    font-size: var(--text-xs);
  }
  .vp-body {
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: 10px 12px;
    overflow: auto;
    color: var(--text-code);
    font-size: var(--text-sm);
    line-height: 1.6;
    white-space: pre-wrap;
    word-break: break-word;
    user-select: text;
  }
  .vp-foot {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 7px 10px 7px 12px;
    border-top: 1px solid var(--divider);
    background: var(--surface-1);
  }
  .vp-hint {
    display: inline-flex;
    align-items: flex-start;
    gap: 4px;
    min-width: 0;
    font-size: var(--text-2xs);
    line-height: 1.5;
    color: var(--text-faint);
  }
  .vp-hint-ic {
    display: inline-flex;
    flex-shrink: 0;
    margin-top: 1px;
  }
  .vp-foot .btn {
    flex-shrink: 0;
  }
</style>
