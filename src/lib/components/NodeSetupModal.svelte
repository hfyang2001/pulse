<script lang="ts">
  import { untrack } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { app } from "../store.svelte";
  import { copyText } from "../format";
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";

  const OFFICIAL_URL = "https://nodejs.org/zh-cn/download";

  let pathInput = $state(untrack(() => app.nodeStatus?.configuredPath || ""));
  let saving = $state(false);

  const st = $derived(app.nodeStatus);
  const isCustom = $derived(!!(pathInput.trim() || st?.configuredPath));

  async function browseNode() {
    try {
      const filters = /Windows/i.test(navigator.userAgent)
        ? [{ name: "Node.js 可执行文件 (node.exe)", extensions: ["exe"] }]
        : undefined;
      const res = await open({
        multiple: false,
        directory: false,
        title: "选择本机 node.exe 可执行文件",
        ...(filters ? { filters } : {}),
      });
      const picked = typeof res === "string" ? res : Array.isArray(res) ? res[0] : "";
      if (picked) pathInput = picked;
    } catch (e) {
      app.toast("打开文件选择框失败", "err");
    }
  }

  async function applyPath(value: string) {
    if (saving) return;
    saving = true;
    try {
      await app.saveNodeExecutablePath(value);
      pathInput = app.nodeStatus?.configuredPath ?? value.trim();
    } finally {
      saving = false;
    }
  }

  async function copyOfficialUrl() {
    await copyText(OFFICIAL_URL);
    app.toast("已复制 Node.js 官网下载地址，可粘贴到浏览器或发给有网的同事代下", "ok");
  }

  function sourceLabel(s: string): string {
    if (s === "custom") return "已指定路径";
    if (s === "env") return "PULSE_NODE_PATH 环境变量";
    return "系统 PATH";
  }
</script>

