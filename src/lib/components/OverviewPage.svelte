<script lang="ts">
  import { app, type ModuleId } from "../store.svelte";
  import { api } from "../api";
  import Icon from "./Icon.svelte";
  import { fmtBytes, fmtMs, methodSlug, statusTone, timeAgo } from "../format";

  let mockRuleCount = $state(0);
  let runCount = $state(0);

  const pid = $derived(app.activeProjectId);
  const project = $derived(app.activeProject);
  const recent = $derived(app.history.slice(0, 7));

  const stats = $derived<Array<{ label: string; value: number; module: ModuleId; hint: string }>>([
    { label: "接口", value: app.interfaces.length, module: "api", hint: "进入接口管理" },
    { label: "目录", value: app.folders.length, module: "api", hint: "进入接口管理" },
    { label: "环境", value: app.environments.length, module: "api", hint: "管理环境变量" },
    { label: "历史请求", value: app.history.length, module: "api", hint: "查看请求历史" },
    { label: "项目变量", value: app.variables.length, module: "api", hint: "全局 / 目录变量" },
    { label: "数据模型", value: app.dataModels.length, module: "models", hint: "JSON Schema 模型" },
    { label: "公共响应", value: app.commonResponses.length, module: "models", hint: "可复用的响应结构" },
    { label: "Mock 规则", value: mockRuleCount, module: "mock", hint: "本地 Mock 服务" },
    { label: "测试报告", value: runCount, module: "test", hint: "测试计划与报告" },
  ]);

  $effect(() => {
    const id = pid;
    if (!id) {
      mockRuleCount = 0;
      runCount = 0;
      return;
    }
    let cancelled = false;
    void (async () => {
      try {
        const [rules, runs] = await Promise.all([api.listMockRules(id), api.listRuns(id, 50)]);
        if (cancelled) return;
        mockRuleCount = rules.length;
        runCount = runs.length;
      } catch {
        if (!cancelled) {
          mockRuleCount = 0;
          runCount = 0;
        }
      }
    })();
    return () => {
      cancelled = true;
    };
  });

  async function openHistory(id: string) {
    const item = app.history.find((h) => h.id === id);
    if (!item) return;
    await app.openHistoryAsQuick(item);
    app.setModule("api");
  }

  async function newInterface() {
    await app.createInterface();
    app.setModule("api");
  }

  async function newQuick() {
    await app.newQuickRequest();
    app.setModule("api");
  }
</script>

