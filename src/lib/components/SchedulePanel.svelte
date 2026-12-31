<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import type { Schedule, ScheduleRanEvent, Scenario, TestDataset } from "../types";
  import { fmtDateTime } from "../format";
  import Icon from "./Icon.svelte";
  import Select, { type SelectOption } from "./Select.svelte";

  interface Draft {
    id: string;
    name: string;
    scenarioId: string;
    envId: string;
    datasetId: string;
    triggerType: string;
    intervalText: string;
    dailyTime: string;
    enabled: boolean;
    lastRunAt: number | null;
    lastStatus: string;
    lastRunId: string | null;
    nextRunAt: number;
    createdAt: number;
    updatedAt: number;
  }

  const HHMM_RE = /^([01]\d|2[0-3]):[0-5]\d$/;

  const TRIGGER_OPTIONS: SelectOption[] = [
    { value: "interval", label: "固定间隔", hint: "每隔 N 分钟运行", icon: "repeat" },
    { value: "daily", label: "每天定时", hint: "每天固定时刻运行", icon: "clock" },
  ];

  function newDraft(): Draft {
    return {
      id: "",
      name: "",
      scenarioId: "",
      envId: "",
      datasetId: "",
      triggerType: "interval",
      intervalText: "30",
      dailyTime: "09:00",
      enabled: true,
      lastRunAt: null,
      lastStatus: "",
      lastRunId: null,
      nextRunAt: 0,
      createdAt: 0,
      updatedAt: 0,
    };
  }

  function draftFromSchedule(s: Schedule): Draft {
    return {
      id: s.id,
      name: s.name ?? "",
      scenarioId: s.scenarioId ?? "",
      envId: s.envId ?? "",
      datasetId: s.datasetId ?? "",
      triggerType: s.triggerType === "daily" ? "daily" : "interval",
      intervalText: String(s.intervalMinutes > 0 ? s.intervalMinutes : 30),
      dailyTime: HHMM_RE.test(s.dailyTime ?? "") ? s.dailyTime : "09:00",
      enabled: s.enabled !== false,
      lastRunAt: s.lastRunAt ?? null,
      lastStatus: s.lastStatus ?? "",
      lastRunId: s.lastRunId ?? null,
      nextRunAt: s.nextRunAt ?? 0,
      createdAt: s.createdAt ?? 0,
      updatedAt: s.updatedAt ?? 0,
    };
  }

  function editableSig(d: Draft): string {
    return [d.name, d.scenarioId, d.envId, d.datasetId, d.triggerType, d.intervalText, d.dailyTime, d.enabled ? "1" : "0"].join("\u0001");
  }

  function statusLabel(status: string): string {
    if (status === "passed") return "通过";
    if (status === "failed") return "失败";
    if (status === "error") return "出错";
    return "未运行";
  }

  function statusTone(status: string): string {
    if (status === "passed") return "ok";
    if (status === "failed") return "danger";
    if (status === "error") return "warn";
    return "";
  }

  function statusIcon(status: string): string {
    if (status === "passed") return "checkCircle";
    if (status === "failed") return "xCircle";
    if (status === "error") return "warning";
    return "clock";
  }

  function triggerDesc(s: Schedule): string {
    if (s.triggerType === "daily") return "每天 " + (s.dailyTime || "--:--");
    return "每 " + s.intervalMinutes + " 分钟";
  }

  let schedules = $state<Schedule[]>([]);
  let scenarios = $state<Scenario[]>([]);
  let datasets = $state<TestDataset[]>([]);
  let loading = $state(false);
  let refreshing = $state(false);
  let listErr = $state<string | null>(null);
  let query = $state("");

  let selectedId = $state<string | null>(null);
  let draft = $state<Draft>(newDraft());
  let baseline = $state(editableSig(newDraft()));
  let tried = $state(false);
  let formErr = $state<string | null>(null);
  let saving = $state(false);
  let runningId = $state<string | null>(null);
  let deletingId = $state<string | null>(null);

  let confirmId = $state<string | null>(null);
  let confirmTimer: number | null = null;

  let loadSeq = 0;
  let schedSeq = 0;
  let destroyed = false;
  let unlisten: UnlistenFn | undefined;
  let refreshTimer: number | null = null;

  const scenarioNames = $derived<Record<string, string>>(
    Object.fromEntries(scenarios.map((s) => [s.id, s.name || "未命名场景"])),
  );

  const dirty = $derived(editableSig(draft) !== baseline);
  const savedCurrent = $derived(draft.id ? (schedules.find((s) => s.id === draft.id) ?? null) : null);

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return schedules;
    return schedules.filter((s) => {
      const sn = scenarioNames[s.scenarioId] ?? "";
      return (s.name || "").toLowerCase().includes(q) || sn.toLowerCase().includes(q);
    });
  });

  const scenarioOptions = $derived<SelectOption[]>(
    scenarios.map((s) => ({
      value: s.id,
      label: s.name || "未命名场景",
      hint: s.steps.length > 0 ? s.steps.length + " 步" : "无步骤",
      icon: "flask",
    })),
  );

  const envOptions = $derived.by(() => {
    const opts: SelectOption[] = [{ value: "", label: "不指定环境", hint: "沿用场景设置" }];
    for (const e of app.environments) {
      opts.push({ value: e.id, label: e.name || "未命名环境" });
    }
    if (draft.envId && !app.environments.some((e) => e.id === draft.envId)) {
      opts.push({ value: draft.envId, label: "已删除的环境", hint: "请重新选择" });
    }
    return opts;
  });

  const datasetOptions = $derived.by(() => {
    const opts: SelectOption[] = [{ value: "", label: "不使用数据集", hint: "按场景步骤执行" }];
    for (const d of datasets) {
      opts.push({ value: d.id, label: d.name || "未命名数据集", hint: d.rows.length + " 行" });
    }
    if (draft.datasetId && !datasets.some((d) => d.id === draft.datasetId)) {
      opts.push({ value: draft.datasetId, label: "已删除的数据集", hint: "请重新选择" });
    }
    return opts;
  });

  const nameTrim = $derived(draft.name.trim());
  const nameInvalid = $derived(nameTrim.length === 0);

  const intervalNum = $derived.by(() => {
    const t = draft.intervalText.trim();
    if (!/^\d+$/.test(t)) return NaN;
    const n = Number(t);
    return Number.isInteger(n) ? n : NaN;
  });
  const intervalInvalid = $derived(!(Number.isFinite(intervalNum) && intervalNum >= 1 && intervalNum <= 10080));
  const intervalHint = $derived(intervalInvalid ? "范围 1–10080 分钟（最长 7 天），仅可输入数字" : "每 " + intervalNum + " 分钟自动运行一次");

  const dailyInvalid = $derived(!HHMM_RE.test(draft.dailyTime));
  const scenarioInvalid = $derived(draft.scenarioId === "" || !scenarios.some((s) => s.id === draft.scenarioId));
  const canSave = $derived(!!app.activeProjectId && scenarios.length > 0 && !saving);

  const canRun = $derived.by(() => {
    const sc = savedCurrent;
    if (!sc || runningId !== null) return false;
    return scenarios.some((s) => s.id === sc.scenarioId);
  });

  const runTitle = $derived.by(() => {
    if (runningId !== null) return "已有定时任务正在运行";
    const sc = savedCurrent;
    if (!sc) return "请先保存定时任务后再运行";
    if (!scenarios.some((s) => s.id === sc.scenarioId)) return "关联场景已删除，无法运行";
    return "立即运行该定时任务关联的场景（需先保存当前修改）";
  });

  const isRunning = $derived(runningId !== null && runningId === draft.id);

  const ciHasScenario = $derived(draft.scenarioId !== "" && scenarios.some((s) => s.id === draft.scenarioId));

  const ciCommand = $derived.by(() => {
    const parts = ["pulse.exe", "run", "--scenario", ciHasScenario ? draft.scenarioId : "<场景ID>"];
    if (draft.envId) parts.push("--env", draft.envId);
    if (draft.datasetId) parts.push("--dataset", draft.datasetId);
    parts.push("--junit", "pulse-junit.xml", "--json", "pulse-report.json");
    return parts.join(" ");
  });

  const ciYaml = $derived.by(() => {
    return [
      "name: Pulse Scenario Run",
      "",
      "on:",
      "  workflow_dispatch:",
      "  schedule:",
      '    - cron: "0 2 * * *"',
      "",
      "jobs:",
      "  pulse-run:",
      "    runs-on: ubuntu-latest",
      "    steps:",
      "      - name: Run Pulse scenario",
      "        run: " + ciCommand,
      "      - name: Upload Pulse reports",
      "        if: always()",
      "        uses: actions/upload-artifact@v4",
      "        with:",
      "          name: pulse-reports",
      "          path: |",
      "            pulse-junit.xml",
      "            pulse-report.json",
    ].join("\n");
  });

  function resetConfirm() {
    confirmId = null;
    if (confirmTimer !== null) {
      window.clearTimeout(confirmTimer);
      confirmTimer = null;
    }
  }

  function armDelete(id: string) {
    confirmId = id;
    if (confirmTimer !== null) window.clearTimeout(confirmTimer);
    confirmTimer = window.setTimeout(() => {
      confirmId = null;
      confirmTimer = null;
    }, 3500);
  }

  function setDraft(d: Draft) {
    draft = d;
    baseline = editableSig(d);
    tried = false;
    formErr = null;
  }

  function applySchedules(list: Schedule[], reinit: boolean) {
    schedules = list;
    if (reinit) {
      if (list.length > 0) {
        selectedId = list[0].id;
        setDraft(draftFromSchedule(list[0]));
      } else {
        selectedId = null;
        setDraft(newDraft());
      }
      return;
    }
    if (!selectedId) return;
    const cur = list.find((s) => s.id === selectedId);
    if (!cur) {
      selectedId = null;
      resetConfirm();
      setDraft(newDraft());
      return;
    }
    if (!dirty) {
      setDraft(draftFromSchedule(cur));
    } else {
      draft.createdAt = cur.createdAt;
      draft.updatedAt = cur.updatedAt;
      draft.lastRunAt = cur.lastRunAt;
      draft.lastStatus = cur.lastStatus;
      draft.lastRunId = cur.lastRunId;
      draft.nextRunAt = cur.nextRunAt;
    }
  }

  async function loadAll(pid: string | null) {
    const seq = ++loadSeq;
    schedSeq++;
    resetConfirm();
    listErr = null;
    query = "";
    refreshing = false;
    deletingId = null;
    if (!pid) {
      schedules = [];
      scenarios = [];
      datasets = [];
      loading = false;
      selectedId = null;
      setDraft(newDraft());
      return;
    }
    loading = true;
    schedules = [];
    scenarios = [];
    datasets = [];
    selectedId = null;
    setDraft(newDraft());
    try {
      const [sch, scn, ds] = await Promise.all([
        api.listSchedules(pid),
        api.listScenarios(pid),
        api.listDatasets(pid),
      ]);
      if (seq !== loadSeq) return;
      scenarios = scn ?? [];
      datasets = ds ?? [];
      applySchedules(sch ?? [], true);
    } catch (e) {
      if (seq === loadSeq) {
        listErr = errorText(e);
        app.toast("加载定时任务失败：" + listErr, "err");
      }
    } finally {
      if (seq === loadSeq) loading = false;
    }
  }

  async function refreshSchedules(pid: string | null, manual = false) {
    if (!pid) return;
    const seq = ++schedSeq;
    if (manual) refreshing = true;
    try {
      const list = await api.listSchedules(pid);
      if (seq !== schedSeq || destroyed) return;
      if (app.activeProjectId !== pid) return;
      listErr = null;
      applySchedules(list ?? [], false);
    } catch (e) {
      if (seq === schedSeq && !destroyed && manual) {
        app.toast("刷新定时任务失败：" + errorText(e), "err");
      }
    } finally {
      if (seq === schedSeq) refreshing = false;
    }
  }

  function selectSchedule(s: Schedule) {
    if (selectedId === s.id && draft.id === s.id) return;
    resetConfirm();
    selectedId = s.id;
    setDraft(draftFromSchedule(s));
  }

  function startNew() {
    resetConfirm();
    selectedId = null;
    setDraft(newDraft());
  }

  async function save() {
    if (saving) return;
    tried = true;
    const pid = app.activeProjectId;
    if (!pid) {
      app.toast("请先选择项目", "err");
      return;
    }
    if (scenarios.length === 0) {
      formErr = "当前项目还没有测试场景，请先到「场景」页签创建。";
      app.toast("请先到「场景」页签创建场景", "err");
      return;
    }
    formErr = null;
    if (nameInvalid || scenarioInvalid) return;
    if (draft.triggerType === "interval" && intervalInvalid) return;
    if (draft.triggerType === "daily" && dailyInvalid) return;

    const existing = draft.id ? (schedules.find((s) => s.id === draft.id) ?? null) : null;
    const intervalVal = intervalInvalid ? 30 : intervalNum;
    const dailyVal = dailyInvalid ? "09:00" : draft.dailyTime;
    const payload: Schedule = {
      id: draft.id || crypto.randomUUID(),
      projectId: pid,
      name: nameTrim,
      scenarioId: draft.scenarioId,
      envId: draft.envId || null,
      datasetId: draft.datasetId || null,
      triggerType: draft.triggerType === "daily" ? "daily" : "interval",
      intervalMinutes: intervalVal,
      dailyTime: dailyVal,
      enabled: draft.enabled,
      lastRunAt: existing?.lastRunAt ?? null,
      lastStatus: existing?.lastStatus ?? "",
      lastRunId: existing?.lastRunId ?? null,
      nextRunAt: existing?.nextRunAt ?? 0,
      createdAt: existing?.createdAt ?? 0,
      updatedAt: existing?.updatedAt ?? 0,
    };

    schedSeq++;
    saving = true;
    try {
      const saved = await api.saveSchedule(payload);
      if (destroyed) return;
      if (saved.projectId && saved.projectId !== app.activeProjectId) {
        await refreshSchedules(app.activeProjectId, false);
        return;
      }
      const exists = schedules.some((s) => s.id === saved.id);
      schedules = exists ? schedules.map((s) => (s.id === saved.id ? saved : s)) : [...schedules, saved];
      selectedId = saved.id;
      setDraft(draftFromSchedule(saved));
      app.toast(
        saved.nextRunAt > 0 && saved.enabled
          ? "定时任务已保存，下次运行：" + fmtDateTime(saved.nextRunAt)
          : "定时任务已保存",
        "ok",
      );
    } catch (e) {
      if (!destroyed) {
        const msg = errorText(e);
        formErr = msg;
        app.toast("保存定时任务失败：" + msg, "err");
      }
    } finally {
      if (!destroyed) saving = false;
    }
  }

  async function onDelete(s: Schedule) {
    if (deletingId) return;
    if (confirmId !== s.id) {
      armDelete(s.id);
      return;
    }
    resetConfirm();
    deletingId = s.id;
    schedSeq++;
    try {
      await api.deleteSchedule(s.id);
    } catch (e) {
      if (!destroyed) {
        deletingId = null;
        app.toast("删除定时任务失败：" + errorText(e), "err");
      }
      return;
    }
    if (destroyed) return;
    deletingId = null;
    app.toast("定时任务「" + (s.name || "未命名") + "」已删除", "ok");
    const idx = schedules.findIndex((x) => x.id === s.id);
    const remaining = schedules.filter((x) => x.id !== s.id);
    if (selectedId === s.id) {
      if (remaining.length > 0) {
        const next = remaining[Math.min(Math.max(idx, 0), remaining.length - 1)];
        selectedId = next.id;
        setDraft(draftFromSchedule(next));
      } else {
        selectedId = null;
        setDraft(newDraft());
      }
    }
    schedules = remaining;
    void refreshSchedules(app.activeProjectId, false);
  }

  async function runCurrent() {
    const sc = savedCurrent;
    if (!sc || runningId) return;
    await runSchedule(sc);
  }

  async function runSchedule(s: Schedule) {
    if (runningId) return;
    const target = schedules.find((x) => x.id === s.id) ?? s;
    if (!scenarios.some((x) => x.id === target.scenarioId)) {
      app.toast("关联场景已删除，无法运行", "err");
      return;
    }
    runningId = target.id;
    try {
      const res = await api.runScenario(target.scenarioId, target.envId, target.datasetId);
      if (destroyed) return;
      const r = res.run;
      const bad = r.failed + r.errors;
      app.toast(
        bad > 0
          ? "运行完成：通过 " + r.passed + "，失败 " + r.failed + "，错误 " + r.errors + "；可在「报告」页签查看详情"
          : "运行完成：全部通过（" + r.passed + "）；可在「报告」页签查看详情",
        bad > 0 ? "err" : "ok",
      );
      await refreshSchedules(app.activeProjectId, false);
    } catch (e) {
      if (!destroyed) app.toast("运行定时任务失败：" + errorText(e), "err");
    } finally {
      if (!destroyed) runningId = null;
    }
  }

  async function copyCi(kind: "cmd" | "yaml") {
    const text = kind === "cmd" ? ciCommand : ciYaml;
    try {
      await navigator.clipboard.writeText(text);
      app.toast(kind === "cmd" ? "已复制 CI 运行命令" : "已复制 GitHub Actions 配置", "ok");
    } catch {
      app.toast("复制失败，请手动选择文本复制", "err");
    }
  }

  $effect(() => {
    const pid = app.activeProjectId;
    untrack(() => {
      void loadAll(pid);
    });
  });

  onMount(() => {
    void (async () => {
      try {
        const un = await listen<ScheduleRanEvent>("pulse://schedule-ran", (ev) => {
          if (destroyed) return;
          const p = ev.payload;
          app.toast("定时任务已执行：" + statusLabel(p.status), p.status === "passed" ? "ok" : "err");
          void refreshSchedules(app.activeProjectId, false);
        });
        if (destroyed) un();
        else unlisten = un;
      } catch {
        unlisten = undefined;
      }
    })();

    refreshTimer = window.setInterval(() => {
      if (destroyed || document.hidden || saving || runningId) return;
      void refreshSchedules(app.activeProjectId, false);
    }, 30_000);
  });

  onDestroy(() => {
    destroyed = true;
    loadSeq++;
    schedSeq++;
    resetConfirm();
    if (refreshTimer !== null) {
      window.clearInterval(refreshTimer);
      refreshTimer = null;
    }
    unlisten?.();
    unlisten = undefined;
  });