<Modal title="脚本环境：Node.js 配置与安装引导" width={660} onclose={() => { app.nodeGuideOpen = false; void app.refreshNodeStatus(true); }}>
  <div class="ng-body">
    <div class={["ng-status", st?.available ? "ok" : "warn"]} data-testid="node-guide-status">
      <span class="ng-st-icon"><Icon name={st?.available ? "check" : "info"} size={15} /></span>
      <div class="ng-st-main">
        <div class="ng-st-title">
          {#if st?.available}
            已检测到 Node.js <strong class="mono">{st.version}</strong>
          {:else if st}
            未检测到可用的 Node.js
          {:else}
            正在检测 Node.js…
          {/if}
        </div>
        {#if st}
          <div class="ng-st-sub">
            来源：{sourceLabel(st.source)} · 路径：<span class="mono">{st.resolved || "-"}</span>
          </div>
        {/if}
      </div>
      <button type="button" class="btn btn-ghost btn-sm" onclick={() => app.refreshNodeStatus(true)} disabled={saving}>
        重新检测
      </button>
    </div>

    <div class="ng-note">
      <Icon name="info" size={13} />
      <span><strong>只有「前置脚本、后置脚本、公共脚本库」需要 Node.js</strong>。普通接口调试、环境/IP 切换、断言校验、数据模型、自测报告均不需要 Node.js，未安装也可正常用。</span>
    </div>

    <div class="ng-guide">
      <h4>方式一：内网推荐 —— 绿色版免安装（无需管理员权限、立即生效）</h4>
      <ol>
        <li>在能上网的电脑打开 Node.js 官网，下载 <strong>Windows x64 的 ZIP 免安装版</strong>（解压即可用，不用运行安装程序）。</li>
        <li>把解压目录拷到内网电脑（例如 <code class="mono">D:\tools\node\</code>），在下方指定里面的 <code class="mono">node.exe</code> 即可使用。</li>
      </ol>
      <h4>方式二：在线安装 LTS 正式版（自动加入系统 PATH）</h4>
      <ol>
        <li>下载 Windows x64 <code class="mono">.msi</code> 安装包，一路「下一步」（保持勾选 Add to PATH）。</li>
        <li>安装完成后点右上角「重新检测」；若 PATH 刚写入未刷新进程环境，重启一次 Pulse 即可。</li>
      </ol>
      <div class="ng-url-row">
        <code class="mono ng-url">{OFFICIAL_URL}</code>
        <button type="button" class="btn btn-subtle btn-sm" data-testid="copy-node-url-btn" onclick={copyOfficialUrl}>
          <Icon name="copy" size={12} /> 复制下载地址
        </button>
      </div>
      <p class="ng-tip">提示：Pulse 脚本沙箱内置了 <code>pm.*</code> API 与 Node 原生 <code>crypto</code> 模块，不需要联网 <code>npm install</code> 第三方包。</p>
    </div>

    <div class="ng-pick">
      <label class="ng-label" for="ng-node-path">指定 node.exe 路径（设置一次永久生效，保存后立即对脚本生效）</label>
      <div class="ng-in-row">
        <input
          id="ng-node-path"
          class="input input-sm mono"
          data-testid="node-path-input"
          bind:value={pathInput}
          placeholder={st?.available ? st.resolved : "如 D:\\tools\\node\\node.exe"}
          spellcheck="false"
          onkeydown={(e) => { if (e.key === "Enter") { e.preventDefault(); void applyPath(pathInput); } }}
        />
        <button type="button" class="btn btn-subtle btn-sm" onclick={browseNode} disabled={saving}>选择 node.exe…</button>
        <button
          type="button"
          class="btn btn-primary btn-sm"
          data-testid="save-node-path-btn"
          onclick={() => applyPath(pathInput)}
          disabled={saving}
        >
          {saving ? "检测中…" : "保存并应用"}
        </button>
      </div>
      {#if isCustom}
        <div class="ng-clear-row">
          <span class="ng-muted">当前使用了自定义路径。</span>
          <button type="button" class="btn btn-ghost btn-sm" onclick={() => { pathInput = ""; void applyPath(""); }} disabled={saving}>
            清除自定义路径（恢复自动查找）
          </button>
        </div>
      {/if}
    </div>
  </div>

  {#snippet footer()}
    <button type="button" class="btn btn-subtle" onclick={() => { app.nodeGuideOpen = false; void app.refreshNodeStatus(true); }}>完成</button>
  {/snippet}
</Modal>

<style>
  .ng-body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    font-size: 12.5px;
    color: var(--text);
  }
  .ng-status {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
  }
  .ng-status.ok {
    background: rgba(34, 197, 94, 0.08);
    border-color: rgba(34, 197, 94, 0.3);
  }
  .ng-status.warn {
    background: rgba(245, 158, 11, 0.08);
    border-color: rgba(245, 158, 11, 0.32);
  }
  .ng-st-icon {
    display: flex;
    align-items: center;
  }
  .ng-status.ok .ng-st-icon {
    color: var(--success, #16a34a);
  }
  .ng-status.warn .ng-st-icon {
    color: #d97706;
  }
  .ng-st-main {
    flex: 1;
    min-width: 0;
  }
  .ng-st-title {
    font-weight: 600;
    font-size: 13px;
  }
  .ng-st-sub {
    font-size: 11.5px;
    color: var(--text-muted);
    margin-top: 2px;
    word-break: break-all;
  }
  .ng-note {
    display: flex;
    align-items: flex-start;
    gap: 7px;
    padding: 8px 10px;
    border-radius: var(--r-sm);
    background: var(--panel-inset);
    line-height: 1.55;
    color: var(--text-muted);
  }
  .ng-guide h4 {
    margin: 8px 0 4px;
    font-size: 12.5px;
  }
  .ng-guide h4:first-child {
    margin-top: 0;
  }
  .ng-guide ol {
    margin: 0;
    padding-left: 20px;
    line-height: 1.65;
    color: var(--text-muted);
  }
  .ng-url-row {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 8px;
  }
  .ng-url {
    flex: 1;
    padding: 5px 8px;
    background: var(--panel-inset);
    border-radius: var(--r-sm);
    font-size: 12px;
  }
  .ng-tip {
    margin: 8px 0 0;
    font-size: 11.5px;
    color: var(--text-faint, var(--text-muted));
  }
  .ng-label {
    display: block;
    font-weight: 600;
    margin-bottom: 6px;
  }
  .ng-in-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .ng-in-row input {
    flex: 1;
    min-width: 0;
  }
  .ng-clear-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-top: 6px;
  }
  .ng-muted {
    color: var(--text-muted);
    font-size: 11.5px;
  }
</style>
