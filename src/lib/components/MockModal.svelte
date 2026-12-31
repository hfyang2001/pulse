<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { fade, scale } from "svelte/transition";
  import { cubicIn, cubicOut } from "svelte/easing";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import type { MockLogEntry, MockRule, MockServerStatus } from "../types";
  import Icon from "./Icon.svelte";
  import MockRuleEditor from "./MockRuleEditor.svelte";
  import { copyText, fmtDateTime, fmtMs, methodSlug, statusTone } from "../format";

  interface Props {
    onclose: () => void;
    /** 作为「Mock」模块页内联渲染（无遮罩、撑满容器、Esc 不关闭）。 */
    inline?: boolean;
  }
  let { onclose, inline = false }: Props = $props();

  let portText = $state("3000");
  let status = $state<MockServerStatus | null>(null);
  let busy = $state(false);
  let rules = $state<MockRule[]>([]);
  let mode = $state<"none" | "new" | "edit">("none");
  let currentId = $state<string | null>(null);
  let newSeq = $state(0);
  let logs = $state<MockLogEntry[]>([]);
  let logsLoading = $state(false);

  let logsTimer: number | null = null;
  let destroyed = false;
  let rulesSeq = 0;
  let logsSeq = 0;

  const running = $derived(status?.running === true);
  const address = $derived(running ? "http://127.0.0.1:" + (status?.port ?? 0) : "");
  const activeProjectName = $derived(app.projects.find((p) => p.id === app.activeProjectId)?.name ?? "");
  const otherProjectName = $derived.by(() => {
    const st = status;
    if (!running || !st) return "";
    if (!st.projectId || st.projectId === app.activeProjectId) return "";
    return app.projects.find((p) => p.id === st.projectId)?.name ?? st.projectId;
  });

  const editKey = $derived(mode === "edit" ? "r:" + (currentId ?? "") : mode === "new" ? "n:" + newSeq : "none");
  const editingRule = $derived.by(() => {
    if (mode !== "edit" || !currentId) return null;
    return rules.find((r) => r.id === currentId) ?? null;
  });
  const blankRule = $derived.by<MockRule>(() => ({
    id: "",
    projectId: app.activeProjectId ?? "",
    name: "",
    method: "GET",
    path: "",
    matchQuery: "",
    matchHeaders: [],
    statusCode: 200,
    headers: [],
    body: "",
    delayMs: 0,
    enabled: true,
    sortOrder: 0,
    createdAt: 0,
    updatedAt: 0,
  }));

  function normalizeStatus(st: Partial<MockServerStatus> | null | undefined, fallbackPort = 3000): MockServerStatus {
    return {
      running: st?.running === true,
      port: st?.port && st.port > 0 ? st.port : fallbackPort,
      projectId: st?.projectId ?? "",
      requestCount: st?.requestCount ?? 0,
      startedAt: st?.startedAt ?? null,
    };
  }

  function parsedPort(): number {
    const n = Math.floor(Number(portText));
    return Number.isFinite(n) ? n : 0;
  }

  function stopPolling() {
    if (logsTimer !== null) {
      window.clearInterval(logsTimer);
      logsTimer = null;
    }
  }

  function startPolling() {
    stopPolling();
    logsTimer = window.setInterval(() => {
      void refreshLogs(true);
    }, 1500);
  }

  async function refreshLogs(silent = false) {
    const seq = ++logsSeq;
    if (!silent) logsLoading = true;
    try {
      const list = await api.listMockLogs(100);
      if (seq === logsSeq && !destroyed) logs = list;
      // 轮询日志时同步刷新“已处理请求数”
      if (seq === logsSeq && !destroyed && status?.running) {
        try {
          const st = await api.getMockStatus();
          if (seq === logsSeq && !destroyed) status = normalizeStatus(st, status.port || 3000);
        } catch {
          /* 状态轮询失败不影响日志展示 */
        }
      }
    } catch (e) {
      if (!silent && seq === logsSeq) app.toast("加载 Mock 请求日志失败：" + errorText(e), "err");
    } finally {
      if (!silent && seq === logsSeq && !destroyed) logsLoading = false;
    }
  }

  async function initStatus() {
    try {
      const st = await api.getMockStatus();
      if (destroyed) return;
      const ns = normalizeStatus(st, 3000);
      status = ns;
      if (ns.running) {
        portText = String(ns.port);
        startPolling();
      }
    } catch (e) {
      if (!destroyed) app.toast("获取 Mock 服务状态失败：" + errorText(e), "err");
    }
  }

  async function loadRules() {
    const pid = app.activeProjectId;
    const seq = ++rulesSeq;
    if (!pid) {
      rules = [];
      mode = "none";
      currentId = null;
      return;
    }
    try {
      const list = await api.listMockRules(pid);
      if (seq !== rulesSeq || destroyed) return;
      rules = list;
      if (mode === "edit" && currentId && list.some((r) => r.id === currentId)) return;
      if (mode === "new") return;
      if (list.length > 0) {
        mode = "edit";
        currentId = list[0].id;
      } else {
        mode = "none";
        currentId = null;
      }
    } catch (e) {
      if (seq === rulesSeq) app.toast("加载 Mock 规则失败：" + errorText(e), "err");
    }
  }

  $effect(() => {
    const pid = app.activeProjectId;
    untrack(() => {
      mode = "none";
      currentId = null;
      void pid;
      void loadRules();
    });
  });

  onMount(() => {
    void initStatus();
    void refreshLogs(false);
  });

  onDestroy(() => {
    destroyed = true;
    stopPolling();
    rulesSeq++;
    logsSeq++;
  });

  async function startServer() {
    if (busy || running) return;
    const pid = app.activeProjectId;
    if (!pid) {
      app.toast("请先选择项目", "err");
      return;
    }
    const p = parsedPort();
    if (p < 1 || p > 65535) {
      app.toast("端口需在 1–65535 之间", "err");
      return;
    }
    busy = true;
    try {
      const st = await api.startMockServer(pid, p);
      if (destroyed) return;
      const ns = normalizeStatus(st, p);
      status = ns;
      portText = String(ns.port);
      app.toast(`Mock 服务已启动：http://127.0.0.1:${ns.port}`, "ok");
      await refreshLogs(true);
      if (ns.running) startPolling();
    } catch (e) {
      app.toast("启动 Mock 服务失败：" + errorText(e), "err");
    } finally {
      if (!destroyed) busy = false;
    }
  }

  async function stopServer() {
    if (busy || !running) return;
    busy = true;
    try {
      const st = await api.stopMockServer();
      if (destroyed) return;
      stopPolling();
      status = normalizeStatus(st, parsedPort() || 3000);
      app.toast("Mock 服务已停止", "ok");
      await refreshLogs(true);
    } catch (e) {
      app.toast("停止 Mock 服务失败：" + errorText(e), "err");
    } finally {
      if (!destroyed) busy = false;
    }
  }

  async function copyAddress() {
    if (!address) return;
    if (await copyText(address)) app.toast("已复制 Mock 地址", "ok");
    else app.toast("复制失败：剪贴板不可用", "err");
  }

  function newRule() {
    if (!app.activeProjectId) return;
    newSeq += 1;
    mode = "new";
    currentId = null;
  }

  function selectRule(r: MockRule) {
    mode = "edit";
    currentId = r.id;
  }

  function handleSaved(saved: MockRule) {
    const exists = rules.some((r) => r.id === saved.id);
    rules = exists ? rules.map((r) => (r.id === saved.id ? saved : r)) : [...rules, saved];
    mode = "edit";
    currentId = saved.id;
  }

  function handleDeleted(id: string) {
    rules = rules.filter((r) => r.id !== id);
    if (currentId !== id) return;
    if (rules.length > 0) {
      mode = "edit";
      currentId = rules[0].id;
    } else {
      mode = "none";
      currentId = null;
    }
  }

  async function toggleRule(r: MockRule, enabled: boolean) {
    if (busy) return;
    const prev = r.enabled;
    r.enabled = enabled;
    try {
      const saved = await api.saveMockRule($state.snapshot(r) as MockRule);
      r.enabled = saved.enabled !== false;
    } catch (e) {
      r.enabled = prev;
      app.toast("切换 Mock 规则启用状态失败：" + errorText(e), "err");
    }
  }

  function onKey(e: KeyboardEvent) {
    if (inline) return;
    if (e.key === "Escape") {
      e.stopPropagation();
      onclose();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div
  class={["backdrop", { inline }]}
  role="presentation"
  transition:fade={{ duration: 160, easing: cubicOut }}
  onclick={(e) => {
    if (!inline && e.target === e.currentTarget) onclose();
  }}
>
  <div
    class={["mk-dialog", "glass-strong", { inline }]}
    role="dialog"
    aria-modal={!inline}
    aria-label="本地 Mock 服务"
    in:scale={{ duration: 220, start: 0.97, opacity: 0, easing: cubicOut }}
    out:scale={{ duration: 140, start: 0.98, opacity: 0, easing: cubicIn }}
  >
    <header class="mk-head">
      <div class="title">
        <div class="title-text">
          <h3>本地 Mock 服务</h3>
        </div>
      </div>
      <span class="proj-tag" title={activeProjectName || "未选择项目"}>
        <Icon name="folder" size={12} />
        <span class="proj-name">{activeProjectName || "未选择项目"}</span>
      </span>
      {#if !inline}
        <button type="button" class="icon-btn close-btn" onclick={onclose} aria-label="关闭本地 Mock 服务" title="关闭（Esc）">
          <Icon name="close" size={15} />
        </button>
      {/if}
    </header>

    <div class="mk-body">
      <div class={["svc", { on: running }]}>
        <div class="svc-main">
          <span class="svc-orb"><i></i></span>
          <div class="svc-info">
            <div class="svc-line">
              <span class="svc-state">{running ? "运行中" : "未启动"}</span>
              <span class={["tag", running ? "ok" : ""]}>{running ? "在线" : "空闲"}</span>
            </div>
            {#if running}
              <button type="button" class="addr mono" onclick={copyAddress} title="点击复制地址">
                <Icon name="link" size={12} />
                <span class="addr-txt">{address}</span>
                <Icon name="copy" size={12} />
              </button>
            {:else}
              <span class="addr-idle mono" title="启动后的监听地址">http://127.0.0.1:{parsedPort() || 3000}</span>
            {/if}
          </div>
        </div>

        <div class="svc-fields">
          <label class="svc-field">
            <span class="svc-k">端口</span>
            <input
              class="input input-sm port-input mono"
              type="number"
              min="1"
              max="65535"
              value={portText}
              oninput={(e) => (portText = e.currentTarget.value)}
              disabled={running || busy}
              aria-label="Mock 服务端口"
            />
          </label>
          <div class="svc-field">
            <span class="svc-k">已处理请求</span>
            <span class="svc-count">
              <b class="num">{running ? (status?.requestCount ?? 0) : "—"}</b>
              {#if running}<span class="svc-unit">个</span>{/if}
            </span>
          </div>
        </div>

        <div class="svc-actions">
          <button type="button" class="btn btn-primary" onclick={startServer} disabled={running || busy || !app.activeProjectId}>
            <Icon name="play" size={13} /> {busy && !running ? "处理中…" : "启动服务"}
          </button>
          <button type="button" class="btn btn-danger" onclick={stopServer} disabled={!running || busy}>
            <Icon name="stop" size={13} /> 停止服务
          </button>
        </div>
      </div>

      {#if otherProjectName}
        <div class="svc-note" role="note">
          <Icon name="warning" size={14} />
          <span>正在运行的 Mock 服务属于项目「{otherProjectName}」，与当前项目不一致。如需为当前项目提供 Mock，请先停止服务再在本项目启动。</span>
        </div>
      {/if}

      <p class="svc-hint">
        <span class="hint-ico"><Icon name="info" size={12} /></span>
        <span>Mock 服务仅监听 127.0.0.1，不会对外暴露；规则修改后自动同步到运行中的服务。请求体 / 响应体中的模板变量会在每次请求时展开。</span>
      </p>

      <div class="mk-main">
        <aside class="rules-pane">
          <div class="pane-head">
            <span class="pane-title">
              <span class="pane-ico"><Icon name="zap" size={12} /></span>
              Mock 规则
              <span class="pill num">{rules.length}</span>
            </span>
            <button type="button" class="btn btn-subtle btn-sm new-rule-btn" onclick={newRule} disabled={!app.activeProjectId}>
              <Icon name="plus" size={13} /> 新建规则
            </button>
          </div>
          {#if !app.activeProjectId}
            <div class="pane-empty">
              <span class="empty-ico"><Icon name="folder" size={18} /></span>
              <p class="empty-title">请先选择一个项目</p>
            </div>
          {:else if rules.length === 0}
            <div class="pane-empty">
              <span class="empty-ico"><Icon name="zap" size={18} /></span>
              <p class="empty-title">当前项目暂无 Mock 规则</p>
              <p class="hint">点击「新建规则」创建一条 Mock 响应规则</p>
            </div>
          {:else}
            <div class="rule-list">
              {#each rules as r (r.id)}
                <div class={["rule-row", { active: mode === "edit" && currentId === r.id, off: r.enabled === false }]}>
                  <input
                    type="checkbox"
                    checked={r.enabled !== false}
                    onchange={(e) => toggleRule(r, e.currentTarget.checked)}
                    title="启用 / 停用规则"
                    aria-label={"启用规则 " + (r.name || r.path)}
                  />
                  <button type="button" class="rule-main" onclick={() => selectRule(r)} title={r.name || r.path}>
                    <span class={["method-badge", methodSlug(r.method)]}>{r.method}</span>
                    <span class="rule-name">{r.name || r.path}</span>
                    <span class="rule-tags">
                      <span class={["rule-code", "s-" + statusTone(r.statusCode)]}>{r.statusCode}</span>
                      {#if r.delayMs > 0}
                        <span class="delay-tag"><Icon name="clock" size={10} />{fmtMs(r.delayMs)}</span>
                      {/if}
                    </span>
                    <span class="rule-sub mono">{r.path}</span>
                  </button>
                </div>
              {/each}
            </div>
          {/if}
        </aside>

        <section class="editor-pane">
          {#if mode === "edit" && editingRule}
            {#key editKey}
              <MockRuleEditor rule={editingRule} isNew={false} onSaved={handleSaved} onDeleted={handleDeleted} />
            {/key}
          {:else if mode === "new"}
            {#key editKey}
              <MockRuleEditor rule={blankRule} isNew={true} onSaved={handleSaved} onDeleted={handleDeleted} />
            {/key}
          {:else}
            <div class="pane-empty editor-empty">
              <span class="empty-ico"><Icon name="edit" size={18} /></span>
              <p class="empty-title">未选择规则</p>
              <p class="hint">选择左侧规则进行编辑，或点击「新建规则」创建一条 Mock 规则。</p>
            </div>
          {/if}
        </section>
      </div>

      <section class="logs-pane">
        <div class="pane-head">
          <span class="pane-title">
            <span class="pane-ico"><Icon name="history" size={12} /></span>
            请求日志
            <span class="pill num">{logs.length}</span>
          </span>
          {#if running}<span class="poll-hint"><i></i> 每 1.5 秒自动刷新</span>{/if}
          <span class="spacer"></span>
          <button type="button" class="btn btn-ghost btn-sm" onclick={() => refreshLogs(false)} disabled={logsLoading}>
            <span class={["spin-wrap", { spinning: logsLoading }]}><Icon name="refresh" size={13} /></span> 刷新
          </button>
        </div>
        {#if logs.length === 0}
          <div class="pane-empty log-empty">
            <span class="empty-ico"><Icon name="history" size={18} /></span>
            <p class="empty-title">暂无 Mock 请求</p>
            <p class="hint">启动服务并请求 Mock 地址后，命中的请求会显示在这里</p>
          </div>
        {:else}
          <div class="log-table">
            <div class="log-head">
              <span>时间</span>
              <span>方法</span>
              <span>路径</span>
              <span>状态</span>
              <span>命中规则</span>
              <span class="log-ms-col">耗时</span>
            </div>
            {#each logs as lg, i (lg.ts + ":" + i)}
              <div class="log-row">
                <span class="mono log-time num">{fmtDateTime(lg.ts)}</span>
                <span class={["method-badge", methodSlug(lg.method)]}>{lg.method}</span>
                <span class="mono log-path" title={lg.path + (lg.query ? "?" + lg.query : "")}>
                  {lg.path}<span class="log-q">{lg.query ? "?" + lg.query : ""}</span>
                </span>
                <span class={["log-status", "s-" + statusTone(lg.status)]}>{lg.status}</span>
                <span class="log-rule" title={lg.matchedRule}>{lg.matchedRule || "—"}</span>
                <span class="mono log-ms num">{fmtMs(lg.durationMs)}</span>
              </div>
            {/each}
          </div>
        {/if}
      </section>
    </div>
  </div>
</div>

<style>
  @keyframes mk-pulse {
    50% {
      box-shadow:
        0 0 0 7px rgba(52, 211, 153, 0.05),
        0 0 14px rgba(52, 211, 153, 0.9);
    }
  }
  @keyframes mk-blink {
    50% {
      opacity: 0.25;
    }
  }
  @keyframes mk-spin {
    to {
      transform: rotate(360deg);
    }
  }
  .spin-wrap {
    display: inline-flex;
  }
  .spin-wrap.spinning {
    animation: mk-spin 0.9s linear infinite;
  }

  .backdrop {
    position: fixed;
    inset: 0;
    z-index: var(--z-modal);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
    background: rgba(3, 6, 14, 0.62);
    /* 不在遮罩上使用 backdrop-filter：父级滤镜会让子弹层的毛玻璃失效，弹层内容会被背景透出 */
  }
  :global([data-theme="light"]) .backdrop {
    background: rgba(15, 23, 52, 0.32);
  }
  .mk-dialog {
    position: relative;
    width: min(1040px, 94vw);
    height: 86vh;
    max-height: calc(100vh - 48px);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    border-radius: var(--r-xl);
    box-shadow: var(--shadow-pop);
  }
  /* 模块页内联模式 */
  .backdrop.inline {
    position: relative;
    inset: auto;
    z-index: auto;
    display: block;
    height: 100%;
    min-height: 0;
    padding: 0;
    background: none;
  }
  .mk-dialog.inline {
    width: 100%;
    height: 100%;
    max-height: none;
    border-radius: var(--radius);
    box-shadow: none;
  }
  .mk-head {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--sp-5);
    flex-shrink: 0;
    height: 56px;
    padding: 0 var(--sp-5) 0 var(--sp-7);
    border-bottom: 1px solid var(--border);
  }
  .mk-head::before {
    content: "";
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 1px;
    background: linear-gradient(
      90deg,
      transparent 4%,
      rgba(var(--accent-rgb), 0.7) 34%,
      rgba(34, 211, 238, 0.55) 68%,
      transparent 96%
    );
    opacity: 0.85;
    pointer-events: none;
  }
  .title {
    display: flex;
    align-items: center;
    gap: var(--sp-5);
    flex-shrink: 0;
    min-width: 0;
  }
  .title-ico {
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
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.14);
  }
  .title-text {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  h3 {
    margin: 0;
    font-size: var(--text-lg);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-tight);
    line-height: var(--lh-tight);
    color: var(--text-strong);
    white-space: nowrap;
  }
  .proj-tag {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-3);
    height: 24px;
    padding: 0 var(--sp-4);
    border-radius: var(--r-sm);
    background: var(--surface-2);
    border: 1px solid var(--border);
    font-size: var(--text-xs);
    color: var(--text-dim);
    max-width: 280px;
    min-width: 0;
  }
  .proj-name {
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .close-btn {
    margin-left: auto;
    align-self: center;
  }
  .mk-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: var(--sp-5) var(--sp-7) var(--sp-7);
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
  }
  .svc {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--sp-7);
    flex-wrap: wrap;
    padding: var(--sp-6) var(--sp-7);
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
    overflow: hidden;
    transition:
      border-color var(--dur-2) var(--ease),
      background var(--dur-2) var(--ease);
  }
  .svc::before {
    content: "";
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    width: 3px;
    background: var(--text-faint);
    opacity: 0.45;
  }
  .svc.on {
    border-color: rgba(52, 211, 153, 0.3);
    background: linear-gradient(135deg, rgba(52, 211, 153, 0.08), var(--surface-1) 55%);
  }
  .svc.on::before {
    background: linear-gradient(180deg, #34d399, #22d3ee);
    opacity: 1;
  }
  .svc-main {
    display: flex;
    align-items: center;
    gap: var(--sp-5);
    flex: 1 1 250px;
    min-width: 0;
  }
  .svc-orb {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 38px;
    height: 38px;
    flex-shrink: 0;
    border-radius: var(--r-lg);
    background: var(--surface-2);
    border: 1px solid var(--border);
  }
  .svc-orb i {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--text-faint);
    transition:
      background var(--dur-2) var(--ease),
      box-shadow var(--dur-2) var(--ease);
  }
  .svc.on .svc-orb {
    background: rgba(52, 211, 153, 0.12);
    border-color: rgba(52, 211, 153, 0.32);
  }
  .svc.on .svc-orb i {
    background: var(--ok);
    box-shadow:
      0 0 0 4px rgba(52, 211, 153, 0.16),
      0 0 10px rgba(52, 211, 153, 0.8);
    animation: mk-pulse 1.8s ease-in-out infinite;
  }
  .svc-info {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-2);
    min-width: 0;
  }
  .svc-line {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
  }
  .svc-state {
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    line-height: var(--lh-tight);
    white-space: nowrap;
  }
  .svc.on .svc-state {
    color: var(--ok);
  }
  .svc-line .tag {
    height: 18px;
    padding: 0 var(--sp-3);
    font-size: var(--text-2xs);
  }
  .addr {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-3);
    max-width: 100%;
    height: 26px;
    padding: 0 var(--sp-4);
    border-radius: var(--r-sm);
    border: 1px solid var(--accent-border);
    background: var(--accent-soft);
    color: var(--accent-ink);
    font-size: var(--text-xs);
    cursor: pointer;
    transition:
      background var(--dur-1) var(--ease),
      border-color var(--dur-1) var(--ease);
  }
  .addr:hover {
    background: rgba(var(--accent-rgb), 0.2);
    border-color: rgba(var(--accent-rgb), 0.5);
  }
  .addr-txt {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .addr-idle {
    font-size: var(--text-xs);
    color: var(--text-faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 100%;
  }
  .svc-fields {
    display: flex;
    align-items: flex-end;
    gap: var(--sp-6);
    flex-shrink: 0;
  }
  .svc-field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .svc-k {
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    color: var(--text-faint);
    white-space: nowrap;
  }
  .port-input {
    width: 96px;
    height: 28px;
    padding: 0 var(--sp-4);
    font-size: var(--text-sm);
  }
  .port-input:disabled {
    opacity: 0.9;
    color: var(--text);
  }
  .svc-count {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    height: 28px;
  }
  .svc-count b {
    font-family: var(--mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--text-lg);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    line-height: 1;
  }
  .svc-unit {
    font-size: var(--text-2xs);
    color: var(--text-faint);
  }
  .svc-actions {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    margin-left: auto;
    flex-shrink: 0;
  }
  .svc-note {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    padding: var(--sp-4) var(--sp-5);
    border-radius: var(--r-md);
    border: 1px solid rgba(251, 191, 36, 0.3);
    background: rgba(251, 191, 36, 0.08);
    color: var(--warn);
    font-size: var(--text-sm);
    line-height: var(--lh-base);
  }
  .svc-note :global(svg) {
    flex-shrink: 0;
    margin-top: 2px;
  }
  .svc-hint {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    margin: 0;
    font-size: var(--text-xs);
    line-height: var(--lh-loose);
    color: var(--text-faint);
  }
  .hint-ico {
    display: inline-flex;
    flex-shrink: 0;
    margin-top: 2px;
  }
  .mk-main {
    display: grid;
    grid-template-columns: 296px minmax(0, 1fr);
    gap: var(--sp-5);
    align-items: start;
  }
  .rules-pane,
  .editor-pane,
  .logs-pane {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    padding: var(--sp-5);
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
    min-width: 0;
  }
  .editor-pane {
    padding: var(--sp-6);
  }
  .pane-head {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    min-height: 28px;
    flex-wrap: wrap;
  }
  .pane-title {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-3);
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    white-space: nowrap;
  }
  .pane-ico {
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
  .new-rule-btn {
    margin-left: auto;
  }
  .spacer {
    flex: 1;
  }
  .pane-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--sp-3);
    padding: var(--sp-8) var(--sp-5);
    text-align: center;
    border: 1px dashed var(--border-strong);
    border-radius: var(--r-md);
    background: var(--panel-inset);
  }
  .pane-empty p {
    margin: 0;
  }
  .editor-empty {
    min-height: 220px;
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
  .empty-title {
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .pane-empty .hint {
    max-width: 280px;
  }
  .rule-list {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    max-height: 400px;
    overflow-y: auto;
    padding-right: var(--sp-1);
  }
  .rule-row {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--r-md);
    border: 1px solid transparent;
    transition:
      background var(--dur-1) var(--ease),
      border-color var(--dur-1) var(--ease);
  }
  .rule-row:hover {
    background: var(--hover);
  }
  .rule-row.active {
    background: rgba(var(--accent-rgb), 0.13);
    border-color: rgba(var(--accent-rgb), 0.32);
  }
  .rule-row.active::before {
    content: "";
    position: absolute;
    left: 0;
    top: 6px;
    bottom: 6px;
    width: 2.5px;
    border-radius: var(--r-full);
    background: var(--grad-line-v);
  }
  .rule-row.off .rule-main {
    opacity: 0.5;
  }
  .rule-row > input[type="checkbox"] {
    flex-shrink: 0;
  }
  .rule-main {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    grid-template-rows: auto auto;
    column-gap: var(--sp-3);
    row-gap: var(--sp-2);
    align-items: center;
    flex: 1;
    min-width: 0;
    padding: var(--sp-2) var(--sp-1);
    border: 0;
    background: transparent;
    color: var(--text);
    text-align: left;
    cursor: pointer;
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
  .rule-name {
    min-width: 0;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .rule-row.active .rule-name {
    color: var(--text-strong);
    font-weight: var(--weight-semibold);
  }
  .rule-tags {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    justify-self: end;
    flex-shrink: 0;
  }
  .rule-code {
    font-family: var(--mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--text-xs);
    font-weight: var(--weight-bold);
  }
  .delay-tag {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    height: 18px;
    padding: 0 var(--sp-2);
    border-radius: var(--r-xs);
    background: var(--surface-2);
    border: 1px solid var(--border);
    font-size: var(--text-2xs);
    font-family: var(--mono);
    color: var(--text-dim);
  }
  .rule-sub {
    grid-column: 1 / -1;
    min-width: 0;
    font-size: var(--text-2xs);
    color: var(--text-faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .poll-hint {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-3);
    font-size: var(--text-xs);
    color: var(--text-faint);
    white-space: nowrap;
  }
  .poll-hint i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--ok);
    box-shadow: 0 0 8px rgba(52, 211, 153, 0.7);
    animation: mk-blink 1.2s ease-in-out infinite;
  }
  .log-table {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 264px;
    overflow-y: auto;
    padding-right: var(--sp-1);
  }
  .log-head,
  .log-row {
    display: grid;
    grid-template-columns: 104px 62px minmax(140px, 1.7fr) 56px minmax(90px, 1fr) 68px;
    gap: var(--sp-4);
    align-items: center;
    font-size: var(--text-xs);
  }
  .log-head {
    position: sticky;
    top: 0;
    z-index: 1;
    padding: var(--sp-2) var(--sp-4) var(--sp-3);
    background: var(--popover-solid);
    border-bottom: 1px solid var(--divider);
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    color: var(--text-faint);
  }
  .log-head .log-ms-col {
    text-align: right;
  }
  .log-row {
    padding: var(--sp-3) var(--sp-4);
    border-radius: var(--r-sm);
    border: 1px solid transparent;
    transition:
      background var(--dur-1) var(--ease),
      border-color var(--dur-1) var(--ease);
  }
  .log-row:hover {
    background: var(--surface-2);
    border-color: var(--border);
  }
  .log-time {
    font-size: var(--text-2xs);
    color: var(--text-dim);
    white-space: nowrap;
  }
  .log-path {
    min-width: 0;
    color: var(--text);
    font-size: var(--text-xs);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .log-q {
    color: var(--text-faint);
  }
  .log-status {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 22px;
    padding: 0 var(--sp-3);
    border-radius: var(--r-xs);
    background: var(--surface-2);
    border: 1px solid var(--border);
    font-family: var(--mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--text-xs);
    font-weight: var(--weight-bold);
  }
  .log-status.s-ok {
    background: rgba(52, 211, 153, 0.12);
    border-color: rgba(52, 211, 153, 0.28);
  }
  .log-status.s-redirect {
    background: rgba(56, 189, 248, 0.12);
    border-color: rgba(56, 189, 248, 0.28);
  }
  .log-status.s-client {
    background: rgba(251, 191, 36, 0.12);
    border-color: rgba(251, 191, 36, 0.28);
  }
  .log-status.s-server {
    background: rgba(251, 113, 133, 0.12);
    border-color: rgba(251, 113, 133, 0.28);
  }
  .log-rule {
    min-width: 0;
    color: var(--text-dim);
    font-size: var(--text-xs);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .log-ms {
    color: var(--text-dim);
    font-size: var(--text-2xs);
    text-align: right;
    white-space: nowrap;
  }

  /* ---------- workbench refinement overrides ---------- */
  .mk-dialog {
    border-radius: var(--r-lg);
  }
  .mk-head {
    height: 44px;
    padding: 0 12px 0 16px;
  }
  .mk-head::before {
    display: none;
  }
  h3 {
    font-size: var(--text-base);
  }
  .proj-tag {
    border: 0;
    background: var(--surface-2);
    height: 22px;
  }
  .mk-body {
    padding: 12px 14px 14px;
    gap: 10px;
  }
  .svc {
    padding: 10px 14px;
    border-radius: var(--r-md);
    background: var(--panel-inset);
  }
  .svc::before,
  .svc.on::before {
    display: none;
  }
  .svc.on {
    background: rgba(52, 211, 153, 0.05);
    border-color: rgba(52, 211, 153, 0.22);
  }
  .svc-orb {
    width: 28px;
    height: 28px;
    border-radius: var(--r-md);
    background: var(--surface-2);
    box-shadow: none !important;
  }
  .svc.on .svc-orb {
    background: rgba(52, 211, 153, 0.12);
    border-color: rgba(52, 211, 153, 0.25);
    box-shadow: none;
  }
  .svc-orb i {
    width: 8px !important;
    height: 8px !important;
    box-shadow: none !important;
    animation: none !important;
  }
  .rules-pane,
  .editor-pane,
  .logs-pane {
    border-radius: var(--r-md);
  }

  .mk-list-card,
  .rules-pane,
  .editor-pane,
  .logs-pane {
    box-shadow: none;
  }
  .title-text {
    justify-content: center;
  }
</style>
