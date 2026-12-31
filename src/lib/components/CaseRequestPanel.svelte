<script lang="ts">
  import { untrack } from "svelte";
  import { app } from "../store.svelte";
  import type { CaseRunResult, ResponseExample, RunItemDetail } from "../types";
  import type { TabState as StoreTabState } from "../store.svelte";
  import { api, errorText } from "../api";
  import RequestPanel from "./RequestPanel.svelte";
  import AssertionList from "./AssertionList.svelte";
  import VariantTableEditor from "./VariantTableEditor.svelte";
  import Select, { type SelectOption } from "./Select.svelte";
  import Icon from "./Icon.svelte";
  import { fmtBytes, fmtMs, uid } from "../format";

  interface Props {
    tab: StoreTabState;
  }
  let { tab }: Props = $props();

  const meta = $derived(tab.caseMeta!);
  const iface = $derived(app.interfaces.find((i) => i.id === tab.draft.interfaceId) ?? null);
  const ifaceShort = $derived(shortIfaceName(iface?.name || "接口"));
  const caseTitleLabel = $derived(`${iface?.name || "所属接口"}（${meta?.name || "未命名用例"}）`);

  let responseExamples = $state<ResponseExample[]>([]);
  let runAssertBusy = $state(false);
  let runAssertResult = $state<CaseRunResult | null>(null);
  let runningVariants = $state(false);
  let variantItems = $state<RunItemDetail[]>([]);
  let confirmDel = $state(false);
  let delTimer: number | null = null;

  $effect(() => {
    const k = tab.key;
    const ifaceId = tab.draft.interfaceId;
    untrack(() => {
      runAssertResult = null;
      variantItems = [];
      void loadExamples(ifaceId);
    });
    void k;
  });

  async function loadExamples(ifaceId: string) {
    if (!ifaceId) {
      responseExamples = [];
      return;
    }
    try {
      responseExamples = await api.listResponseExamples(ifaceId);
    } catch {
      responseExamples = [];
    }
  }

  function shortIfaceName(n: string): string {
    const t = n.trim();
    return t.length > 8 ? t.slice(0, 8) + "…" : t;
  }

  const enabledAssertCount = $derived(
    (meta?.assertions ?? []).filter((a) => a.enabled !== false).length + (meta?.extracts ?? []).filter((x) => x.enabled !== false).length,
  );
  const enabledVarCount = $derived((meta?.variants ?? []).filter((v) => v.enabled !== false).length);
  const respFlagOn = $derived(app.saveRespFlagFor(tab.key));

  const EXTRACT_KIND_OPTIONS: SelectOption[] = [
    { value: "jsonPath", label: "JSON 路径" },
    { value: "regex", label: "正则" },
    { value: "header", label: "响应头" },
    { value: "cookie", label: "Cookie" },
    { value: "status", label: "状态码" },
  ];
  const EXTRACT_SCOPE_OPTIONS: SelectOption[] = [
    { value: "temp", label: "临时变量" },
    { value: "env", label: "环境变量" },
    { value: "global", label: "全局变量" },
  ];

  function addExtract() {
    meta.extracts.push({
      id: uid(),
      kind: "jsonPath",
      target: "",
      variable: "",
      scope: "temp",
      template: "",
      enabled: true,
    });
  }

  async function runAssertions() {
    if (runAssertBusy) return;
    runAssertBusy = true;
    try {
      const res = await app.runCaseTabByKey(tab.key);
      if (res) {
        runAssertResult = res;
        const passed = res.assertions.filter((a) => a.passed).length;
        app.toast(
          `用例「${res.name}」执行${res.ok ? "通过" : "未通过"}（断言 ${passed}/${res.assertions.length}，状态码 ${res.status ?? "-"}）`,
          res.ok ? "ok" : "err",
        );
      }
    } finally {
      runAssertBusy = false;
    }
  }

  async function runAllVariants() {
    if (runningVariants) return;
    runningVariants = true;
    variantItems = [];
    try {
      // 直接保存当前用例（名称缺失时先弹命名弹窗）
      const saved = await app.saveCaseTabDirect(tab.key);
      if (!saved) return;
      const res = await api.runTestPlan({
        projectId: app.activeProjectId ?? "",
        envId: app.activeEnvId ?? null,
        interfaceIds: [],
        caseIds: [saved.id],
        folderId: null,
        includeCases: false,
        channels: [],
        categories: [],
        concurrency: 4,
        loops: 1,
        intervalMs: 0,
        stopOnFailure: false,
      });
      variantItems = res.items;
      const bad = res.run.failed + res.run.errors;
      app.toast(`参数组执行完成：通过 ${res.run.passed} 项，未通过 ${bad} 项`, bad > 0 ? "err" : "ok");
    } catch (e) {
      app.toast("运行参数组失败：" + errorText(e), "err");
    } finally {
      runningVariants = false;
    }
  }

  function onDelClick() {
    if (!meta.caseId) return;
    if (!confirmDel) {
      confirmDel = true;
      if (delTimer !== null) clearTimeout(delTimer);
      delTimer = window.setTimeout(() => { confirmDel = false; }, 3200);
      return;
    }
    confirmDel = false;
    void app.deleteCaseEverywhere(meta.caseId);
  }

  function toggleSaveResp() {
    app.setSaveRespFlag(tab.key, !respFlagOn);
    app.toast(respFlagOn ? "已关闭「同时保存响应」" : "已开启「同时保存响应」（下次保存用例时把当前响应一并存为参考响应）", "ok");
  }

  function openInterfaceTab() {
    if (iface) app.openInterfaceTab(iface, "run", true);
  }