</script>

<div class="sp">
  <aside class="sp-list" aria-label="定时任务列表">
    <div class="list-head">
      <span class="list-title">
        <span class="list-ico"><Icon name="timer" size={13} /></span>
        定时任务
        <span class="pill num">{schedules.length}</span>
      </span>
      <button
        type="button"
        class="icon-btn sm"
        onclick={() => void refreshSchedules(app.activeProjectId, true)}
        disabled={loading || refreshing || !app.activeProjectId}
        title="刷新"
        aria-label="刷新定时任务列表"
      >
        <span class={["spin-wrap", { spinning: loading || refreshing }]}><Icon name="refresh" size={14} /></span>
      </button>
    </div>

    <div class="search-wrap">
      <span class="search-ico"><Icon name="search" size={13} /></span>
      <input
        class="input search-input"
        type="search"
        placeholder="搜索任务或场景…"
        aria-label="搜索定时任务"
        value={query}
        oninput={(e) => (query = e.currentTarget.value)}
      />
      {#if query}
        <button
          type="button"
          class="icon-btn sm search-clear"
          onclick={() => (query = "")}
          title="清空搜索"
          aria-label="清空搜索"
        >
          <Icon name="close" size={12} />
        </button>
      {/if}
    </div>

    <button
      type="button"
      class="btn btn-subtle btn-block new-btn"
      onclick={startNew}
      disabled={!app.activeProjectId}
      title="新建定时任务"
    >
      <Icon name="plus" size={13} /> 新建定时任务
    </button>

    {#if listErr}
      <div class="list-err" role="alert" title={listErr}>
        <Icon name="warning" size={12} />
        <span>{listErr}</span>
      </div>
    {/if}

    <div class="list-scroll">
      {#if loading && schedules.length === 0}
        <div class="list-loading">
          <span class="skeleton sk-row"></span>
          <span class="skeleton sk-row"></span>
          <span class="skeleton sk-row"></span>
        </div>
      {:else if !app.activeProjectId}
        <div class="list-empty">
          <span class="empty-ico"><Icon name="timer" size={18} /></span>
          <p class="empty-title">请先选择项目</p>
          <p class="hint">选择项目后可管理定时任务</p>
        </div>
      {:else if schedules.length === 0}
        <div class="list-empty">
          <span class="empty-ico"><Icon name="timer" size={18} /></span>
          <p class="empty-title">暂无定时任务</p>
          <p class="hint">点击上方「新建定时任务」，按固定间隔或每天定时自动运行场景</p>
        </div>
      {:else if filtered.length === 0}
        <div class="list-empty">
          <span class="empty-ico"><Icon name="search" size={18} /></span>
          <p class="empty-title">没有匹配的定时任务</p>
          <p class="hint">试试其他关键词，或清空搜索</p>
        </div>
      {:else}
        {#each filtered as s (s.id)}
          <div class={["sch-item", { active: selectedId === s.id }]}>
            <button
              type="button"
              class="sch-main"
              onclick={() => selectSchedule(s)}
              title={s.name || "未命名定时任务"}
            >
              <span class="sch-top">
                <span class={["dot", { on: s.enabled }]} aria-hidden="true"></span>
                <span class="sch-name">{s.name || "未命名定时任务"}</span>
                <span class={["tag", statusTone(s.lastStatus)]}>
                  <Icon name={statusIcon(s.lastStatus)} size={11} />
                  {statusLabel(s.lastStatus)}
                </span>
              </span>
              <span class="sch-sub">
                {#if scenarioNames[s.scenarioId]}
                  <span class="sch-scn"><Icon name="flask" size={11} /> {scenarioNames[s.scenarioId]}</span>
                {:else}
                  <span class="sch-scn gone"><Icon name="warning" size={11} /> 场景已删除</span>
                {/if}
              </span>
              <span class="sch-meta">
                <span class="sch-trig">
                  <Icon name={s.triggerType === "daily" ? "clock" : "repeat"} size={11} />
                  {triggerDesc(s)}
                </span>
                <span class={["sch-en", { on: s.enabled, off: !s.enabled }]}>{s.enabled ? "已启用" : "已停用"}</span>
              </span>
              <span class="sch-next">
                <Icon name="timer" size={11} />
                {#if !s.enabled}
                  <span>已停用，不参与调度</span>
                {:else if s.nextRunAt > 0}
                  <span>下次 <span class="num">{fmtDateTime(s.nextRunAt)}</span></span>
                {:else}
                  <span>等待后端调度</span>
                {/if}
              </span>
            </button>
            <button
              type="button"
              class={["icon-btn sm sch-del", { arming: confirmId === s.id }]}
              onclick={() => void onDelete(s)}
              disabled={deletingId !== null}
              title={confirmId === s.id ? "再次点击确认删除" : "删除定时任务"}
              aria-label={confirmId === s.id ? "确认删除定时任务" : "删除定时任务"}
            >
              {#if confirmId === s.id}
                <Icon name="warning" size={12} /><span>确认删除</span>
              {:else}
                <Icon name="trash" size={13} />
              {/if}
            </button>
          </div>
        {/each}
      {/if}
    </div>
  </aside>

  <div class="sp-main">
    <section class="editor card" aria-label="定时任务配置">
      <header class="ed-head">
        <div class="ed-title">
          <span class="ed-ico"><Icon name="timer" size={15} /></span>
          <div class="ed-title-txt">
            <h4>{draft.id ? "编辑定时任务" : "新建定时任务"}</h4>
            <span class="ed-sub">
              {#if draft.id}
                下次运行由后端计算{#if draft.enabled && draft.nextRunAt > 0}：<span class="num">{fmtDateTime(draft.nextRunAt)}</span>{/if}
              {:else}
                配置关联场景与触发方式，保存后由后端自动调度
              {/if}
            </span>
          </div>
          {#if draft.id}
            {#if dirty}
              <span class="tag warn"><Icon name="edit" size={11} /> 未保存更改</span>
            {:else}
              <span class="tag ok"><Icon name="checkCircle" size={11} /> 已保存</span>
            {/if}
          {:else}
            <span class="tag accent"><Icon name="sparkles" size={11} /> 新建</span>
          {/if}
        </div>
        <div class="ed-actions">
          <button
            type="button"
            class="btn"
            onclick={() => void runCurrent()}
            disabled={!canRun}
            title={runTitle}
          >
            {#if isRunning}
              <span class="spin"><Icon name="loader" size={13} /></span> 运行中…
            {:else}
              <Icon name="play" size={13} /> 立即运行
            {/if}
          </button>
          <button
            type="button"
            class="btn btn-primary"
            onclick={() => void save()}
            disabled={!canSave}
            title={scenarios.length === 0 ? "请先到「场景」页签创建场景" : "保存定时任务"}
          >
            {#if saving}
              <span class="spin"><Icon name="save" size={13} /></span> 保存中…
            {:else}
              <Icon name="save" size={13} /> 保存
            {/if}
          </button>
        </div>
      </header>

      {#if !app.activeProjectId}
        <div class="form-err" role="alert">
          <Icon name="warning" size={13} />
          <span>请先选择一个项目，再配置定时任务。</span>
        </div>
      {/if}

      {#if draft.id}
        <div class="ed-meta">
          <span class="meta-item" title="下次运行时间由后端计算，保存后更新">
            <Icon name="clock" size={12} />
            <span class="mk">下次运行</span>
            {#if !draft.enabled}
              <b>—</b><em>已停用</em>
            {:else if draft.nextRunAt > 0}
              <b class="num">{fmtDateTime(draft.nextRunAt)}</b>
            {:else}
              <b>待后端计算</b>
            {/if}
          </span>
          <span class="meta-item">
            <Icon name="activity" size={12} />
            <span class="mk">最近运行</span>
            {#if draft.lastRunAt}
              <b class="num">{fmtDateTime(draft.lastRunAt)}</b>
            {:else}
              <b>尚未运行</b>
            {/if}
          </span>
          <span class={["tag", statusTone(draft.lastStatus)]}>
            <Icon name={statusIcon(draft.lastStatus)} size={11} />
            {statusLabel(draft.lastStatus)}
          </span>
          {#if draft.lastStatus === "passed" || draft.lastStatus === "failed"}
            <span class="meta-note">最近结果可在「报告」页签查看</span>
          {/if}
        </div>
      {/if}

      <div class="form">
        <label class="field">
          <span class="lbl">任务名称 <em class="req">*</em></span>
          <input
            class={["input", { invalid: tried && nameInvalid }]}
            type="text"
            placeholder="例如：每 30 分钟冒烟测试"
            maxlength="80"
            aria-label="任务名称"
            value={draft.name}
            oninput={(e) => (draft.name = e.currentTarget.value)}
            aria-invalid={tried && nameInvalid ? "true" : undefined}
          />
          {#if tried && nameInvalid}
            <span class="err"><Icon name="warning" size={11} /> 请填写任务名称</span>
          {/if}
        </label>

        <div class="field">
          <span class="lbl">关联场景 <em class="req">*</em></span>
          <Select
            value={draft.scenarioId}
            options={scenarioOptions}
            onchange={(v) => {
              draft.scenarioId = v;
            }}
            placeholder={scenarios.length === 0 ? "暂无可选场景" : "选择要运行的测试场景"}
            size="md"
            searchable="auto"
            width="100%"
            disabled={scenarios.length === 0}
            ariaLabel="关联场景"
          />
          {#if scenarios.length === 0}
            <span class="warn-hint"><Icon name="warning" size={11} /> 当前项目还没有测试场景，请先到「场景」页签创建。</span>
          {:else if draft.scenarioId && !scenarioNames[draft.scenarioId]}
            <span class="err"><Icon name="warning" size={11} /> 原关联场景已删除，请重新选择后保存。</span>
          {:else if tried && scenarioInvalid}
            <span class="err"><Icon name="warning" size={11} /> 请选择关联场景</span>
          {/if}
        </div>

        <div class="form-row">
          <div class="field">
            <span class="lbl">运行环境</span>
            <Select
              value={draft.envId}
              options={envOptions}
              onchange={(v) => {
                draft.envId = v;
              }}
              placeholder="不指定环境"
              size="md"
              searchable="auto"
              width="100%"
              ariaLabel="运行环境"
            />
            <span class="hint">不指定时沿用场景自身的环境设置</span>
          </div>
          <div class="field">
            <span class="lbl">数据集</span>
            <Select
              value={draft.datasetId}
              options={datasetOptions}
              onchange={(v) => {
                draft.datasetId = v;
              }}
              placeholder="不使用数据集"
              size="md"
              searchable="auto"
              width="100%"
              ariaLabel="测试数据集"
            />
            <span class="hint">选择后按数据集多行数据驱动场景执行</span>
          </div>
        </div>

        <div class="form-row">
          <div class="field">
            <span class="lbl">触发方式 <em class="req">*</em></span>
            <Select
              value={draft.triggerType}
              options={TRIGGER_OPTIONS}
              onchange={(v) => {
                draft.triggerType = v === "daily" ? "daily" : "interval";
              }}
              placeholder="选择触发方式"
              size="md"
              searchable={false}
              width="100%"
              ariaLabel="触发方式"
            />
          </div>
          {#if draft.triggerType === "daily"}
            <label class="field">
              <span class="lbl">每天运行时间 <em class="req">*</em></span>
              <input
                class={["input mono time-input", { invalid: tried && dailyInvalid }]}
                type="time"
                aria-label="每天运行时间"
                value={draft.dailyTime}
                oninput={(e) => (draft.dailyTime = e.currentTarget.value.slice(0, 5))}
                aria-invalid={tried && dailyInvalid ? "true" : undefined}
              />
              <span class="hint">24 小时制 HH:MM，按本机本地时间计算下次运行</span>
              {#if tried && dailyInvalid}
                <span class="err"><Icon name="warning" size={11} /> 请填写有效时间，格式 HH:MM（00:00–23:59）</span>
              {/if}
            </label>
          {:else}
            <label class="field">
              <span class="lbl">间隔分钟数 <em class="req">*</em></span>
              <span class="num-wrap">
                <input
                  class={["input mono num-input", { invalid: tried && intervalInvalid }]}
                  type="text"
                  inputmode="numeric"
                  placeholder="30"
                  maxlength="5"
                  aria-label="间隔分钟数"
                  value={draft.intervalText}
                  oninput={(e) => {
                    const cleaned = e.currentTarget.value.replace(/\D/g, "").slice(0, 5);
                    if (e.currentTarget.value !== cleaned) e.currentTarget.value = cleaned;
                    draft.intervalText = cleaned;
                  }}
                  aria-invalid={tried && intervalInvalid ? "true" : undefined}
                />
                <span class="unit">分钟</span>
              </span>
              <span class="hint">{intervalHint}</span>
              {#if tried && intervalInvalid}
                <span class="err"><Icon name="warning" size={11} /> 间隔需为 1–10080 的整数分钟</span>
              {/if}
            </label>
          {/if}
        </div>

        <div class="field en-field">
          <span class="lbl">启用状态</span>
          <label class="switch en-switch">
            <input
              type="checkbox"
              aria-label="启用定时任务"
              checked={draft.enabled}
              onchange={(e) => (draft.enabled = e.currentTarget.checked)}
            />
            <span class="track"></span>
            <span class="en-txt">
              <b>{draft.enabled ? "已启用" : "已停用"}</b>
              <span class="hint">
                {draft.enabled ? "到达触发时间后由后端自动运行关联场景" : "停用后不会自动触发，仍可手动「立即运行」"}
              </span>
            </span>
          </label>
        </div>
      </div>

      {#if formErr}
        <div class="form-err" role="alert">
          <Icon name="warning" size={13} />
          <span>{formErr}</span>
        </div>
      {/if}

      <footer class="ed-foot">
        <span class="foot-hint">
          <Icon name="info" size={12} />
          启用后后端每 15 秒检查到期任务并自动运行；下次运行时间（nextRunAt）由后端在保存时计算并返回。
        </span>
        <span class="foot-hint">
          <Icon name="doc" size={12} />
          「立即运行」的结果可在「报告」页签查看。
        </span>
      </footer>
    </section>

    <section class="ci card" aria-label="CI 接入">
      <header class="ci-head">
        <div class="ci-title">
          <span class="ci-ico"><Icon name="terminal" size={14} /></span>
          <div class="ci-title-txt">
            <h4>CI 接入</h4>
            <span class="hint">无界面 CLI 命令与 GitHub Actions 片段，供流水线直接运行当前场景</span>
          </div>
        </div>
        {#if ciHasScenario}
          <span class="tag accent"><Icon name="checkCircle" size={11} /> 使用当前已选场景 ID</span>
        {:else}
          <span class="tag warn"><Icon name="warning" size={11} /> 占位：请先选择已保存场景</span>
        {/if}
      </header>

      <div class="ci-block">
        <div class="ci-block-head">
          <span class="section-title"><Icon name="code" size={12} /> 运行命令</span>
          <button type="button" class="btn btn-sm" onclick={() => void copyCi("cmd")} title="复制 CI 运行命令">
            <Icon name="copy" size={12} /> 复制命令
          </button>
        </div>
        <pre class="ci-pre mono">{ciCommand}</pre>
      </div>

      <div class="ci-block">
        <div class="ci-block-head">
          <span class="section-title"><Icon name="layers" size={12} /> GitHub Actions 工作流片段</span>
          <button type="button" class="btn btn-sm" onclick={() => void copyCi("yaml")} title="复制 GitHub Actions YAML 片段">
            <Icon name="copy" size={12} /> 复制 YAML
          </button>
        </div>
        <pre class="ci-pre mono yaml">{ciYaml}</pre>
      </div>

      <div class="ci-foot">
        <p>
          <Icon name="info" size={12} />
          <span>
            退出码约定：<b class="num">0</b> 全部通过 · <b class="num">1</b> 有失败 · <b class="num">2</b> 执行出错；报告写入
            <code>--junit</code> / <code>--json</code> 指定的文件。
          </span>
        </p>
        <p>
          <Icon name="info" size={12} />
          <span>CLI 运行不依赖界面，报告文件可直接供 CI 解析；定时任务仅在 Pulse 运行时触发（关闭应用后不会自动调度）。</span>
        </p>
        <p>
          <Icon name="info" size={12} />
          <span>运行前请确保 CI 环境中可执行 <code>pulse.exe</code>（例如随仓库或预构建产物提供），报告路径可按需调整。</span>
        </p>
        {#if !ciHasScenario}
          <p class="ci-warn">
            <Icon name="warning" size={12} />
            <span>当前未选择已保存的场景，命令中的 <code>&lt;场景ID&gt;</code> 需替换为实际场景 ID。</span>
          </p>
        {/if}
      </div>
    </section>
  </div>
</div>

<style>
  @keyframes sp-spin {
    to {
      transform: rotate(360deg);
    }
  }
  .spin,
  .spin-wrap.spinning {
    animation: sp-spin 0.9s linear infinite;
  }
  .spin-wrap {
    display: inline-flex;
  }
  .spin {
    display: inline-flex;
  }

  .sp {
    height: 100%;
    min-height: 0;
    display: grid;
    grid-template-columns: 300px minmax(0, 1fr);
    gap: var(--sp-6);
    color: var(--text);
  }

  /* ---------- 左侧列表 ---------- */
  .sp-list {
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
  .search-wrap {
    position: relative;
    display: flex;
    align-items: center;
  }
  .search-ico {
    position: absolute;
    left: var(--sp-4);
    display: inline-flex;
    color: var(--text-faint);
    pointer-events: none;
  }
  .search-input {
    height: 30px;
    padding-left: 28px;
    padding-right: 28px;
    font-size: var(--text-sm);
  }
  .search-input::-webkit-search-cancel-button {
    display: none;
  }
  .search-clear {
    position: absolute;
    right: 3px;
  }
  .new-btn {
    height: 30px;
    font-size: var(--text-sm);
  }
  .list-err {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-3) var(--sp-4);
    border-radius: var(--r-sm);
    background: color-mix(in srgb, var(--danger) 10%, transparent);
    border: 1px solid color-mix(in srgb, var(--danger) 28%, transparent);
    color: var(--danger);
    font-size: var(--text-xs);
  }
  .list-err span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .list-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding-right: 2px;
  }
  .list-loading {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    padding: var(--sp-2);
  }
  .sk-row {
    display: block;
    height: 62px;
    border-radius: var(--r-md);
  }
  .list-empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--sp-3);
    padding: var(--sp-8) var(--sp-5);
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
    max-width: 220px;
  }

  .sch-item {
    position: relative;
    display: flex;
    align-items: flex-start;
    gap: 2px;
    border-radius: var(--r-md);
    border: 1px solid transparent;
    background: transparent;
    transition:
      background var(--dur-1) var(--ease),
      border-color var(--dur-1) var(--ease);
  }
  .sch-item:hover {
    background: var(--hover);
  }
  .sch-item.active {
    background: var(--accent-soft);
    border-color: var(--accent-border);
  }
  .sch-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: var(--sp-4) var(--sp-4) var(--sp-4) var(--sp-5);
    border: 0;
    border-radius: var(--r-md);
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .sch-main:focus-visible {
    outline: none;
    box-shadow: var(--ring);
  }
  .sch-top {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-width: 0;
  }
  .dot {
    width: 7px;
    height: 7px;
    flex-shrink: 0;
    border-radius: 50%;
    background: var(--text-faint);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--text-faint) 20%, transparent);
  }
  .dot.on {
    background: var(--ok);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--ok) 24%, transparent);
  }
  .sch-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--text-strong);
  }
  .sch-item.active .sch-name {
    color: var(--text-strong);
  }
  .sch-sub {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-width: 0;
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .sch-scn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sch-scn.gone {
    color: var(--warn);
    font-weight: var(--weight-medium);
  }
  .sch-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-4);
    min-width: 0;
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .sch-trig {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sch-en {
    display: inline-flex;
    align-items: center;
    flex-shrink: 0;
    height: 17px;
    padding: 0 5px;
    border-radius: var(--r-xs);
    border: 1px solid var(--border);
    background: var(--surface-2);
    font-size: var(--text-2xs);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .sch-en.on {
    color: var(--ok);
    border-color: color-mix(in srgb, var(--ok) 30%, transparent);
    background: color-mix(in srgb, var(--ok) 10%, transparent);
  }
  .sch-en.off {
    color: var(--text-faint);
  }
  .sch-next {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .sch-item .sch-del {
    opacity: 0;
    margin-top: 6px;
    transition:
      opacity var(--dur-1) var(--ease),
      background var(--dur-1) var(--ease),
      color var(--dur-1) var(--ease),
      border-color var(--dur-1) var(--ease);
  }
  .sch-item:hover .sch-del,
  .sch-item:focus-within .sch-del,
  .sch-del:focus-visible,
  .sch-item .sch-del.arming {
    opacity: 1;
  }
  .sch-item .sch-del:hover {
    color: var(--danger);
    background: color-mix(in srgb, var(--danger) 12%, transparent);
  }
  .sch-item .sch-del:disabled {
    opacity: 0.35;
    cursor: not-allowed;
  }
  .sch-item .sch-del.arming {
    width: auto;
    padding: 0 var(--sp-4);
    display: inline-flex;
    align-items: center;
    gap: 4px;
    white-space: nowrap;
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    color: var(--danger);
    background: color-mix(in srgb, var(--danger) 12%, transparent);
    border-color: color-mix(in srgb, var(--danger) 34%, transparent);
  }

  /* ---------- 右侧主区 ---------- */
  .sp-main {
    min-width: 0;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: var(--sp-6);
    padding-right: 2px;
    scrollbar-width: thin;
    scrollbar-color: var(--surface-3) transparent;
  }
  .editor {
    display: flex;
    flex-direction: column;
    gap: var(--sp-6);
    padding: var(--sp-7);
    flex-shrink: 0;
  }
  .ed-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--sp-5);
    flex-wrap: wrap;
  }
  .ed-title {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    min-width: 0;
    flex-wrap: wrap;
  }
  .ed-ico {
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
    gap: 2px;
    min-width: 0;
  }
  .ed-title-txt h4 {
    margin: 0;
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-tight);
    color: var(--text-strong);
    line-height: var(--lh-tight);
  }
  .ed-sub {
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .ed-actions {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    flex-shrink: 0;
    margin-left: auto;
  }
  .ed-meta {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--sp-4) var(--sp-6);
    padding: var(--sp-4) var(--sp-5);
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--panel-inset);
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .meta-item {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .meta-item b {
    font-weight: var(--weight-medium);
    color: var(--text);
  }
  .meta-item em {
    font-style: normal;
    color: var(--text-faint);
  }
  .mk {
    color: var(--text-faint);
  }
  .meta-note {
    color: var(--text-faint);
  }

  .form {
    display: flex;
    flex-direction: column;
    gap: var(--sp-6);
  }
  .form-row {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-6);
    align-items: start;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .lbl {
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
  .field .hint {
    margin: 0;
  }
  .err {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: var(--text-xs);
    color: var(--danger);
  }
  .warn-hint {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: var(--text-xs);
    color: var(--warn);
  }
  .num-wrap {
    position: relative;
    display: flex;
    align-items: center;
  }
  .num-input {
    padding-right: 46px;
    font-variant-numeric: tabular-nums;
  }
  .unit {
    position: absolute;
    right: var(--sp-5);
    font-size: var(--text-xs);
    color: var(--text-faint);
    pointer-events: none;
  }
  .time-input {
    max-width: 180px;
    font-variant-numeric: tabular-nums;
  }

  .en-field {
    padding-top: var(--sp-1);
  }
  .switch.en-switch {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-4);
    width: 100%;
    padding: var(--sp-4) var(--sp-5);
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--panel-inset);
    transition:
      border-color var(--dur-1) var(--ease),
      background var(--dur-1) var(--ease);
  }
  .switch.en-switch:hover {
    border-color: var(--border-strong);
  }
  .switch.en-switch .track {
    margin-top: 1px;
  }
  .en-txt {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .en-txt b {
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--text);
  }
  .en-txt .hint {
    margin: 0;
  }

  .form-err {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-4) var(--sp-5);
    border-radius: var(--r-md);
    background: color-mix(in srgb, var(--danger) 10%, transparent);
    border: 1px solid color-mix(in srgb, var(--danger) 28%, transparent);
    color: var(--danger);
    font-size: var(--text-xs);
  }
  .form-err span {
    min-width: 0;
    word-break: break-word;
  }
  .ed-foot {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding-top: var(--sp-5);
    border-top: 1px solid var(--divider);
  }
  .foot-hint {
    display: inline-flex;
    align-items: flex-start;
    gap: 5px;
    font-size: var(--text-xs);
    line-height: var(--lh-base);
    color: var(--text-faint);
  }
  .foot-hint :global(svg) {
    flex-shrink: 0;
    margin-top: 2px;
  }

  /* ---------- CI 接入 ---------- */
  .ci {
    display: flex;
    flex-direction: column;
    gap: var(--sp-6);
    padding: var(--sp-7);
    flex-shrink: 0;
  }
  .ci-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-4);
    flex-wrap: wrap;
  }
  .ci-title {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    min-width: 0;
  }
  .ci-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    flex-shrink: 0;
    border-radius: var(--r-md);
    background: var(--accent-soft);
    border: 1px solid var(--accent-border);
    color: var(--accent-ink);
  }
  .ci-title-txt {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .ci-title-txt h4 {
    margin: 0;
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    line-height: var(--lh-tight);
  }
  .ci-title .hint {
    margin: 0;
  }
  .ci-block {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .ci-block-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-4);
  }
  .ci-pre {
    margin: 0;
    max-width: 100%;
    padding: var(--sp-5);
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--inset);
    color: var(--text-code);
    font-family: var(--mono);
    font-size: var(--text-xs);
    line-height: var(--lh-loose);
    white-space: pre;
    overflow-x: auto;
  }
  .ci-pre.yaml {
    max-height: 320px;
    overflow-y: auto;
  }
  .ci-foot {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding-top: var(--sp-5);
    border-top: 1px solid var(--divider);
  }
  .ci-foot p {
    margin: 0;
    display: flex;
    align-items: flex-start;
    gap: 5px;
    font-size: var(--text-xs);
    line-height: var(--lh-base);
    color: var(--text-faint);
  }
  .ci-foot p span {
    min-width: 0;
  }
  .ci-foot p :global(svg) {
    flex-shrink: 0;
    margin-top: 2px;
  }
  .ci-foot b {
    font-weight: var(--weight-semibold);
    color: var(--text-dim);
  }
  .ci-foot code {
    padding: 1px 4px;
    border-radius: var(--r-xs);
    background: var(--surface-2);
    color: var(--text);
    font-family: var(--mono);
    font-size: var(--text-2xs);
  }
  .ci-foot p.ci-warn {
    color: var(--warn);
  }

  /* ---------- 滚动条 ---------- */
  .sp-main::-webkit-scrollbar,
  .list-scroll::-webkit-scrollbar,
  .ci-pre::-webkit-scrollbar {
    width: 8px;
    height: 8px;
  }
  .sp-main::-webkit-scrollbar-thumb,
  .list-scroll::-webkit-scrollbar-thumb,
  .ci-pre::-webkit-scrollbar-thumb {
    background: var(--surface-3);
    border-radius: var(--r-full);
  }
  .sp-main::-webkit-scrollbar-track,
  .list-scroll::-webkit-scrollbar-track,
  .ci-pre::-webkit-scrollbar-track {
    background: transparent;
  }

  @media (max-width: 900px) {
    .sp {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: minmax(0, 240px) minmax(0, 1fr);
    }
    .form-row {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .spin,
    .spin-wrap.spinning {
      animation: none;
    }
    .sch-item,
    .sch-item .sch-del,
    .switch.en-switch {
      transition: none;
    }
  }
</style>