<section class="ov">
  <header class="ov-head">
    <div class="ov-title">
      <h2>{project?.name ?? "未选择项目"}</h2>
      <p>{project?.description?.trim() || "本地优先的 API 调试与测试工作台 · 所有数据保存在本机"}</p>
    </div>
    <div class="ov-actions">
      <button class="btn btn-primary" onclick={newInterface} disabled={!project}>
        <Icon name="plus" size={14} /> 新建接口
      </button>
      <button class="btn" onclick={newQuick} disabled={!project}>
        <Icon name="bolt" size={14} /> 快捷请求
      </button>
      <button class="btn btn-ghost" onclick={() => (app.modal = "importExport")}>
        <Icon name="download" size={14} /> 导入 / 导出
      </button>
    </div>
  </header>

  <div class="stats" aria-label="项目统计">
    {#each stats as s (s.label)}
      <button class="stat" onclick={() => app.setModule(s.module)} title={s.hint}>
        <span class="stat-label">{s.label}</span>
        <span class="stat-value num">{s.value}</span>
      </button>
    {/each}
  </div>

  <div class="cols">
    <section class="panel">
      <header class="panel-head">
        <span class="panel-title">最近请求</span>
        <button class="btn btn-ghost btn-sm" onclick={() => app.setModule("api")}>查看全部</button>
      </header>
      {#if recent.length === 0}
        <div class="empty">
          <p>还没有请求记录</p>
          <span class="hint">在「接口」模块发送一次请求后，这里会显示最近的历史。</span>
        </div>
      {:else}
        <ul class="list">
          {#each recent as h (h.id)}
            <li>
              <button class="row" onclick={() => openHistory(h.id)} title="在快捷请求中打开">
                <span class={["badge", methodSlug(h.method)]}>{h.method}</span>
                <span class="row-main">
                  <span class="row-name">{h.name || h.url}</span>
                  <span class="row-url mono">{h.url}</span>
                </span>
                <span class={["chip", "s-" + statusTone(h.status)]}>{h.status ?? "失败"}</span>
                <span class="row-meta num">{fmtMs(h.totalMs)} · {fmtBytes(h.sizeBytes)}</span>
                <span class="row-time num">{timeAgo(h.createdAt)}</span>
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    <section class="panel env-panel">
      <header class="panel-head">
        <span class="panel-title">环境</span>
        <button class="btn btn-ghost btn-sm" onclick={() => (app.modal = "env")}>管理环境</button>
      </header>
      {#if app.environments.length === 0}
        <div class="empty">
          <p>还没有环境</p>
          <span class="hint">环境变量会在发送请求时替换 URL / Header / Body 中的 {"{{变量}}"}。</span>
        </div>
      {:else}
        <ul class="list">
          {#each app.baseEnvs as env (env.id)}
            <li>
              <button class="row" onclick={() => app.setActiveEnv(env.id)} title="点击切换为当前环境">
                <span class={["dot", { on: env.id === app.activeEnvId }]}></span>
                <span class="row-main">
                  <span class="row-name">{env.name}</span>
                  <span class="row-url">{env.variables.filter((v) => v.enabled && v.key.trim()).length} 个启用变量</span>
                </span>
                {#if env.id === app.activeEnvId}<span class="cur-label">当前环境</span>{/if}
              </button>
            </li>
          {/each}
        </ul>
        {#if app.activeOverlayEnvs.length > 0 || app.envStack.routeId}
          <div style="padding:4px 10px 8px; font-size:11px; color:var(--text-faint)">
            已叠加：{app.activeOverlayEnvs.map((e) => e.name).join(" + ") || "无"}{app.envStack.routeId ? ` · 入口：${app.routeOptions.find((r) => r.value === app.envStack.routeId)?.label}` : ""}
            <button class="btn btn-ghost btn-sm" style="margin-left:8px" onclick={() => void app.setEnvStack({ ...app.envStack, overlayIds: [], routeId: "" })}>清除</button>
          </div>
        {/if}
      {/if}
    </section>
  </div>

  <section class="shortcuts">
    <header class="panel-head">
      <span class="panel-title">常用入口</span>
    </header>
    <div class="tips-grid">
      <button class="tip" onclick={() => app.setModule("api")}>
        <Icon name="folder" size={15} />
        <span><b>接口管理</b>目录树、请求编辑、响应查看与历史</span>
      </button>
      <button class="tip" onclick={() => app.setModule("test")}>
        <Icon name="flask" size={15} />
        <span><b>测试中心</b>用例断言、场景编排、计划与报告</span>
      </button>
      <button class="tip" onclick={() => app.setModule("mock")}>
        <Icon name="server" size={15} />
        <span><b>本地 Mock</b>规则、延迟、模板与请求日志</span>
      </button>
      <button class="tip" onclick={() => app.setModule("models")}>
        <Icon name="database" size={15} />
        <span><b>数据模型</b>JSON Schema 与公共响应</span>
      </button>
      <button class="tip" onclick={() => (app.modal = "variables")}>
        <Icon name="braces" size={15} />
        <span><b>变量与公共参数</b>全局 / 目录 / 临时变量</span>
      </button>
      <button class="tip" onclick={() => app.setModule("settings")}>
        <Icon name="sliders" size={15} />
        <span><b>设置</b>请求默认项、代理与证书、数据备份</span>
      </button>
    </div>
  </section>
</section>

<style>
  .ov {
    flex: 1;
    min-width: 0;
    min-height: 0;
    overflow-y: auto;
    padding: 20px 26px 28px;
    background: var(--panel);
  }
  .ov-head {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 20px;
    flex-wrap: wrap;
    padding-bottom: 16px;
  }
  .ov-title {
    min-width: 0;
  }
  .ov-title h2 {
    font-size: 18px;
    font-weight: var(--weight-semibold);
    letter-spacing: -0.01em;
  }
  .ov-title p {
    margin: 4px 0 0;
    font-size: var(--text-sm);
    color: var(--text-dim);
  }
  .ov-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  /* unified metric strip instead of 9 cards */
  .stats {
    display: flex;
    align-items: stretch;
    flex-wrap: wrap;
    padding: 4px 0;
    border-top: 1px solid var(--border);
    border-bottom: 1px solid var(--border);
  }
  .stat {
    display: flex;
    align-items: baseline;
    gap: 8px;
    padding: 10px 18px;
    border: 0;
    background: transparent;
    color: var(--text);
    text-align: left;
    cursor: pointer;
    transition: background var(--dur-1) var(--ease);
  }
  .stat:first-child {
    padding-left: 2px;
  }
  .stat:hover {
    background: var(--hover);
  }
  .stat-label {
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .stat-value {
    font-family: var(--mono);
    font-size: 16px;
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    font-variant-numeric: tabular-nums;
  }

  .cols {
    display: grid;
    grid-template-columns: minmax(0, 1.65fr) minmax(0, 1fr);
    gap: 28px;
    margin-top: 20px;
  }
  @media (max-width: 1080px) {
    .cols {
      grid-template-columns: minmax(0, 1fr);
      gap: 18px;
    }
  }
  .panel {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .panel-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    height: 34px;
    border-bottom: 1px solid var(--border);
    margin-bottom: 4px;
  }
  .panel-title {
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
  }
  .list {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .list li + li {
    border-top: 1px solid var(--border-subtle, var(--border));
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 46px;
    padding: 5px 6px;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text);
    text-align: left;
    cursor: pointer;
    transition: background var(--dur-1) var(--ease);
  }
  .row:hover {
    background: var(--hover);
  }
  .badge {
    flex-shrink: 0;
    width: 46px;
    font-family: var(--mono);
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.02em;
  }
  .row-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .row-name {
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row-url {
    font-size: 11px;
    color: var(--text-faint);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chip {
    flex-shrink: 0;
    font-family: var(--mono);
    font-size: 11.5px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .chip.s-ok { color: var(--ok); }
  .chip.s-redirect { color: var(--accent-ink); }
  .chip.s-client { color: var(--warn); }
  .chip.s-server { color: var(--danger); }
  .row-meta {
    margin-left: 8px;
  }
  .row-meta,
  .row-time {
    flex-shrink: 0;
    font-size: 11px;
    color: var(--text-faint);
  }
  .row-time {
    width: 62px;
    text-align: right;
  }
  .dot {
    width: 7px;
    height: 7px;
    flex-shrink: 0;
    border-radius: 50%;
    background: var(--surface-3);
  }
  .dot.on {
    background: var(--ok);
  }
  .cur-label {
    flex-shrink: 0;
    font-size: 11.5px;
    color: var(--accent-ink);
  }
  .empty {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 22px 4px;
  }
  .empty p {
    margin: 0;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .empty .hint {
    font-size: var(--text-xs);
    color: var(--text-faint);
  }

  .shortcuts {
    margin-top: 22px;
  }
  .tips-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 2px 20px;
    margin-top: 4px;
  }
  .tip {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 6px;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-xs);
    line-height: 1.45;
    text-align: left;
    cursor: pointer;
    transition: background var(--dur-1) var(--ease), color var(--dur-1) var(--ease);
  }
  .tip:hover {
    background: var(--hover);
    color: var(--text);
  }
  .tip > :global(svg) {
    flex-shrink: 0;
    color: var(--text-faint);
  }
  .tip b {
    display: block;
    margin-bottom: 1px;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--text-strong);
  }
</style>
