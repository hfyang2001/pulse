<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { save } from "@tauri-apps/plugin-dialog";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import type { RunReportDetail, RunSummary } from "../types";
  import Icon from "./Icon.svelte";
  import { fmtBytes, fmtDateTime, fmtMs, methodSlug, statusTone } from "../format";

  let runs = $state<RunSummary[]>([]);
  let loadingList = $state(false);
  let listErr = $state<string | null>(null);
  let selectedId = $state<string | null>(null);
  let detail = $state<RunReportDetail | null>(null);
  let loadingDetail = $state(false);
  let detailErr = $state<string | null>(null);
  let confirmDelete = $state(false);
  let exporting = $state(false);
  let exportingJunit = $state(false);
  let confirmTimer: number | null = null;
  let listSeq = 0;
  let detailSeq = 0;

  function resetConfirm() {
    confirmDelete = false;
    if (confirmTimer !== null) {
      window.clearTimeout(confirmTimer);
      confirmTimer = null;
    }
  }

  function armDelete() {
    confirmDelete = true;
    if (confirmTimer !== null) window.clearTimeout(confirmTimer);
    confirmTimer = window.setTimeout(() => {
      confirmDelete = false;
      confirmTimer = null;
    }, 3500);
  }

  async function loadRuns(pid: string | null) {
    const seq = ++listSeq;
    listErr = null;
    if (!pid) {
      runs = [];
      selectedId = null;
      detail = null;
      loadingList = false;
      return;
    }
    loadingList = true;
    try {
      const list = await api.listRuns(pid, 50);
      if (seq !== listSeq) return;
      runs = list;
      if (selectedId && !list.some((r) => r.id === selectedId)) {
        detailSeq++;
        selectedId = null;
        detail = null;
        loadingDetail = false;
        resetConfirm();
      }
    } catch (e) {
      if (seq === listSeq) {
        listErr = errorText(e);
        app.toast("加载测试报告失败：" + listErr, "err");
      }
    } finally {
      if (seq === listSeq) loadingList = false;
    }
  }

  $effect(() => {
    const pid = app.activeProjectId;
    untrack(() => {
      detailSeq++;
      detail = null;
      selectedId = null;
      loadingDetail = false;
      detailErr = null;
      resetConfirm();
      void loadRuns(pid);
    });
  });

  async function openRun(id: string) {
    if (selectedId === id && loadingDetail) return;
    const seq = ++detailSeq;
    selectedId = id;
    detail = null;
    detailErr = null;
    loadingDetail = true;
    resetConfirm();
    try {
      const d = await api.getRun(id);
      if (seq === detailSeq) detail = d;
    } catch (e) {
      if (seq === detailSeq) {
        detailErr = errorText(e);
        app.toast("加载报告详情失败：" + detailErr, "err");
      }
    } finally {
      if (seq === detailSeq) loadingDetail = false;
    }
  }

  async function onDeleteClick() {
    const id = selectedId;
    if (!id) return;
    if (!confirmDelete) {
      armDelete();
      return;
    }
    resetConfirm();
    try {
      await api.deleteRun(id);
      app.toast("测试报告已删除", "ok");
    } catch (e) {
      app.toast("删除测试报告失败：" + errorText(e), "err");
      return;
    }
    detailSeq++;
    selectedId = null;
    detail = null;
    detailErr = null;
    loadingDetail = false;
    await loadRuns(app.activeProjectId);
  }

  function safeFileName(name: string): string {
    const base = name.trim().replace(/[\\/:*?"<>|]/g, "_") || "test-report";
    return base.toLowerCase().endsWith(".json") ? base.slice(0, -5) : base;
  }

  async function exportJson() {
    if (!detail || exporting) return;
    const run = detail.run;
    exporting = true;
    try {
      const path = await save({
        defaultPath: safeFileName(run.name) + ".json",
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (!path) return;
      const out = await api.exportRunJson(run.id, path);
      app.toast("已导出报告：" + out, "ok");
    } catch (e) {
      app.toast("导出测试报告失败：" + errorText(e), "err");
    } finally {
      exporting = false;
    }
  }

  function junitFileName(name: string): string {
    const base = name.trim().replace(/[\\/:*?"<>|]/g, "_") || "test-report";
    const lower = base.toLowerCase();
    if (lower.endsWith(".xml")) return base;
    if (lower.endsWith(".json")) return base.slice(0, -5) + ".xml";
    return base + ".xml";
  }

  async function exportJunit() {
    if (!detail || exportingJunit) return;
    const run = detail.run;
    exportingJunit = true;
    try {
      const path = await save({
        defaultPath: junitFileName(run.name),
        filters: [{ name: "JUnit XML", extensions: ["xml"] }],
      });
      if (!path) return;
      const out = await api.exportRunJunit(run.id, path);
      app.toast("已导出 JUnit 报告：" + out, "ok");
    } catch (e) {
      app.toast("导出 JUnit 报告失败：" + errorText(e), "err");
    } finally {
      exportingJunit = false;
    }
  }

  onDestroy(() => {
    resetConfirm();
    listSeq++;
    detailSeq++;
  });
</script>

<div class="tr">
  <aside class="rep-list" aria-label="测试报告列表">
    <div class="list-head">
      <span class="list-title">
        <span class="list-ico"><Icon name="doc" size={13} /></span>
        报告列表
        <span class="pill num">{runs.length}</span>
      </span>
      <button
        type="button"
        class="icon-btn sm"
        onclick={() => loadRuns(app.activeProjectId)}
        disabled={loadingList || !app.activeProjectId}
        title="刷新"
        aria-label="刷新测试报告列表"
      >
        <span class={["spin-wrap", { spinning: loadingList }]}><Icon name="refresh" size={14} /></span>
      </button>
    </div>
    {#if listErr}
      <div class="list-err" title={listErr}><Icon name="warning" size={12} /> <span>{listErr}</span></div>
    {/if}
    {#if loadingList && runs.length === 0}
      <div class="list-loading">
        <span class="skeleton sk-row"></span>
        <span class="skeleton sk-row"></span>
        <span class="skeleton sk-row"></span>
      </div>
    {:else if runs.length === 0}
      <div class="list-empty">
        <span class="empty-ico"><Icon name="doc" size={18} /></span>
        <p class="empty-title">暂无测试报告</p>
        <p class="hint">先在「测试计划」中执行一次</p>
      </div>
    {:else}
      <div class="items-scroll">
        {#each runs as r (r.id)}
          <button
            type="button"
            class={["rep-item", { active: selectedId === r.id }]}
            onclick={() => openRun(r.id)}
            title={r.name || "测试计划"}
          >
            <div class="rep-top">
              <span class="rep-name">{r.name || "测试计划"}</span>
              <span class={["tag", r.failed + r.errors > 0 ? "danger" : "ok"]}>
                <Icon name={r.failed + r.errors > 0 ? "xCircle" : "checkCircle"} size={11} />
                {r.failed + r.errors > 0 ? "未全部通过" : "全部通过"}
              </span>
            </div>
            <div class="rep-meta">
              <span class="rep-time"><Icon name="clock" size={11} /><span class="num">{fmtDateTime(r.createdAt)}</span></span>
              <span class="rep-dur">耗时 <b class="num">{fmtMs(r.durationMs)}</b></span>
            </div>
            <div class="rep-badges">
              <span class="rep-b"><span class="rb-k">共</span><b class="num">{r.total}</b></span>
              <span class="rep-b ok"><span class="rb-k">通过</span><b class="num">{r.passed}</b></span>
              {#if r.failed > 0}<span class="rep-b bad"><span class="rb-k">失败</span><b class="num">{r.failed}</b></span>{/if}
              {#if r.errors > 0}<span class="rep-b warn"><span class="rb-k">错误</span><b class="num">{r.errors}</b></span>{/if}
            </div>
          </button>
        {/each}
      </div>
    {/if}
  </aside>

  <section class="rep-detail">
    {#if loadingDetail}
      <div class="det-empty">
        <span class="spin"><Icon name="loader" size={16} /></span>
        <p class="empty-title">正在加载报告详情…</p>
      </div>
    {:else if detailErr}
      <div class="det-errcard" role="alert">
        <span class="err-ico"><Icon name="warning" size={15} /></span>
        <p>加载报告详情失败：{detailErr}</p>
        {#if selectedId}
          <button type="button" class="btn btn-sm" onclick={() => { const id = selectedId; if (id) void openRun(id); }}>重试</button>
        {/if}
      </div>
    {:else if !detail}
      <div class="det-empty">
        <span class="empty-ico"><Icon name="doc" size={20} /></span>
        <p class="empty-title">{runs.length === 0 ? "暂无测试报告" : "选择左侧的一份报告查看详情"}</p>
        <p class="hint">{runs.length === 0 ? "先在「测试计划」中执行一次" : "可查看汇总统计、逐条明细并导出 JSON"}</p>
      </div>
    {:else}
      <div class="det-head">
        <div class="det-title">
          <span class="det-ico"><Icon name="doc" size={15} /></span>
          <div class="det-title-txt">
            <h4>{detail.run.name || "测试计划"}</h4>
            <span class="det-time"><Icon name="clock" size={11} /> {fmtDateTime(detail.run.createdAt)}</span>
          </div>
          <span class={["tag", detail.run.failed + detail.run.errors > 0 ? "danger" : "ok"]}>
            <Icon name={detail.run.failed + detail.run.errors > 0 ? "xCircle" : "checkCircle"} size={11} />
            {detail.run.failed + detail.run.errors > 0 ? "未全部通过" : "全部通过"}
          </span>
        </div>
        <div class="det-actions">
          <button type="button" class="btn btn-subtle" onclick={exportJson} disabled={exporting}>
            <Icon name="download" size={13} /> {exporting ? "导出中…" : "导出 JSON…"}
          </button>
          <button type="button" class="btn btn-subtle" onclick={exportJunit} disabled={exportingJunit}>
            <Icon name="download" size={13} /> {exportingJunit ? "导出中…" : "导出 JUnit…"}
          </button>
          <button type="button" class="btn btn-danger" onclick={onDeleteClick}>
            <Icon name={confirmDelete ? "warning" : "trash"} size={13} /> {confirmDelete ? "确认删除？" : "删除报告"}
          </button>
        </div>
      </div>

      <div class="summary">
        <div class="sum-cell">
          <span class="sum-lbl"><Icon name="list" size={11} /> 总数</span>
          <b class="num">{detail.run.total}</b>
        </div>
        <div class="sum-cell ok">
          <span class="sum-lbl"><Icon name="checkCircle" size={11} /> 通过</span>
          <b class="num">{detail.run.passed}</b>
        </div>
        <div class="sum-cell bad">
          <span class="sum-lbl"><Icon name="xCircle" size={11} /> 失败</span>
          <b class="num">{detail.run.failed}</b>
        </div>
        <div class="sum-cell warn">
          <span class="sum-lbl"><Icon name="warning" size={11} /> 错误</span>
          <b class="num">{detail.run.errors}</b>
        </div>
        <div class="sum-cell">
          <span class="sum-lbl"><Icon name="clock" size={11} /> 总耗时</span>
          <b class="num">{fmtMs(detail.run.durationMs)}</b>
        </div>
      </div>

      {#if detail.items.length === 0}
        <div class="det-empty">
          <span class="empty-ico"><Icon name="list" size={18} /></span>
          <p class="empty-title">本次报告没有明细条目</p>
        </div>
      {:else}
        <div class="items-head">
          <span class="section-title"><Icon name="list" size={12} /> 执行明细</span>
          <span class="pill num">{detail.items.length}</span>
        </div>
        <div class="items">
          {#each detail.items as it, i (it.id + ":" + it.seq + ":" + i)}
            <div class={["item", { bad: !it.ok }]}>
              <div class="item-head">
                <span class="seq num">#{it.seq}</span>
                <span class={["method-badge", methodSlug(it.method)]}>{it.method}</span>
                <span class="item-name" title={it.url}>{it.name || it.url || "未命名"}</span>
                {#if it.caseId}<span class="tag">用例</span>{/if}
                {#if it.status != null}
                  <span class={["status-chip", "s-" + statusTone(it.status)]}>{it.status}</span>
                {/if}
                <span class={["verdict-chip", it.ok ? "ok" : "bad"]}>
                  <Icon name={it.ok ? "checkCircle" : "xCircle"} size={12} />{it.ok ? "通过" : "失败"}
                </span>
                <span class="item-metrics">
                  <span class="item-meta" title="耗时"><Icon name="clock" size={11} /> <span class="num">{fmtMs(it.totalMs)}</span></span>
                  <span class="item-meta" title="响应大小"><Icon name="box" size={11} /> <span class="num">{fmtBytes(it.sizeBytes)}</span></span>
                </span>
              </div>
              {#if it.url}<div class="item-url mono" title={it.url}>{it.url}</div>{/if}
              {#if it.error}
                <div class="item-err"><Icon name="warning" size={12} /> <span>{it.error}</span></div>
              {/if}
              {#if it.assertions.length > 0}
                <div class="item-sect">
                  <div class="mini-head"><span class="section-title"><Icon name="shield" size={11} /> 断言</span></div>
                  {#each it.assertions as a, ai (ai)}
                    <div class={["mini-res", a.passed ? "ok" : "bad"]}>
                      <span class="mr-ico"><Icon name={a.passed ? "checkCircle" : "xCircle"} size={12} /></span>
                      <span class="mr-k">{a.kind}</span>
                      <span class="mr-m">{a.message}</span>
                      {#if a.expected || a.actual}
                        <span class="mr-v mono"><span class="rv-k">期望</span> {a.expected || "—"} <span class="rv-sep">·</span> <span class="rv-k">实际</span> {a.actual || "—"}</span>
                      {/if}
                    </div>
                  {/each}
                </div>
              {/if}
              {#if it.extracts.length > 0}
                <div class="item-sect">
                  <div class="mini-head"><span class="section-title"><Icon name="braces" size={11} /> 提取</span></div>
                  {#each it.extracts as x, xi (xi)}
                    <div class={["mini-res", x.ok ? "ok" : "bad"]}>
                      <span class="mr-ico"><Icon name={x.ok ? "checkCircle" : "xCircle"} size={12} /></span>
                      <span class="mr-k">{x.variable || "（未命名）"}</span>
                      <span class="mr-m mono">{x.value || "（空）"}</span>
                      <span class="mr-v">{x.scope}{x.message ? " · " + x.message : ""}</span>
                    </div>
                  {/each}
                </div>
              {/if}
              {#if it.requestJson || it.responsePreview}
                <details class="item-details">
                  <summary><span class="det-caret"><Icon name="chevronRight" size={12} /></span> 请求 / 响应详情</summary>
                  {#if it.requestJson}
                    <div class="det-lbl">请求</div>
                    <pre class="pre">{it.requestJson.slice(0, 4000)}</pre>
                  {/if}
                  {#if it.responsePreview}
                    <div class="det-lbl">响应预览（前 4000 字符）</div>
                    <pre class="pre">{it.responsePreview.slice(0, 4000)}</pre>
                  {/if}
                </details>
              {/if}
            </div>
          {/each}
        </div>
      {/if}
    {/if}
  </section>
</div>

<style>
  @keyframes tr-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @keyframes tr-in {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }
  .spin {
    display: inline-flex;
    animation: tr-spin 0.9s linear infinite;
  }
  .spin-wrap {
    display: inline-flex;
  }
  .spin-wrap.spinning {
    animation: tr-spin 0.9s linear infinite;
  }

  .tr {
    height: 100%;
    min-height: 0;
    display: grid;
    grid-template-columns: 284px minmax(0, 1fr);
    gap: var(--sp-6);
  }
  .rep-list {
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    padding: var(--sp-4);
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
  }
  .list-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    padding: var(--sp-1) var(--sp-2) var(--sp-3);
    border-bottom: 1px solid var(--divider);
  }
  .list-title {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-3);
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    color: var(--text-dim);
  }
  .list-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    border-radius: var(--r-sm);
    background: var(--accent-soft);
    border: 1px solid var(--accent-border);
    color: var(--accent-ink);
  }
  .list-err {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-3) var(--sp-4);
    border-radius: var(--r-sm);
    background: rgba(251, 113, 133, 0.1);
    border: 1px solid rgba(251, 113, 133, 0.25);
    color: var(--danger);
    font-size: var(--text-xs);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .list-err span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .list-loading {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-2);
  }
  .sk-row {
    display: block;
    height: 58px;
    border-radius: var(--r-md);
  }
  .list-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-9) var(--sp-5);
    text-align: center;
  }
  .empty-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    border-radius: var(--r-lg);
    background: var(--surface-2);
    border: 1px solid var(--border);
    color: var(--text-faint);
  }
  .empty-title {
    margin: 0;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .list-empty .hint {
    margin: 0;
  }
  .items-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding-right: var(--sp-1);
  }
  .rep-item {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: var(--sp-3);
    width: 100%;
    padding: var(--sp-4) var(--sp-5);
    border-radius: var(--r-md);
    border: 1px solid transparent;
    background: transparent;
    color: var(--text);
    text-align: left;
    cursor: pointer;
    transition:
      background var(--dur-1) var(--ease),
      border-color var(--dur-1) var(--ease),
      transform var(--dur-1) var(--ease);
  }
  .rep-item::before {
    content: "";
    position: absolute;
    left: 0;
    top: 8px;
    bottom: 8px;
    width: 2.5px;
    border-radius: var(--r-full);
    background: var(--grad-line-v);
    opacity: 0;
    transform: scaleY(0.4);
    transition:
      opacity var(--dur-2) var(--ease),
      transform var(--dur-2) var(--ease);
  }
  .rep-item:hover {
    background: var(--hover);
  }
  .rep-item:active {
    transform: scale(0.992);
  }
  .rep-item.active {
    background: rgba(var(--accent-rgb), 0.13);
    border-color: rgba(var(--accent-rgb), 0.32);
    box-shadow: inset 0 1px 0 rgba(var(--tint), 0.06);
  }
  .rep-item.active::before {
    opacity: 1;
    transform: scaleY(1);
  }
  .rep-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    width: 100%;
  }
  .rep-name {
    min-width: 0;
    flex: 1;
    font-size: var(--text-base);
    font-weight: var(--weight-medium);
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .rep-item.active .rep-name {
    color: var(--text-strong);
    font-weight: var(--weight-semibold);
  }
  .rep-top .tag {
    flex-shrink: 0;
    height: 20px;
    font-size: var(--text-2xs);
    gap: 3px;
  }
  .rep-meta {
    display: flex;
    align-items: center;
    gap: var(--sp-5);
    flex-wrap: wrap;
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .rep-time {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    white-space: nowrap;
  }
  .rep-time .num {
    font-family: var(--mono);
  }
  .rep-dur {
    white-space: nowrap;
  }
  .rep-dur b {
    font-family: var(--mono);
    font-weight: var(--weight-semibold);
    color: var(--text-dim);
  }
  .rep-badges {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    flex-wrap: wrap;
  }
  .rep-b {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 20px;
    padding: 0 var(--sp-3);
    border-radius: var(--r-xs);
    background: var(--surface-2);
    border: 1px solid var(--border);
    font-size: var(--text-2xs);
    color: var(--text-dim);
    white-space: nowrap;
  }
  .rb-k {
    color: var(--text-faint);
  }
  .rep-b b {
    font-family: var(--mono);
    font-weight: var(--weight-semibold);
  }
  .rep-b.ok {
    color: var(--ok);
    background: rgba(52, 211, 153, 0.1);
    border-color: rgba(52, 211, 153, 0.26);
  }
  .rep-b.ok .rb-k {
    color: var(--ok);
  }
  .rep-b.bad {
    color: var(--danger);
    background: rgba(251, 113, 133, 0.1);
    border-color: rgba(251, 113, 133, 0.26);
  }
  .rep-b.bad .rb-k {
    color: var(--danger);
  }
  .rep-b.warn {
    color: var(--warn);
    background: rgba(251, 191, 36, 0.1);
    border-color: rgba(251, 191, 36, 0.26);
  }
  .rep-b.warn .rb-k {
    color: var(--warn);
  }
  .rep-detail {
    min-height: 0;
    overflow-y: auto;
    padding-right: var(--sp-2);
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
  }
  .det-empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--sp-4);
    padding: 56px 20px;
    text-align: center;
    border: 1px dashed var(--border-strong);
    border-radius: var(--r-lg);
    background: var(--surface-1);
  }
  .det-empty .empty-title {
    font-size: var(--text-md);
    color: var(--text-dim);
  }
  .det-empty .hint {
    margin: 0;
  }
  .det-errcard {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    padding: var(--sp-5) var(--sp-6);
    border-radius: var(--r-lg);
    border: 1px solid rgba(251, 113, 133, 0.28);
    background: rgba(251, 113, 133, 0.07);
  }
  .err-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    flex-shrink: 0;
    border-radius: var(--r-md);
    background: rgba(251, 113, 133, 0.14);
    color: var(--danger);
  }
  .det-errcard p {
    flex: 1;
    margin: 0;
    font-size: var(--text-sm);
    color: var(--danger);
    word-break: break-word;
  }
  .det-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-5);
    flex-wrap: wrap;
    padding: var(--sp-5) var(--sp-6);
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
  }
  .det-title {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    min-width: 0;
    flex-wrap: wrap;
  }
  .det-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 30px;
    height: 30px;
    flex-shrink: 0;
    border-radius: var(--r-md);
    background: var(--grad-soft);
    border: 1px solid var(--accent-border);
    color: var(--accent-ink);
  }
  .det-title-txt {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .det-title-txt h4 {
    margin: 0;
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    line-height: var(--lh-tight);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 360px;
  }
  .det-time {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-xs);
    color: var(--text-faint);
    white-space: nowrap;
  }
  .det-title .tag {
    flex-shrink: 0;
  }
  .det-actions {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    flex-wrap: wrap;
  }
  .summary {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: var(--sp-4);
  }
  .sum-cell {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-4) var(--sp-5);
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-1);
  }
  .sum-lbl {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    color: var(--text-faint);
    white-space: nowrap;
  }
  .sum-cell b {
    font-family: var(--mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--text-xl);
    font-weight: var(--weight-semibold);
    line-height: var(--lh-tight);
    color: var(--text-strong);
  }
  .sum-cell.ok {
    border-color: rgba(52, 211, 153, 0.28);
    background: rgba(52, 211, 153, 0.07);
  }
  .sum-cell.ok .sum-lbl,
  .sum-cell.ok b {
    color: var(--ok);
  }
  .sum-cell.bad {
    border-color: rgba(251, 113, 133, 0.28);
    background: rgba(251, 113, 133, 0.07);
  }
  .sum-cell.bad .sum-lbl,
  .sum-cell.bad b {
    color: var(--danger);
  }
  .sum-cell.warn {
    border-color: rgba(251, 191, 36, 0.28);
    background: rgba(251, 191, 36, 0.07);
  }
  .sum-cell.warn .sum-lbl,
  .sum-cell.warn b {
    color: var(--warn);
  }
  .items-head {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: 0 var(--sp-1);
  }
  .items {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
  }
  .item {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-5) var(--sp-6);
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
    animation: tr-in var(--dur-3) var(--ease-out);
    transition:
      border-color var(--dur-2) var(--ease),
      background var(--dur-2) var(--ease);
  }
  .item:hover {
    border-color: var(--border-strong);
  }
  .item.bad {
    border-color: rgba(251, 113, 133, 0.28);
    background: linear-gradient(180deg, rgba(251, 113, 133, 0.055), var(--surface-1) 50%);
  }
  .item-head {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    flex-wrap: wrap;
  }
  .seq {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 30px;
    height: 20px;
    padding: 0 var(--sp-3);
    border-radius: var(--r-xs);
    background: var(--surface-2);
    border: 1px solid var(--border);
    font-family: var(--mono);
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    color: var(--text-faint);
  }
  .method-badge {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 19px;
    padding: 0 var(--sp-3);
    border-radius: var(--r-xs);
    font-family: var(--mono);
    font-size: var(--text-2xs);
    font-weight: var(--weight-bold);
    letter-spacing: var(--tracking-wide);
    background: var(--surface-2);
    border: 1px solid var(--border);
    flex-shrink: 0;
  }
  .item-name {
    min-width: 0;
    flex: 1;
    font-size: var(--text-base);
    font-weight: var(--weight-medium);
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .item-head .tag {
    flex-shrink: 0;
    height: 20px;
    font-size: var(--text-2xs);
  }
  .status-chip {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 42px;
    height: 22px;
    padding: 0 var(--sp-4);
    border-radius: var(--r-sm);
    background: var(--surface-2);
    border: 1px solid var(--border);
    font-family: var(--mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--text-sm);
    font-weight: var(--weight-bold);
    flex-shrink: 0;
  }
  .status-chip.s-ok {
    background: rgba(52, 211, 153, 0.12);
    border-color: rgba(52, 211, 153, 0.28);
  }
  .status-chip.s-redirect {
    background: rgba(56, 189, 248, 0.12);
    border-color: rgba(56, 189, 248, 0.28);
  }
  .status-chip.s-client {
    background: rgba(251, 191, 36, 0.12);
    border-color: rgba(251, 191, 36, 0.28);
  }
  .status-chip.s-server {
    background: rgba(251, 113, 133, 0.12);
    border-color: rgba(251, 113, 133, 0.28);
  }
  .verdict-chip {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    height: 22px;
    padding: 0 var(--sp-4);
    border-radius: var(--r-full);
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    border: 1px solid transparent;
    white-space: nowrap;
    flex-shrink: 0;
  }
  .verdict-chip.ok {
    color: var(--ok);
    background: rgba(52, 211, 153, 0.12);
    border-color: rgba(52, 211, 153, 0.28);
  }
  .verdict-chip.bad {
    color: var(--danger);
    background: rgba(251, 113, 133, 0.12);
    border-color: rgba(251, 113, 133, 0.28);
  }
  .item-metrics {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-5);
    flex-shrink: 0;
  }
  .item-meta {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-xs);
    color: var(--text-dim);
    white-space: nowrap;
  }
  .item-meta .num {
    font-family: var(--mono);
  }
  .item-url {
    font-size: var(--text-xs);
    color: var(--text-faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .item-err {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    padding: var(--sp-3) var(--sp-4);
    border-radius: var(--r-sm);
    background: rgba(251, 113, 133, 0.08);
    border: 1px solid rgba(251, 113, 133, 0.22);
    color: var(--danger);
    font-size: var(--text-sm);
    line-height: var(--lh-base);
    word-break: break-word;
  }
  .item-sect {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .mini-head {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
  }
  .mini-head .section-title {
    color: var(--text-dim);
  }
  .mini-res {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    flex-wrap: wrap;
    padding: var(--sp-3) var(--sp-4);
    border-radius: var(--r-sm);
    border: 1px solid transparent;
    background: var(--surface-2);
    font-size: var(--text-sm);
  }
  .mini-res.bad {
    background: rgba(251, 113, 133, 0.09);
    border-color: rgba(251, 113, 133, 0.22);
  }
  .mr-ico {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--ok);
  }
  .mini-res.bad .mr-ico {
    color: var(--danger);
  }
  .mr-k {
    font-family: var(--mono);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
    white-space: nowrap;
  }
  .mr-m {
    min-width: 0;
    flex: 1;
    color: var(--text);
    word-break: break-word;
  }
  .mini-res.bad .mr-m {
    color: var(--danger);
    font-weight: var(--weight-medium);
  }
  .mr-v {
    font-size: var(--text-xs);
    color: var(--text-dim);
    overflow-wrap: anywhere;
  }
  .rv-k {
    color: var(--text-faint);
  }
  .rv-sep {
    color: var(--text-faint);
    margin: 0 2px;
  }
  .item-details summary {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-3);
    cursor: pointer;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--accent-ink);
    padding: var(--sp-1) 0;
    user-select: none;
    list-style: none;
  }
  .item-details summary::-webkit-details-marker {
    display: none;
  }
  .det-caret {
    display: inline-flex;
    transition: transform var(--dur-2) var(--ease);
  }
  .item-details[open] .det-caret {
    transform: rotate(90deg);
  }
  .det-lbl {
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    color: var(--text-faint);
    margin: var(--sp-4) 0 var(--sp-2);
  }
  .pre {
    margin: 0 0 var(--sp-3);
    padding: var(--sp-4) var(--sp-5);
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--inset);
    color: var(--text-code);
    font-family: var(--mono);
    font-size: var(--text-xs);
    line-height: var(--lh-loose);
    white-space: pre-wrap;
    word-break: break-word;
    max-height: 240px;
    overflow: auto;
  }
</style>
