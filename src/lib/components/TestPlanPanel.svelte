<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import type { RunItemDetail, RunPlanPayload, RunProgressEvent, RunReportDetail, TestCase, TestDataset } from "../types";
  import Icon from "./Icon.svelte";
  import Select, { type SelectOption } from "./Select.svelte";
  import { fmtBytes, fmtMs, methodSlug, statusTone } from "../format";

  let selectedIds = $state<string[]>([]);
  let includeCases = $state(true);
  let concurrencyText = $state("4");
  let loopsText = $state("1");
  let intervalText = $state("0");
  let stopOnFailure = $state(false);
  let datasets = $state<TestDataset[]>([]);
  let datasetId = $state("");
  let projectCases = $state<TestCase[]>([]);
  let selectedChannels = $state<string[]>([]);

  let running = $state(false);
  let items = $state<RunItemDetail[]>([]);
  let done = $state(0);
  let total = $state(0);
  let report = $state<RunReportDetail | null>(null);
  let error = $state<string | null>(null);

  let unlisten: UnlistenFn | undefined;
  let destroyed = false;
  let datasetSeq = 0;

  const ifaces = $derived(app.interfaces);
  const selectedIfaces = $derived(ifaces.filter((i) => selectedIds.includes(i.id)));
  const percent = $derived(total > 0 ? Math.min(100, Math.round((done / total) * 100)) : 0);
  const reportBad = $derived(report ? report.run.failed + report.run.errors : 0);
  const datasetOptions = $derived(buildDatasetOptions(datasets));
  const projectChannels = $derived.by(() => {
    const set = new Set<string>();
    for (const c of projectCases) {
      if ((c.channel ?? "").trim()) set.add(c.channel!.trim());
      for (const tg of c.tags ?? []) if (tg.trim()) set.add(tg.trim());
      for (const v of c.variants ?? []) {
        if (v.enabled !== false && (v.channel ?? "").trim()) set.add(v.channel.trim());
      }
    }
    return Array.from(set).sort();
  });

  function toggleChannel(ch: string) {
    selectedChannels = selectedChannels.includes(ch)
      ? selectedChannels.filter((x) => x !== ch)
      : [...selectedChannels, ch];
  }

  async function loadProjectCasesForFilter(pid: string | null) {
    if (!pid) {
      projectCases = [];
      return;
    }
    try {
      const list = await api.listProjectCases(pid);
      if (app.activeProjectId === pid) projectCases = list;
    } catch {
      projectCases = [];
    }
  }

  function buildDatasetOptions(list: TestDataset[]): SelectOption[] {
    if (list.length === 0) return [];
    const opts: SelectOption[] = [{ value: "", label: "不使用数据集", hint: "单次执行" }];
    for (const d of list) {
      opts.push({
        value: d.id,
        label: d.name || "未命名数据集",
        hint: d.columns.length + " 列 × " + d.rows.length + " 行",
        icon: "database",
      });
    }
    return opts;
  }

  async function loadDatasets(pid: string | null) {
    const seq = ++datasetSeq;
    if (!pid) {
      datasets = [];
      datasetId = "";
      return;
    }
    try {
      const list = await api.listDatasets(pid);
      if (seq !== datasetSeq || destroyed) return;
      datasets = Array.isArray(list) ? list : [];
      if (datasetId && !datasets.some((d) => d.id === datasetId)) datasetId = "";
    } catch (e) {
      if (seq !== datasetSeq || destroyed) return;
      datasets = [];
      app.toast("加载数据集列表失败：" + errorText(e), "err");
    }
  }

  $effect(() => {
    const pid = app.activeProjectId;
    untrack(() => {
      datasetId = "";
      datasets = [];
      void loadDatasets(pid);
      void loadProjectCasesForFilter(pid);
      selectedChannels = [];
    });
  });

  function folderName(folderId: string | null): string {
    if (!folderId) return "";
    return app.folders.find((f) => f.id === folderId)?.name ?? "";
  }

  function toggle(id: string, on: boolean) {
    if (on) {
      if (!selectedIds.includes(id)) selectedIds = [...selectedIds, id];
    } else {
      selectedIds = selectedIds.filter((x) => x !== id);
    }
  }

  function selectAll() {
    selectedIds = ifaces.map((i) => i.id);
  }

  function clearAll() {
    selectedIds = [];
  }

  function clampNum(text: string, def: number, min: number, max: number): number {
    const v = Math.floor(Number(text));
    if (!Number.isFinite(v)) return def;
    return Math.min(max, Math.max(min, v));
  }

  async function start() {
    if (running) return;
    const pid = app.activeProjectId;
    if (!pid) {
      app.toast("请先选择项目", "err");
      return;
    }
    const ids = selectedIfaces.map((i) => i.id);
    if (ids.length === 0) {
      app.toast("请至少勾选一个目标接口", "err");
      return;
    }
    const payload: RunPlanPayload = {
      projectId: pid,
      envId: app.activeEnvId ?? null,
      interfaceIds: ids,
      caseIds: [],
      folderId: null,
      includeCases,
      channels: selectedChannels,
      concurrency: clampNum(concurrencyText, 4, 1, 16),
      loops: clampNum(loopsText, 1, 1, 100),
      intervalMs: clampNum(intervalText, 0, 0, 60000),
      stopOnFailure,
      datasetId: datasetId || null,
    };
    concurrencyText = String(payload.concurrency);
    loopsText = String(payload.loops);
    intervalText = String(payload.intervalMs);

    running = true;
    error = null;
    report = null;
    items = [];
    done = 0;
    total = 0;

    unlisten?.();
    unlisten = undefined;
    try {
      unlisten = await listen<RunProgressEvent>("pulse://run-progress", (event) => {
        if (destroyed) return;
        const p = event.payload;
        done = p.done;
        total = p.total;
        items = [p.item, ...items];
      });
    } catch {
      unlisten = undefined;
    }

    try {
      const res = await api.runTestPlan(payload);
      if (!destroyed) {
        report = res;
        items = [...res.items].sort((a, b) => b.seq - a.seq);
        done = res.run.total;
        total = res.run.total;
        const bad = res.run.failed + res.run.errors;
        app.toast(
          bad > 0
            ? `测试计划完成：通过 ${res.run.passed}，失败 ${res.run.failed}，错误 ${res.run.errors}`
            : `测试计划完成：全部通过（${res.run.passed}）`,
          bad > 0 ? "err" : "ok",
        );
      }
    } catch (e) {
      if (!destroyed) {
        const msg = errorText(e);
        error = msg;
        app.toast("测试计划执行失败：" + msg, "err");
      }
    } finally {
      unlisten?.();
      unlisten = undefined;
      if (!destroyed) running = false;
    }
  }

  onDestroy(() => {
    destroyed = true;
    unlisten?.();
    unlisten = undefined;
  });
