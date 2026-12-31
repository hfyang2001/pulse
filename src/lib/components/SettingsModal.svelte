<script lang="ts">
  import { save } from "@tauri-apps/plugin-dialog";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import { fmtBytes } from "../format";
  import type { DataInfo, ExtSettings } from "../types";
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";
  import Select, { type SelectOption } from "./Select.svelte";

  type STab = "request" | "network" | "data" | "perf";

  interface Props {
    /** 作为「设置」模块页内联渲染。 */
    inline?: boolean;
  }
  let { inline = false }: Props = $props();

  function close() {
    if (inline) app.setModule("api");
    else app.modal = null;
  }

  let tab = $state<STab>("request");

  // ---------- 请求设置（保持原有交互与校验） ----------
  let timeout = $state<string | number>(app.settings.requestTimeoutMs);
  let follow = $state(app.settings.followRedirects);
  let ssl = $state(app.settings.sslVerify);
  let busy = $state(false);

  const parsed = $derived.by(() => {
    const raw = String(timeout ?? "").trim();
    if (raw === "") return NaN;
    const n = Number(raw);
    if (!Number.isFinite(n) || n < 0 || n > 600000) return NaN;
    return Math.round(n);
  });

  async function submit(e?: Event) {
    e?.preventDefault();
    if (busy || !Number.isFinite(parsed)) return;
    busy = true;
    await app.saveSettings({ requestTimeoutMs: parsed, followRedirects: follow, sslVerify: ssl });
    busy = false;
  }

  // ---------- 网络与代理 / 数据与备份（app.extSettings 本地副本） ----------
  let proxyMode = $state(app.extSettings.proxyMode || "system");
  let proxyUrl = $state(app.extSettings.proxyUrl ?? "");
  let proxyBypass = $state(app.extSettings.proxyBypass ?? "");
  let connectTimeout = $state<string | number>(app.extSettings.connectTimeoutMs ?? 10000);
  let caCertPath = $state(app.extSettings.caCertPath ?? "");
  let clientCertPath = $state(app.extSettings.clientCertPath ?? "");
  let clientCertPassword = $state(app.extSettings.clientCertPassword ?? "");
  let autoBackup = $state(app.extSettings.autoBackup !== false);
  let historyLimit = $state<string | number>(app.extSettings.historyLimit ?? 2000);

  let netBusy = $state(false);
  let dataBusy = $state(false);

  // ---------- 内存与后台优化 ----------
  let bgLowMem = $state(true);
  let memLoaded = $state(false);
  let bgLowBusy = $state(false);
  let releaseBusy = $state(false);
  let releaseDone = $state(false);

  async function loadBgLowMem() {
    if (memLoaded) return;
    try {
      bgLowMem = await api.getBackgroundLowMemory();
      memLoaded = true;
    } catch {
      // 保持默认开启
    }
  }

  async function toggleBgLowMem(next: boolean) {
    if (bgLowBusy) return;
    bgLowBusy = true;
    try {
      bgLowMem = await api.setBackgroundLowMemory(next);
      app.toast(next ? "已开启后台自动压缩内存（切走 10 秒后生效）" : "已关闭后台自动压缩内存", "ok");
    } catch (e) {
      app.toast("保存失败：" + errorText(e), "err");
    } finally {
      bgLowBusy = false;
    }
  }

  async function releaseMemNow() {
    if (releaseBusy) return;
    releaseBusy = true;
    releaseDone = false;
    try {
      await api.releaseUiMemory();
      releaseDone = true;
      app.toast("已触发 WebView2 内存回收（页面、Tab 与未保存草稿均未丢失）", "ok");
    } catch (e) {
      app.toast("释放内存失败：" + errorText(e), "err");
    } finally {
      releaseBusy = false;
    }
  }

  const PROXY_OPTIONS: SelectOption[] = [
    { value: "system", label: "跟随系统代理", icon: "monitor", hint: "使用系统代理设置" },
    { value: "none", label: "不使用代理", icon: "globe", hint: "始终直连" },
    { value: "custom", label: "自定义代理", icon: "sliders", hint: "手动填写地址" },
  ];

  const connectParsed = $derived.by(() => {
    const raw = String(connectTimeout ?? "").trim();
    if (raw === "") return NaN;
    const n = Number(raw);
    if (!Number.isFinite(n) || n < 0 || n > 600000) return NaN;
    return Math.round(n);
  });

  const historyParsed = $derived.by(() => {
    const raw = String(historyLimit ?? "").trim();
    if (raw === "") return NaN;
    const n = Number(raw);
    if (!Number.isFinite(n) || n < 50 || n > 100000) return NaN;
    return Math.round(n);
  });

  function applyExtToLocal() {
    const s = app.extSettings;
    proxyMode = s.proxyMode || "system";
    proxyUrl = s.proxyUrl ?? "";
    proxyBypass = s.proxyBypass ?? "";
    connectTimeout = s.connectTimeoutMs ?? 10000;
    caCertPath = s.caCertPath ?? "";
    clientCertPath = s.clientCertPath ?? "";
    clientCertPassword = s.clientCertPassword ?? "";
    autoBackup = s.autoBackup !== false;
    historyLimit = s.historyLimit ?? 2000;
  }

  function buildExt(forNetwork: boolean): ExtSettings | null {
    if (forNetwork && !Number.isFinite(connectParsed)) return null;
    if (!forNetwork && !Number.isFinite(historyParsed)) return null;
    return {
      proxyMode,
      proxyUrl: proxyUrl.trim(),
      proxyBypass: proxyBypass.trim(),
      connectTimeoutMs: Number.isFinite(connectParsed) ? connectParsed : app.extSettings.connectTimeoutMs,
      caCertPath: caCertPath.trim(),
      clientCertPath: clientCertPath.trim(),
      clientCertPassword,
      autoBackup,
      historyLimit: Number.isFinite(historyParsed) ? historyParsed : app.extSettings.historyLimit,
    };
  }

  async function saveNetwork() {
    if (netBusy) return;
    const next = buildExt(true);
    if (!next) return;
    netBusy = true;
    const ok = await app.saveExtSettings(next);
    netBusy = false;
    if (ok) applyExtToLocal();
  }

  async function saveDataSettings() {
    if (dataBusy) return;
    const next = buildExt(false);
    if (!next) return;
    dataBusy = true;
    const ok = await app.saveExtSettings(next);
    dataBusy = false;
    if (ok) applyExtToLocal();
  }

  // ---------- 数据目录信息 / 备份 ----------
  let dataInfo = $state<DataInfo | null>(null);
  let infoError = $state<string | null>(null);
  let infoLoading = $state(false);
  let infoTried = $state(false);
  let backupBusy = $state(false);

  async function loadInfo() {
    if (infoLoading) return;
    infoTried = true;
    infoLoading = true;
    infoError = null;
    try {
      dataInfo = await api.getDataInfo();
    } catch (e) {
      dataInfo = null;
      infoError = errorText(e);
    } finally {
      infoLoading = false;
    }
  }

  $effect(() => {
    if (tab === "data" && !infoTried) void loadInfo();
  });

  async function backupNow() {
    if (backupBusy) return;
    try {
      const picked = await save({
        defaultPath: "pulse-backup.db",
        filters: [{ name: "SQLite 数据库", extensions: ["db"] }],
      });
      if (!picked) return;
      backupBusy = true;
      const out = await api.backupDatabase(picked);
      app.toast(`数据库已备份到 ${out}`, "ok");
      backupBusy = false;
      infoTried = false;
      void loadInfo();
    } catch (e) {
      backupBusy = false;
      app.toast("备份数据库失败：" + errorText(e), "err");
    }
  }
