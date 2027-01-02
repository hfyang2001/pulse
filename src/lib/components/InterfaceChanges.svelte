<script lang="ts">
  import { untrack } from "svelte";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import type { InterfaceChange } from "../types";
  import Icon from "./Icon.svelte";
  import Select from "./Select.svelte";
  import { fmtDateTime } from "../format";

  const draft = $derived(app.draft!);
  const realIfaceId = $derived(app.activeTab?.kind === "interface" ? app.activeTab.draft.interfaceId : "");

  let scope = $state<"current" | "project">("current");
  let changes = $state<InterfaceChange[]>([]);
  let loading = $state(false);
  let err = $state<string | null>(null);
  let expanded = $state<Record<string, boolean>>({});
  let seq = 0;

  const scopeOptions = $derived([
    { value: "current", label: `当前接口：${draft.name || draft.url || "未命名"}` },
    { value: "project", label: "项目全部接口" },
  ]);

  $effect(() => {
    const pid = app.activeProjectId;
    const iid = realIfaceId;
    const sc = scope;
    untrack(() => {
      void load(pid, iid, sc);
    });
  });

  async function load(pid: string | null, iid: string, sc: "current" | "project") {
    const my = ++seq;
    err = null;
    if (!pid || (sc === "current" && !iid)) {
      changes = [];
      loading = false;
      return;
    }
    loading = true;
    try {
      const list = await api.listInterfaceChanges(pid, sc === "current" ? iid : null, 150);
      if (my !== seq) return;
      changes = list ?? [];
    } catch (e) {
      if (my === seq) {
        err = errorText(e);
        changes = [];
      }
    } finally {
      if (my === seq) loading = false;
    }
  }

  function actionLabel(a: string): string {
    return a === "create" ? "新建" : a === "delete" ? "删除" : "修改";
  }

  function actionIcon(a: string): string {
    return a === "create" ? "plus" : a === "delete" ? "trash" : "edit";
  }

  function refresh() {
    expanded = {};
    void load(app.activeProjectId, realIfaceId, scope);
  }
</script>

