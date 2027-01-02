<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import Modal from "./Modal.svelte";
  import Select from "./Select.svelte";
  import KVEditor from "./KVEditor.svelte";
  import Icon from "./Icon.svelte";
  import { uid } from "../format";
  import type { Environment, KV } from "../types";
  import { computeChannelBaseUrl, extractHostAndScheme } from "../channelCompose";
  import { buildPrefixCandidates, searchPrefixCandidates } from "../prefixSearch";

  interface Props {
    /** "overview" 主视图；"edit" 展开原始变量区；"ports" 定位并高亮端口表 */
    initialTab?: "overview" | "edit" | "ports";
  }
  let { initialTab = "overview" }: Props = $props();

  let busy = $state(false);
  let portsCardEl = $state<HTMLDivElement | null>(null);
  let rawKvEl = $state<HTMLDivElement | null>(null);
  let portsFlash = $state(false);
  let advOvOpen = $state(false);
  let rawKvOpen = $state(false);

  // ---------- 左栏：环境 IP 行内直接编辑 ----------
  let ipDraft = $state<Record<string, { name: string; ip: string }>>({});
  const ipEditing = new Set<string>();

  function envIpOf(env: Environment): string {
    let hv = "";
    let bv = "";
    for (const v of env.variables) {
      if (!v.enabled) continue;
      if (v.key.trim() === "host") hv = v.value;
      if (v.key.trim() === "baseUrl") bv = v.value;
    }
    return extractHostAndScheme(hv, bv)?.host ?? "";
  }

  $effect(() => {
    const list = app.baseEnvs;
    const sig = list.map((e) => `${e.id}|${e.name}|${envIpOf(e)}`).join(";");
    void sig;
    untrack(() => {
      const next: Record<string, { name: string; ip: string }> = {};
      for (const e of list) {
        if (ipEditing.has(e.id) && ipDraft[e.id]) next[e.id] = { ...ipDraft[e.id] };
        else next[e.id] = { name: e.name, ip: envIpOf(e) };
      }
      ipDraft = next;
    });
  });

  async function saveIpRow(env: Environment) {
    const row = ipDraft[env.id];
    ipEditing.delete(env.id);
    if (!row) return;
    const curName = env.name;
    const curIp = envIpOf(env);
    if (row.name.trim() === curName && row.ip.trim() === curIp) return;
    await app.updateBaseEnvIpName(env.id, row.name, row.ip);
  }

  let addIp = $state("");
  let addName = $state("");

  async function submitAddEnv(e?: SubmitEvent) {
    e?.preventDefault();
    const saved = await app.addBaseEnvByIp(addIp, addName);
    if (saved) {
      addIp = "";
      addName = "";
    }
  }

  let confirmDelEnvId = $state<string | null>(null);

  async function removeEnv(env: Environment) {
    if (confirmDelEnvId !== env.id) {
      confirmDelEnvId = env.id;
      setTimeout(() => { if (confirmDelEnvId === env.id) confirmDelEnvId = null; }, 3000);
      return;
    }
    confirmDelEnvId = null;
    await app.removeEnvironmentById(env.id);
  }

  // ---------- 右栏：端口表（直接改响应式 state，失焦自动保存） ----------
  async function savePortsNow() {
    await app.setEnvStack({
      ...app.envStack,
      hostCompose: true,
      servicePorts: (app.envStack.servicePorts ?? []).map((r) => ({
        label: (r.label || "").trim(),
        matchText: (r.matchText || "").trim(),
        port: (r.port || "").trim(),
        ipFilter: (r.ipFilter || "").trim(),
      })),
    });
  }

  async function addRuleRow() {
    await app.setEnvStack({
      ...app.envStack,
      servicePorts: [...(app.envStack.servicePorts ?? []), { label: "", matchText: "", port: "", ipFilter: "" }],
    });
  }

  async function removeRuleRow(i: number) {
    await app.setEnvStack({
      ...app.envStack,
      servicePorts: (app.envStack.servicePorts ?? []).filter((_, idx) => idx !== i),
    });
  }

  async function fillExamplePorts() {
    await app.setEnvStack({
      ...app.envStack,
      hostCompose: true,
      gatewayPort: "8912",
      defaultDirectPort: "8912",
      sidecarAddr: "15001",
      servicePorts: [
        { label: "服务A", matchText: "order, 订单", port: "8912", ipFilter: "" },
        { label: "服务B", matchText: "stock, 库存", port: "8918", ipFilter: "" },
      ],
    });
    app.toast("已填入示例端口：网关 8912、边车 15001、服务A 8912、服务B 8918，可直接改", "ok");
  }

  function rawModalVar(key: string): string {
    let val = "";
    for (const v of app.activeEnv?.variables ?? []) if (v.enabled && v.key.trim() === key) val = v.value;
    for (const ov of app.activeOverlayEnvs) for (const v of ov.variables) if (v.enabled && v.key.trim() === key) val = v.value;
    return val;
  }

  const modalEnvHost = $derived(
    extractHostAndScheme(rawModalVar((app.envStack.hostVarKey || "host").trim() || "host"), rawModalVar("baseUrl"))?.host ?? "（请先填环境 IP）",
  );

  const gwPreview = $derived(computeChannelBaseUrl({ ...app.envStack, hostCompose: true }, rawModalVar, "/demo", "gateway") || "");
  const sidePreview = $derived(computeChannelBaseUrl({ ...app.envStack, hostCompose: true }, rawModalVar, "/demo", "sidecar") || "");

  /** 每行直连服务规则的真实预览：直接展示该规则自己配置的端口（不再拿假路径去碰兜底端口） */
  const directPreviewRows = $derived.by(() => {
    const host = modalEnvHost.startsWith("（") ? "环境IP" : modalEnvHost;
    const scheme = extractHostAndScheme(rawModalVar((app.envStack.hostVarKey || "host").trim() || "host"), rawModalVar("baseUrl"))?.scheme ?? "http";
    const baseRaw = rawModalVar("baseUrl").toLowerCase();
    return (app.envStack.servicePorts ?? [])
      .filter((x) => (x.port || "").trim())
      .map((rule) => {
        const p = rule.port.trim();
        const ipf = (rule.ipFilter || "").trim();
        const applicable = !ipf || host.toLowerCase().includes(ipf.toLowerCase()) || baseRaw.includes(ipf.toLowerCase());
        return {
          name: rule.label?.trim() || rule.matchText?.split(/[,，、\s]+/)[0] || "服务",
          url: `${scheme}://${host}:${p}`,
          applicable,
          ipFilter: ipf,
        };
      });
  });

  // ---------- 顶部关键词试搜地址（对齐前缀 URL 搜索思路） ----------
  let probeQuery = $state("");

  const probeCandidates = $derived(buildPrefixCandidates({ envs: app.environments, stack: app.envStack, globalVars: app.variables }));
  const probeMatches = $derived(searchPrefixCandidates(probeCandidates, probeQuery, app.activeEnvId ?? undefined).slice(0, 30));

  async function applyProbeGlobal(c: { envId: string; channelId: string; envName: string; serviceLabel: string; baseUrl: string }) {
    if (busy) return;
    busy = true;
    try {
      app.setActiveEnv(c.envId);
      await app.selectChannelQuick(c.channelId);
      app.toast(`已全局切换：${c.envName} · ${c.serviceLabel}（${c.baseUrl}）`, "ok");
    } finally {
      busy = false;
    }
  }

  // ---------- 高级：差异覆盖 ----------
  let multiOvMode = $state(untrack(() => app.envStack.overlayIds.length > 1));
  let ovQuery = $state("");
  let editingOvId = $state<string | null>(null);
  let editOvName = $state("");
  let editOvVars = $state<KV[]>([]);
  let showNewOv = $state(false);
  let newOvName = $state("");
  let copyBaseVars = $state(false);
  let showBatch = $state(false);
  let batchTemplate = $state("SIT-{n}");
  let batchStart = $state("1");
  let batchEnd = $state("10");
  let batchFromId = $state("");

  const filteredOverlays = $derived.by(() => {
    const q = ovQuery.trim().toLowerCase();
    return app.overlayEnvs.filter((e) => !q || e.name.toLowerCase().includes(q) || e.variables.some((v) => v.key.toLowerCase().includes(q)));
  });

  function toggleOverlay(id: string) {
    const has = app.envStack.overlayIds.includes(id);
    if (multiOvMode) {
      void app.setOverlayIds(has ? app.envStack.overlayIds.filter((x) => x !== id) : [...app.envStack.overlayIds, id]);
    } else {
      void app.setOverlayIds(has ? [] : [id]);
    }
  }

  function moveOverlay(id: string, delta: number) {
    const idx = app.envStack.overlayIds.indexOf(id);
    const to = idx + delta;
    if (idx < 0 || to < 0 || to >= app.envStack.overlayIds.length) return;
    const ids = [...app.envStack.overlayIds];
    const [item] = ids.splice(idx, 1);
    ids.splice(to, 0, item);
    void app.setOverlayIds(ids);
  }

  function ovDiffSummary(env: Environment): string {
    const baseMap = new Map((app.activeEnv?.variables ?? []).filter((v) => v.enabled && v.key.trim()).map((v) => [v.key.trim(), v.value]));
    const diffs: string[] = [];
    for (const v of env.variables) {
      const k = v.key.trim();
      if (!v.enabled || !k) continue;
      if (baseMap.get(k) !== v.value) diffs.push(`${k}: ${v.value || "(空)"}`);
    }
    if (!diffs.length) return `${env.variables.filter((v) => v.enabled && v.key.trim()).length} 项变量（与当前环境一致）`;
    return diffs.slice(0, 2).join("；") + (diffs.length > 2 ? ` 等 ${diffs.length} 项` : "");
  }

  function startEditOv(env: Environment) {
    if (editingOvId === env.id) {
      editingOvId = null;
      return;
    }
    editingOvId = env.id;
    editOvName = env.name;
    editOvVars = JSON.parse(JSON.stringify(env.variables)) as KV[];
  }

  async function saveOvEdit() {
    const src = app.environments.find((e) => e.id === editingOvId);
    if (!src || busy) return;
    busy = true;
    try {
      await api.saveEnvironment({
        ...src,
        name: editOvName.trim() || src.name,
        kind: "overlay",
        variables: editOvVars,
      });
      await app.reloadEnvironments();
      app.toast("差异覆盖已保存并立即生效", "ok");
    } catch (e) {
      app.toast("保存失败：" + errorText(e), "err");
    } finally {
      busy = false;
    }
  }

  async function submitNewOverlay() {
    const pid = app.activeProjectId;
    if (!pid || busy) return;
    const name = newOvName.trim() || `SIT-${app.overlayEnvs.length + 1}`;
    const vars: KV[] = copyBaseVars
      ? (JSON.parse(JSON.stringify(app.activeEnv?.variables ?? [])) as KV[])
      : [{ key: "baseUrl", value: "", enabled: true, description: "该节点请求前置地址" }];
    busy = true;
    try {
      const saved = await api.saveEnvironment({ id: uid(), projectId: pid, name, kind: "overlay", variables: vars, createdAt: 0, updatedAt: 0 });
      await app.reloadEnvironments();
      await app.setOverlayIds([...app.envStack.overlayIds.filter((x) => x !== saved.id), saved.id]);
      newOvName = "";
      showNewOv = false;
      startEditOv(saved);
      app.toast(`已创建差异覆盖「${saved.name}」并应用`, "ok");
    } catch (e) {
      app.toast("创建失败：" + errorText(e), "err");
    } finally {
      busy = false;
    }
  }

  async function cloneOverlay(env: Environment) {
    const pid = app.activeProjectId;
    if (!pid || busy) return;
    const baseName = env.name.replace(/\s*副本\d*$/, "");
    let n = 1;
    let name = `${baseName} 副本`;
    while (app.environments.some((e) => e.name === name)) {
      n += 1;
      name = `${baseName} 副本${n}`;
    }
    busy = true;
    try {
      await api.saveEnvironment({
        id: uid(),
        projectId: pid,
        name,
        kind: "overlay",
        variables: JSON.parse(JSON.stringify(env.variables)) as KV[],
        createdAt: 0,
        updatedAt: 0,
      });
      await app.reloadEnvironments();
      app.toast(`已克隆为「${name}」`, "ok");
    } catch (e) {
      app.toast("克隆失败：" + errorText(e), "err");
    } finally {
      busy = false;
    }
  }

  async function runBatchGenerate() {
    const tpl = batchTemplate.trim();
    if (!tpl.includes("{n}")) {
      app.toast("名称模板需包含 {n} 占位符，例如 SIT-{n}", "err");
      return;
    }
    const start = Math.max(0, Math.floor(Number(batchStart)) || 1);
    const endRaw = Math.floor(Number(batchEnd));
    const end = Math.min(start + 49, Math.max(start, Number.isFinite(endRaw) ? endRaw : start));
    const from = batchFromId ? (app.environments.find((e) => e.id === batchFromId) ?? null) : null;
    const pid = app.activeProjectId;
    if (!pid || busy) return;
    busy = true;
    try {
      let count = 0;
      for (let i = start; i <= end; i++) {
        const name = tpl.replaceAll("{n}", String(i));
        const vars = from ? (JSON.parse(JSON.stringify(from.variables)) as KV[]) : [{ key: "baseUrl", value: "", enabled: true, description: "" }];
        await api.saveEnvironment({ id: uid(), projectId: pid, name, kind: "overlay", variables: vars, createdAt: 0, updatedAt: 0 });
        count++;
      }
      await app.reloadEnvironments();
      ovQuery = tpl.split("{n}")[0];
      showBatch = false;
      app.toast(`已批量生成 ${count} 个差异配置`, "ok");
    } catch (e) {
      app.toast("批量生成中断：" + errorText(e), "err");
    } finally {
      busy = false;
    }
  }

  // ---------- 高级：环境原始 KV 与静态入口变量 / 自定义路由 ----------
  let kvEnvId = $state(untrack(() => app.activeEnvId ?? app.baseEnvs[0]?.id ?? ""));
  let kvRows = $state<KV[]>(untrack(() => loadKvRows(app.activeEnvId ?? app.baseEnvs[0]?.id ?? "")));
  let kvDirty = $state(false);
  let kvSaving = $state(false);

  function loadKvRows(id: string): KV[] {
    const e = app.environments.find((x) => x.id === id);
    return e ? (JSON.parse(JSON.stringify(e.variables)) as KV[]) : [];
  }

  function onPickKvEnv(id: string) {
    kvEnvId = id;
    kvRows = loadKvRows(id);
    kvDirty = false;
  }

  const kvEnvOptions = $derived(app.environments.map((e) => ({ value: e.id, label: `${e.name}${e.kind === "overlay" ? "（差异覆盖）" : ""}` })));

  async function saveKvRows() {
    const e = app.environments.find((x) => x.id === kvEnvId);
    if (!e || kvSaving) return;
    kvSaving = true;
    try {
      await api.saveEnvironment({ ...e, variables: kvRows });
      await app.reloadEnvironments();
      kvDirty = false;
      app.toast(`已保存「${e.name}」的变量`, "ok");
    } catch (err) {
      app.toast("保存变量失败：" + errorText(err), "err");
    } finally {
      kvSaving = false;
    }
  }

  let staticVarDraft = $state({ gatewayUrl: "", directUrl: "", sidecarUrl: "" });
  $effect(() => {
    const vars = app.activeEnv?.variables ?? [];
    const read = (k: string) => vars.find((v) => v.enabled && v.key.trim() === k)?.value ?? "";
    const g = read("gatewayUrl");
    const d = read("directUrl");
    const s = read("sidecarUrl");
    untrack(() => {
      staticVarDraft = { gatewayUrl: g, directUrl: d, sidecarUrl: s };
    });
  });

  async function saveStaticVar(key: "gatewayUrl" | "directUrl" | "sidecarUrl") {
    await app.upsertActiveBaseEnvVar(key, staticVarDraft[key].trim());
  }

  let crLabel = $state("");
  let crValue = $state("");
  function addCustomRoute() {
    const value = crValue.trim();
    if (!value) return;
    const id = uid();
    void app.setEnvStack({
      ...app.envStack,
      routeId: id,
      customRoutes: [...app.envStack.customRoutes, { id, label: crLabel.trim() || value.slice(0, 20), varKey: "baseUrl", value }],
    });
    crLabel = "";
    crValue = "";
  }

  onMount(() => {
    if (initialTab === "ports" || app.envModalFocus === "ports") {
      portsFlash = true;
      setTimeout(() => {
        portsCardEl?.scrollIntoView({ behavior: "smooth", block: "start" });
      }, 80);
      setTimeout(() => (portsFlash = false), 2200);
    }
    if (initialTab === "edit" || app.envModalFocus === "vars") {
      rawKvOpen = true;
      setTimeout(() => rawKvEl?.scrollIntoView({ behavior: "smooth", block: "start" }), 80);
    }
  });