</script>

<div class="tp">
  <section class="cfg">
    <div class="sec-head">
      <div class="sec-title-wrap">
        <span class="sec-ico"><Icon name="target" size={13} /></span>
        <h4>目标接口</h4>
        <span class="count-chip">
          <span class="cc-k">已选</span>
          <b class="num">{selectedIfaces.length}</b>
          <span class="cc-sep">/</span>
          <span class="num cc-total">{ifaces.length}</span>
        </span>
        <span class="env-hint">
          <Icon name="globe" size={12} />
          {app.activeEnvId ? "使用当前选中的环境变量" : "未选择环境"}
        </span>
      </div>
      <div class="cfg-actions">
        <button type="button" class="btn btn-ghost btn-sm" onclick={selectAll} disabled={ifaces.length === 0 || running}>
          <Icon name="check" size={12} /> 全选
        </button>
        <button type="button" class="btn btn-ghost btn-sm" onclick={clearAll} disabled={selectedIfaces.length === 0 || running}>
          清空
        </button>
      </div>
    </div>

    {#if ifaces.length === 0}
      <div class="cfg-empty">
        <span class="empty-ico"><Icon name="layers" size={18} /></span>
        <p>当前项目暂无接口，请先保存接口后再配置测试计划。</p>
      </div>
    {:else}
      <div class="if-list">
        {#each ifaces as it (it.id)}
          <label class={["if-item", { active: selectedIds.includes(it.id), locked: running }]}>
            <input
              type="checkbox"
              checked={selectedIds.includes(it.id)}
              onchange={(e) => toggle(it.id, e.currentTarget.checked)}
              disabled={running}
            />
            <span class={["method-badge", methodSlug(it.method)]}>{it.method}</span>
            <span class="if-name" title={it.url}>{it.name || it.url || "未命名接口"}</span>
            {#if folderName(it.folderId)}
              <span class="tag folder-tag"><Icon name="folder" size={10} />{folderName(it.folderId)}</span>
            {/if}
          </label>
        {/each}
      </div>
    {/if}

    <div class="cfg-divider"></div>

    <div class="sec-head">
      <div class="sec-title-wrap">
        <span class="sec-ico"><Icon name="sliders" size={13} /></span>
        <h4>执行参数</h4>
        <span class="sec-hint">控制并发、循环与请求间隔，运行期间不可修改</span>
      </div>
    </div>

    <div class="cfg-nums">
      <label class="num-field">
        <span class="num-lbl"><span>并发数</span><span class="range num">1–16</span></span>
        <span class="num-wrap">
          <input
            class="input mono num-input"
            type="number"
            min="1"
            max="16"
            value={concurrencyText}
            oninput={(e) => (concurrencyText = e.currentTarget.value)}
            disabled={running}
          />
          <span class="unit">个</span>
        </span>
      </label>
      <label class="num-field">
        <span class="num-lbl"><span>循环次数</span><span class="range num">1–100</span></span>
        <span class="num-wrap">
          <input
            class="input mono num-input"
            type="number"
            min="1"
            max="100"
            value={loopsText}
            oninput={(e) => (loopsText = e.currentTarget.value)}
            disabled={running}
          />
          <span class="unit">次</span>
        </span>
      </label>
      <label class="num-field">
        <span class="num-lbl"><span>请求间隔</span><span class="range num">0–60000</span></span>
        <span class="num-wrap">
          <input
            class="input mono num-input"
            type="number"
            min="0"
            max="60000"
            value={intervalText}
            oninput={(e) => (intervalText = e.currentTarget.value)}
            disabled={running}
          />
          <span class="unit">ms</span>
        </span>
      </label>
      <div class="run-btn-wrap">
        <button
          type="button"
          class="btn btn-primary btn-lg run-btn"
          onclick={start}
          disabled={running || selectedIfaces.length === 0}
        >
          {#if running}
            <span class="spin"><Icon name="loader" size={14} /></span>
          {:else}
            <Icon name="play" size={14} />
          {/if}
          {running ? "执行中…" : "开始执行"}
        </button>
      </div>
    </div>

    <div class="dataset-row">
      <div class="ds-field">
        <span class="num-lbl"><span>数据集</span><span class="range">可选</span></span>
        <Select
          value={datasetId}
          options={datasetOptions}
          onchange={(v) => (datasetId = v)}
          placeholder={datasets.length === 0 ? "暂无数据集" : "不使用数据集"}
          disabled={running || datasets.length === 0}
          size="md"
          ariaLabel="测试数据集"
          width="100%"
        />
      </div>
      <p class="ds-hint">
        {#if datasets.length === 0}
          暂无数据集，请先在「数据集」页签中新建或导入。
        {:else if datasetId}
          按所选数据集的每一行逐行迭代，列名作为临时变量（最高优先级）。
        {:else}
          选择后按数据行逐行迭代，列名作为临时变量。
        {/if}
      </p>
    </div>

    {#if projectChannels.length > 0}
      <div class="ch-pick-row">
        <span class="ch-pick-lbl">按标签 / 渠道过滤（可选）</span>
        <div class="ch-pick-chips">
          <button
            type="button"
            class={["ch-p", { active: selectedChannels.length === 0 }]}
            onclick={() => (selectedChannels = [])}
          >全部标签</button>
          {#each projectChannels as ch (ch)}
            <button type="button" class={["ch-p mono", { active: selectedChannels.includes(ch) }]} onclick={() => toggleChannel(ch)}>{ch}</button>
          {/each}
        </div>
      </div>
    {/if}

    <div class="cfg-opts">
      <label class={["switch opt-switch", { locked: running }]}>
        <input type="checkbox" bind:checked={includeCases} disabled={running} />
        <span class="track"></span>
        <span class="opt-txt">同时运行所选接口下的用例</span>
      </label>
        {#if includeCases}<span class="var-note">含参数变体的用例按每个启用参数组独立展开</span>{/if}
      <label class={["switch opt-switch", { locked: running }]}>
        <input type="checkbox" bind:checked={stopOnFailure} disabled={running} />
        <span class="track"></span>
        <span class="opt-txt">失败即停<span class="opt-sub">遇到失败或错误后不再派发后续请求</span></span>
      </label>
    </div>
  </section>

  {#if running || items.length > 0 || report || error}
    <section class="prog">
      <div class="prog-top">
        <div class="bar" role="progressbar" aria-valuenow={percent} aria-valuemin="0" aria-valuemax="100">
          <div class={["fill", { done: !running && report !== null && reportBad === 0, run: running }]} style="width: {percent}%"></div>
        </div>
        <span class="pct num">{percent}%</span>
      </div>
      <div class="stats">
        <div class="stat">
          <span class="stat-k">进度</span>
          <span class="stat-v num">{done}<em> / </em>{total || "…"}</span>
        </div>
        <div class="stat ok">
          <span class="stat-k">通过</span>
          <span class="stat-v num">{report ? report.run.passed : "—"}</span>
        </div>
        <div class="stat bad">
          <span class="stat-k">失败</span>
          <span class="stat-v num">{report ? report.run.failed : "—"}</span>
        </div>
        <div class="stat warn">
          <span class="stat-k">错误</span>
          <span class="stat-v num">{report ? report.run.errors : "—"}</span>
        </div>
        <div class="stat">
          <span class="stat-k">总耗时</span>
          <span class="stat-v num">{report ? fmtMs(report.run.durationMs) : "—"}</span>
        </div>
      </div>
      {#if running || report}
        <div class="prog-foot">
          {#if running}<span class="running"><i></i> 运行中</span>{/if}
          {#if report}
            <span class="saved-tag"><Icon name="doc" size={12} /> 已保存报告：{report.run.name}</span>
          {/if}
        </div>
      {/if}
      {#if error}
        <div class="err-box" role="alert"><Icon name="warning" size={14} /> <span>{error}</span></div>
      {/if}
    </section>

    {#if items.length > 0}
      <div class="items-head">
        <span class="section-title"><Icon name="list" size={12} /> 执行结果</span>
        <span class="pill num">{items.length}</span>
      </div>
      <div class="items">
        {#each items as it, i (it.id + ":" + it.seq + ":" + i)}
          <div class={["item", { bad: !it.ok }]}>
            <div class="item-head">
              <span class="seq num">#{it.seq}</span>
              <span class={["method-badge", methodSlug(it.method)]}>{it.method}</span>
              <span class="item-name" title={it.url}>{it.name || it.url || "未命名"}</span>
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
            {#if it.responsePreview || it.requestJson}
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
</div>

<style>
  @keyframes tp-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @keyframes tp-blink {
    50% {
      opacity: 0.25;
    }
  }
  @keyframes tp-in {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }
  .spin {
    display: inline-flex;
    animation: tp-spin 0.9s linear infinite;
  }

  .tp {
    height: 100%;
    min-height: 0;
    overflow-y: auto;
    padding-right: var(--sp-2);
    display: flex;
    flex-direction: column;
    gap: var(--sp-6);
  }
  .cfg {
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
    padding: var(--sp-6);
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
  }
  .sec-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-4);
    flex-wrap: wrap;
  }
  .sec-title-wrap {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    flex-wrap: wrap;
    min-width: 0;
  }
  .sec-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    flex-shrink: 0;
    border-radius: var(--r-sm);
    background: var(--accent-soft);
    border: 1px solid var(--accent-border);
    color: var(--accent-ink);
  }
  .sec-title-wrap h4 {
    margin: 0;
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    line-height: var(--lh-tight);
    white-space: nowrap;
  }
  .count-chip {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    height: 22px;
    padding: 0 var(--sp-4);
    border-radius: var(--r-full);
    background: var(--surface-2);
    border: 1px solid var(--border);
    font-size: var(--text-xs);
    color: var(--text-dim);
    white-space: nowrap;
  }
  .cc-k {
    color: var(--text-faint);
    font-size: var(--text-2xs);
  }
  .count-chip b {
    color: var(--accent-ink);
    font-family: var(--mono);
    font-weight: var(--weight-bold);
  }
  .cc-sep {
    color: var(--text-faint);
  }
  .cc-total {
    font-family: var(--mono);
    color: var(--text-faint);
  }
  .env-hint {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-xs);
    color: var(--text-faint);
    white-space: nowrap;
  }
  .sec-hint {
    font-size: var(--text-xs);
    color: var(--text-faint);
    line-height: var(--lh-base);
  }
  .cfg-actions {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .cfg-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-7) var(--sp-6);
    text-align: center;
    border: 1px dashed var(--border-strong);
    border-radius: var(--r-md);
    background: var(--panel-inset);
  }
  .cfg-empty p {
    margin: 0;
    font-size: var(--text-sm);
    line-height: var(--lh-loose);
    color: var(--text-faint);
  }
  .empty-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    border-radius: var(--r-md);
    background: var(--surface-2);
    border: 1px solid var(--border);
    color: var(--text-faint);
  }
  .if-list {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(250px, 1fr));
    gap: var(--sp-3);
    max-height: 192px;
    overflow-y: auto;
    padding: var(--sp-1) var(--sp-2) var(--sp-1) var(--sp-1);
  }
  .if-item {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    min-width: 0;
    padding: var(--sp-4) var(--sp-5);
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-1);
    cursor: pointer;
    transition:
      background var(--dur-1) var(--ease),
      border-color var(--dur-1) var(--ease),
      box-shadow var(--dur-2) var(--ease);
  }
  .if-item:hover {
    background: var(--hover);
    border-color: var(--border-strong);
  }
  .if-item.active {
    background: rgba(var(--accent-rgb), 0.1);
    border-color: rgba(var(--accent-rgb), 0.32);
    box-shadow: inset 0 1px 0 rgba(var(--tint), 0.06);
  }
  .if-item.active:hover {
    background: rgba(var(--accent-rgb), 0.15);
  }
  .if-item.locked {
    cursor: not-allowed;
    opacity: 0.72;
  }
  .if-item input[type="checkbox"] {
    flex-shrink: 0;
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
  .if-name {
    min-width: 0;
    flex: 1;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .folder-tag {
    flex-shrink: 0;
    max-width: 96px;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: var(--text-2xs);
    height: 18px;
    padding: 0 var(--sp-3);
  }
  .cfg-divider {
    height: 1px;
    background: var(--divider);
  }
  .cfg-nums {
    display: flex;
    align-items: flex-end;
    gap: var(--sp-5);
    flex-wrap: wrap;
  }
  .num-field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    width: 150px;
  }
  .num-lbl {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .range {
    font-size: var(--text-2xs);
    color: var(--text-faint);
    padding: 0 var(--sp-2);
    height: 16px;
    display: inline-flex;
    align-items: center;
    border-radius: var(--r-xs);
    background: var(--surface-2);
    border: 1px solid var(--border);
  }
  .num-wrap {
    position: relative;
    display: block;
  }
  .num-input {
    width: 100%;
    padding-right: 38px;
    font-family: var(--mono);
    font-size: var(--text-base);
    text-align: left;
  }
  .num-wrap input[type="number"]::-webkit-inner-spin-button,
  .num-wrap input[type="number"]::-webkit-outer-spin-button {
    -webkit-appearance: none;
    appearance: none;
    margin: 0;
  }
  .unit {
    position: absolute;
    right: var(--sp-4);
    top: 50%;
    transform: translateY(-50%);
    font-size: var(--text-2xs);
    color: var(--text-faint);
    pointer-events: none;
  }
  .run-btn-wrap {
    margin-left: auto;
    padding-bottom: 0;
  }
  .run-btn {
    min-width: 136px;
    height: 34px;
  }
  .cfg-opts {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-7);
    flex-wrap: wrap;
    padding-top: var(--sp-1);
  }
  .opt-switch {
    align-items: flex-start;
    color: var(--text);
    font-size: var(--text-base);
  }
  .opt-switch .track {
    margin-top: 1px;
  }
  .opt-switch.locked {
    opacity: 0.55;
    cursor: not-allowed;
  }
  .opt-txt {
    display: inline-flex;
    flex-direction: column;
    gap: 1px;
    line-height: var(--lh-base);
  }
  .opt-sub {
    font-size: var(--text-xs);
    color: var(--text-faint);
    line-height: var(--lh-base);
  }
  .dataset-row {
    display: flex;
    align-items: flex-end;
    gap: var(--sp-5);
    flex-wrap: wrap;
  }
  .ds-field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    width: 260px;
    max-width: 100%;
  }
  .ds-hint {
    flex: 1;
    min-width: 180px;
    margin: 0;
    padding-bottom: 6px;
    font-size: var(--text-xs);
    color: var(--text-faint);
    line-height: var(--lh-base);
  }
  .prog {
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
    padding: var(--sp-6);
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
    animation: tp-in var(--dur-3) var(--ease-out);
  }
  .prog-top {
    display: flex;
    align-items: center;
    gap: var(--sp-5);
  }
  .bar {
    flex: 1;
    height: 7px;
    border-radius: var(--r-full);
    background: var(--surface-3);
    overflow: hidden;
    box-shadow: inset 0 1px 2px rgba(0, 0, 0, 0.18);
  }
  .fill {
    height: 100%;
    border-radius: var(--r-full);
    background: var(--grad-line);
    box-shadow: 0 0 12px rgba(var(--accent-rgb), 0.65);
    transition: width var(--dur-3) var(--ease);
  }
  .fill.done {
    background: var(--ok);
    box-shadow: none;
  }
  .pct {
    flex-shrink: 0;
    min-width: 40px;
    text-align: right;
    font-family: var(--mono);
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    color: var(--text-dim);
  }
  .stats {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: var(--sp-4);
  }
  .stat {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    padding: var(--sp-4) var(--sp-5);
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-1);
  }
  .stat-k {
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wider);
    color: var(--text-faint);
  }
  .stat-v {
    font-family: var(--mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--text-lg);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    line-height: var(--lh-tight);
  }
  .stat-v em {
    font-style: normal;
    color: var(--text-faint);
    font-weight: var(--weight-regular);
  }
  .stat.ok {
    border-color: rgba(52, 211, 153, 0.28);
    background: rgba(52, 211, 153, 0.07);
  }
  .stat.ok .stat-k,
  .stat.ok .stat-v {
    color: var(--ok);
  }
  .stat.bad {
    border-color: rgba(251, 113, 133, 0.28);
    background: rgba(251, 113, 133, 0.07);
  }
  .stat.bad .stat-k,
  .stat.bad .stat-v {
    color: var(--danger);
  }
  .stat.warn {
    border-color: rgba(251, 191, 36, 0.28);
    background: rgba(251, 191, 36, 0.07);
  }
  .stat.warn .stat-k,
  .stat.warn .stat-v {
    color: var(--warn);
  }
  .prog-foot {
    display: flex;
    align-items: center;
    gap: var(--sp-5);
    flex-wrap: wrap;
  }
  .running {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-3);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    color: var(--accent-ink);
  }
  .running i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 8px rgba(var(--accent-rgb), 0.8);
    animation: tp-blink 1.1s ease-in-out infinite;
  }
  .saved-tag {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-1) var(--sp-4);
    border-radius: var(--r-sm);
    background: var(--accent-soft);
    border: 1px solid var(--accent-border);
    color: var(--accent-ink);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
  }
  .err-box {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    padding: var(--sp-4) var(--sp-5);
    border-radius: var(--r-md);
    border: 1px solid rgba(251, 113, 133, 0.26);
    background: rgba(251, 113, 133, 0.08);
    color: var(--danger);
    font-size: var(--text-sm);
    line-height: var(--lh-base);
    word-break: break-word;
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
    animation: tp-in var(--dur-3) var(--ease-out);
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
  .ch-pick-row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    margin-top: 10px;
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel-inset);
  }
  .ch-pick-lbl {
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .ch-pick-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }
  .ch-p {
    padding: 3px 9px;
    border-radius: var(--r-sm);
    border: 1px solid var(--border);
    background: var(--panel);
    color: var(--text-dim);
    font-size: var(--text-xs);
    cursor: pointer;
  }
  .ch-p.active {
    background: var(--accent-soft);
    border-color: rgba(var(--accent-rgb), 0.45);
    color: var(--accent-ink);
  }
  .var-note {
    font-size: 11px;
    color: var(--text-faint);
    margin-left: 4px;
  }
</style>