</script>

<Modal title="设置中心" width={600} onclose={close} {inline}>
  <div class="tabs" role="tablist">
    <button class={["tab", { active: tab === "request" }]} role="tab" aria-selected={tab === "request"} onclick={() => (tab = "request")}>
      <Icon name="zap" size={14} /> 请求
    </button>
    <button class={["tab", { active: tab === "network" }]} role="tab" aria-selected={tab === "network"} onclick={() => (tab = "network")}>
      <Icon name="globe" size={14} /> 网络与代理
    </button>
    <button class={["tab", { active: tab === "data" }]} role="tab" aria-selected={tab === "data"} onclick={() => (tab = "data")}>
      <Icon name="database" size={14} /> 数据与备份
    </button>
    <button
      class={["tab", { active: tab === "perf" }]}
      role="tab"
      aria-selected={tab === "perf"}
      data-testid="settings-tab-memory"
      onclick={() => { tab = "perf"; void loadBgLowMem(); }}
    >
      <Icon name="layers" size={14} /> 内存
    </button>
  </div>

  {#if tab === "request"}
    <form class="form" onsubmit={submit}>
      <div class="note-card">
        <Icon name="info" size={14} />
        <span>这里是所有请求的默认设置。单个接口可在「请求 → 设置」页签中覆盖（超时 / 重定向 / SSL）。</span>
      </div>

      <div class="group">
        <div class="section-title"><Icon name="timer" size={13} /> 请求超时</div>
        <div class="field">
          <label class="lbl" for="gs-timeout">默认超时（毫秒）</label>
          <div class="control-row">
            <input
              id="gs-timeout"
              class={["input mono narrow", { invalid: !Number.isFinite(parsed) }]}
              type="number"
              min="0"
              max="600000"
              step="1000"
              bind:value={timeout}
              spellcheck="false"
              aria-invalid={!Number.isFinite(parsed)}
            />
            <span class="unit">ms</span>
          </div>
          <p class="hint">范围 0–600000；0 表示不限制超时。默认 30000 ms（30 秒）。</p>
        </div>
      </div>

      <div class="group">
        <div class="section-title"><Icon name="refresh" size={13} /> 重定向与证书</div>
        <label class="check">
          <input type="checkbox" bind:checked={follow} />
          <span><b>跟随重定向</b><em>自动跟随 3xx 跳转（最多 10 次），关闭后返回首个响应</em></span>
        </label>
        <label class="check">
          <input type="checkbox" bind:checked={ssl} />
          <span><b>校验 SSL 证书</b><em>关闭后接受自签名 / 过期证书（仅建议在本地调试时关闭）</em></span>
        </label>
      </div>

      {#if !Number.isFinite(parsed)}
        <div class="err" role="alert"><Icon name="warning" size={14} /> <span>请输入 0–600000 之间的整数毫秒数</span></div>
      {/if}
    </form>
  {:else if tab === "network"}
    <form class="form" onsubmit={(e) => { e.preventDefault(); void saveNetwork(); }}>
      <div class="note-card">
        <Icon name="info" size={14} />
        <span>代理与证书设置对所有新请求生效；保存后写入本地 settings 表。代理仅支持 HTTP/HTTPS 代理。</span>
      </div>

      <div class="group">
        <div class="section-title"><Icon name="route" size={13} /> 代理设置</div>
        <div class="field">
          <label class="lbl" for="gs-proxy-mode">代理模式</label>
          <Select
            value={proxyMode}
            options={PROXY_OPTIONS}
            onchange={(v) => (proxyMode = v)}
            width="100%"
            ariaLabel="代理模式"
            id="gs-proxy-mode"
          />
        </div>

        {#if proxyMode === "custom"}
          <div class="field">
            <label class="lbl" for="gs-proxy-url">代理地址</label>
            <input
              id="gs-proxy-url"
              class="input mono"
              bind:value={proxyUrl}
              placeholder="http://127.0.0.1:7890"
              spellcheck="false"
              autocomplete="off"
            />
            <p class="hint">支持 <code>http://user:pass@host:port</code> 形式的认证代理。</p>
          </div>

          <div class="field">
            <label class="lbl" for="gs-proxy-bypass">绕过主机</label>
            <input
              id="gs-proxy-bypass"
              class="input mono"
              bind:value={proxyBypass}
              placeholder="localhost,127.0.0.1,.internal"
              spellcheck="false"
              autocomplete="off"
            />
            <p class="hint">逗号分隔的主机名 / 后缀，匹配的请求不走代理。</p>
          </div>
        {/if}

        <div class="field">
          <label class="lbl" for="gs-connect-timeout">连接超时（毫秒）</label>
          <div class="control-row">
            <input
              id="gs-connect-timeout"
              class={["input mono narrow", { invalid: !Number.isFinite(connectParsed) }]}
              type="number"
              min="0"
              max="600000"
              step="1000"
              bind:value={connectTimeout}
              spellcheck="false"
              aria-invalid={!Number.isFinite(connectParsed)}
            />
            <span class="unit">ms</span>
          </div>
          <p class="hint">范围 0–600000；0 表示不限制。默认 10000 ms（10 秒）。</p>
        </div>
      </div>

      <div class="group">
        <div class="section-title"><Icon name="shield" size={13} /> 证书设置</div>
        <div class="field">
          <label class="lbl" for="gs-ca-path">自定义 CA 证书路径（PEM）</label>
          <input
            id="gs-ca-path"
            class="input mono"
            bind:value={caCertPath}
            placeholder="C:\certs\ca.pem（留空使用系统根证书）"
            spellcheck="false"
            autocomplete="off"
          />
        </div>

        <div class="field">
          <label class="lbl" for="gs-client-cert">客户端证书路径（PKCS#12 .p12 / .pfx）</label>
          <input
            id="gs-client-cert"
            class="input mono"
            bind:value={clientCertPath}
            placeholder="C:\certs\client.p12"
            spellcheck="false"
            autocomplete="off"
          />
        </div>

        <div class="field">
          <label class="lbl" for="gs-client-pass">客户端证书密码</label>
          <input
            id="gs-client-pass"
            class="input"
            type="password"
            bind:value={clientCertPassword}
            placeholder="PKCS#12 密码（可选）"
            autocomplete="off"
          />
        </div>
      </div>

      {#if !Number.isFinite(connectParsed)}
        <div class="err" role="alert"><Icon name="warning" size={14} /> <span>请输入 0–600000 之间的整数毫秒数</span></div>
      {/if}
    </form>
  {:else if tab === "data"}
    <form class="form" onsubmit={(e) => { e.preventDefault(); void saveDataSettings(); }}>
      <div class="note-card">
        <Icon name="info" size={14} />
        <span>数据设置写入本地 settings 表；当前版本仅支持手动 / 自动备份数据库，暂不提供数据目录迁移与从备份恢复。</span>
      </div>

      <div class="group">
        <div class="section-title"><Icon name="save" size={13} /> 备份与历史</div>
        <label class="check">
          <input type="checkbox" bind:checked={autoBackup} />
          <span><b>自动备份</b><em>应用启动时自动备份本地数据库（pulse.db）</em></span>
        </label>
        <div class="field">
          <label class="lbl" for="gs-history-limit">历史记录保留条数</label>
          <div class="control-row">
            <input
              id="gs-history-limit"
              class={["input mono narrow", { invalid: !Number.isFinite(historyParsed) }]}
              type="number"
              min="50"
              max="100000"
              step="50"
              bind:value={historyLimit}
              spellcheck="false"
              aria-invalid={!Number.isFinite(historyParsed)}
            />
            <span class="unit">条</span>
          </div>
          <p class="hint">范围 50–100000；超出条数的历史请求会被自动清理。默认 2000 条。</p>
        </div>
        {#if !Number.isFinite(historyParsed)}
          <div class="err" role="alert"><Icon name="warning" size={14} /> <span>请输入 50–100000 之间的整数条数</span></div>
        {/if}
      </div>

      <div class="group">
        <div class="section-head">
          <div class="section-title"><Icon name="database" size={13} /> 数据目录与备份</div>
          <span style="flex: 1"></span>
          <button type="button" class="btn btn-ghost btn-sm" onclick={() => loadInfo()} disabled={infoLoading}>
            <Icon name="refresh" size={13} /> {infoLoading ? "读取中…" : "刷新"}
          </button>
        </div>
        {#if dataInfo}
          <div class="info-card">
            <div class="info-row">
              <span class="info-k">数据库</span>
              <span class="info-v mono selectable">{dataInfo.dbPath} · {fmtBytes(dataInfo.dbSize)}</span>
            </div>
            <div class="info-row">
              <span class="info-k">Blob 存储</span>
              <span class="info-v"><span class="num">{dataInfo.blobCount}</span> 个文件 · <span class="num">{fmtBytes(dataInfo.blobSize)}</span></span>
            </div>
            <div class="info-row">
              <span class="info-k">数据目录</span>
              <span class="info-v mono selectable">{dataInfo.dataDir}</span>
            </div>
            <div class="info-row">
              <span class="info-k">自动备份</span>
              <span class="info-v">{dataInfo.backupExists ? "已存在备份文件" : "尚无备份文件"}</span>
            </div>
          </div>
        {:else if infoError}
          <div class="err" role="alert"><Icon name="warning" size={14} /> <span>读取数据信息失败：{infoError}</span></div>
        {:else}
          <p class="hint">{infoLoading ? "正在读取数据目录信息…" : "切换到本页签后自动读取数据目录信息。"}</p>
        {/if}

        <div class="backup-row">
          <button type="button" class="btn" onclick={backupNow} disabled={backupBusy}>
            <Icon name="save" size={13} /> {backupBusy ? "备份中…" : "立即备份数据库…"}
          </button>
          <span class="hint">选择保存位置后将当前数据库完整备份为一个 .db 文件。</span>
        </div>
      </div>
    </form>
  {/if}

  {#if tab === "perf"}
    <div class="form">
      <div class="note-card">
        <Icon name="info" size={14} />
        <span>底层使用微软 WebView2 官方低内存接口（MemoryUsageTargetLevel）让内核主动回收缓存并执行 GC，<strong>不刷新页面、不关闭 Tab、不丢未保存草稿</strong>，也不影响后端 Mock 与定时任务。</span>
      </div>

      <div class="group" data-testid="memory-settings-group">
        <div class="section-title"><Icon name="layers" size={13} /> 后台自动压缩内存</div>
        <label class="toggle-row">
          <input
            type="checkbox"
            checked={bgLowMem}
            disabled={bgLowBusy}
            data-testid="bg-low-memory-toggle"
            onchange={(e) => void toggleBgLowMem(e.currentTarget.checked)}
          />
          <span>切到后台或最小化时自动压缩内存（默认开启）</span>
        </label>
        <p class="hint">窗口切走约 10 秒（最小化约 3 秒）后，自动让 WebView2 进入低内存目标模式；重新点击窗口时立即恢复流畅标准模式。适合一边用 IDE 写代码、一边把 Pulse 留在后台联调的场景。</p>
      </div>

      <div class="group">
        <div class="section-title"><Icon name="refresh" size={13} /> 立即回收一次缓存</div>
        <div class="backup-row">
          <button type="button" class="btn btn-primary btn-sm" data-testid="release-ui-memory-btn" onclick={releaseMemNow} disabled={releaseBusy}>
            {releaseBusy ? "正在回收…" : "立即释放界面内存"}
          </button>
          {#if releaseDone}<span class="hint">已触发一轮缓存与垃圾回收</span>{/if}
        </div>
        <p class="hint">刚批量跑完大报文接口或长时间挂着后点一下，可让 Chromium 立即清理积累的内部缓存，不用重启软件。</p>
      </div>

      <p class="hint">提示：Pulse 前端自身的 JS 堆约 35MB，大头主要是 WebView2 内核自身的缓存与图形缓冲；正式打包（Release）的 Rust 原生部分内存与 CPU 也会低于开发调试包。</p>
    </div>
  {/if}

  {#snippet footer()}
    <button class="btn btn-ghost" onclick={close}>{tab === "request" ? "取消" : "关闭"}</button>
    {#if tab === "request"}
      <button class="btn btn-primary" onclick={() => submit()} disabled={!Number.isFinite(parsed) || busy}>
        {busy ? "保存中…" : "保存设置"}
      </button>
    {:else if tab === "network"}
      <button class="btn btn-primary" onclick={saveNetwork} disabled={netBusy || !Number.isFinite(connectParsed)}>
        {netBusy ? "保存中…" : "保存网络设置"}
      </button>
    {:else if tab === "data"}
      <button class="btn btn-primary" onclick={saveDataSettings} disabled={dataBusy || !Number.isFinite(historyParsed)}>
        {dataBusy ? "保存中…" : "保存数据设置"}
      </button>
    {/if}
  {/snippet}
</Modal>

<style>
  .tabs {
    display: flex;
    align-items: center;
    gap: 2px;
    margin-bottom: var(--sp-7);
    border-bottom: 1px solid var(--border);
  }
  .tab {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 34px;
    padding: 0 12px;
    border: none;
    border-radius: var(--r-md) var(--r-md) 0 0;
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    cursor: pointer;
    transition: color var(--dur-1) var(--ease), background var(--dur-1) var(--ease);
  }
  .tab::after {
    content: "";
    position: absolute;
    left: 10px;
    right: 10px;
    bottom: -1px;
    height: 2px;
    border-radius: 2px;
    background: var(--grad-line);
    box-shadow: none;
    opacity: 0;
    transform: scaleX(0.4);
    transition: opacity var(--dur-2) var(--ease), transform var(--dur-3) var(--ease-spring);
  }
  .tab:hover {
    background: var(--hover);
    color: var(--text);
  }
  .tab.active {
    color: var(--ink-1);
  }
  .tab.active::after {
    opacity: 1;
    transform: scaleX(1);
  }
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--sp-7);
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
  }
  .group > .section-title {
    padding-bottom: var(--sp-3);
    border-bottom: 1px solid var(--divider);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .lbl {
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .control-row {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
  }
  .control-row .narrow {
    width: 170px;
  }
  .unit {
    font-size: var(--text-sm);
    font-family: var(--mono);
    color: var(--text-faint);
  }
  .hint {
    margin: 0;
  }
  code {
    font-family: var(--mono);
    font-size: var(--text-xs);
    padding: 1px 5px;
    border-radius: var(--r-xs);
    background: rgba(var(--tint), 0.07);
    color: var(--accent-ink);
  }
  .note-card {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-4);
    padding: var(--sp-5) var(--sp-6);
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
    font-size: var(--text-sm);
    line-height: var(--lh-loose);
    color: var(--text-dim);
  }
  .note-card > :global(svg) {
    flex-shrink: 0;
    margin-top: 2px;
    color: var(--accent-ink);
  }
  .check {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-5);
    padding: 9px 12px;
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
    cursor: pointer;
    transition: border-color var(--dur-1) var(--ease), background var(--dur-1) var(--ease);
  }
  .check:hover {
    background: var(--surface-2);
    border-color: var(--border-strong);
  }
  .check input {
    margin-top: 2px;
  }
  .check span {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .check b {
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
    color: var(--text);
  }
  .check em {
    font-style: normal;
    font-size: var(--text-xs);
    line-height: var(--lh-base);
    color: var(--text-faint);
  }
  .err {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    padding: 8px 10px;
    border-radius: var(--r-md);
    border: 1px solid rgba(251, 113, 133, 0.28);
    background: rgba(251, 113, 133, 0.09);
    color: var(--danger);
    font-size: var(--text-xs);
    line-height: var(--lh-base);
    word-break: break-word;
  }
  .err > :global(svg) {
    flex-shrink: 0;
    margin-top: 1px;
  }
  .section-head {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    padding-bottom: var(--sp-3);
    border-bottom: 1px solid var(--divider);
  }
  .info-card {
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
    overflow: hidden;
  }
  .info-row {
    display: grid;
    grid-template-columns: 82px minmax(0, 1fr);
    gap: var(--sp-5);
    align-items: baseline;
    padding: 7px 12px;
    border-bottom: 1px solid var(--divider);
    font-size: var(--text-xs);
    line-height: var(--lh-base);
  }
  .info-row:last-child {
    border-bottom: none;
  }
  .info-k {
    color: var(--text-faint);
  }
  .info-v {
    color: var(--text-dim);
    word-break: break-all;
  }
  .backup-row {
    display: flex;
    align-items: center;
    gap: var(--sp-5);
    flex-wrap: wrap;
  }
  .backup-row .hint {
    flex: 1 1 220px;
    min-width: 0;
  }
  .toggle-row {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--text-sm);
    color: var(--text);
    cursor: pointer;
    padding: 4px 0;
  }
  .toggle-row input {
    accent-color: var(--accent, #4f46e5);
    width: 14px;
    height: 14px;
  }
</style>