</script>

{#snippet urlActions()}
  <button
    type="button"
    class="btn btn-subtle case-save-btn"
    data-testid="case-save-btn"
    onclick={() => void app.saveCaseTabDirect(tab.key)}
    title="保存当前用例（Ctrl+S）：已保存过的用例直接保存，不弹窗；新用例会先弹出命名框"
  >
    <Icon name="save" size={12} /> 保存
  </button>
  <button
    type="button"
    class="btn btn-ghost btn-sm save-as-case-btn"
    data-testid="case-save-as-btn"
    onclick={() => app.openSaveCaseDialog(tab.key)}
    title="重命名 / 修改分组与标签，或另存为一条新用例"
  >
    <Icon name="saveAs" size={12} /> 另存为
  </button>
  <button
    type="button"
    class={["btn btn-ghost btn-sm save-resp-btn", { on: respFlagOn }]}
    onclick={toggleSaveResp}
    title={`同时保存响应：${respFlagOn ? "已开启" : "已关闭"}。开启后点「保存」会把最近一次响应一并存入接口的参考响应`}
    aria-pressed={respFlagOn}
  >
    <Icon name={respFlagOn ? "checkCircle" : "check"} size={12} />
    <span class="srb-txt">存响应</span>
  </button>
  {#if meta.caseId}
    <button
      type="button"
      class={["btn btn-ghost btn-sm del-case-btn", { danger: confirmDel }]}
      onclick={onDelClick}
      title="删除当前测试用例"
    >
      <Icon name={confirmDel ? "warning" : "trash"} size={12} /> {confirmDel ? "确认删除" : "删除"}
    </button>
  {/if}
{/snippet}

{#snippet casePostPanel()}
  <div class="cp-wrap" data-testid="case-post-panel">
    <div class="cp-bar">
      <span class="cp-hint">断言与提取保存在当前用例下；上方「保存」会直接写入当前用例（不弹窗），也可点「另存为」改名或复制新用例。</span>
      <button
        type="button"
        class="btn btn-primary btn-sm"
        data-testid="run-assert-btn"
        onclick={() => void runAssertions()}
        disabled={runAssertBusy}
      >
        <Icon name="play" size={12} /> {runAssertBusy ? "执行中…" : "保存并运行断言"}
      </button>
    </div>

    {#if runAssertResult}
      <div class={["cp-result", runAssertResult.ok ? "pass" : "fail"]}>
        <div class="cpr-head">
          <Icon name={runAssertResult.ok ? "checkCircle" : "xCircle"} size={14} />
          <strong>{runAssertResult.ok ? "用例通过" : "用例未通过"}</strong>
          <span class="mono">HTTP {runAssertResult.status ?? "-"}</span>
          <span class="mono">{fmtMs(runAssertResult.totalMs)}</span>
          <span class="mono">{fmtBytes(runAssertResult.sizeBytes)}</span>
          <span class="cpr-n">断言 {runAssertResult.assertions.filter((a) => a.passed).length}/{runAssertResult.assertions.length}</span>
        </div>
        {#each runAssertResult.assertions as a, i (i)}
          <div class={["cpr-row", { bad: !a.passed }]}>
            <Icon name={a.passed ? "checkCircle" : "xCircle"} size={12} />
            <span>{a.message}</span>
          </div>
        {/each}
        {#if runAssertResult.extracts.length > 0}
          <div class="cpr-sub">提取结果：</div>
          {#each runAssertResult.extracts as x, i (i)}
            <div class={["cpr-row", { bad: !x.ok }]}>
              <Icon name={x.ok ? "checkCircle" : "xCircle"} size={12} />
              <span class="mono">{x.variable} = {x.value || x.message}</span>
            </div>
          {/each}
        {/if}
      </div>
    {/if}

    <div class="cp-section">
      <div class="cp-sec-title">断言规则</div>
      <AssertionList assertions={meta.assertions} examples={responseExamples} />
    </div>

    <div class="cp-section">
      <div class="cp-sec-title">变量提取</div>
      {#if meta.extracts.length === 0}
        <button type="button" class="ex-add-btn" onclick={addExtract}><Icon name="plus" size={12} /> 添加提取变量规则</button>
      {:else}
        <div class="ex-grid">
          <div class="ex-head"><span>类型</span><span>目标</span><span>变量名</span><span>模板/下标</span><span>作用域</span><span></span></div>
          {#each meta.extracts as x, i (x.id + ":" + i)}
            <div class={["ex-r", { off: !x.enabled }]}>
              <Select value={x.kind} options={EXTRACT_KIND_OPTIONS} onchange={(v) => (x.kind = v)} size="sm" searchable={false} width="100%" minWidth={105} ariaLabel="提取类型" />
              <input class="input input-sm mono ex-in" bind:value={x.target} placeholder="如 $.data.token" aria-label="提取目标" />
              <input class="input input-sm mono ex-in" bind:value={x.variable} placeholder="变量名" aria-label="提取变量名" />
              <input class="input input-sm mono ex-in" bind:value={x.template} disabled={x.kind !== "regex" && x.kind !== "jsonPath"} placeholder="如 $1 / 下标" aria-label="提取模板" />
              <Select value={x.scope} options={EXTRACT_SCOPE_OPTIONS} onchange={(v) => (x.scope = v)} size="sm" searchable={false} width="100%" minWidth={95} ariaLabel="作用域" />
              <button type="button" class="icon-btn sm danger" onclick={() => meta.extracts.splice(i, 1)} aria-label="删除提取"><Icon name="close" size={12} /></button>
            </div>
          {/each}
          <button type="button" class="ex-add-btn" onclick={addExtract}><Icon name="plus" size={12} /> 添加提取</button>
        </div>
      {/if}
    </div>
  </div>
{/snippet}

{#snippet caseVariantsPanel()}
  <div class="cv-wrap">
    <VariantTableEditor
      variants={meta.variants}
      defaultChannel={meta.tags[0] ?? ""}
      runningVariants={runningVariants}
      variantItems={variantItems}
      onRunAll={() => void runAllVariants()}
    />
  </div>
{/snippet}

<RequestPanel
  mode="case"
  caseTitleLabel={caseTitleLabel}
  casePostCount={enabledAssertCount}
  caseVarCount={enabledVarCount}
  casePostPanel={casePostPanel}
  caseVariantsPanel={caseVariantsPanel}
  urlActions={urlActions}
/>


<style>
  .save-resp-btn {
    height: 30px;
    padding: 0 7px;
    font-size: 11px;
    color: var(--text-dim);
    border: 1px solid var(--border);
    white-space: nowrap;
  }
  .case-save-btn {
    height: 30px;
    padding: 0 10px;
    white-space: nowrap;
  }
  .save-as-case-btn {
    height: 30px;
    padding: 0 7px;
    font-size: 11px;
    white-space: nowrap;
  }
  .del-case-btn {
    height: 30px;
    padding: 0 6px;
    white-space: nowrap;
  }
  .save-resp-btn.on {
    color: var(--ok);
    background: rgba(46, 196, 141, 0.08);
    border-color: rgba(46, 196, 141, 0.35);
  }
  .del-case-btn.danger {
    color: var(--danger);
  }
  .cp-wrap,
  .cv-wrap {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 2px 2px 6px;
  }
  .cp-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
  }
  .cp-hint {
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .cp-section {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .cp-sec-title {
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--text-dim);
  }
  .cp-result {
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: var(--text-xs);
    background: var(--panel-inset);
  }
  .cp-result.pass { border-color: rgba(46, 196, 141, 0.35); }
  .cp-result.fail { border-color: rgba(240, 98, 110, 0.38); }
  .cpr-head {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .cp-result.pass .cpr-head { color: var(--ok); }
  .cp-result.fail .cpr-head { color: var(--danger); }
  .cpr-n {
    margin-left: auto;
    color: var(--text-dim);
  }
  .cpr-row {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--ok);
  }
  .cpr-row span { color: var(--text); }
  .cpr-row.bad { color: var(--danger); }
  .cpr-row.bad span { color: var(--danger); }
  .cpr-sub {
    margin-top: 4px;
    color: var(--text-faint);
  }
  .ex-grid {
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    overflow: hidden;
    display: flex;
    flex-direction: column;
    background: var(--panel-inset);
  }
  .ex-head,
  .ex-r {
    display: grid;
    grid-template-columns: 115px minmax(110px, 1.2fr) minmax(80px, 0.8fr) minmax(90px, 0.8fr) 105px 30px;
    gap: 6px;
    align-items: center;
    padding: 3px 8px;
  }
  .ex-head {
    height: 28px;
    background: var(--surface-1);
    font-size: 11px;
    color: var(--text-faint);
    font-weight: 600;
  }
  .ex-r {
    min-height: 32px;
    border-top: 1px solid var(--divider);
  }
  .ex-r.off { opacity: 0.5; }
  .ex-in {
    width: 100%;
    min-width: 0;
    height: 26px;
  }
  .ex-add-btn {
    display: flex;
    align-items: center;
    gap: 5px;
    height: 30px;
    padding: 0 10px;
    border: 0;
    background: transparent;
    color: var(--accent-ink);
    font-size: var(--text-xs);
    cursor: pointer;
  }
  .ex-add-btn:hover {
    background: rgba(var(--accent-rgb), 0.06);
  }
</style>
