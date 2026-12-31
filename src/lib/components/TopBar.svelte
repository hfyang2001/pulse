<script lang="ts">
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import Icon from "./Icon.svelte";
  import Select from "./Select.svelte";
  import AppearanceMenu from "./AppearanceMenu.svelte";
  import type { Environment, EnvVarPreviewRow } from "../types";
  import { computeChannelBaseUrl, extractHostAndScheme } from "../channelCompose";

  function cycleSplit() {
    app.setSplitMode(app.splitMode === "rows" ? "cols" : app.splitMode === "cols" ? "none" : "rows");
  }
  const splitTitle = $derived(
    app.splitMode === "rows" ? "布局：上下分屏（点击切换为左右分屏）" : app.splitMode === "cols" ? "布局：左右分屏（点击切换为单面板）" : "布局：单面板（点击切换为上下分屏）",
  );
  const splitIcon = $derived(app.splitMode === "rows" ? "layoutRows" : app.splitMode === "cols" ? "layoutCols" : "layoutSingle");

  const projectOptions = $derived(
    app.projects.map((p) => ({ value: p.id, label: p.icon ? `${p.icon}  ${p.name}` : p.name })),
  );

  // ===================== 极简环境与通道切换器 =====================
  let stackOpen = $state(false);
  let stackRoot = $state<HTMLDivElement | undefined>();
  let advOpen = $state(false);
  let envFilter = $state("");
  let multiOvMode = $state(app.envStack.overlayIds.length > 1);

  let newIp = $state("");
  let newName = $state("");
  let newOvOpen = $state(false);
  let newOvName = $state("");
  let newOvKey = $state("baseUrl");
  let newOvVal = $state("");

  let crLabel = $state("");
  let crValue = $state("");

  let previewRows = $state<EnvVarPreviewRow[]>([]);
  let previewSeq = 0;

  $effect(() => {
    if (!stackOpen) return;
    const sig = JSON.stringify({ s: app.envStack, eid: app.activeEnvId, t: app.environments.map((e) => e.updatedAt).join(",") });
    void sig;
    const pid = app.activeProjectId;
    if (!pid) {
      previewRows = [];
      return;
    }
    const timer = setTimeout(() => {
      const seq = ++previewSeq;
      api
        .previewEnvStack(pid, app.activeEnvId, JSON.parse(JSON.stringify(app.envStack)))
        .then((rows) => {
          if (seq === previewSeq) previewRows = rows;
        })
        .catch(() => {});
    }, 120);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    if (!stackOpen) return;
    const onPointer = (e: PointerEvent) => {
      if (stackRoot && e.target instanceof globalThis.Node && !stackRoot.contains(e.target)) stackOpen = false;
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        stackOpen = false;
      }
    };
    window.addEventListener("pointerdown", onPointer, true);
    window.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("pointerdown", onPointer, true);
      window.removeEventListener("keydown", onKey, true);
    };
  });

  function previewVal(key: string): string {
    return previewRows.find((r) => r.key === key)?.value ?? "";
  }

  const hasStack = $derived(app.envStack.overlayIds.length > 0 || app.envStack.routeId !== "");
  const routeShortLabel = $derived.by(() => {
    switch (app.envStack.routeId) {
      case "":
        return "";
      case "gateway":
        return "网关";
      case "direct":
        return "直连";
      case "sidecar":
        return "边车";
      default:
        return app.routeOptions.find((r) => r.value === app.envStack.routeId)?.label ?? "自定义";
    }
  });

  function envIpText(env: Environment): string {
    let hv = "";
    let bv = "";
    for (const v of env.variables) {
      if (!v.enabled) continue;
      if (v.key.trim() === "host") hv = v.value;
      if (v.key.trim() === "baseUrl") bv = v.value;
    }
    return extractHostAndScheme(hv, bv)?.host ?? "";
  }

  function rawEnvVar(key: string): string {
    let val = "";
    for (const v of app.activeEnv?.variables ?? []) if (v.enabled && v.key.trim() === key) val = v.value;
    for (const ov of app.activeOverlayEnvs) for (const v of ov.variables) if (v.enabled && v.key.trim() === key) val = v.value;
    return val;
  }

  const activeEnvIp = $derived(app.activeEnv ? envIpText(app.activeEnv) : "");
  const filteredBaseEnvs = $derived.by(() => {
    const q = envFilter.trim().toLowerCase();
    return app.baseEnvs.filter((e) => !q || e.name.toLowerCase().includes(q) || envIpText(e).toLowerCase().includes(q));
  });

  const channelPreviewText = $derived.by(() => {
    const ch = app.envStack.routeId;
    if (ch === "") return rawEnvVar("baseUrl") || previewVal("baseUrl") || "（未设置默认地址）";
    if (app.envStack.hostCompose && (ch === "gateway" || ch === "direct" || ch === "sidecar")) {
      const u = computeChannelBaseUrl(app.envStack, rawEnvVar, app.draft?.url || "", ch);
      if (ch === "direct") return u ? `当前接口直连：${u}` : "按服务端口表逐接口分配端口";
      return u || "请在下方端口表里设置对应端口";
    }
    const k = ch === "gateway" ? "gatewayUrl" : ch === "direct" ? "directUrl" : "sidecarUrl";
    return previewVal(k) || rawEnvVar(k) || "（未设置地址）";
  });

  function ruleSummary(): string {
    const rules = (app.envStack.servicePorts ?? []).filter((r) => (r.port || "").trim());
    if (!rules.length) return `兜底端口 ${app.envStack.defaultDirectPort || "未设置"}`;
    return rules
      .slice(0, 3)
      .map((r) => `${r.label?.trim() || (r.matchText.split(/[,，、\s]+/)[0] || "服务")}:${r.port}`)
      .join(" · ") + (rules.length > 3 ? ` 等${rules.length}条` : "");
  }

  const effectiveBasePreview = $derived.by(() => {
    const raw = previewVal("baseUrl");
    return raw || computeChannelBaseUrl(app.envStack, rawEnvVar, app.draft?.url || "") || "";
  });

  async function submitAddIp(e?: SubmitEvent) {
    e?.preventDefault();
    const added = await app.addBaseEnvByIp(newIp, newName);
    if (added) {
      newIp = "";
      newName = "";
    }
  }

  function toggleOv(id: string) {
    const has = app.envStack.overlayIds.includes(id);
    let ids: string[];
    if (multiOvMode) ids = has ? app.envStack.overlayIds.filter((x) => x !== id) : [...app.envStack.overlayIds, id];
    else ids = has ? [] : [id];
    void app.setOverlayIds(ids);
  }

  async function submitNewOverlay() {
    const pid = app.activeProjectId;
    if (!pid) return;
    const name = newOvName.trim() || `覆盖-${app.overlayEnvs.length + 1}`;
    try {
      const vars = newOvKey.trim() && newOvVal.trim() ? [{ key: newOvKey.trim(), value: newOvVal.trim(), enabled: true, description: "" }] : [];
      const saved = await api.saveEnvironment({ id: "", projectId: pid, name, kind: "overlay", variables: vars, createdAt: 0, updatedAt: 0 });
      await app.reloadEnvironments();
      await app.setOverlayIds([...app.envStack.overlayIds.filter((x) => x !== saved.id), saved.id]);
      newOvName = "";
      newOvVal = "";
      newOvOpen = false;
      app.toast(`已应用差异覆盖「${saved.name}」`, "ok");
    } catch (e) {
      app.toast("创建失败：" + errorText(e), "err");
    }
  }

  function addCustomRoute() {
    const value = crValue.trim();
    if (!value) return;
    const id = `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
    void app.setEnvStack({
      ...app.envStack,
      routeId: id,
      customRoutes: [...app.envStack.customRoutes, { id, label: crLabel.trim() || value.slice(0, 18), varKey: "baseUrl", value }],
    });
    crLabel = "";
    crValue = "";
  }
</script>

<header class="topbar">
  <div class="field">
    <Select
      value={app.activeProjectId ?? ""}
      options={projectOptions}
      onchange={(v) => app.selectProject(v)}
      width="168px"
      placeholder="暂无项目"
      disabled={app.projects.length === 0}
      ariaLabel="切换项目"
    />
    <button class="icon-btn sm" onclick={() => (app.modal = "newProject")} title="新建项目" aria-label="新建项目">
      <Icon name="plus" size={15} />
    </button>
    <button
      class="icon-btn sm"
      onclick={() => (app.modal = "projectSettings")}
      disabled={!app.activeProject}
      title="项目设置（名称 / 描述 / 图标）"
      aria-label="项目设置"
    >
      <Icon name="settings" size={15} />
    </button>
  </div>

  <div class="field env-field">
    <div class="stack-anchor" bind:this={stackRoot}>
      <button
        type="button"
        class={["env-switcher", { active: hasStack || stackOpen }]}
        onclick={(e) => { e.stopPropagation(); stackOpen = !stackOpen; }}
        data-testid="env-switcher-btn"
        title="选择环境 IP 与通道（网关/直连/边车）。点击展开"
        aria-label="切换环境与请求入口"
        aria-expanded={stackOpen}
      >
        <Icon name="globe" size={14} />
        <span class="es-name">{app.activeEnv?.name ?? "添加环境 IP"}</span>
        {#if activeEnvIp && app.activeEnv?.name !== activeEnvIp}
          <span class="es-ip mono">{activeEnvIp}</span>
        {/if}
        {#if app.activeOverlayEnvs.length > 0}
          <span class="es-chip ov">+{app.activeOverlayEnvs.length}</span>
        {/if}
        {#if routeShortLabel}
          <span class="es-chip rt">{routeShortLabel}</span>
        {/if}
        <Icon name="chevronDown" size={12} />
      </button>

      {#if stackOpen}
        <div class="stack-pop" role="dialog" aria-label="环境与请求入口切换">
          <div class="sp-top">
            <span class="sp-title">环境 IP 与通道</span>
            {#if hasStack}
              <button
                type="button"
                class="sp-link-btn"
                data-testid="env-reset-default-btn"
                onclick={() => void app.setEnvStack({ ...app.envStack, overlayIds: [], routeId: "" })}
                title="清除差异覆盖与通道切换，回到当前环境默认地址"
              >恢复默认</button>
            {:else}
              <span class="sp-autosave">即选即生效</span>
            {/if}
          </div>

          <div class="sp-body">
            <!-- 第 1 步：选环境 IP -->
            <div class="sp-sec">
              <div class="sp-h-row">
                <span class="sp-h">1. 环境 IP</span>
                {#if app.baseEnvs.length > 8}
                  <input class="sp-mini-search" bind:value={envFilter} placeholder="筛选名称或 IP…" aria-label="筛选环境 IP" />
                {/if}
              </div>
              <div class="env-list" data-testid="topbar-env-list">
                {#each filteredBaseEnvs as env (env.id)}
                  <button
                    type="button"
                    class={["env-item", { on: app.activeEnvId === env.id }]}
                    data-testid="topbar-env-item"
                    onclick={() => app.setActiveEnv(env.id)}
                  >
                    <span class={["radio-dot", { on: app.activeEnvId === env.id }]}></span>
                    <span class="env-name">{env.name}</span>
                    <span class="env-ip mono">{envIpText(env) || "（未设 IP）"}</span>
                    {#if app.activeEnvId === env.id}<Icon name="check" size={12} stroke={2.4} />{/if}
                  </button>
                {:else}
                  <p class="sp-empty">{app.baseEnvs.length === 0 ? "还没有环境 IP，在下面直接加一行即可。" : "无匹配的环境"}</p>
                {/each}
              </div>
              <form class="ip-add-row" onsubmit={submitAddIp}>
                <input class="input input-sm mono ip-in" bind:value={newIp} placeholder="填 IP 即新增环境" aria-label="新环境 IP" data-testid="new-env-ip-input" />
                <input class="input input-sm name-in" bind:value={newName} placeholder="名称(如SIT)" aria-label="新环境名称" data-testid="new-env-label-input" />
                <button type="submit" class="btn btn-subtle btn-sm add-in" data-testid="topbar-add-env-btn">+ 加</button>
              </form>
            </div>

            <!-- 第 2 步：一键选通道 -->
            <div class="sp-sec">
              <div class="sp-h-row">
                <span class="sp-h">2. 请求怎么走</span>
                <button type="button" class="sp-link-btn" data-testid="topbar-open-port-rules" onclick={() => { stackOpen = false; app.openEnvConfig("ports"); }}>改端口表 →</button>
              </div>
              <div class="ch-seg" role="group" aria-label="请求通道选择">
                {#each [
                  { id: "", label: "默认", testId: "topbar-route-default" },
                  { id: "gateway", label: "走网关", testId: "topbar-route-gateway" },
                  { id: "direct", label: "直连服务", testId: "topbar-route-direct" },
                  { id: "sidecar", label: "走边车", testId: "topbar-route-sidecar" },
                ] as item (item.id)}
                  <button
                    type="button"
                    class={["ch-seg-btn", { on: app.envStack.routeId === item.id }]}
                    data-testid={item.testId}
                    onclick={() => void app.selectChannelQuick(item.id)}
                  >{item.label}</button>
                {/each}
              </div>
              <div class="ch-preview mono" data-testid="topbar-channel-preview" title={channelPreviewText}>
                {channelPreviewText}
              </div>
              {#if app.envStack.routeId === "direct"}
                <div class="ch-sub-tip">{ruleSummary()}</div>
              {:else if app.envStack.routeId === "gateway" && app.envStack.hostCompose}
                <div class="ch-sub-tip">IP 用当前环境的 {activeEnvIp || "IP"}，端口统一走端口表里的网关端口（{app.envStack.gatewayPort || "未设"}）</div>
              {/if}
            </div>

            <!-- 高级折叠：差异覆盖 / 自定义路由 / 旧静态地址映射 -->
            <details class="sp-adv" bind:open={advOpen}>
              <summary>高级：差异覆盖、自定义入口或旧地址映射</summary>
              <div class="sp-adv-in">
                <div class="adv-sub-h">
                  <span>差异覆盖（临时盖掉个别变量）</span>
                  <label class="adv-multi"><input type="checkbox" bind:checked={multiOvMode} /> 多选</label>
                </div>
                <div class="ov-mini-list" data-testid="topbar-overlay-list">
                  {#each app.overlayEnvs.slice(0, 30) as ov (ov.id)}
                    <button type="button" class={["ov-mini-row", { on: app.envStack.overlayIds.includes(ov.id) }]} data-testid="topbar-overlay-item" onclick={() => toggleOv(ov.id)}>
                      <span class={["sp-chk", { on: app.envStack.overlayIds.includes(ov.id) }]}>{#if app.envStack.overlayIds.includes(ov.id)}<Icon name="check" size={9} stroke={3} />{/if}</span>
                      <span>{ov.name}</span>
                    </button>
                  {:else}
                    <span class="sp-faint">无差异覆盖配置</span>
                  {/each}
                </div>
                <div class="adv-btn-row">
                  <button type="button" class="sp-link-btn" onclick={() => (newOvOpen = !newOvOpen)}>+ 新建差异覆盖</button>
                  <button type="button" class="sp-link-btn" onclick={() => { stackOpen = false; app.openEnvConfig("vars"); }}>批量生成 / 编辑 KV…</button>
                </div>
                {#if newOvOpen}
                  <div class="ov-new-box">
                    <input class="input input-sm" bind:value={newOvName} placeholder="名称，如 SIT-07" aria-label="差异覆盖名称" />
                    <div class="ov-kv2">
                      <input class="input input-sm mono" bind:value={newOvKey} placeholder="变量名" aria-label="差异变量名" />
                      <input class="input input-sm mono" bind:value={newOvVal} placeholder="覆盖值" aria-label="差异变量值" />
                    </div>
                    <button type="button" class="btn btn-primary btn-sm" onclick={() => void submitNewOverlay()}>创建并应用</button>
                  </div>
                {/if}

                <label class="adv-legacy-lbl" title="关闭后网关/直连/边车使用旧版静态变量（gatewayUrl / directUrl / sidecarUrl）">
                  <input
                    type="checkbox"
                    checked={app.envStack.hostCompose}
                    onchange={(e) => void app.setEnvStack({ ...app.envStack, hostCompose: e.currentTarget.checked })}
                  /> 使用「IP + 端口表」自动拼地址（推荐）
                </label>

                {#if app.envStack.customRoutes.length > 0}
                  <div class="cr-list">
                    {#each app.envStack.customRoutes as cr (cr.id)}
                      <div class="cr-item">
                        <button type="button" class={["ov-mini-row", { on: app.envStack.routeId === cr.id }]} onclick={() => void app.selectChannelQuick(cr.id)}>
                          <span class={["sp-chk", { on: app.envStack.routeId === cr.id }]}></span><span>{cr.label}</span>
                        </button>
                        <button type="button" class="icon-btn sm danger" aria-label="删除自定义入口" onclick={() => void app.setEnvStack({ ...app.envStack, customRoutes: app.envStack.customRoutes.filter((x) => x.id !== cr.id), routeId: app.envStack.routeId === cr.id ? "" : app.envStack.routeId })}><Icon name="close" size={11} /></button>
                      </div>
                    {/each}
                  </div>
                {/if}
                <div class="ov-kv2">
                  <input class="input input-sm" bind:value={crLabel} placeholder="自定义入口名称" aria-label="自定义入口名称" />
                  <input class="input input-sm mono" bind:value={crValue} placeholder="地址 http://…" aria-label="自定义入口地址" />
                </div>
                <button type="button" class="btn btn-subtle btn-sm" onclick={addCustomRoute}>添加并切换到自定义入口</button>
              </div>
            </details>
          </div>

          <div class="sp-foot">
            <div class="sp-eff-row" title={effectiveBasePreview}>
              <span class="sp-eff-lbl">当前生效</span>
              <code class="mono sp-eff-val">{effectiveBasePreview || "未识别地址"}</code>
            </div>
            <button
              type="button"
              class="btn btn-primary btn-sm sp-open-cfg"
              data-testid="open-env-modal-btn"
              onclick={() => { stackOpen = false; app.openEnvConfig("main"); }}
            >
              <Icon name="sliders" size={12} /> 配置环境与端口
            </button>
          </div>
        </div>
      {/if}
    </div>
    <button class="icon-btn sm" onclick={() => app.openEnvConfig("main")} title="环境与端口配置" aria-label="编辑环境变量">
      <Icon name="sliders" size={15} />
    </button>
  </div>

  <div class="field">
    <button
      class="icon-btn"
      onclick={() => (app.modal = "variables")}
      title={`变量与公共参数（全局 / 目录 / 临时 / 公共参数）${app.variables.length > 0 ? ` · ${app.variables.length} 个项目变量` : ""}`}
      aria-label="变量与公共参数"
    >
      <Icon name="braces" />
    </button>
    <button
      class="icon-btn cookie-btn"
      onclick={() => {
        void app.reloadCookies();
        app.modal = "cookies";
      }}
      title={app.cookies.length > 0 ? `Cookies 管理（${app.cookies.length} 条）` : "Cookies 管理"}
      aria-label="Cookies 管理"
    >
      <Icon name="cookie" />
      {#if app.cookies.length > 0}<span class="cookie-count num">{app.cookies.length > 99 ? "99+" : app.cookies.length}</span>{/if}
    </button>
  </div>

  <div class="spacer"></div>

  <button class="cmdk" onclick={() => app.openPalette()} title="全局搜索 (Ctrl+K)" aria-label="全局搜索">
    <Icon name="search" size={13} />
    <span class="cmdk-text">搜索接口、URL 或命令…</span>
    <span class="cmdk-keys"><kbd>Ctrl</kbd><kbd>K</kbd></span>
  </button>

  <div class="spacer"></div>

  <div class="actions">
    <button
      class="btn run-btn"
      onclick={() => app.openRunModal()}
      disabled={!app.activeProject}
      title="按当前环境批量运行项目内所有已保存接口"
    >
      <Icon name="play" size={12} /> 批量运行
    </button>
    <span class="sep-v" aria-hidden="true"></span>
    <button
      class="btn import-btn"
      onclick={() => (app.modal = "importExport")}
      title="导入 / 导出（cURL / Postman / OpenAPI / Apifox / YApi / .pulse）"
      aria-label="导入 / 导出"
    >
      <Icon name="download" size={13} /> 导入 / 导出
    </button>
    <span class="sep-v" aria-hidden="true"></span>
    <button class="icon-btn" onclick={cycleSplit} title={splitTitle} aria-label="切换布局">
      <Icon name={splitIcon} />
    </button>
    <AppearanceMenu />
    <button
      class={["icon-btn", { active: app.rightOpen }]}
      onclick={() => (app.rightOpen = !app.rightOpen)}
      title="切换右侧面板（历史 / 文档）"
      aria-label="切换右侧面板"
    >
      <Icon name="panelRight" />
    </button>
  </div>
</header>

<style>
  .topbar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 46px;
    padding: 0 10px 0 14px;
    background: var(--panel);
    border: 0;
    border-bottom: 1px solid var(--border);
    border-radius: 0;
  }
  .field {
    display: flex;
    align-items: center;
    gap: 3px;
  }
  .spacer {
    flex: 1 1 24px;
    min-width: 4px;
  }
  .cookie-btn {
    position: relative;
  }
  .cookie-count {
    position: absolute;
    top: -2px;
    right: -3px;
    min-width: 14px;
    height: 14px;
    padding: 0 4px;
    border-radius: var(--r-full);
    background: var(--accent);
    color: #fff;
    font-size: 9px;
    font-weight: 600;
    line-height: 14px;
    text-align: center;
    box-shadow: 0 0 0 2px var(--panel);
    pointer-events: none;
  }
  .cmdk {
    flex: 0 1 340px;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 29px;
    min-width: 120px;
    padding: 0 7px 0 10px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--inset);
    color: var(--text-faint);
    font-size: var(--text-xs);
    cursor: pointer;
    transition: border-color var(--dur-1) var(--ease), color var(--dur-1) var(--ease), background var(--dur-1) var(--ease);
  }
  .cmdk:hover {
    border-color: var(--border-strong);
    background: var(--surface-1);
    color: var(--text-dim);
  }
  .cmdk-text {
    flex: 1;
    text-align: left;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .cmdk-keys {
    display: inline-flex;
    gap: 3px;
    flex-shrink: 0;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 3px;
    flex-shrink: 0;
  }
  .sep-v {
    width: 1px;
    height: 18px;
    margin: 0 5px;
    background: var(--border);
  }
  .run-btn {
    height: 28px;
    padding: 0 10px;
    font-size: var(--text-xs);
  }
  .import-btn {
    height: 28px;
    padding: 0 10px;
    font-size: var(--text-xs);
    background: transparent;
  }
  @media (max-width: 1260px) {
    .cmdk-text {
      display: none;
    }
    .cmdk {
      flex: 0 0 auto;
      min-width: 0;
    }
  }

  /* 极简环境切换器 */
  .env-field {
    position: relative;
  }
  .stack-anchor {
    position: relative;
  }
  .env-switcher {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 29px;
    max-width: 360px;
    padding: 0 9px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--inset);
    color: var(--text);
    font-size: var(--text-xs);
    cursor: pointer;
    transition: border-color 0.14s ease, background 0.14s ease;
  }
  .env-switcher:hover {
    border-color: var(--border-strong);
    background: var(--surface-1);
  }
  .env-switcher.active {
    border-color: var(--accent-border);
  }
  .es-name {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 120px;
  }
  .es-ip {
    font-size: 11px;
    color: var(--text-dim);
    max-width: 110px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .es-chip {
    font-size: 10px;
    line-height: 16px;
    padding: 0 6px;
    border-radius: 999px;
    white-space: nowrap;
  }
  .es-chip.ov {
    background: rgba(229, 174, 56, 0.16);
    color: var(--warn);
  }
  .es-chip.rt {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }

  .stack-pop {
    position: absolute;
    top: calc(100% + 8px);
    left: 0;
    z-index: var(--z-popover);
    width: 372px;
    border-radius: var(--r-lg, 12px);
    border: 1px solid var(--border-strong, var(--border));
    background: var(--panel);
    box-shadow: var(--shadow-lg, 0 18px 44px rgba(0, 0, 0, 0.38));
    overflow: hidden;
  }
  .sp-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 11px 14px 9px;
    border-bottom: 1px solid var(--border);
  }
  .sp-title {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--text);
  }
  .sp-autosave {
    font-size: 11px;
    color: var(--text-faint);
  }
  .sp-body {
    max-height: calc(100vh - 250px);
    overflow-y: auto;
  }
  .sp-sec {
    padding: 11px 14px;
    border-bottom: 1px solid var(--border);
  }
  .sp-h-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 8px;
  }
  .sp-h {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-dim);
  }
  .sp-link-btn {
    border: none;
    background: transparent;
    color: var(--accent-ink);
    font-size: 11.5px;
    cursor: pointer;
    padding: 2px 4px;
  }
  .sp-link-btn:hover {
    text-decoration: underline;
  }
  .sp-mini-search {
    width: 130px;
    height: 24px;
    padding: 0 7px;
    border-radius: 6px;
    border: 1px solid var(--border);
    background: var(--panel-inset);
    color: var(--text);
    font-size: 11px;
    outline: none;
  }
  .env-list {
    display: flex;
    flex-direction: column;
    gap: 3px;
    max-height: 180px;
    overflow-y: auto;
  }
  .env-item {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 32px;
    padding: 0 9px;
    border-radius: 7px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--text);
    font-size: 12.5px;
    cursor: pointer;
    text-align: left;
  }
  .env-item:hover {
    background: var(--surface-1);
  }
  .env-item.on {
    background: var(--accent-soft);
    border-color: var(--accent-border);
    color: var(--accent-ink);
  }
  .radio-dot {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    border: 1.5px solid var(--border-strong, var(--text-faint));
    flex-shrink: 0;
  }
  .radio-dot.on {
    border: 3.5px solid var(--accent);
  }
  .env-name {
    font-weight: 500;
    max-width: 110px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .env-ip {
    margin-left: auto;
    font-size: 12px;
    color: var(--text-dim);
  }
  .env-item.on .env-ip {
    color: var(--accent-ink);
  }
  .ip-add-row {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 8px;
  }
  .ip-in {
    flex: 1.25;
    min-width: 0;
  }
  .name-in {
    flex: 0.95;
    min-width: 0;
  }
  .add-in {
    flex-shrink: 0;
    padding: 0 9px;
  }

  .ch-seg {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 4px;
    padding: 3px;
    border-radius: 9px;
    background: var(--panel-inset);
    border: 1px solid var(--border);
  }
  .ch-seg-btn {
    height: 28px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--text-dim);
    font-size: 12px;
    cursor: pointer;
    transition: all 0.12s ease;
  }
  .ch-seg-btn:hover {
    color: var(--text);
    background: var(--surface-1);
  }
  .ch-seg-btn.on {
    background: var(--panel);
    border-color: var(--accent-border);
    color: var(--accent-ink);
    font-weight: 600;
    box-shadow: 0 1px 4px rgba(0, 0, 0, 0.12);
  }
  .ch-preview {
    margin-top: 8px;
    font-size: 11.5px;
    color: var(--text-dim);
    background: var(--surface-1);
    border-radius: 6px;
    padding: 6px 8px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ch-sub-tip {
    margin-top: 5px;
    font-size: 11px;
    color: var(--text-faint);
    line-height: 1.45;
  }

  .sp-adv {
    border-bottom: 1px solid var(--border);
    padding: 8px 14px;
    font-size: 11.5px;
  }
  .sp-adv summary {
    cursor: pointer;
    color: var(--text-dim);
    user-select: none;
    padding: 2px 0;
  }
  .sp-adv-in {
    margin-top: 8px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 9px;
    background: var(--panel-inset);
    border-radius: 8px;
    border: 1px solid var(--border);
  }
  .adv-sub-h {
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 11px;
    color: var(--text-dim);
  }
  .adv-multi {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    cursor: pointer;
  }
  .ov-mini-list {
    display: flex;
    flex-direction: column;
    gap: 3px;
    max-height: 120px;
    overflow-y: auto;
  }
  .ov-mini-row {
    display: flex;
    align-items: center;
    gap: 7px;
    border: none;
    background: transparent;
    color: var(--text-dim);
    font-size: 11.5px;
    text-align: left;
    padding: 4px 6px;
    border-radius: 5px;
    cursor: pointer;
    width: 100%;
  }
  .ov-mini-row:hover {
    background: var(--surface-1);
  }
  .ov-mini-row.on {
    color: var(--accent-ink);
    background: var(--accent-soft);
  }
  .sp-chk {
    width: 13px;
    height: 13px;
    border-radius: 3px;
    border: 1px solid var(--border-strong, var(--text-faint));
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }
  .sp-chk.on {
    background: var(--accent);
    border-color: var(--accent);
    color: #fff;
  }
  .adv-btn-row {
    display: flex;
    justify-content: space-between;
  }
  .ov-new-box {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .ov-kv2 {
    display: flex;
    gap: 6px;
  }
  .ov-kv2 .input {
    flex: 1;
    min-width: 0;
  }
  .adv-legacy-lbl {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
    color: var(--text-dim);
    cursor: pointer;
  }
  .cr-list {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .cr-item {
    display: flex;
    align-items: center;
  }
  .sp-empty,
  .sp-faint {
    margin: 4px 0;
    font-size: 11.5px;
    color: var(--text-faint);
  }

  .sp-foot {
    padding: 10px 14px 12px;
    background: var(--panel);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .sp-eff-row {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 11px;
  }
  .sp-eff-lbl {
    color: var(--text-faint);
    flex-shrink: 0;
  }
  .sp-eff-val {
    color: var(--text);
    font-size: 11.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sp-open-cfg {
    width: 100%;
    justify-content: center;
  }
  .mono {
    font-family: var(--font-mono, ui-monospace, SFMono-Regular, Consolas, monospace);
  }
</style>
