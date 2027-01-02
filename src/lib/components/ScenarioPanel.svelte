<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import type {
    RunItemDetail,
    RunProgressEvent,
    RunReportDetail,
    Scenario,
    ScenarioStep,
    TestCase,
    TestDataset,
  } from "../types";
  import Select, { type SelectOption } from "./Select.svelte";
  import Icon from "./Icon.svelte";
  import { fmtMs, methodSlug, statusTone } from "../format";

  const pid = $derived(app.activeProjectId);

  let scenarios = $state<Scenario[]>([]);
  let cases = $state<TestCase[]>([]);
  let datasets = $state<TestDataset[]>([]);
  let loadingList = $state(false);
  let listErr = $state<string | null>(null);
  let query = $state("");

  // 当前编辑中的场景草稿
  let selectedId = $state<string | null>(null);
  let creating = $state(false);
  let draftId = $state<string | null>(null);
  let draftName = $state("");
  let draftDesc = $state("");
  let draftEnvId = $state("");
  let draftDatasetId = $state("");
  let draftStop = $state(false);
  let draftSteps = $state<ScenarioStep[]>([]);
  let draftCreatedAt = $state(0);
  let baselineSig = $state("");
  let addPick = $state("");
  // P1-4：步骤控制流展开状态与拖拽排序
  let openCtrl = $state<Record<string, boolean>>({});
  let dragIndex = $state<number | null>(null);
  let dragOverIndex = $state<number | null>(null);

  function normalizeStep(st: ScenarioStep): ScenarioStep {
    return {
      ...st,
      name: st.name ?? "",
      enabled: st.enabled !== false,
      condition: st.condition ?? "",
      loopCount: st.loopCount ?? 0,
      forEach: st.forEach ?? "",
      itemVar: st.itemVar ?? "",
      indexVar: st.indexVar ?? "",
      variantId: st.variantId ?? "",
    };
  }

  function updateStep(id: string, patch: Partial<ScenarioStep>) {
    draftSteps = draftSteps.map((st) => (st.id === id ? { ...st, ...patch } : st));
  }

  function toggleCtrl(id: string) {
    openCtrl = { ...openCtrl, [id]: !openCtrl[id] };
  }

  function stepCtrlSummary(st: ScenarioStep): string {
    const parts: string[] = [];
    if ((st.condition ?? "").trim()) parts.push("条件");
    if ((st.loopCount ?? 0) > 1) parts.push(`×${st.loopCount}`);
    if ((st.forEach ?? "").trim()) parts.push("ForEach");
    return parts.join(" · ");
  }

  function variantOptionsFor(st: ScenarioStep): SelectOption[] {
    const c = cases.find((x) => x.id === st.refId);
    const opts: SelectOption[] = [{ value: "", label: "默认（不绑定变体）" }];
    for (const v of c?.variants ?? []) {
      opts.push({ value: v.id, label: v.channel ? `${v.name || "未命名变体"} · ${v.channel}` : v.name || "未命名变体" });
    }
    return opts;
  }

  function onStepDragStart(i: number, e: DragEvent) {
    if (locked) {
      e.preventDefault();
      return;
    }
    dragIndex = i;
    if (e.dataTransfer) {
      e.dataTransfer.effectAllowed = "move";
      e.dataTransfer.setData("text/plain", String(i));
    }
  }

  function onStepDragOver(i: number, e: DragEvent) {
    if (dragIndex === null || locked) return;
    e.preventDefault();
    if (dragOverIndex !== i) dragOverIndex = i;
  }

  function onStepDrop(i: number, e: DragEvent) {
    e.preventDefault();
    const from = dragIndex;
    dragIndex = null;
    dragOverIndex = null;
    if (from === null || from === i || locked) return;
    const next = [...draftSteps];
    const [moved] = next.splice(from, 1);
    if (!moved) return;
    next.splice(i, 0, moved);
    draftSteps = next;
  }

  function onStepDragEnd() {
    dragIndex = null;
    dragOverIndex = null;
  }

  // 运行时选择（不写入草稿，除非保存后同步默认值）
  let runEnvId = $state("");
  let runDatasetId = $state("");

  let saving = $state(false);
  let running = $state(false);
  let deletingId = $state<string | null>(null);
  let confirmDeleteId = $state<string | null>(null);
  let confirmTimer: number | null = null;

  let result = $state<RunReportDetail | null>(null);
  let error = $state<string | null>(null);
  let done = $state(0);
  let total = $state(0);

  let listSeq = 0;
  let destroyed = false;
  let unlisten: UnlistenFn | undefined;
  let listenCancelled = false;

  function resetConfirm() {
    confirmDeleteId = null;
    if (confirmTimer !== null) {
      window.clearTimeout(confirmTimer);
      confirmTimer = null;
    }
  }

  function armDelete(id: string) {
    confirmDeleteId = id;
    if (confirmTimer !== null) window.clearTimeout(confirmTimer);
    confirmTimer = window.setTimeout(() => {
      confirmDeleteId = null;
      confirmTimer = null;
    }, 3500);
  }

  function enabledStepCount(s: Scenario): number {
    return (s.steps ?? []).filter((st) => st.enabled).length;
  }

  function envName(envId: string | null): string {
    if (!envId) return "";
    return app.environments.find((e) => e.id === envId)?.name ?? "";
  }

  function upsertScenario(list: Scenario[], saved: Scenario): Scenario[] {
    const idx = list.findIndex((s) => s.id === saved.id);
    if (idx >= 0) {
      const next = [...list];
      next[idx] = saved;
      return next;
    }
    return [saved, ...list];
  }

  function currentSig(): string {
    return JSON.stringify([
      draftName,
      draftDesc,
      draftEnvId,
      draftDatasetId,
      draftStop,
      draftSteps.map((st) => [st.id, st.kind, st.refId, st.name, st.enabled]),
    ]);
  }

  const editorOpen = $derived(selectedId !== null || creating);
  const dirty = $derived(editorOpen && (creating || currentSig() !== baselineSig));
  const locked = $derived(running || saving);
  const enabledDraftCount = $derived(draftSteps.filter((st) => st.enabled).length);
  const percent = $derived(total > 0 ? Math.min(100, Math.round((done / total) * 100)) : 0);
  const badCount = $derived(result ? result.run.failed + result.run.errors : 0);

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return scenarios;
    return scenarios.filter(
      (s) => (s.name || "").toLowerCase().includes(q) || (s.description || "").toLowerCase().includes(q),
    );
  });

  const defaultEnvOptions = $derived<SelectOption[]>([
    { value: "", label: "不指定" },
    ...app.environments.map((e) => ({ value: e.id, label: e.name || "未命名环境" })),
  ]);

  const runEnvOptions = $derived<SelectOption[]>([
    {
      value: "",
      label: app.activeEnv ? `当前默认（${app.activeEnv.name || "未命名环境"}）` : "不指定环境",
    },
    ...app.environments.map((e) => ({ value: e.id, label: e.name || "未命名环境" })),
  ]);

  const datasetOptions = $derived<SelectOption[]>([
    { value: "", label: "不使用数据集" },
    ...datasets.map((d) => ({
      value: d.id,
      label: d.name || "未命名数据集",
      hint: (d.rows ?? []).length > 0 ? `${(d.rows ?? []).length} 行` : undefined,
    })),
  ]);

  const addOptions = $derived<SelectOption[]>([
    ...cases.map((c) => {
      const iface = app.interfaces.find((i) => i.id === c.interfaceId);
      return {
        value: "case:" + c.id,
        label: c.name || "未命名用例",
        hint: iface ? iface.name || `${iface.method} ${iface.url || ""}`.trim() : undefined,
        group: "用例",
      };
    }),
    ...app.interfaces.map((i) => ({
      value: "interface:" + i.id,
      label: `${i.method} ${i.name || i.url || "未命名接口"}`,
      hint: i.name && i.url ? i.url : undefined,
      group: "接口",
    })),
  ]);

  function stepPrimary(st: ScenarioStep): string {
    const custom = (st.name || "").trim();
    if (custom) return custom;
    if (st.kind === "interface") {
      const it = app.interfaces.find((i) => i.id === st.refId);
      if (!it) return "接口已删除";
      return `${it.method} ${it.url || it.name || "未命名接口"}`;
    }
    const c = cases.find((x) => x.id === st.refId);
    if (!c) return "用例已删除";
    return c.name || "未命名用例";
  }

  function stepSecondary(st: ScenarioStep): string {
    const custom = (st.name || "").trim();
    if (st.kind === "interface") {
      const it = app.interfaces.find((i) => i.id === st.refId);
      if (!it) return "引用的接口不在当前项目中";
      if (custom) return `接口 · ${it.method} ${it.url || it.name || "未命名接口"}`;
      return it.name && it.url ? `接口 · ${it.name}` : "";
    }
    const c = cases.find((x) => x.id === st.refId);
    if (!c) return "引用的用例不在当前项目中";
    const it = app.interfaces.find((i) => i.id === c.interfaceId);
    return it ? `用例 · 所属接口 ${it.method} ${it.name || it.url || "未命名接口"}` : "用例";
  }

  function failedAssertions(it: RunItemDetail) {
    return it.assertions.filter((a) => !a.passed);
  }

  function scopeLabel(scope: string): string {
    if (scope === "env") return "环境变量（env）";
    if (scope === "global") return "全局变量（global）";
    if (scope === "temp") return "临时变量（temp）";
    return scope || "—";
  }

  function clearSelection() {
    resetConfirm();
    selectedId = null;
    creating = false;
    draftId = null;
    draftName = "";
    draftDesc = "";
    draftEnvId = "";
    draftDatasetId = "";
    draftStop = false;
    draftSteps = [];
    draftCreatedAt = 0;
    baselineSig = currentSig();
    runEnvId = "";
    runDatasetId = "";
    addPick = "";
    result = null;
    error = null;
    done = 0;
    total = 0;
  }

  function startNew() {
    if (locked) return;
    resetConfirm();
    clearSelection();
    creating = true;
    baselineSig = currentSig();
  }

  function pickScenario(s: Scenario) {
    if (locked) return;
    resetConfirm();
    selectedId = s.id;
    creating = false;
    draftId = s.id;
    draftName = s.name ?? "";
    draftDesc = s.description ?? "";
    draftEnvId = s.envId ?? "";
    draftDatasetId = s.datasetId ?? "";
    draftStop = !!s.stopOnFailure;
    draftSteps = (s.steps ?? []).map(normalizeStep);
    draftCreatedAt = s.createdAt ?? 0;
    openCtrl = {};
    baselineSig = currentSig();
    runEnvId = s.envId ?? "";
    runDatasetId = s.datasetId ?? "";
    addPick = "";
    result = null;
    error = null;
    done = 0;
    total = 0;
  }

  function toggleStep(id: string, on: boolean) {
    draftSteps = draftSteps.map((st) => (st.id === id ? { ...st, enabled: on } : st));
  }

  function moveStep(i: number, dir: -1 | 1) {
    const j = i + dir;
    if (j < 0 || j >= draftSteps.length) return;
    const next = [...draftSteps];
    const a = next[i];
    const b = next[j];
    if (!a || !b) return;
    next[i] = b;
    next[j] = a;
    draftSteps = next;
  }

  function removeStep(id: string) {
    draftSteps = draftSteps.filter((st) => st.id !== id);
  }

  function addStep() {
    if (locked) return;
    const raw = addPick;
    if (!raw) {
      app.toast("请先选择要添加的用例或接口", "err");
      return;
    }
    const sep = raw.indexOf(":");
    const kind = raw.slice(0, sep);
    const refId = raw.slice(sep + 1);
    if (kind === "case") {
      if (!cases.some((c) => c.id === refId)) {
        app.toast("所选用例不存在", "err");
        return;
      }
    } else if (kind === "interface") {
      if (!app.interfaces.some((i) => i.id === refId)) {
        app.toast("所选接口不存在", "err");
        return;
      }
    } else {
      return;
    }
    draftSteps = [
      ...draftSteps,
      normalizeStep({ id: crypto.randomUUID(), kind, refId, name: "", enabled: true }),
    ];
    addPick = "";
  }

  async function loadAll(projectId: string | null) {
    const seq = ++listSeq;
    listErr = null;
    if (!projectId) {
      scenarios = [];
      cases = [];
      datasets = [];
      loadingList = false;
      return;
    }
    loadingList = true;
    try {
      const [sc, cs, ds] = await Promise.all([
        api.listScenarios(projectId),
        api.listProjectCases(projectId),
        api.listDatasets(projectId),
      ]);
      if (seq !== listSeq) return;
      scenarios = sc;
      cases = cs;
      datasets = ds;
      if (selectedId && !sc.some((s) => s.id === selectedId)) {
        clearSelection();
      }
    } catch (e) {
      if (seq === listSeq) {
        listErr = errorText(e);
        app.toast("加载测试场景失败：" + listErr, "err");
      }
    } finally {
      if (seq === listSeq) loadingList = false;
    }
  }

  $effect(() => {
    const p = pid;
    untrack(() => {
      clearSelection();
      void loadAll(p);
    });
  });

  async function saveDraft(): Promise<Scenario | null> {
    if (locked) return null;
    const projectId = app.activeProjectId;
    if (!projectId) {
      app.toast("请先选择项目", "err");
      return null;
    }
    const name = draftName.trim();
    if (!name) {
      app.toast("场景名称不能为空", "err");
      return null;
    }
    const isNew = creating || !draftId;
    // 允许保存无步骤或全部停用的场景；运行前再校验是否至少有一个启用步骤
    const payload: Scenario = {
      id: draftId ?? crypto.randomUUID(),
      projectId,
      name,
      description: draftDesc.trim(),
      envId: draftEnvId || null,
      datasetId: draftDatasetId || null,
      stopOnFailure: draftStop,
      steps: draftSteps.map((st) => ({
        id: st.id,
        kind: st.kind,
        refId: st.refId,
        name: (st.name || "").trim(),
        enabled: st.enabled,
        condition: (st.condition ?? "").trim(),
        loopCount: Math.max(0, Math.min(100, Math.round(st.loopCount ?? 0))),
        forEach: (st.forEach ?? "").trim(),
        itemVar: (st.itemVar ?? "").trim(),
        indexVar: (st.indexVar ?? "").trim(),
        variantId: (st.variantId ?? "").trim(),
      })),
      createdAt: isNew ? 0 : draftCreatedAt,
      updatedAt: 0,
    };
    saving = true;
    try {
      const saved = await api.saveScenario(payload);
      scenarios = upsertScenario(scenarios, saved);
      selectedId = saved.id;
      creating = false;
      draftId = saved.id;
      draftName = saved.name ?? "";
      draftDesc = saved.description ?? "";
      draftEnvId = saved.envId ?? "";
      draftDatasetId = saved.datasetId ?? "";
      draftStop = !!saved.stopOnFailure;
      draftSteps = (saved.steps ?? []).map(normalizeStep);
      draftCreatedAt = saved.createdAt ?? 0;
      runEnvId = saved.envId ?? "";
      runDatasetId = saved.datasetId ?? "";
      baselineSig = currentSig();
      app.toast(isNew ? "场景已创建" : "场景已保存", "ok");
      return saved;
    } catch (e) {
      app.toast("保存场景失败：" + errorText(e), "err");
      return null;
    } finally {
      saving = false;
    }
  }

  async function onDeleteClick(id: string) {
    if (locked || deletingId !== null) return;
    if (confirmDeleteId !== id) {
      armDelete(id);
      return;
    }
    resetConfirm();
    deletingId = id;
    try {
      await api.deleteScenario(id);
    } catch (e) {
      deletingId = null;
      app.toast("删除场景失败：" + errorText(e), "err");
      return;
    }
    deletingId = null;
    app.toast("场景已删除", "ok");
    clearSelection();
    await loadAll(app.activeProjectId);
  }

  async function runScenario() {
    if (locked) return;
    const projectId = app.activeProjectId;
    if (!projectId) {
      app.toast("请先选择项目", "err");
      return;
    }
    if (!editorOpen) {
      app.toast("请先选择或新建一个场景", "err");
      return;
    }
    if (dirty) {
      const saved = await saveDraft();
      if (!saved) return;
    }
    const scenarioId = selectedId;
    if (!scenarioId) {
      app.toast("请先保存场景", "err");
      return;
    }
    if (!draftSteps.some((st) => st.enabled)) {
      app.toast("场景没有启用的步骤，请先添加或启用步骤", "err");
      return;
    }
    // 显式传空串表示“不使用环境/数据集”，避免后端回退到场景默认值
    const envId = runEnvId || app.activeEnvId || "";
    const datasetId = runDatasetId || "";
    running = true;
    error = null;
    result = null;
    done = 0;
    total = 0;
    try {
      const res = await api.runScenario(scenarioId, envId, datasetId);
      if (!destroyed) {
        result = { run: res.run, items: [...(res.items ?? [])].sort((a, b) => a.seq - b.seq) };
        done = res.run.total;
        total = res.run.total;
        const bad = res.run.failed + res.run.errors;
        app.toast(
          bad > 0
            ? `场景运行完成：通过 ${res.run.passed}，失败 ${res.run.failed}，错误 ${res.run.errors}`
            : `场景运行完成：全部通过（${res.run.passed}）`,
          bad > 0 ? "err" : "ok",
        );
      }
    } catch (e) {
      if (!destroyed) {
        const msg = errorText(e);
        error = msg;
        app.toast("场景运行失败：" + msg, "err");
      }
    } finally {
      running = false;
    }
  }

  onMount(() => {
    void listen<RunProgressEvent>("pulse://run-progress", (event) => {
      if (destroyed || !running) return;
      const p = event.payload;
      done = p.done;
      total = p.total;
    })
      .then((fn) => {
        if (listenCancelled) {
          fn();
          return;
        }
        unlisten = fn;
      })
      .catch(() => {
        /* 进度监听不可用时静默降级，最终结果仍由 api.runScenario 返回值更新 */
      });
  });

  onDestroy(() => {
    destroyed = true;
    listenCancelled = true;
    unlisten?.();
    unlisten = undefined;
    resetConfirm();
    listSeq++;
  });
