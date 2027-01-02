<script lang="ts">
  import { onMount } from "svelte";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import type { RunReportDetail, RunSummary, SelfTestItem } from "../types";
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";
  import { fmtDateTime, fmtMs, methodSlug } from "../format";

  interface Props {
    reportId: string;
    items: SelfTestItem[];
    onClose: () => void;
    onDone: (created: SelfTestItem[]) => void;
  }
  let { reportId, items, onClose, onDone }: Props = $props();

  let runs = $state<RunSummary[]>([]);
  let loading = $state(true);
  let loadErr = $state<string | null>(null);
  let selectedId = $state("");
  let detail = $state<RunReportDetail | null>(null);
  let detailLoading = $state(false);
  let onlyFailed = $state(false);
  // 默认跳过报告中已存在的用例 / 接口，避免重复生成
  let skipExisting = $state(true);
  let busy = $state(false);
  let loadSeq = 0;

  onMount(() => {
    void loadRuns();
  });

  async function loadRuns() {
    const pid = app.activeProjectId;
    if (!pid) {
      loading = false;
      return;
    }
    loading = true;
    loadErr = null;
    try {
      const list = await api.listRuns(pid, 50);
      runs = list ?? [];
      if (runs.length > 0) await selectRun(runs[0].id);
    } catch (e) {
      loadErr = errorText(e);
    } finally {
      loading = false;
    }
  }

  async function selectRun(id: string) {
    selectedId = id;
    detail = null;
    if (!id) return;
    const seq = ++loadSeq;
    detailLoading = true;
    try {
      const d = await api.getRun(id);
      if (seq === loadSeq) detail = d;
    } catch (e) {
      if (seq === loadSeq) {
        detail = null;
        app.toast("加载测试计划报告详情失败：" + errorText(e), "err");
      }
    } finally {
      if (seq === loadSeq) detailLoading = false;
    }
  }

  /** 当前自测报告里已绑定的用例 / 接口 ID，用于预览去重数量（与后端去重规则一致）。 */
  const existingIds = $derived.by(() => {
    const cases = new Set<string>();
    const ifaces = new Set<string>();
    for (const it of items) {
      for (const s of it.steps ?? []) {
        if (s.caseId) cases.add(s.caseId);
        else if (s.interfaceId) ifaces.add(s.interfaceId);
      }
    }
    return { cases, ifaces };
  });

  const candidateItems = $derived.by(() => {
    if (!detail) return [] as RunReportDetail["items"];
    return detail.items.filter((ri) => {
      if (onlyFailed && ri.ok) return false;
      if (!skipExisting) return true;
      const cid = ri.caseId ?? "";
      const iid = ri.interfaceId ?? "";
      if (cid) return !existingIds.cases.has(cid);
      if (iid) return !existingIds.ifaces.has(iid);
      return true;
    });
  });

  const skippedCount = $derived.by(() => {
    if (!detail) return 0;
    const base = detail.items.filter((ri) => !(onlyFailed && ri.ok)).length;
    return Math.max(0, base - candidateItems.length);
  });

  /** 按接口所属目录预览分组（仅用于预览，最终分类由后端按同一规则落库）。 */
  const groups = $derived.by(() => {
    const specMap = new Map(app.interfaces.map((s) => [s.id, s]));
    const folderMap = new Map(app.folders.map((f) => [f.id, f.name]));
    const map = new Map<string, { total: number; pass: number; bad: number }>();
    for (const ri of candidateItems) {
      const spec = ri.interfaceId ? specMap.get(ri.interfaceId) : undefined;
      const cat = (spec?.folderId ? folderMap.get(spec.folderId) : "") || "接口自测";
      const g = map.get(cat) ?? { total: 0, pass: 0, bad: 0 };
      g.total += 1;
      if (ri.ok) g.pass += 1;
      else g.bad += 1;
      map.set(cat, g);
    }
    return Array.from(map.entries()).map(([category, s]) => ({ category, ...s }));
  });

  async function doImport() {
    if (!selectedId || !detail || busy) return;
    busy = true;
    try {
      const res = await api.importSelftestFromRun(reportId, selectedId, onlyFailed, skipExisting);
      const parts = [`已导入 ${res.created.length} 个自测场景`];
      if (res.skippedExisting > 0) parts.push(`跳过已存在 ${res.skippedExisting} 项`);
      app.toast(parts.join("，"), res.created.length > 0 ? "ok" : "err");
      onDone(res.created);
      onClose();
    } catch (e) {
      app.toast("导入测试计划失败：" + errorText(e), "err");
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="从测试计划一键导入自测场景" width={940} onclose={onClose}>
  <div class="pi-wrap" data-testid="st-plan-import-modal">
    {#if loading}
      <p class="pi-empty">正在加载测试计划执行报告…</p>
    {:else if loadErr}
      <p class="pi-err" role="alert"><Icon name="warning" size={13} /> 加载失败：{loadErr}</p>
    {:else if runs.length === 0}
      <div class="pi-empty-box">
        <span class="pi-empty-ico"><Icon name="doc" size={22} /></span>
        <p>当前项目还没有测试计划执行报告</p>
        <span class="pi-empty-hint">请先到「测试」模块的「测试计划」中勾选目标接口 / 用例并执行一次，再回来一键整套导入（会自动带入实测结果与断言证据）。</span>
      </div>
    {:else}
      <div class="pi-layout">
        <aside class="pi-runs" aria-label="测试计划执行报告">
          <div class="pi-col-h">选择测试计划报告 <span class="num">{runs.length}</span></div>
          <div class="pi-run-list">
            {#each runs as r (r.id)}
              <button type="button" class={["pi-run", { active: selectedId === r.id }]} onclick={() => void selectRun(r.id)} title={r.name}>
                <div class="pi-run-top">
                  <span class="pi-run-name">{r.name || "测试计划"}</span>
                  <span class={["pi-run-tag", { bad: r.failed + r.errors > 0 }]}>{r.failed + r.errors > 0 ? "未全通过" : "全部通过"}</span>
                </div>
                <div class="pi-run-meta">
                  <span><Icon name="clock" size={10} /> {fmtDateTime(r.createdAt)}</span>
                  <span class="num">{fmtMs(r.durationMs)}</span>
                </div>
                <div class="pi-run-stats">
                  <span>共 <b class="num">{r.total}</b></span>
                  <span class="ok">通过 <b class="num">{r.passed}</b></span>
                  {#if r.failed > 0}<span class="bad">失败 <b class="num">{r.failed}</b></span>{/if}
                  {#if r.errors > 0}<span class="warn">错误 <b class="num">{r.errors}</b></span>{/if}
                </div>
              </button>
            {/each}
          </div>
        </aside>

        <section class="pi-detail">
          {#if detailLoading}
            <p class="pi-empty">正在加载执行明细…</p>
          {:else if !detail}
            <p class="pi-empty">选择左侧一份测试计划报告查看将导入的场景。</p>
          {:else}
            <div class="pi-opts">
              <label class="pi-check">
                <input type="checkbox" bind:checked={onlyFailed} />
                仅导入未通过项（失败 / 错误，共 {detail.run.failed + detail.run.errors} 项）
              </label>
              <label class="pi-check">
                <input type="checkbox" bind:checked={skipExisting} />
                跳过当前报告中已存在的用例 / 接口
              </label>
              <span class="pi-sum">
                预计导入 <b class="num">{candidateItems.length}</b> 项
                {#if skippedCount > 0}<span class="pi-skip">（跳过已存在 {skippedCount} 项）</span>{/if}
              </span>
            </div>

            {#if groups.length > 0}
              <div class="pi-groups">
                {#each groups as g (g.category)}
                  <span class="pi-group-chip" title={`${g.category}：共 ${g.total} 项，通过 ${g.pass}，未通过 ${g.bad}`}>
                    <Icon name="folder" size={10} /> {g.category} <b class="num">{g.total}</b>
                    {#if g.bad > 0}<i class="g-bad">{g.bad} 未过</i>{/if}
                  </span>
                {/each}
              </div>
            {/if}

            <div class="pi-preview">
              {#each candidateItems as ri (ri.id)}
                <div class={["pi-item", { bad: !ri.ok }]}>
                  <span class="pi-seq num">#{ri.seq}</span>
                  <span class={["method-badge", methodSlug(ri.method || "GET")]}>{ri.method || "GET"}</span>
                  <span class="pi-item-name">{ri.name || ri.url || "未命名"}</span>
                  {#if ri.caseId}<span class="pi-chip">用例</span>{:else}<span class="pi-chip iface">接口</span>{/if}
                  {#if ri.assertions.length > 0}
                    <span class="pi-item-assert num">{ri.assertions.filter((a) => a.passed).length}/{ri.assertions.length} 断言</span>
                  {/if}
                  <span class={["pi-item-st", ri.ok ? "ok" : "bad"]}>
                    <Icon name={ri.ok ? "checkCircle" : "xCircle"} size={11} /> {ri.ok ? "通过" : ri.error ? "错误" : "失败"}
                  </span>
                </div>
              {:else}
                <p class="pi-empty">
                  {onlyFailed ? "所选报告中没有失败 / 错误项。" : "没有需要导入的新场景（可取消勾选「跳过已存在」或切换其他报告）。"}
                </p>
              {/each}
            </div>
            <p class="pi-tip">导入后每个测试项生成一个自测场景：分类取接口所属目录，步骤自动绑定用例 / 接口，并写入 HTTP 状态、耗时、断言结果与响应证据，可在报告中继续逐项复核。</p>
          {/if}
        </section>
      </div>
    {/if}
  </div>

  {#snippet footer()}
    <button type="button" class="btn btn-ghost" onclick={onClose} disabled={busy}>取消</button>
    <button
      type="button"
      class="btn btn-primary"
      data-testid="st-plan-import-confirm"
      disabled={busy || !detail || candidateItems.length === 0}
      onclick={() => void doImport()}
    >
      <Icon name="download" size={13} /> {busy ? "导入中…" : `一键导入整套测试计划（${candidateItems.length} 项）`}
    </button>
  {/snippet}
</Modal>

<style>
  .pi-wrap {
    display: flex;
    flex-direction: column;
    min-height: 380px;
    max-height: 560px;
  }
  .pi-empty {
    padding: 22px 8px;
    text-align: center;
    font-size: var(--text-sm);
    color: var(--text-dim);
  }
  .pi-err {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--danger);
    font-size: var(--text-sm);
  }
  .pi-empty-box {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 36px 30px;
    text-align: center;
    color: var(--text-dim);
  }
  .pi-empty-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 44px;
    border-radius: var(--r-lg);
    background: var(--accent-soft);
    border: 1px solid var(--accent-border);
    color: var(--accent-ink);
  }
  .pi-empty-box p {
    margin: 0;
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
    color: var(--text);
  }
  .pi-empty-hint {
    max-width: 460px;
    font-size: var(--text-xs);
    line-height: var(--lh-loose);
  }
  .pi-layout {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 268px minmax(0, 1fr);
    gap: 12px;
  }
  .pi-runs {
    display: flex;
    flex-direction: column;
    min-height: 0;
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
    background: var(--panel-inset);
    overflow: hidden;
  }
  .pi-col-h {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 10px;
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--text-dim);
    border-bottom: 1px solid var(--border);
  }
  .pi-run-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 4px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .pi-run {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px 9px;
    border: 1px solid transparent;
    border-radius: var(--r-md);
    background: transparent;
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }
  .pi-run:hover {
    background: var(--hover);
  }
  .pi-run.active {
    background: var(--accent-soft);
    border-color: var(--accent-border);
  }
  .pi-run-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }
  .pi-run-name {
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pi-run-tag {
    flex-shrink: 0;
    padding: 1px 6px;
    border-radius: var(--r-full);
    font-size: 10.5px;
    background: rgba(12, 143, 97, 0.14);
    color: var(--ok);
  }
  .pi-run-tag.bad {
    background: rgba(220, 38, 38, 0.12);
    color: var(--danger);
  }
  .pi-run-meta {
    display: flex;
    justify-content: space-between;
    gap: 6px;
    font-size: 11px;
    color: var(--text-faint);
  }
  .pi-run-meta span {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }
  .pi-run-stats {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 8px;
    font-size: 11px;
    color: var(--text-dim);
  }
  .pi-run-stats .ok { color: var(--ok); }
  .pi-run-stats .bad { color: var(--danger); }
  .pi-run-stats .warn { color: var(--warn); }
  .pi-detail {
    display: flex;
    flex-direction: column;
    min-height: 0;
    gap: 8px;
  }
  .pi-opts {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 14px;
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--surface-1);
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .pi-check {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    cursor: pointer;
  }
  .pi-sum {
    margin-left: auto;
    color: var(--text);
  }
  .pi-sum b {
    color: var(--accent-ink);
  }
  .pi-skip {
    color: var(--text-faint);
  }
  .pi-groups {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }
  .pi-group-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 8px;
    border: 1px solid var(--border);
    border-radius: var(--r-full);
    background: var(--surface-1);
    font-size: 11px;
    color: var(--text-dim);
  }
  .pi-group-chip b {
    color: var(--text);
  }
  .g-bad {
    font-style: normal;
    color: var(--danger);
  }
  .pi-preview {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel-inset);
    padding: 4px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .pi-item {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 5px 8px;
    border-radius: var(--r-sm);
    background: var(--panel);
    font-size: var(--text-xs);
  }
  .pi-item.bad {
    border-left: 2px solid var(--danger);
  }
  .pi-seq {
    width: 26px;
    color: var(--text-faint);
    flex-shrink: 0;
  }
  .pi-item-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pi-chip {
    flex-shrink: 0;
    padding: 0 5px;
    border-radius: 3px;
    font-size: 10.5px;
    background: rgba(var(--accent-rgb), 0.14);
    color: var(--accent-ink);
  }
  .pi-chip.iface {
    background: var(--surface-2);
    color: var(--text-dim);
  }
  .pi-item-assert {
    flex-shrink: 0;
    color: var(--text-faint);
    font-size: 11px;
  }
  .pi-item-st {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    flex-shrink: 0;
    font-size: 11px;
  }
  .pi-item-st.ok { color: var(--ok); }
  .pi-item-st.bad { color: var(--danger); }
  .pi-tip {
    margin: 0;
    font-size: 11px;
    line-height: var(--lh-base);
    color: var(--text-faint);
  }
  .method-badge {
    flex-shrink: 0;
    width: 44px;
    text-align: center;
    font-size: 10px;
    font-weight: 700;
    padding: 1px 0;
    border-radius: 3px;
  }
</style>