<section class="chg">
  <div class="bar">
    <span class="bar-ico"><Icon name="history" size={14} /></span>
    <span class="bar-title">接口变更记录</span>
    <span class="bar-sub">{scope === "current" ? draft.name || draft.url || "未命名接口" : "项目全部接口"}</span>
    <span class="grow"></span>
    {#if realIfaceId}
      <Select
        value={scope}
        options={scopeOptions}
        onchange={(v) => (scope = v === "project" ? "project" : "current")}
        width="230px"
        size="sm"
        searchable={false}
        ariaLabel="变更记录范围"
      />
    {/if}
    <button type="button" class="btn btn-ghost btn-sm" onclick={refresh} disabled={loading} title="刷新变更记录">
      <Icon name="refresh" size={12} /> 刷新
    </button>
    <button type="button" class="btn btn-ghost btn-sm" onclick={() => app.setView("doc")}>
      <Icon name="doc" size={12} /> 查看文档
    </button>
    <button type="button" class="btn btn-primary btn-sm" onclick={() => app.setView("run")}>
      <Icon name="play" size={12} /> 去运行调试
    </button>
  </div>
  <p class="tip">每次保存、删除或移动接口时自动记录字段级差异（认证与敏感请求头已脱敏）；保存无实际改动的接口不会产生记录。</p>

  <div class="body">
    {#if scope === "current" && !realIfaceId}
      <div class="empty">
        <span class="empty-ico"><Icon name="history" size={22} /></span>
        <p>当前接口尚未保存</p>
        <span class="hint">保存接口后开始记录每一次变更历史。</span>
      </div>
    {:else if loading}
      <div class="empty"><p>正在加载变更记录…</p></div>
    {:else if err}
      <div class="err" role="alert"><Icon name="warning" size={13} /> 加载变更记录失败：{err}</div>
    {:else if changes.length === 0}
      <div class="empty">
        <span class="empty-ico"><Icon name="history" size={22} /></span>
        <p>暂无变更记录</p>
        <span class="hint">修改并保存{scope === "current" ? "当前接口" : "项目接口"}后，这里会记录每一次字段变化。</span>
      </div>
    {:else}
      <div class="timeline" data-testid="interface-changes-list">
        {#each changes as c (c.id)}
          <article class="entry">
            <div class={["dot", "act-" + c.action]}><Icon name={actionIcon(c.action)} size={11} /></div>
            <div class="card">
              <button
                type="button"
                class="card-head"
                onclick={() => (expanded = { ...expanded, [c.id]: !expanded[c.id] })}
                aria-expanded={!!expanded[c.id]}
                disabled={c.fields.length === 0}
                title={c.fields.length > 0 ? "点击展开字段差异" : "无字段明细"}
              >
                <span class={["act-badge", "act-" + c.action]}>{actionLabel(c.action)}</span>
                {#if scope === "project"}<span class="if-name">{c.interfaceName || c.interfaceId}</span>{/if}
                <span class="summary">{c.summary}</span>
                <span class="grow"></span>
                {#if c.fields.length > 0}
                  <span class="field-count">{c.fields.length} 项字段</span>
                  <Icon name={expanded[c.id] ? "chevronDown" : "chevronRight"} size={13} />
                {/if}
              </button>
              <div class="time"><Icon name="clock" size={11} /> {fmtDateTime(c.createdAt)}</div>
              {#if expanded[c.id] && c.fields.length > 0}
                <div class="fields">
                  {#each c.fields as f (f.field)}
                    <div class="field-row">
                      <div class="f-label">{f.label}</div>
                      <div class="f-diff">
                        <div class="f-side before">
                          <span class="fk">修改前</span>
                          <pre>{f.before || "（空）"}</pre>
                        </div>
                        <div class="f-arrow"><Icon name="arrowRight" size={12} /></div>
                        <div class="f-side after">
                          <span class="fk">修改后</span>
                          <pre>{f.after || "（空）"}</pre>
                        </div>
                      </div>
                    </div>
                  {/each}
                </div>
              {/if}
            </div>
          </article>
        {/each}
      </div>
    {/if}
  </div>
</section>

<style>
  .chg {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--panel);
  }
  .bar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    padding: 9px 14px;
    border-bottom: 1px solid var(--border);
    background: var(--panel-inset);
  }
  .bar-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    border-radius: var(--r-sm);
    background: var(--accent-soft);
    border: 1px solid var(--accent-border);
    color: var(--accent-ink);
  }
  .bar-title {
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
  }
  .bar-sub {
    font-size: var(--text-xs);
    color: var(--text-dim);
    max-width: 260px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .grow {
    flex: 1;
  }
  .tip {
    margin: 0;
    padding: 8px 16px;
    font-size: var(--text-xs);
    color: var(--text-faint);
    border-bottom: 1px solid var(--divider);
    background: var(--panel-inset);
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 16px;
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-height: 260px;
    color: var(--text-dim);
    text-align: center;
  }
  .empty p {
    margin: 0;
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
    color: var(--text);
  }
  .empty-ico {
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
  .hint {
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .err {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 12px 14px;
    border-radius: var(--r-md);
    border: 1px solid rgba(220, 38, 38, 0.35);
    background: rgba(220, 38, 38, 0.08);
    color: var(--danger);
    font-size: var(--text-sm);
  }
  .timeline {
    position: relative;
    max-width: 960px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .timeline::before {
    content: "";
    position: absolute;
    left: 13px;
    top: 8px;
    bottom: 8px;
    width: 1px;
    background: var(--border);
  }
  .entry {
    position: relative;
    display: flex;
    gap: 12px;
  }
  .dot {
    position: relative;
    z-index: 1;
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 27px;
    height: 27px;
    border-radius: 50%;
    border: 1px solid var(--border);
    background: var(--surface-1);
    color: var(--text-dim);
    margin-top: 8px;
  }
  .dot.act-create {
    color: var(--ok);
    border-color: rgba(12, 143, 97, 0.35);
    background: rgba(12, 143, 97, 0.1);
  }
  .dot.act-delete {
    color: var(--danger);
    border-color: rgba(220, 38, 38, 0.35);
    background: rgba(220, 38, 38, 0.08);
  }
  .dot.act-update {
    color: var(--accent-ink);
    border-color: var(--accent-border);
    background: var(--accent-soft);
  }
  .card {
    flex: 1;
    min-width: 0;
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
    background: var(--surface-1);
    padding: 8px 12px;
  }
  .card-head {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 7px;
    width: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text);
    font-size: var(--text-sm);
    text-align: left;
    cursor: pointer;
  }
  .card-head:disabled {
    cursor: default;
  }
  .act-badge {
    flex-shrink: 0;
    padding: 1px 7px;
    border-radius: var(--r-full);
    font-size: 11px;
    font-weight: 600;
    background: var(--surface-3);
    color: var(--text-dim);
  }
  .act-badge.act-create {
    background: rgba(12, 143, 97, 0.14);
    color: var(--ok);
  }
  .act-badge.act-delete {
    background: rgba(220, 38, 38, 0.12);
    color: var(--danger);
  }
  .act-badge.act-update {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }
  .if-name {
    flex-shrink: 0;
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
  }
  .summary {
    flex: 1;
    min-width: 0;
    color: var(--text);
  }
  .field-count {
    flex-shrink: 0;
    font-size: 11px;
    color: var(--text-faint);
  }
  .time {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-top: 4px;
    font-size: 11px;
    color: var(--text-faint);
  }
  .fields {
    margin-top: 8px;
    border-top: 1px solid var(--divider);
    padding-top: 8px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .field-row {
    display: grid;
    grid-template-columns: 112px minmax(0, 1fr);
    gap: 8px;
    align-items: start;
  }
  .f-label {
    padding-top: 5px;
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--text-dim);
  }
  .f-diff {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 18px minmax(0, 1fr);
    gap: 4px;
    align-items: stretch;
  }
  .f-side {
    min-width: 0;
    border-radius: var(--r-sm);
    border: 1px solid var(--border);
    background: var(--panel-inset);
    padding: 4px 8px;
  }
  .f-side.before {
    border-color: rgba(220, 38, 38, 0.22);
  }
  .f-side.after {
    border-color: rgba(12, 143, 97, 0.25);
  }
  .fk {
    display: block;
    font-size: 10.5px;
    color: var(--text-faint);
    margin-bottom: 2px;
  }
  .f-side pre {
    margin: 0;
    font-family: var(--mono);
    font-size: 11.5px;
    line-height: 1.5;
    color: var(--text-code);
    white-space: pre-wrap;
    word-break: break-word;
    max-height: 180px;
    overflow-y: auto;
  }
  .f-arrow {
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-faint);
  }
  @media (max-width: 860px) {
    .field-row {
      grid-template-columns: 1fr;
      gap: 4px;
    }
    .f-diff {
      grid-template-columns: 1fr;
    }
    .f-arrow {
      transform: rotate(90deg);
    }
  }
</style>