</script>

<div class="sp">
  <aside class="sc-list" aria-label="场景列表">
    <div class="list-head">
      <span class="list-title">
        <span class="list-ico"><Icon name="route" size={13} /></span>
        场景列表
        <span class="pill num">{scenarios.length}</span>
      </span>
      <div class="list-actions">
        <button
          type="button"
          class="icon-btn sm"
          onclick={() => void loadAll(pid)}
          disabled={loadingList || !pid || locked}
          title="刷新"
          aria-label="刷新场景列表"
        >
          <span class={["spin-wrap", { spinning: loadingList }]}><Icon name="refresh" size={14} /></span>
        </button>
        <button type="button" class="btn btn-subtle btn-sm" onclick={startNew} disabled={!pid || locked}>
          <Icon name="plus" size={12} /> 新建场景
        </button>
      </div>
    </div>

    <div class="search-wrap">
      <span class="search-ico"><Icon name="search" size={13} /></span>
      <input
        class="input input-sm search-input"
        type="text"
        bind:value={query}
        placeholder="搜索场景名称或描述…"
        spellcheck="false"
        autocomplete="off"
        aria-label="搜索场景"
      />
      {#if query}
        <button type="button" class="icon-btn sm search-clear" onclick={() => (query = "")} title="清空搜索" aria-label="清空搜索">
          <Icon name="close" size={12} />
        </button>
      {/if}
    </div>

    {#if listErr}
      <div class="list-err" title={listErr}><Icon name="warning" size={12} /> <span>{listErr}</span></div>
    {/if}

    {#if !pid}
      <div class="list-empty">
        <span class="empty-ico"><Icon name="route" size={18} /></span>
        <p class="empty-title">请先选择项目</p>
        <p class="hint">选择项目后即可查看与编排测试场景</p>
      </div>
    {:else if loadingList && scenarios.length === 0}
      <div class="list-loading">
        <span class="skeleton sk-row"></span>
        <span class="skeleton sk-row"></span>
        <span class="skeleton sk-row"></span>
      </div>
    {:else if scenarios.length === 0}
      <div class="list-empty">
        <span class="empty-ico"><Icon name="route" size={18} /></span>
        <p class="empty-title">暂无测试场景</p>
        <p class="hint">点击「新建场景」编排多个用例与接口，按顺序执行并共享临时变量</p>
      </div>
    {:else if filtered.length === 0}
      <div class="list-empty">
        <span class="empty-ico"><Icon name="search" size={18} /></span>
        <p class="empty-title">没有匹配的场景</p>
        <p class="hint">换个关键词试试</p>
      </div>
    {:else}
      <div class="items-scroll">
        {#each filtered as s (s.id)}
          <div class={["sc-item", { active: selectedId === s.id && !creating }]}>
            <button
              type="button"
              class="sc-main"
              onclick={() => pickScenario(s)}
              disabled={locked}
              title={s.name || "未命名场景"}
            >
              <span class="sc-name">{s.name || "未命名场景"}</span>
              <span class="sc-meta">
                <span class="sc-m">
                  <Icon name="list" size={11} /> 启用 <b class="num">{enabledStepCount(s)}</b> /
                  <span class="num">{(s.steps ?? []).length}</span> 步
                </span>
                {#if envName(s.envId)}
                  <span class="sc-m"><Icon name="layers" size={11} /> {envName(s.envId)}</span>
                {/if}
              </span>
            </button>
            <button
              type="button"
              class={["icon-btn sm sc-del", { arming: confirmDeleteId === s.id }]}
              onclick={() => void onDeleteClick(s.id)}
              disabled={locked || deletingId !== null}
              title={confirmDeleteId === s.id ? "再次点击确认删除" : "删除场景"}
              aria-label={confirmDeleteId === s.id ? "确认删除场景" : "删除场景"}
            >
              {#if deletingId === s.id}
                <span class="spin"><Icon name="loader" size={13} /></span>
              {:else}
                <Icon name={confirmDeleteId === s.id ? "warning" : "trash"} size={13} />
              {/if}
            </button>
          </div>
        {/each}
      </div>
    {/if}
  </aside>

  <section class="sc-editor">
    {#if !editorOpen}
      <div class="det-empty">
        <span class="empty-ico"><Icon name="route" size={20} /></span>
        <p class="empty-title">{scenarios.length === 0 ? "暂无测试场景" : "选择左侧的场景开始编辑，或新建一个场景"}</p>
        <p class="hint">场景按顺序执行多个步骤，步骤间可通过提取变量传递数据</p>
        {#if pid}
          <button type="button" class="btn btn-primary" onclick={startNew} disabled={locked}>
            <Icon name="plus" size={13} /> 新建场景
          </button>
        {/if}
      </div>
    {:else}
      <div class="ed-head">
        <div class="ed-title">
          <span class="det-ico"><Icon name="route" size={15} /></span>
          <div class="ed-title-txt">
            <h4 class="ed-name">{creating || !draftId ? "新建场景" : draftName.trim() || "未命名场景"}</h4>
            <span class="ed-sub">
              {creating || !draftId ? "新建场景 · 保存后可运行" : "修改后请保存；运行时会自动保存未保存的修改"}
            </span>
          </div>
          {#if dirty}
            <span class="tag warn dirty-tag" title="当前修改尚未保存"><span class="dirty-dot"></span>未保存</span>
          {:else}
            <span class="tag ok" title="当前草稿已保存"><Icon name="check" size={11} /> 已保存</span>
          {/if}
        </div>
        <div class="ed-actions">
          <button type="button" class="btn btn-primary" onclick={() => void saveDraft()} disabled={locked}>
            {#if saving}
              <span class="spin"><Icon name="loader" size={13} /></span>
            {:else}
              <Icon name="save" size={13} />
            {/if}
            {saving ? "保存中…" : "保存场景"}
          </button>
        </div>
      </div>

      <section class="ed-card">
        <div class="card-head">
          <span class="sec-ico"><Icon name="edit" size={13} /></span>
          <h5 class="card-title">基本信息</h5>
          <span class="sec-hint">名称必填；默认环境与默认数据集可在运行时覆盖</span>
        </div>

        <div class="form-grid">
          <div class="field">
            <span class="field-lbl">场景名称 <i class="req">*</i></span>
            <input
              class="input"
              type="text"
              bind:value={draftName}
              placeholder="例如：登录后下单主流程"
              spellcheck="false"
              autocomplete="off"
              maxlength="120"
              disabled={locked}
              aria-label="场景名称"
            />
          </div>
          <div class="field">
            <span class="field-lbl">默认环境</span>
            <Select
              value={draftEnvId}
              options={defaultEnvOptions}
              onchange={(v) => (draftEnvId = v)}
              disabled={locked}
              width="100%"
              searchable={false}
              ariaLabel="默认环境"
              placeholder="不指定"
            />
            <span class="field-hint">为空时运行默认使用当前选中的环境</span>
          </div>
          <div class="field field-wide">
            <span class="field-lbl">描述</span>
            <textarea
              class="input"
              rows="2"
              bind:value={draftDesc}
              placeholder="可选：说明场景用途或前置条件"
              spellcheck="false"
              disabled={locked}
              aria-label="场景描述"
            ></textarea>
          </div>
          <div class="field">
            <span class="field-lbl">默认数据集</span>
            <Select
              value={draftDatasetId}
              options={datasetOptions}
              onchange={(v) => (draftDatasetId = v)}
              disabled={locked}
              width="100%"
              searchable={false}
              ariaLabel="默认数据集"
              placeholder="不使用数据集"
            />
            <span class="field-hint">选择后按数据行逐行迭代整个场景</span>
          </div>
        </div>

        <div class="form-opts">
          <label class={["switch opt-switch", { locked }]}>
            <input
              type="checkbox"
              checked={draftStop}
              onchange={(e) => (draftStop = e.currentTarget.checked)}
              disabled={locked}
              aria-label="失败即停"
            />
            <span class="track"></span>
            <span class="opt-txt">失败即停<span class="opt-sub">某一步骤失败或出错后不再执行后续步骤</span></span>
          </label>
        </div>
      </section>

      <section class="ed-card">
        <div class="card-head">
          <span class="sec-ico"><Icon name="list" size={13} /></span>
          <h5 class="card-title">步骤编排</h5>
          <span class="pill num">{draftSteps.length}</span>
          <span class="sec-hint">按顺序执行；已启用 <b class="num">{enabledDraftCount}</b> 个步骤</span>
        </div>

        {#if draftSteps.length === 0}
          <div class="steps-empty">
            <span class="empty-ico"><Icon name="layers" size={18} /></span>
            <p class="empty-title">还没有步骤</p>
            <p class="hint">从下方选择用例或接口添加到场景中，按顺序执行并共享临时变量；每个步骤可单独配置执行条件、循环次数与 ForEach</p>
          </div>
        {:else}
          <div class="steps">
            {#each draftSteps as st, i (st.id)}
              <div class={["step-block", { dragging: dragIndex === i, dragover: dragOverIndex === i && dragIndex !== i }]}>
                <div
                  class={["step", { off: !st.enabled }]}
                  role="listitem"
                  draggable={!locked}
                  ondragstart={(e) => onStepDragStart(i, e)}
                  ondragover={(e) => onStepDragOver(i, e)}
                  ondrop={(e) => onStepDrop(i, e)}
                  ondragend={onStepDragEnd}
                >
                  <span class="drag-dots" title="拖动排序" aria-hidden="true">⋮⋮</span>
                  <span class="step-idx num">{i + 1}</span>
                  <span class={["kind-chip", st.kind === "case" ? "k-case" : "k-iface"]}>
                    {st.kind === "case" ? "用例" : "接口"}
                  </span>
                  <div class="step-txt">
                    <span class="step-name" title={stepPrimary(st)}>{stepPrimary(st)}</span>
                    {#if stepSecondary(st)}
                      <span class="step-sub" title={stepSecondary(st)}>{stepSecondary(st)}</span>
                    {/if}
                    {#if stepCtrlSummary(st)}
                      <span class="step-ctrl-sum" title="该步骤已配置执行控制">
                        <Icon name="sliders" size={10} /> {stepCtrlSummary(st)}
                      </span>
                    {/if}
                  </div>
                  <div class="step-ops">
                    <label class="switch step-switch" title={st.enabled ? "点击停用该步骤" : "点击启用该步骤"}>
                      <input
                        type="checkbox"
                        checked={st.enabled}
                        onchange={(e) => toggleStep(st.id, e.currentTarget.checked)}
                        disabled={locked}
                        aria-label="启用步骤"
                      />
                      <span class="track"></span>
                    </label>
                    <button
                      type="button"
                      class={["icon-btn sm", { active: openCtrl[st.id] }]}
                      onclick={() => toggleCtrl(st.id)}
                      title="执行条件 / 循环 / ForEach"
                      aria-label="执行条件与循环控制"
                    >
                      <Icon name="sliders" size={13} />
                    </button>
                    <button
                      type="button"
                      class="icon-btn sm"
                      onclick={() => moveStep(i, -1)}
                      disabled={locked || i === 0}
                      title="上移"
                      aria-label="上移步骤"
                    >
                      <Icon name="arrowUp" size={13} />
                    </button>
                    <button
                      type="button"
                      class="icon-btn sm"
                      onclick={() => moveStep(i, 1)}
                      disabled={locked || i === draftSteps.length - 1}
                      title="下移"
                      aria-label="下移步骤"
                    >
                      <Icon name="arrowDown" size={13} />
                    </button>
                    <button
                      type="button"
                      class="icon-btn sm"
                      onclick={() => removeStep(st.id)}
                      disabled={locked}
                      title="删除步骤"
                      aria-label="删除步骤"
                    >
                      <Icon name="trash" size={13} />
                    </button>
                  </div>
                </div>

                {#if st.kind === "case" && (cases.find((c) => c.id === st.refId)?.variants?.length ?? 0) > 0}
                  <div class="step-variant">
                    <span class="sv-lbl">用例变体</span>
                    <div class="sv-sel">
                      <Select
                        value={st.variantId ?? ""}
                        options={variantOptionsFor(st)}
                        onchange={(v) => updateStep(st.id, { variantId: v })}
                        size="sm"
                        searchable={false}
                        width="100%"
                        ariaLabel="步骤绑定的用例变体"
                      />
                    </div>
                  </div>
                {/if}

                {#if openCtrl[st.id]}
                  <div class="step-ctrl">
                    <label class="sc-field">
                      <span>执行条件（空 = 总是执行）</span>
                      <input
                        class="input mono"
                        value={st.condition ?? ""}
                        oninput={(e) => updateStep(st.id, { condition: e.currentTarget.value })}
                        placeholder={"如 status == 200；支持 && || ! contains 与 {{变量}}"}
                        spellcheck="false"
                      />
                    </label>
                    <div class="sc-row">
                      <label class="sc-field">
                        <span>循环次数（0/1 = 单次）</span>
                        <input
                          class="input mono"
                          type="number"
                          min="0"
                          max="100"
                          value={st.loopCount ?? 0}
                          oninput={(e) => updateStep(st.id, { loopCount: Number(e.currentTarget.value) || 0 })}
                          placeholder="0"
                        />
                      </label>
                      <label class="sc-field">
                        <span>下标变量名</span>
                        <input
                          class="input mono"
                          value={st.indexVar ?? ""}
                          oninput={(e) => updateStep(st.id, { indexVar: e.currentTarget.value })}
                          placeholder="index"
                          spellcheck="false"
                        />
                      </label>
                    </div>
                    <div class="sc-row">
                      <label class="sc-field sc-grow">
                        <span>ForEach 数据（JSON 数组或 {'{{变量}}'}，设置后优先于循环次数）</span>
                        <input
                          class="input mono"
                          value={st.forEach ?? ""}
                          oninput={(e) => updateStep(st.id, { forEach: e.currentTarget.value })}
                          placeholder={'["A","B"] 或 {{items}}'}
                          spellcheck="false"
                        />
                      </label>
                      <label class="sc-field">
                        <span>当前项变量名</span>
                        <input
                          class="input mono"
                          value={st.itemVar ?? ""}
                          oninput={(e) => updateStep(st.id, { itemVar: e.currentTarget.value })}
                          placeholder="item"
                          spellcheck="false"
                        />
                      </label>
                    </div>
                    <p class="sc-hint">执行顺序：先判断条件，不满足则跳过本步骤；再按 ForEach（或循环次数）重复执行，循环变量仅在本步骤内有效。</p>
                  </div>
                {/if}
              </div>
            {/each}
          </div>
        {/if}

        <div class="add-row">
          <div class="add-pick">
            <Select
              value={addPick}
              options={addOptions}
              onchange={(v) => (addPick = v)}
              placeholder={addOptions.length === 0 ? "暂无可添加的用例或接口" : "选择要添加的用例或接口…"}
              size="md"
              searchable={true}
              disabled={locked || addOptions.length === 0}
              width="100%"
              minWidth={300}
              ariaLabel="选择要添加的步骤"
            />
          </div>
          <button type="button" class="btn btn-subtle" onclick={addStep} disabled={locked || addPick === ""}>
            <Icon name="plus" size={13} /> 添加
          </button>
        </div>
        {#if cases.length === 0}
          <p class="add-hint">
            <Icon name="info" size={12} />
            {addOptions.length === 0
              ? "当前项目暂无可添加的用例或接口；用例在「用例」页签创建，接口请先在接口页保存。"
              : "当前项目暂无用例；用例在「用例」页签创建后会自动出现在上方「用例」分组中。"}
          </p>
        {/if}
      </section>

      <section class="ed-card run-card">
        <div class="card-head">
          <span class="sec-ico"><Icon name="play" size={13} /></span>
          <h5 class="card-title">运行场景</h5>
          <span class="sec-hint">运行前会自动保存尚未保存的修改</span>
        </div>

        <div class="run-row">
          <div class="run-field">
            <span class="field-lbl">运行环境</span>
            <Select
              value={runEnvId}
              options={runEnvOptions}
              onchange={(v) => (runEnvId = v)}
              disabled={locked}
              width="100%"
              searchable={false}
              ariaLabel="运行环境"
              placeholder="当前默认 / 不指定环境"
            />
          </div>
          <div class="run-field">
            <span class="field-lbl">运行数据集</span>
            <Select
              value={runDatasetId}
              options={datasetOptions}
              onchange={(v) => (runDatasetId = v)}
              disabled={locked}
              width="100%"
              searchable={false}
              ariaLabel="运行数据集"
              placeholder="不使用数据集"
            />
          </div>
          <div class="run-btn-wrap">
            <button type="button" class="btn btn-primary btn-lg run-btn" onclick={() => void runScenario()} disabled={locked}>
              {#if running}
                <span class="spin"><Icon name="loader" size={14} /></span>
              {:else}
                <Icon name="play" size={14} />
              {/if}
              {running ? "运行中…" : "运行场景"}
            </button>
          </div>
        </div>

        {#if enabledDraftCount === 0}
          <p class="add-hint warn">
            <Icon name="info" size={12} />
            {draftSteps.length === 0
              ? "当前场景还没有步骤；可先保存，但运行前请先添加并启用至少一个步骤。"
              : "当前没有启用的步骤；请至少启用一个步骤后再运行。"}
          </p>
        {/if}

        {#if running || result || error}
          <div class="run-progress">
            {#if running}
              <div class="prog-top">
                <div class="bar" role="progressbar" aria-valuenow={percent} aria-valuemin="0" aria-valuemax="100" aria-label="场景运行进度">
                  <div class={["fill", { run: running }]} style="width: {percent}%"></div>
                </div>
                <span class="pct num">{percent}%</span>
              </div>
              <div class="run-status">
                <span class="running"><i></i> 运行中</span>
                <span class="run-count">进度 <b class="num">{done}</b> / <b class="num">{total || "…"}</b></span>
              </div>
            {/if}

            {#if error}
              <div class="err-box" role="alert"><Icon name="warning" size={14} /> <span>{error}</span></div>
            {/if}

            {#if result}
              <div class="result-head">
                <span class={["result-badge", badCount > 0 ? "bad" : "ok"]}>
                  <Icon name={badCount > 0 ? "xCircle" : "checkCircle"} size={13} />
                  {badCount > 0 ? "未全部通过" : "全部通过"}
                </span>
                <span class="saved-tip">
                  <Icon name="doc" size={12} /> 报告已保存，可在「报告」页签查看{result.run.name ? "：" + result.run.name : ""}
                </span>
              </div>

              <div class="summary">
                <div class="sum-cell">
                  <span class="sum-lbl"><Icon name="list" size={11} /> 总数</span>
                  <b class="num">{result.run.total}</b>
                </div>
                <div class="sum-cell ok">
                  <span class="sum-lbl"><Icon name="checkCircle" size={11} /> 通过</span>
                  <b class="num">{result.run.passed}</b>
                </div>
                <div class="sum-cell bad">
                  <span class="sum-lbl"><Icon name="xCircle" size={11} /> 失败</span>
                  <b class="num">{result.run.failed}</b>
                </div>
                <div class="sum-cell warn">
                  <span class="sum-lbl"><Icon name="warning" size={11} /> 错误</span>
                  <b class="num">{result.run.errors}</b>
                </div>
                <div class="sum-cell">
                  <span class="sum-lbl"><Icon name="clock" size={11} /> 耗时</span>
                  <b class="num">{fmtMs(result.run.durationMs)}</b>
                </div>
              </div>

              {#if result.items.length === 0}
                <p class="add-hint"><Icon name="info" size={12} /> 本次运行没有产生执行明细。</p>
              {:else}
                <div class="items-head">
                  <span class="section-title"><Icon name="list" size={12} /> 执行结果</span>
                  <span class="pill num">{result.items.length}</span>
                </div>
                <div class="items">
                  {#each result.items as it, i (it.id + ":" + it.seq + ":" + i)}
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
                          <span class="item-meta" title="耗时">
                            <Icon name="clock" size={11} /> <span class="num">{fmtMs(it.totalMs)}</span>
                          </span>
                        </span>
                      </div>
                      {#if it.url}<div class="item-url mono" title={it.url}>{it.url}</div>{/if}
                      {#if it.error}
                        <div class="item-err"><Icon name="warning" size={12} /> <span>{it.error}</span></div>
                      {/if}
                      {#if failedAssertions(it).length > 0}
                        <div class="item-sect">
                          <div class="mini-head"><span class="section-title"><Icon name="target" size={11} /> 失败断言</span></div>
                          {#each failedAssertions(it) as a, ai (ai)}
                            <div class="mini-res bad">
                              <span class="mr-ico"><Icon name="xCircle" size={12} /></span>
                              <span class="mr-k">{a.kind}</span>
                              <span class="mr-m">{a.message}</span>
                              {#if a.expected || a.actual}
                                <span class="mr-v mono">
                                  <span class="rv-k">期望</span> {a.expected || "—"} <span class="rv-sep">·</span>
                                  <span class="rv-k">实际</span> {a.actual || "—"}
                                </span>
                              {/if}
                            </div>
                          {/each}
                        </div>
                      {/if}
                      {#if it.extracts.length > 0}
                        <div class="item-sect">
                          <div class="mini-head"><span class="section-title"><Icon name="zap" size={11} /> 提取变量</span></div>
                          {#each it.extracts as x, xi (xi)}
                            <div class={["mini-res", x.ok ? "ok" : "bad"]}>
                              <span class="mr-ico"><Icon name={x.ok ? "checkCircle" : "xCircle"} size={12} /></span>
                              <span class="mr-k">{x.variable || "（未命名）"}</span>
                              <span class="mr-m mono">{x.value || "（空）"}</span>
                              <span class="mr-v">
                                <span class="rv-k">落点</span> {scopeLabel(x.scope)}{x.message ? " · " + x.message : ""}
                              </span>
                            </div>
                          {/each}
                        </div>
                      {/if}
                    </div>
                  {/each}
                </div>
              {/if}
            {/if}
          </div>
        {/if}
      </section>
    {/if}
  </section>
</div>

<style>
  @keyframes sp-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @keyframes sp-in {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }
  .spin {
    display: inline-flex;
    animation: sp-spin 0.9s linear infinite;
  }
  .spin-wrap {
    display: inline-flex;
  }
  .spin-wrap.spinning {
    animation: sp-spin 0.9s linear infinite;
  }

  .sp {
    height: 100%;
    min-height: 0;
    display: grid;
    grid-template-columns: 284px minmax(0, 1fr);
    gap: var(--sp-6);
  }

  /* ---------- 左侧场景列表 ---------- */
  .sc-list {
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
    flex-wrap: wrap;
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
    white-space: nowrap;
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
  .list-actions {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    margin-left: auto;
  }
  .search-wrap {
    position: relative;
    display: flex;
    align-items: center;
  }
  .search-ico {
    position: absolute;
    left: 8px;
    display: inline-flex;
    color: var(--text-faint);
    pointer-events: none;
  }
  .search-wrap .search-input {
    padding-left: 26px;
    padding-right: 28px;
  }
  .search-clear {
    position: absolute;
    right: 2px;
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
    height: 52px;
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
    gap: var(--sp-2);
    padding-right: var(--sp-1);
  }
  .sc-item {
    position: relative;
    display: flex;
    align-items: stretch;
    gap: 2px;
    border-radius: var(--r-md);
    border: 1px solid transparent;
    transition:
      background var(--dur-1) var(--ease),
      border-color var(--dur-1) var(--ease);
  }
  .sc-item::before {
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
  .sc-item:hover {
    background: var(--hover);
  }
  .sc-item.active {
    background: rgba(var(--accent-rgb), 0.13);
    border-color: rgba(var(--accent-rgb), 0.32);
    box-shadow: inset 0 1px 0 rgba(var(--tint), 0.06);
  }
  .sc-item.active::before {
    opacity: 1;
    transform: scaleY(1);
  }
  .sc-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-3) var(--sp-2) var(--sp-3) var(--sp-5);
    border: 0;
    border-radius: var(--r-md);
    background: transparent;
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }
  .sc-main:disabled {
    cursor: not-allowed;
    opacity: 0.6;
  }
  .sc-name {
    font-size: var(--text-base);
    font-weight: var(--weight-medium);
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sc-item.active .sc-name {
    color: var(--text-strong);
    font-weight: var(--weight-semibold);
  }
  .sc-meta {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    flex-wrap: wrap;
    font-size: var(--text-2xs);
    color: var(--text-faint);
  }
  .sc-m {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sc-m b {
    font-family: var(--mono);
    font-weight: var(--weight-semibold);
    color: var(--text-dim);
  }
  .sc-del {
    align-self: center;
    margin-right: var(--sp-1);
  }
  .sc-del.arming {
    background: rgba(251, 113, 133, 0.14);
    color: var(--danger);
    border-color: rgba(251, 113, 133, 0.4);
  }

  /* ---------- 右侧编辑区 ---------- */
  .sc-editor {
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
    max-width: 380px;
  }
  .ed-head {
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
  .ed-title {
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
  .ed-title-txt {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .ed-name {
    margin: 0;
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    line-height: var(--lh-tight);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 420px;
  }
  .ed-sub {
    font-size: var(--text-2xs);
    color: var(--text-faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 420px;
  }
  .dirty-tag {
    flex-shrink: 0;
    gap: 5px;
  }
  .dirty-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--warn);
  }
  .ed-actions {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    flex-wrap: wrap;
  }

  .ed-card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    padding: var(--sp-5) var(--sp-6);
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
  }
  .card-head {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    flex-wrap: wrap;
  }
  .sec-ico {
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
  .card-title {
    margin: 0;
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    letter-spacing: 0.005em;
  }
  .sec-hint {
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .sec-hint b {
    font-family: var(--mono);
    font-weight: var(--weight-semibold);
    color: var(--text-dim);
  }

  .form-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-4) var(--sp-5);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }
  .field-wide {
    grid-column: 1 / -1;
  }
  .field-lbl {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    color: var(--text-dim);
  }
  .req {
    font-style: normal;
    color: var(--danger);
  }
  .field-hint {
    font-size: var(--text-2xs);
    color: var(--text-faint);
    line-height: var(--lh-base);
  }
  .form-opts {
    display: flex;
    align-items: center;
    gap: var(--sp-5);
    flex-wrap: wrap;
    padding-top: var(--sp-4);
    border-top: 1px solid var(--divider);
  }
  .opt-switch.locked {
    cursor: not-allowed;
    opacity: 0.6;
  }
  .opt-txt {
    display: inline-flex;
    flex-direction: column;
    gap: 1px;
    color: var(--text);
    line-height: var(--lh-tight);
  }
  .opt-sub {
    font-size: var(--text-2xs);
    color: var(--text-faint);
  }

  /* ---------- 步骤编排 ---------- */
  .steps-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-7) var(--sp-5);
    text-align: center;
    border: 1px dashed var(--border-strong);
    border-radius: var(--r-md);
    background: var(--surface-2);
  }
  .steps-empty .hint {
    margin: 0;
    max-width: 360px;
  }
  .steps {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .step {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-3) var(--sp-4);
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-2);
    transition:
      border-color var(--dur-1) var(--ease),
      background var(--dur-1) var(--ease),
      opacity var(--dur-1) var(--ease);
  }
  .step:hover {
    border-color: var(--border-strong);
  }
  .step.off {
    opacity: 0.62;
  }
  .step-idx {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 24px;
    height: 22px;
    padding: 0 var(--sp-2);
    flex-shrink: 0;
    border-radius: var(--r-xs);
    background: var(--surface-1);
    border: 1px solid var(--border);
    font-family: var(--mono);
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--text-faint);
  }
  .kind-chip {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 20px;
    padding: 0 var(--sp-3);
    flex-shrink: 0;
    border-radius: var(--r-sm);
    border: 1px solid var(--border);
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    white-space: nowrap;
  }
  .kind-chip.k-case {
    background: rgba(var(--accent-rgb), 0.12);
    border-color: var(--accent-border);
    color: var(--accent-ink);
  }
  .kind-chip.k-iface {
    background: var(--surface-3);
    border-color: var(--border);
    color: var(--text-dim);
  }
  .step-txt {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .step-name {
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .step-sub {
    font-size: var(--text-2xs);
    color: var(--text-faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .step-ops {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    flex-shrink: 0;
  }
  /* P1-4：拖拽、变体、条件 / 循环控制 */
  .step-block {
    display: flex;
    flex-direction: column;
    gap: 4px;
    border-radius: var(--r-md);
  }
  .step-block.dragging {
    opacity: 0.5;
  }
  .step-block.dragover .step {
    border-color: var(--accent-border);
    box-shadow: inset 0 2px 0 0 var(--accent);
  }
  .drag-dots {
    flex-shrink: 0;
    cursor: grab;
    color: var(--text-faint);
    font-size: 11px;
    line-height: 1;
    letter-spacing: -2px;
    user-select: none;
    padding-right: 2px;
  }
  .step:active .drag-dots {
    cursor: grabbing;
  }
  .step-ctrl-sum {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    margin-top: 2px;
    font-size: var(--text-2xs);
    color: var(--accent-ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .step-variant {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px 4px 34px;
  }
  .sv-lbl {
    flex-shrink: 0;
    font-size: var(--text-2xs);
    color: var(--text-dim);
  }
  .sv-sel {
    flex: 1;
    min-width: 0;
    max-width: 260px;
  }
  .step-ctrl {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-left: 26px;
    padding: 8px 10px;
    border: 1px dashed var(--border-strong);
    border-radius: var(--r-md);
    background: var(--surface-1);
  }
  .sc-row {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .sc-field {
    flex: 1;
    min-width: 110px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .sc-field.sc-grow {
    flex: 2;
    min-width: 180px;
  }
  .sc-field > span {
    font-size: var(--text-2xs);
    color: var(--text-dim);
  }
  .sc-field .input {
    height: 28px;
    padding: 0 8px;
    font-size: var(--text-xs);
  }
  .sc-hint {
    margin: 0;
    font-size: var(--text-2xs);
    line-height: var(--lh-base);
    color: var(--text-faint);
  }
  .step-switch {
    margin-right: var(--sp-2);
  }

  .add-row {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    flex-wrap: wrap;
    padding-top: var(--sp-3);
    border-top: 1px solid var(--divider);
  }
  .add-pick {
    flex: 1;
    min-width: 200px;
  }
  .add-hint {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-2);
    margin: 0;
    padding: var(--sp-3) var(--sp-4);
    border-radius: var(--r-sm);
    background: var(--surface-2);
    border: 1px solid var(--border);
    font-size: var(--text-xs);
    line-height: var(--lh-base);
    color: var(--text-faint);
  }
  .add-hint.warn {
    color: var(--warn);
    background: rgba(251, 191, 36, 0.08);
    border-color: rgba(251, 191, 36, 0.25);
  }

  /* ---------- 运行与结果 ---------- */
  .run-row {
    display: flex;
    align-items: flex-end;
    gap: var(--sp-4);
    flex-wrap: wrap;
  }
  .run-field {
    flex: 1;
    min-width: 180px;
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .run-btn-wrap {
    flex-shrink: 0;
  }
  .run-btn {
    min-width: 132px;
  }
  .run-progress {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    padding-top: var(--sp-4);
    border-top: 1px solid var(--divider);
  }
  .prog-top {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
  }
  .bar {
    flex: 1;
    height: 6px;
    border-radius: var(--r-full);
    background: var(--surface-3);
    border: 1px solid var(--border);
    overflow: hidden;
  }
  .fill {
    height: 100%;
    border-radius: var(--r-full);
    background: var(--grad-line);
    transition: width var(--dur-3) var(--ease-out);
  }
  .fill.run {
    background: var(--grad-line);
  }
  .pct {
    font-family: var(--mono);
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--text-dim);
    min-width: 38px;
    text-align: right;
  }
  .run-status {
    display: flex;
    align-items: center;
    gap: var(--sp-5);
    flex-wrap: wrap;
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .running {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    color: var(--accent-ink);
    font-weight: var(--weight-medium);
  }
  .running i {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 0 3px rgba(var(--accent-rgb), 0.22);
    animation: sp-spin 1.2s linear infinite;
  }
  .run-count b {
    font-family: var(--mono);
    font-weight: var(--weight-semibold);
    color: var(--text-dim);
  }
  .err-box {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    padding: var(--sp-4) var(--sp-5);
    border-radius: var(--r-md);
    border: 1px solid rgba(251, 113, 133, 0.28);
    background: rgba(251, 113, 133, 0.08);
    color: var(--danger);
    font-size: var(--text-sm);
    line-height: var(--lh-base);
    word-break: break-word;
  }
  .result-head {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    flex-wrap: wrap;
  }
  .result-badge {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    padding: 0 var(--sp-4);
    border-radius: var(--r-sm);
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    border: 1px solid var(--border);
    white-space: nowrap;
  }
  .result-badge.ok {
    color: var(--ok);
    background: rgba(52, 211, 153, 0.1);
    border-color: rgba(52, 211, 153, 0.28);
  }
  .result-badge.bad {
    color: var(--danger);
    background: rgba(251, 113, 133, 0.1);
    border-color: rgba(251, 113, 133, 0.28);
  }
  .saved-tip {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-xs);
    color: var(--text-faint);
    word-break: break-word;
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
    background: var(--surface-2);
    min-width: 0;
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
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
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
    animation: sp-in var(--dur-3) var(--ease-out);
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
    min-width: 46px;
    height: 20px;
    padding: 0 var(--sp-3);
    border-radius: var(--r-xs);
    background: var(--surface-2);
    border: 1px solid var(--border);
    font-family: var(--mono);
    font-size: var(--text-2xs);
    font-weight: var(--weight-bold);
    letter-spacing: 0.04em;
  }
  .item-name {
    flex: 1;
    min-width: 80px;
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
    height: 20px;
    padding: 0 var(--sp-3);
    border-radius: var(--r-xs);
    background: var(--surface-2);
    border: 1px solid var(--border);
    font-family: var(--mono);
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
  }
  .verdict-chip {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    height: 20px;
    padding: 0 var(--sp-3);
    border-radius: var(--r-sm);
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    border: 1px solid var(--border);
    white-space: nowrap;
  }
  .verdict-chip.ok {
    color: var(--ok);
    background: rgba(52, 211, 153, 0.1);
    border-color: rgba(52, 211, 153, 0.26);
  }
  .verdict-chip.bad {
    color: var(--danger);
    background: rgba(251, 113, 133, 0.1);
    border-color: rgba(251, 113, 133, 0.26);
  }
  .item-metrics {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-4);
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .item-meta {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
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
    gap: var(--sp-2);
    padding: var(--sp-3) var(--sp-4);
    border-radius: var(--r-sm);
    background: rgba(251, 113, 133, 0.08);
    border: 1px solid rgba(251, 113, 133, 0.22);
    color: var(--danger);
    font-size: var(--text-xs);
    line-height: var(--lh-base);
    word-break: break-word;
  }
  .item-sect {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding-top: var(--sp-2);
    border-top: 1px dashed var(--divider);
  }
  .mini-head {
    display: flex;
    align-items: center;
  }
  .mini-res {
    display: flex;
    align-items: baseline;
    gap: var(--sp-3);
    flex-wrap: wrap;
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--r-sm);
    background: var(--surface-2);
    border: 1px solid var(--border);
    font-size: var(--text-xs);
    line-height: var(--lh-base);
  }
  .mini-res.bad {
    border-color: rgba(251, 113, 133, 0.24);
    background: rgba(251, 113, 133, 0.06);
  }
  .mini-res.ok {
    border-color: rgba(52, 211, 153, 0.2);
    background: rgba(52, 211, 153, 0.05);
  }
  .mr-ico {
    display: inline-flex;
    align-self: center;
    flex-shrink: 0;
  }
  .mini-res.bad .mr-ico {
    color: var(--danger);
  }
  .mini-res.ok .mr-ico {
    color: var(--ok);
  }
  .mr-k {
    flex-shrink: 0;
    font-weight: var(--weight-semibold);
    color: var(--text-dim);
    white-space: nowrap;
  }
  .mr-m {
    flex: 1;
    min-width: 60px;
    color: var(--text);
    word-break: break-word;
  }
  .mr-v {
    font-size: var(--text-2xs);
    color: var(--text-faint);
    word-break: break-word;
  }
  .rv-k {
    color: var(--text-faint);
    font-weight: var(--weight-semibold);
  }
  .rv-sep {
    margin: 0 2px;
    color: var(--text-faint);
  }

  @media (max-width: 900px) {
    .sp {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: minmax(0, 220px) minmax(0, 1fr);
    }
  }
  @media (max-width: 640px) {
    .form-grid {
      grid-template-columns: minmax(0, 1fr);
    }
    .summary {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .spin,
    .spin-wrap.spinning,
    .running i {
      animation: none;
    }
    .item {
      animation: none;
    }
    .sc-item,
    .step,
    .fill,
    .sc-item::before {
      transition: none;
    }
  }
</style>