</script>

<Modal title="环境与端口配置" width={1040} onclose={() => (app.modal = null)}>
  <div class="ec-root" data-testid="env-config-modal">
    <!-- 顶部心智说明 -->
    <div class="ec-idea-bar">
      <div class="ec-idea-flow">
        <span class="idea-node"><b>1</b> 环境 = 一行 IP（SIT / UAT）</span>
        <Icon name="chevronRight" size={12} />
        <span class="idea-node"><b>2</b> 端口 = 一张服务表</span>
        <Icon name="chevronRight" size={12} />
        <span class="idea-node"><b>3</b> 自动拼「IP:端口」</span>
      </div>
      <span class="ec-save-tip">所有修改自动保存</span>
    </div>

    <!-- 关键词试搜地址（验证配置 + 直接切目标） -->
    <div class="ec-probe">
      <div class="probe-input-row">
        <Icon name="search" size={14} />
        <input
          class="probe-input mono"
          bind:value={probeQuery}
          data-testid="env-config-search-input"
          placeholder="关键词试搜地址（验证端口表配得对不对）：如 sit 订单 或 uat，8918（空格 / 逗号分隔）"
          spellcheck="false"
          aria-label="关键词试搜地址"
        />
        {#if probeQuery}
          <button type="button" class="icon-btn sm" onclick={() => (probeQuery = "")} aria-label="清空试搜"><Icon name="close" size={12} /></button>
        {/if}
      </div>
      {#if probeQuery.trim()}
        <div class="probe-results" data-testid="env-config-probe-results">
          {#each probeMatches as m (m.candidate.id)}
            <div class="pr-res-row">
              <button type="button" class="pr-res-main" disabled={busy} onclick={() => void applyProbeGlobal(m.candidate)} title="点击全局切换到该环境与通道">
                <span class="pr-res-env">{m.candidate.envName}</span>
                <span class="pr-res-svc">{m.candidate.serviceLabel}</span>
                <code class="mono pr-res-url">{m.candidate.baseUrl}</code>
              </button>
              <button type="button" class="btn btn-subtle btn-sm" disabled={busy} title="只把当前打开的接口/用例前置地址设成这个 URL" onclick={() => void app.applyPrefixUrlToCurrent(m.candidate.baseUrl)}>仅此接口用</button>
            </div>
          {:else}
            <div class="pr-res-empty">没有匹配的地址——检查关键词或右侧端口表是否配了对应端口。</div>
          {/each}
        </div>
      {/if}
    </div>

    <!-- 主区：左右两栏 -->
    <div class="ec-grid">
      <!-- 左：环境 IP -->
      <div class="ec-card" data-testid="simple-env-card">
        <div class="ec-card-h">
          <strong>1. 环境 IP</strong>
          <span class="ec-card-h-sub">加一行 IP 就是一个环境</span>
        </div>
        <div class="ip-table-head">
          <span class="c">用</span>
          <span>名称</span>
          <span>IP 地址</span>
          <span></span>
        </div>
        <div class="ip-table-body">
          {#each app.baseEnvs as env (env.id)}
            <div class={["ip-t-row", { on: app.activeEnvId === env.id }]} data-testid="simple-env-row">
              <div class="c">
                <input
                  type="radio"
                  name="activeBaseEnvIp"
                  checked={app.activeEnvId === env.id}
                  onchange={() => app.setActiveEnv(env.id)}
                  title="设为当前环境"
                  aria-label={"设为当前环境 " + env.name}
                />
              </div>
              <input
                class="ip-cell name-cell"
                value={ipDraft[env.id]?.name ?? env.name}
                placeholder="如 SIT"
                aria-label={"环境名称 " + env.id}
                data-testid="env-name-input"
                onfocus={() => ipEditing.add(env.id)}
                oninput={(e) => { ipDraft[env.id] = { name: e.currentTarget.value, ip: ipDraft[env.id]?.ip ?? "" }; }}
                onblur={() => void saveIpRow(env)}
                onchange={() => void saveIpRow(env)}
                onkeydown={(e) => { if (e.key === "Enter") { e.preventDefault(); (e.currentTarget as HTMLInputElement).blur(); } }}
              />
              <input
                class="ip-cell mono ip-val-cell"
                value={ipDraft[env.id]?.ip ?? envIpOf(env)}
                placeholder="如 192.168.10.20"
                aria-label={"环境 IP " + env.id}
                data-testid="env-ip-input"
                onfocus={() => ipEditing.add(env.id)}
                oninput={(e) => { ipDraft[env.id] = { name: ipDraft[env.id]?.name ?? env.name, ip: e.currentTarget.value }; }}
                onblur={() => void saveIpRow(env)}
                onchange={() => void saveIpRow(env)}
                onkeydown={(e) => { if (e.key === "Enter") { e.preventDefault(); (e.currentTarget as HTMLInputElement).blur(); } }}
              />
              <div class="c">
                <button type="button" class={["icon-btn sm danger", { danger: confirmDelEnvId === env.id }]} title={confirmDelEnvId === env.id ? "再点一次确认删除" : "删除此环境"} onclick={() => void removeEnv(env)}>
                  <Icon name="trash" size={12} />
                </button>
              </div>
            </div>
          {:else}
            <p class="ec-empty">还没有环境 IP，在下方填一行即可。</p>
          {/each}
        </div>
        <form class="ip-add-form" onsubmit={submitAddEnv}>
          <input class="input input-sm" bind:value={addName} placeholder="名称 如 SIT" aria-label="新增环境名称" data-testid="modal-new-env-name" />
          <input class="input input-sm mono" bind:value={addIp} placeholder="IP 192.168.10.20" aria-label="新增环境 IP" data-testid="modal-new-env-ip" />
          <button type="submit" class="btn btn-primary btn-sm" data-testid="modal-add-env-btn">+ 添加</button>
        </form>
        <p class="ec-foot-note">「用」列一键切换当前环境；改完 IP 或名称点别处即自动保存。</p>
      </div>

      <!-- 右：端口与服务匹配表 -->
      <div class={["ec-card", { flash: portsFlash }]} bind:this={portsCardEl} data-testid="simple-ports-card">
        <div class="ec-card-h">
          <strong>2. 端口与服务匹配表</strong>
          <button type="button" class="sp-link-btn" data-testid="fill-hc-example-btn" onclick={() => void fillExamplePorts()}>填入示例配置</button>
        </div>

        <div class="port-top-grid">
          <label class="pt-field">
            <span>网关端口</span>
            <input class="input input-sm mono" data-testid="hc-gateway-port" bind:value={app.envStack.gatewayPort} onchange={() => void savePortsNow()} placeholder="如 8912" />
          </label>
          <label class="pt-field">
            <span>边车端口或地址（纯数字用环境 IP）</span>
            <input class="input input-sm mono" data-testid="hc-sidecar-addr" bind:value={app.envStack.sidecarAddr} onchange={() => void savePortsNow()} placeholder="如 15001" />
          </label>
          <label class="pt-field">
            <span>直连兜底端口（未命中服务时）</span>
            <input class="input input-sm mono" data-testid="hc-default-port" bind:value={app.envStack.defaultDirectPort} onchange={() => void savePortsNow()} placeholder="如 8912" />
          </label>
        </div>

        <div class="rules-hint">匹配顺序：① 限定 IP + 关键词/服务名 ② 匹配关键词 ③ 服务名称本身（关键词留空也能匹配！）④ URL 原有端口 ⑤ 兜底端口。匹配范围包含接口 URL、接口名与目录名；同分时后加的行优先。</div>

        <div class="svc-table" data-testid="hc-rules-table">
          <div class="svc-head">
            <span>服务名称</span>
            <span>匹配关键词（逗号分隔多个）</span>
            <span>端口</span>
            <span>限定 IP（可空）</span>
            <span></span>
          </div>
          <div class="svc-body">
            {#each app.envStack.servicePorts ?? [] as r, i (i)}
              <div class="svc-row">
                <input class="ip-cell" bind:value={r.label} onchange={() => void savePortsNow()} placeholder="如 订单A" aria-label="服务名称" data-testid="hc-rule-label" />
                <input class="ip-cell mono" data-testid="hc-rule-match" bind:value={r.matchText} onchange={() => void savePortsNow()} placeholder="如 order, 订单（空=用服务名）" aria-label="路径匹配关键字" />
                <input class="ip-cell mono" data-testid="hc-rule-port" bind:value={r.port} onchange={() => void savePortsNow()} placeholder="8912" aria-label="直连端口" />
                <input class="ip-cell mono" data-testid="hc-rule-ip" bind:value={r.ipFilter} onchange={() => void savePortsNow()} placeholder="如 192.168" aria-label="限定 IP（可选）" />
                <div class="c"><button type="button" class="icon-btn sm danger" onclick={() => void removeRuleRow(i)} aria-label="删除该规则"><Icon name="trash" size={12} /></button></div>
              </div>
            {:else}
              <div class="svc-empty">还没有服务规则：点下方「+ 加一条服务」，填服务名、关键词和端口。</div>
            {/each}
          </div>
        </div>
        <div class="svc-foot-btns">
          <button type="button" class="btn btn-subtle btn-sm" data-testid="add-hc-rule-btn" onclick={() => void addRuleRow()}><Icon name="plus" size={11} /> 加一条服务</button>
          <div class="ch-inline-switch">
            <button
              type="button"
              class={["ch-pill", { on: app.envStack.routeId === "gateway" }]}
              onclick={() => void app.selectChannelQuick("gateway")}
            >走网关</button>
            <button
              type="button"
              class={["ch-pill", { on: app.envStack.routeId === "direct" }]}
              onclick={() => void app.selectChannelQuick("direct")}
            >直连服务</button>
            <button
              type="button"
              class={["ch-pill", { on: app.envStack.routeId === "sidecar" }]}
              onclick={() => void app.selectChannelQuick("sidecar")}
            >走边车</button>
          </div>
        </div>

        <!-- 当前环境实时拼地址预览 -->
        <div class="live-prev" data-testid="hc-live-preview">
          <div class="lp-head">当前环境（IP：<code class="mono">{modalEnvHost}</code>）拼出来的地址预览</div>
          <div class="lp-grid">
            <div class="lp-col">
              <span class="lp-lbl">走网关</span>
              <code class="mono">{gwPreview || "-"}</code>
            </div>
            <div class="lp-col">
              <span class="lp-lbl">直连各服务（按各自端口）</span>
              <div class="lp-svc-list">
                {#each directPreviewRows.slice(0, 5) as row, idx (idx)}
                  <code class={["mono", { "lp-na": !row.applicable }]} title={row.applicable ? row.url : `该规则限定了 IP ${row.ipFilter}，当前环境 IP 不满足，不会命中此端口`}>
                    {row.name}: {row.url}{!row.applicable ? `（限 ${row.ipFilter} 不适用）` : ""}
                  </code>
                {:else}
                  <span class="lp-none">填了服务端口后在这里预览</span>
                {/each}
              </div>
            </div>
            <div class="lp-col">
              <span class="lp-lbl">走边车</span>
              <code class="mono">{sidePreview || "-"}</code>
            </div>
          </div>
        </div>
      </div>
    </div>

    <!-- 高级折叠 1：差异覆盖 -->
    <details class="adv-block" bind:open={advOvOpen} data-testid="adv-overlays-block">
      <summary>高级：差异覆盖（几十台机器只差一个变量 / 节点 IP 时使用）{#if app.envStack.overlayIds.length > 0} · 当前已启用 {app.envStack.overlayIds.length} 个{/if}</summary>
      <div class="adv-body">
        <div class="ov-toolbar">
          <label class="chk-line"><input type="checkbox" bind:checked={multiOvMode} /> 允许多选叠加</label>
          <button type="button" class="btn btn-subtle btn-sm" onclick={() => void app.setOverlayIds([])}>清空已选差异</button>
          <button type="button" class="btn btn-subtle btn-sm" onclick={() => (showNewOv = !showNewOv)}>+ 新建差异覆盖</button>
          <button type="button" class="btn btn-subtle btn-sm" onclick={() => (showBatch = !showBatch)}>批量生成 SIT-1..N</button>
          <input class="input input-sm ov-filter-in" bind:value={ovQuery} placeholder="搜索差异名称/变量…" aria-label="搜索差异覆盖" />
        </div>
        {#if showNewOv}
          <div class="ov-inline-create">
            <input class="input input-sm" bind:value={newOvName} placeholder="名称（如 SIT-07）" aria-label="差异覆盖名称" />
            <label class="chk-line"><input type="checkbox" bind:checked={copyBaseVars} /> 复制当前环境变量</label>
            <button type="button" class="btn btn-primary btn-sm" onclick={() => void submitNewOverlay()}>创建并应用</button>
          </div>
        {/if}
        {#if showBatch}
          <div class="ov-inline-create batch">
            <input class="input input-sm" bind:value={batchTemplate} placeholder={'名称模板 SIT-{n}'} aria-label="批量名称模板" />
            <input class="input input-sm" style="width:60px" bind:value={batchStart} placeholder="起" aria-label="批量起始序号" />
            <input class="input input-sm" style="width:60px" bind:value={batchEnd} placeholder="止" aria-label="批量结束序号" />
            <Select value={batchFromId} options={[{ value: "", label: "空白覆盖层" }, ...app.environments.map((e) => ({ value: e.id, label: "克隆自：" + e.name }))]} onchange={(v) => (batchFromId = v)} width="170px" size="sm" searchable={false} ariaLabel="批量克隆来源" />
            <button type="button" class="btn btn-primary btn-sm" onclick={() => void runBatchGenerate()}>生成</button>
          </div>
        {/if}
        <div class="ov-grid">
          {#each filteredOverlays as env (env.id)}
            <div class={["ov-card", { on: app.envStack.overlayIds.includes(env.id) }]}>
              <div class="ov-card-top">
                <button type="button" class="ov-pick-btn" onclick={() => toggleOverlay(env.id)}>
                  <span class={["ov-dot", { on: app.envStack.overlayIds.includes(env.id) }]}></span>
                  <strong>{env.name}</strong>
                </button>
                <div class="ov-ops">
                  {#if app.envStack.overlayIds.includes(env.id)}
                    <button type="button" class="icon-btn sm" title="上移优先级" onclick={() => moveOverlay(env.id, -1)} aria-label="上移"><Icon name="chevronUp" size={11} /></button>
                    <button type="button" class="icon-btn sm" title="下移优先级" onclick={() => moveOverlay(env.id, 1)} aria-label="下移"><Icon name="chevronDown" size={11} /></button>
                  {/if}
                  <button type="button" class="icon-btn sm" title="编辑覆盖变量" onclick={() => startEditOv(env)} aria-label="编辑覆盖"><Icon name="edit" size={11} /></button>
                  <button type="button" class="icon-btn sm" title="克隆" onclick={() => void cloneOverlay(env)} aria-label="克隆覆盖"><Icon name="copy" size={11} /></button>
                  <button type="button" class="icon-btn sm danger" title="删除" onclick={() => void app.removeEnvironmentById(env.id)} aria-label="删除覆盖"><Icon name="trash" size={11} /></button>
                </div>
              </div>
              <p class="ov-diff mono" title={ovDiffSummary(env)}>{ovDiffSummary(env)}</p>
              {#if editingOvId === env.id}
                <div class="ov-editor">
                  <input class="input input-sm" bind:value={editOvName} aria-label="编辑覆盖名称" />
                  <KVEditor rows={editOvVars} allowSecret={true} onChange={() => {}} />
                  <div class="ov-ed-btns">
                    <button type="button" class="btn btn-primary btn-sm" onclick={() => void saveOvEdit()}>保存覆盖</button>
                    <button type="button" class="btn btn-ghost btn-sm" onclick={() => (editingOvId = null)}>取消</button>
                  </div>
                </div>
              {/if}
            </div>
          {:else}
            <p class="ec-empty">没有差异覆盖。多数场景只配上面的「环境 IP + 端口表」就够了，不需要用差异覆盖。</p>
          {/each}
        </div>
      </div>
    </details>

    <!-- 高级折叠 2：原始 KV 变量与自定义入口 -->
    <div bind:this={rawKvEl}>
      <details class="adv-block" bind:open={rawKvOpen} data-testid="adv-raw-kv-block">
        <summary>高级：环境原始变量（KV）、静态地址变量与自定义入口</summary>
        <div class="adv-body">
          <div class="kv-bar">
            <Select value={kvEnvId} options={kvEnvOptions} onchange={onPickKvEnv} width="220px" size="sm" searchable={true} ariaLabel="选择要编辑原始变量的环境" />
            {#if kvDirty}<span class="kv-dirty">有未保存修改</span>{/if}
            <button type="button" class="btn btn-primary btn-sm" data-testid="save-kv-btn" disabled={!kvDirty || kvSaving} onclick={() => void saveKvRows()}>{kvSaving ? "保存中…" : "保存这些变量"}</button>
          </div>
          <KVEditor rows={kvRows} allowSecret={true} showDescription={true} onChange={() => (kvDirty = true)} />

          <div class="static-vars-box">
            <div class="sv-title">旧版静态入口地址（关闭「IP+端口表」模式时使用，变量名 gatewayUrl / directUrl / sidecarUrl）</div>
            <div class="sv-grid">
              {#each [
                { key: "gatewayUrl" as const, label: "网关 gatewayUrl" },
                { key: "directUrl" as const, label: "直连 directUrl" },
                { key: "sidecarUrl" as const, label: "边车 sidecarUrl" },
              ] as item (item.key)}
                <label class="pt-field">
                  <span>{item.label}</span>
                  <input class="input input-sm mono" bind:value={staticVarDraft[item.key]} onchange={() => void saveStaticVar(item.key)} placeholder="http://…" />
                </label>
              {/each}
            </div>
            <label class="chk-line"><input type="checkbox" checked={app.envStack.hostCompose} onchange={(e) => void app.setEnvStack({ ...app.envStack, hostCompose: e.currentTarget.checked })} /> 使用「IP + 端口表」自动拼地址（推荐）</label>
          </div>

          <div class="cr-adv-box">
            <div class="sv-title">自定义入口（切换前置变量或指定固定地址）</div>
            {#each app.envStack.customRoutes as cr (cr.id)}
              <div class="cr-adv-row">
                <span>{cr.label}</span><code class="mono">{cr.varKey} = {cr.value}</code>
                <button type="button" class="icon-btn sm danger" aria-label="删除自定义路由" onclick={() => void app.setEnvStack({ ...app.envStack, customRoutes: app.envStack.customRoutes.filter((x) => x.id !== cr.id), routeId: app.envStack.routeId === cr.id ? "" : app.envStack.routeId })}><Icon name="close" size={11} /></button>
              </div>
            {/each}
            <div class="cr-adv-add">
              <input class="input input-sm" bind:value={crLabel} placeholder="名称（如 联调专线）" aria-label="自定义入口名称" />
              <input class="input input-sm mono" bind:value={crValue} placeholder="地址 http://10.0.0.8:9000" aria-label="自定义入口地址" />
              <button type="button" class="btn btn-subtle btn-sm" onclick={addCustomRoute}>添加</button>
            </div>
          </div>
        </div>
      </details>
    </div>
  </div>

  {#snippet footer()}
    <span class="foot-hint">改 IP、改端口、改匹配词都会自动保存并立即生效</span>
    <button type="button" class="btn btn-primary" data-testid="env-config-close-btn" onclick={() => (app.modal = null)}>完成</button>
  {/snippet}
</Modal>

<style>
  .ec-root {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .ec-idea-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 9px 12px;
    border-radius: 9px;
    background: var(--accent-soft);
    border: 1px solid var(--accent-border);
    flex-wrap: wrap;
  }
  .ec-idea-flow {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    color: var(--text);
    flex-wrap: wrap;
  }
  .idea-node {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-weight: 500;
  }
  .idea-node b {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--accent-contrast);
    font-size: 11px;
  }
  .ec-save-tip {
    font-size: 11px;
    color: var(--text-dim);
  }

  .ec-probe {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .probe-input-row {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 36px;
    padding: 0 11px;
    border-radius: 8px;
    border: 1px solid var(--border);
    background: var(--panel-inset);
    color: var(--text-faint);
  }
  .probe-input-row:focus-within {
    border-color: var(--accent-border);
    color: var(--accent-ink);
  }
  .probe-input {
    flex: 1;
    min-width: 0;
    border: none;
    outline: none;
    background: transparent;
    color: var(--text);
    font-size: 12.5px;
    height: 100%;
  }
  .probe-results {
    max-height: 176px;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--panel-inset);
    padding: 4px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .pr-res-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .pr-res-main {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border: none;
    background: transparent;
    color: var(--text);
    border-radius: 6px;
    cursor: pointer;
    text-align: left;
  }
  .pr-res-main:hover {
    background: var(--accent-soft);
  }
  .pr-res-env {
    font-size: 11px;
    font-weight: 600;
    color: var(--accent-2);
    flex-shrink: 0;
  }
  .pr-res-svc {
    font-size: 11.5px;
    color: var(--text-dim);
    flex-shrink: 0;
    max-width: 130px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pr-res-url {
    font-size: 12px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pr-res-empty {
    padding: 10px;
    font-size: 12px;
    color: var(--text-faint);
  }

  .ec-grid {
    display: grid;
    grid-template-columns: 350px minmax(0, 1fr);
    gap: 12px;
    align-items: start;
  }
  @media (max-width: 980px) {
    .ec-grid {
      grid-template-columns: 1fr;
    }
  }
  .ec-card {
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-1);
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 9px;
    transition: border-color 0.2s ease, box-shadow 0.2s ease;
  }
  .ec-card.flash {
    border-color: var(--accent);
    box-shadow: 0 0 0 3px var(--accent-soft);
  }
  .ec-card-h {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 13px;
  }
  .ec-card-h-sub {
    font-size: 11px;
    color: var(--text-faint);
    font-weight: 400;
  }
  .sp-link-btn {
    border: none;
    background: transparent;
    color: var(--accent-ink);
    font-size: 11.5px;
    cursor: pointer;
  }
  .sp-link-btn:hover {
    text-decoration: underline;
  }

  .ip-table-head,
  .ip-t-row {
    display: grid;
    grid-template-columns: 24px minmax(0, 1fr) minmax(0, 1.25fr) 28px;
    gap: 6px;
    align-items: center;
  }
  .ip-table-head {
    font-size: 11px;
    color: var(--text-faint);
    padding: 0 2px;
  }
  .ip-table-body {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 260px;
    overflow-y: auto;
  }
  .ip-t-row {
    padding: 3px 4px;
    border-radius: 7px;
    border: 1px solid transparent;
  }
  .ip-t-row.on {
    background: var(--accent-soft);
    border-color: var(--accent-border);
  }
  .ip-cell {
    width: 100%;
    min-width: 0;
    height: 29px;
    padding: 0 7px;
    border-radius: 6px;
    border: 1px solid transparent;
    background: var(--panel-inset);
    color: var(--text);
    font-size: 12px;
    outline: none;
    transition: border-color 0.12s ease;
  }
  .ip-cell:hover {
    border-color: var(--border);
  }
  .ip-cell:focus {
    border-color: var(--accent);
    background: var(--panel);
  }
  .c {
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .ip-add-form {
    display: grid;
    grid-template-columns: minmax(0, 0.95fr) minmax(0, 1.2fr) auto;
    gap: 5px;
    margin-top: 2px;
  }
  .ec-foot-note {
    margin: 0;
    font-size: 11px;
    color: var(--text-faint);
    line-height: 1.45;
  }
  .ec-empty {
    margin: 8px 0;
    font-size: 11.5px;
    color: var(--text-faint);
  }

  .port-top-grid {
    display: grid;
    grid-template-columns: 0.8fr 1.25fr 1fr;
    gap: 8px;
  }
  .pt-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11px;
    color: var(--text-dim);
  }
  .rules-hint {
    font-size: 11px;
    color: var(--text-faint);
    line-height: 1.5;
    background: var(--panel-inset);
    padding: 6px 8px;
    border-radius: 6px;
  }
  .svc-table {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .svc-head,
  .svc-row {
    display: grid;
    grid-template-columns: 1.05fr 1.45fr 0.6fr 0.95fr 28px;
    gap: 6px;
    align-items: center;
  }
  .svc-head {
    font-size: 11px;
    color: var(--text-faint);
  }
  .svc-body {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .svc-empty {
    font-size: 11.5px;
    color: var(--text-faint);
    padding: 8px 2px;
  }
  .svc-foot-btns {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .ch-inline-switch {
    display: inline-flex;
    gap: 4px;
  }
  .ch-pill {
    height: 25px;
    padding: 0 10px;
    border-radius: 999px;
    border: 1px solid var(--border);
    background: transparent;
    color: var(--text-dim);
    font-size: 11px;
    cursor: pointer;
  }
  .ch-pill.on {
    background: var(--accent-soft);
    border-color: var(--accent-border);
    color: var(--accent-ink);
    font-weight: 600;
  }

  .live-prev {
    border-radius: 8px;
    border: 1px solid var(--border);
    background: var(--panel-inset);
    padding: 8px 10px;
  }
  .lp-head {
    font-size: 11px;
    color: var(--text-dim);
    margin-bottom: 6px;
  }
  .lp-grid {
    display: grid;
    grid-template-columns: 1fr 1.6fr 1fr;
    gap: 8px;
  }
  .lp-col {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .lp-lbl {
    font-size: 10.5px;
    color: var(--text-faint);
  }
  .lp-col code {
    font-size: 11.5px;
    color: var(--text);
    word-break: break-all;
  }
  .lp-svc-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .lp-none {
    font-size: 11px;
    color: var(--text-faint);
  }
  .lp-na {
    color: var(--text-faint) !important;
    text-decoration: line-through;
  }

  .adv-block {
    border: 1px solid var(--border);
    border-radius: 9px;
    background: var(--surface-1);
  }
  .adv-block summary {
    padding: 9px 12px;
    font-size: 12px;
    color: var(--text-dim);
    cursor: pointer;
    user-select: none;
  }
  .adv-body {
    padding: 0 12px 12px;
    display: flex;
    flex-direction: column;
    gap: 9px;
  }
  .ov-toolbar,
  .ov-inline-create {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .ov-filter-in {
    margin-left: auto;
    width: 180px;
  }
  .chk-line {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11.5px;
    color: var(--text-dim);
    cursor: pointer;
  }
  .ov-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(270px, 1fr));
    gap: 8px;
  }
  .ov-card {
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--panel-inset);
    padding: 8px 10px;
  }
  .ov-card.on {
    border-color: var(--accent-border);
    background: var(--accent-soft);
  }
  .ov-card-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .ov-pick-btn {
    display: flex;
    align-items: center;
    gap: 7px;
    border: none;
    background: transparent;
    color: var(--text);
    cursor: pointer;
    font-size: 12px;
    padding: 0;
  }
  .ov-dot {
    width: 11px;
    height: 11px;
    border-radius: 50%;
    border: 1.5px solid var(--text-faint);
  }
  .ov-dot.on {
    border: 3px solid var(--accent);
  }
  .ov-ops {
    display: flex;
    align-items: center;
  }
  .ov-diff {
    margin: 6px 0 0;
    font-size: 11px;
    color: var(--text-dim);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ov-editor {
    margin-top: 8px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .ov-ed-btns {
    display: flex;
    gap: 6px;
    justify-content: flex-end;
  }
  .kv-bar {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .kv-dirty {
    font-size: 11.5px;
    color: var(--warn);
  }
  .static-vars-box,
  .cr-adv-box {
    padding-top: 9px;
    border-top: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .sv-title {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-dim);
  }
  .sv-grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px;
  }
  .cr-adv-row {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 12px;
  }
  .cr-adv-row code {
    flex: 1;
    color: var(--text-dim);
  }
  .cr-adv-add {
    display: flex;
    gap: 6px;
  }
  .cr-adv-add .input {
    flex: 1;
    min-width: 0;
  }
  .foot-hint {
    margin-right: auto;
    font-size: 11.5px;
    color: var(--text-faint);
  }
  .mono {
    font-family: var(--font-mono, ui-monospace, SFMono-Regular, Consolas, monospace);
  }
</style>
