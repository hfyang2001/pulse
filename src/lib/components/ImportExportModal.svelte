<script lang="ts">
  import { save } from "@tauri-apps/plugin-dialog";
  import { app } from "../store.svelte";
  import { errorText } from "../api";
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";
  import Select, { type SelectOption } from "./Select.svelte";

  type IETab = "import" | "export" | "pulse";

  interface ImportFormat {
    value: string;
    label: string;
    icon: string;
    hint: string;
    placeholder: string;
  }

  interface ExportFormat {
    value: string;
    label: string;
    icon: string;
    ext: string;
    filter: string;
  }

  const IMPORT_FORMATS: ImportFormat[] = [
    {
      value: "curl",
      label: "cURL（粘贴命令）",
      icon: "terminal",
      hint: "解析为快捷请求",
      placeholder: "curl 'https://api.example.com/users?page=1' \\\n  -H 'Accept: application/json' \\\n  -H 'Authorization: Bearer {{token}}'",
    },
    {
      value: "postman",
      label: "Postman Collection v2.1",
      icon: "box",
      hint: "Collection JSON",
      placeholder: "粘贴 Postman Collection v2.1 导出的 JSON（含 info.schema 与 item 列表）…",
    },
    {
      value: "openapi",
      label: "OpenAPI 2.0 / 3.0（Swagger）",
      icon: "doc",
      hint: "JSON / YAML",
      placeholder: "粘贴 OpenAPI / Swagger 2.0 / 3.0 的 JSON 或 YAML…",
    },
    { value: "apifox", label: "Apifox（OpenAPI 导出）", icon: "bolt", hint: "OpenAPI JSON", placeholder: "粘贴 Apifox 导出的 OpenAPI JSON…" },
    { value: "yapi", label: "YApi JSON", icon: "layers", hint: "YApi 导出", placeholder: "粘贴 YApi 导出的 JSON…" },
  ];

  const EXPORT_FORMATS: ExportFormat[] = [
    { value: "openapi", label: "OpenAPI 3.0（JSON）", icon: "braces", ext: "json", filter: "OpenAPI JSON" },
    { value: "openapi-yaml", label: "OpenAPI 3.1（YAML）", icon: "doc", ext: "yaml", filter: "OpenAPI YAML" },
    { value: "postman", label: "Postman Collection v2.1", icon: "box", ext: "json", filter: "Postman Collection" },
    { value: "markdown", label: "Markdown 文档", icon: "doc", ext: "md", filter: "Markdown" },
    { value: "html", label: "HTML 静态单文件", icon: "code", ext: "html", filter: "HTML" },
  ];

  const CONFLICTS: Array<{ value: string; label: string; desc: string }> = [
    { value: "skip", label: "跳过", desc: "已存在同方法 + 路径的接口时保留现有接口" },
    { value: "overwrite", label: "覆盖", desc: "用导入内容覆盖已存在的接口" },
    { value: "duplicate", label: "新建副本", desc: "为冲突接口创建一份新的副本" },
  ];

  let tab = $state<IETab>("import");
  let importFormat = $state("curl");
  let importText = $state("");
  let conflict = $state("skip");
  let importing = $state(false);
  let importError = $state<string | null>(null);
  let exportFormat = $state("openapi");
  let exporting = $state(false);
  let exportError = $state<string | null>(null);
  // .pulse 项目包安全选项（P0-4）
  let pulseIncludeSecrets = $state(false);
  let pulsePassword = $state("");
  // 导出范围（P1-1 选择性导出）："" 表示全部接口；否则为目录 ID（含子目录）
  let exportFolderId = $state("");

  const folderPathOf = (f: (typeof app.folders)[number]): string => {
    const byId = new Map(app.folders.map((x) => [x.id, x]));
    const names = [f.name || "未命名目录"];
    let cur: (typeof app.folders)[number] | undefined = f;
    let guard = 0;
    while (cur?.parentId && guard++ < 100) {
      const p = byId.get(cur.parentId);
      if (!p) break;
      names.unshift(p.name || "未命名目录");
      cur = p;
    }
    return names.join(" / ");
  };

  const exportScopeOptions = $derived<SelectOption[]>([
    { value: "", label: "全部接口与目录", icon: "list" },
    ...app.folders.map((f) => ({ value: f.id, label: `仅目录：${folderPathOf(f)}`, icon: "folder" })),
  ]);

  const currentImport = $derived(IMPORT_FORMATS.find((f) => f.value === importFormat) ?? IMPORT_FORMATS[0]);
  const currentExport = $derived(EXPORT_FORMATS.find((f) => f.value === exportFormat) ?? EXPORT_FORMATS[0]);
  const isCurl = $derived(importFormat === "curl");
  const importSelectOptions = $derived<SelectOption[]>(
    IMPORT_FORMATS.map((f) => ({ value: f.value, label: f.label, icon: f.icon, hint: f.hint })),
  );

  function selectTab(next: IETab) {
    tab = next;
    importError = null;
    exportError = null;
  }

  function onImportFormatChange(val: string) {
    importFormat = val;
    importError = null;
  }

  async function importCurl() {
    if (importing) return;
    importError = null;
    if (!importText.trim()) {
      importError = "请先粘贴 cURL 命令";
      return;
    }
    importing = true;
    const ok = await app.createQuickFromCurl(importText);
    importing = false;
    if (ok) app.modal = null;
  }

  async function runImport() {
    if (importing) return;
    importError = null;
    if (!importText.trim()) {
      importError = "请先粘贴要导入的内容";
      return;
    }
    importing = true;
    try {
      await app.importData(importFormat, importText, conflict);
      importText = "";
    } catch (e) {
      importError = errorText(e);
    } finally {
      importing = false;
    }
  }

  function safeFileName(name: string): string {
    const cleaned = name.replace(/[\\/:*?"<>|]/g, "_").trim();
    return cleaned || "pulse-export";
  }

  async function runExport() {
    if (exporting) return;
    exportError = null;
    if (!app.activeProjectId) {
      exportError = "请先选择项目";
      return;
    }
    const fmt = currentExport;
    try {
      const picked = await save({
        defaultPath: `${safeFileName(app.activeProject?.name ?? "pulse")}.${fmt.ext}`,
        filters: [{ name: fmt.filter, extensions: [fmt.ext] }],
      });
      if (!picked) return;
      exporting = true;
      await app.saveExport(fmt.value, picked, { folderId: exportFolderId || null });
    } catch (e) {
      exportError = errorText(e);
    } finally {
      exporting = false;
    }
  }
</script>

<Modal title="导入 / 导出" width={740} onclose={() => (app.modal = null)}>
  <div class="tabs" role="tablist">
    <button class={["tab", { active: tab === "import" }]} role="tab" aria-selected={tab === "import"} onclick={() => selectTab("import")}>
      <Icon name="upload" size={14} /> 导入
    </button>
    <button class={["tab", { active: tab === "export" }]} role="tab" aria-selected={tab === "export"} onclick={() => selectTab("export")}>
      <Icon name="download" size={14} /> 导出
    </button>
    <button class={["tab", { active: tab === "pulse" }]} role="tab" aria-selected={tab === "pulse"} onclick={() => selectTab("pulse")}>
      <Icon name="bolt" size={14} /> .pulse 项目包
    </button>
  </div>

  {#if tab === "import"}
    <div class="form">
      <div class="field">
        <label class="lbl" for="ie-format">导入格式</label>
        <Select
          value={importFormat}
          options={importSelectOptions}
          onchange={onImportFormatChange}
          width="100%"
          ariaLabel="导入格式"
          id="ie-format"
        />
        <p class="hint">
          {isCurl
            ? "粘贴 cURL 命令后会解析为快捷请求，不直接写入项目；打开的快捷请求可继续编辑并「保存为接口」。"
            : "从对应工具导出的文本中解析接口并导入当前项目，仅支持粘贴文本（不读取本地文件）。"}
        </p>
      </div>

      <div class="field">
        <label class="lbl" for="ie-content">粘贴内容</label>
        <textarea
          id="ie-content"
          class={["input mono paste-area", { invalid: !!importError && !importText.trim() }]}
          rows="12"
          value={importText}
          oninput={(e) => (importText = e.currentTarget.value)}
          placeholder={currentImport.placeholder}
          spellcheck="false"
          aria-label="粘贴导入内容"
        ></textarea>
      </div>

      {#if !isCurl}
        <div class="field">
          <div class="lbl">冲突策略<span class="lbl-note">已存在同方法 + 路径的接口时</span></div>
          <div class="conflict-list" role="radiogroup" aria-label="冲突策略">
            {#each CONFLICTS as c (c.value)}
              <label class={["conflict", { active: conflict === c.value }]}>
                <input
                  type="radio"
                  name="ie-conflict"
                  value={c.value}
                  checked={conflict === c.value}
                  onchange={() => (conflict = c.value)}
                />
                <span class="conflict-text">
                  <b>{c.label}</b>
                  <em>{c.desc}</em>
                </span>
              </label>
            {/each}
          </div>
        </div>
      {/if}

      {#if importError}
        <div class="err" role="alert"><Icon name="warning" size={14} /> <span>{importError}</span></div>
      {/if}

      <div class="actions">
        <span class="hint actions-hint">
          导入到当前项目：<b>{app.activeProject?.name ?? "未选择"}</b>。导入完成后会刷新接口树、变量与文档数据，右下角提示新增 / 更新 / 跳过 / 新建目录数量。
        </span>
        <span style="flex: 1"></span>
        {#if isCurl}
          <button class="btn btn-primary" onclick={importCurl} disabled={importing}>
            <Icon name="bolt" size={13} /> {importing ? "解析中…" : "解析并打开为快捷请求"}
          </button>
        {:else}
          <button class="btn btn-primary" onclick={runImport} disabled={importing}>
            <Icon name="upload" size={13} /> {importing ? "导入中…" : "开始导入"}
          </button>
        {/if}
      </div>
    </div>
  {:else if tab === "export"}
    <div class="form">
      <div class="field">
        <div class="lbl">导出格式</div>
        <div class="fmt-grid" role="radiogroup" aria-label="导出格式">
          {#each EXPORT_FORMATS as f (f.value)}
            <label class={["fmt-card", { active: exportFormat === f.value }]}>
              <input
                type="radio"
                name="ie-export-fmt"
                value={f.value}
                checked={exportFormat === f.value}
                onchange={() => (exportFormat = f.value)}
              />
              <span class="fmt-ico"><Icon name={f.icon} size={15} /></span>
              <span class="fmt-text">
                <b>{f.label}</b>
                <em>.{f.ext} · {f.filter}</em>
              </span>
            </label>
          {/each}
        </div>
      </div>

      <div class="field">
        <label class="lbl" for="ie-export-scope">导出范围</label>
        <Select
          value={exportFolderId}
          options={exportScopeOptions}
          onchange={(v) => (exportFolderId = v)}
          width="100%"
          ariaLabel="导出范围"
          id="ie-export-scope"
        />
        <p class="hint">导出 OpenAPI 时会带上请求头参数、全部参考响应与响应 Schema，并把数据模型引用转换为 components.schemas $ref。</p>
      </div>

      <div class="note-card">
        <Icon name="info" size={14} />
        <span>
          将当前项目（<b>{app.activeProject?.name ?? "未选择"}</b>）{exportFolderId ? "所选目录（含子目录）" : "的全部接口与目录"}导出为 <b>{currentExport.label}</b>，保存扩展名为 .{currentExport.ext}。
        </span>
      </div>

      {#if exportError}
        <div class="err" role="alert"><Icon name="warning" size={14} /> <span>{exportError}</span></div>
      {/if}

      <div class="actions">
        <span style="flex: 1"></span>
        <button class="btn btn-primary" onclick={runExport} disabled={exporting || !app.activeProjectId}>
          <Icon name="download" size={13} /> {exporting ? "导出中…" : "选择保存位置并导出"}
        </button>
      </div>
    </div>
  {:else}
    <div class="form">
      <div class="note-card pulse-card">
        <span class="pulse-ico"><Icon name="bolt" size={16} /></span>
        <span>
          <b>.pulse 项目包</b> 是 Pulse 的自研打包格式（v3），包含当前项目的接口、目录、环境、变量与公共参数、数据模型、用例、接口脚本、Mock 规则、测试数据集、场景、定时任务与公共脚本；导入后会作为新项目加入项目列表。
        </span>
      </div>
      <div class="pulse-options">
        <label class="pulse-check">
          <input type="checkbox" bind:checked={pulseIncludeSecrets} />
          <span><b>包含敏感值</b><em>默认不导出 Token / 密码 / 标记为敏感的变量值；仅在完整迁移时勾选</em></span>
        </label>
        <div class="pulse-pass">
          <label class="lbl" for="pulse-password">加密口令（可选）</label>
          <input
            id="pulse-password"
            class="input"
            type="password"
            bind:value={pulsePassword}
            placeholder="留空则不加密；导入加密包时填写同一口令"
            autocomplete="new-password"
            spellcheck="false"
          />
          <p class="hint">填写口令后导出的 .pulse 文件使用 AES-256-GCM + Argon2id 加密；导入时输入相同口令即可解密。忘记口令无法恢复。</p>
        </div>
      </div>
      <div class="pulse-actions">
        <button class="btn btn-primary" onclick={() => app.exportProject({ includeSecrets: pulseIncludeSecrets, password: pulsePassword })}>
          <Icon name="download" size={13} /> 导出当前项目为 .pulse
        </button>
        <button class="btn" onclick={() => app.importProject(pulsePassword)}>
          <Icon name="upload" size={13} /> 导入 .pulse 为新项目
        </button>
      </div>
      <p class="hint">导出时会弹出保存位置对话框；导入时会弹出文件选择对话框，并在右下角提示导入结果。</p>
    </div>
  {/if}

  {#snippet footer()}
    <span style="flex: 1"></span>
    <button class="btn btn-ghost" onclick={() => (app.modal = null)}>关闭</button>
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
    gap: var(--sp-6);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .lbl {
    display: flex;
    align-items: baseline;
    gap: var(--sp-4);
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .lbl-note {
    font-size: var(--text-xs);
    font-weight: var(--weight-regular);
    color: var(--text-faint);
  }
  .hint {
    margin: 0;
  }
  .hint b,
  .note-card b {
    color: var(--text);
    font-weight: var(--weight-semibold);
  }
  .paste-area {
    min-height: 190px;
    resize: vertical;
    font-size: var(--text-sm);
    line-height: 1.6;
    white-space: pre;
    overflow: auto;
  }
  .conflict-list {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .conflict {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-5);
    padding: 8px 10px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-1);
    cursor: pointer;
    transition: border-color var(--dur-1) var(--ease), background var(--dur-1) var(--ease),
      box-shadow var(--dur-2) var(--ease);
  }
  .conflict:hover {
    background: var(--surface-2);
    border-color: var(--border-strong);
  }
  .conflict.active {
    border-color: rgba(var(--accent-rgb), 0.45);
    background: rgba(var(--accent-rgb), 0.09);
    box-shadow: 0 0 0 1px rgba(var(--accent-rgb), 0.18);
  }
  .conflict input {
    margin-top: 2px;
  }
  .conflict-text {
    display: flex;
    align-items: baseline;
    gap: var(--sp-4);
    min-width: 0;
    flex-wrap: wrap;
  }
  .conflict b {
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
    color: var(--text);
  }
  .conflict.active b {
    color: var(--accent-ink);
  }
  .conflict em {
    font-style: normal;
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .fmt-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-4);
  }
  .fmt-card {
    display: flex;
    align-items: center;
    gap: var(--sp-5);
    padding: 10px 12px;
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
    cursor: pointer;
    transition: border-color var(--dur-1) var(--ease), background var(--dur-1) var(--ease),
      box-shadow var(--dur-2) var(--ease);
  }
  .fmt-card:hover {
    background: var(--surface-2);
    border-color: var(--border-strong);
  }
  .fmt-card.active {
    border-color: rgba(var(--accent-rgb), 0.5);
    background: rgba(var(--accent-rgb), 0.09);
    box-shadow: 0 0 0 1px rgba(var(--accent-rgb), 0.2), 0 6px 18px rgba(var(--accent-rgb), 0.12);
  }
  .fmt-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 30px;
    height: 30px;
    flex-shrink: 0;
    border-radius: var(--r-md);
    background: var(--surface-2);
    border: 1px solid var(--border);
    color: var(--text-dim);
    transition: color var(--dur-1) var(--ease), border-color var(--dur-1) var(--ease),
      background var(--dur-1) var(--ease);
  }
  .fmt-card.active .fmt-ico {
    color: var(--accent-ink);
    border-color: var(--accent-border);
    background: rgba(var(--accent-rgb), 0.16);
  }
  .fmt-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .fmt-text b {
    font-size: var(--text-base);
    font-weight: var(--weight-medium);
    color: var(--text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .fmt-card.active .fmt-text b {
    color: var(--text-strong);
  }
  .fmt-text em {
    font-style: normal;
    font-family: var(--mono);
    font-size: var(--text-2xs);
    color: var(--text-faint);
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
  .pulse-options {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
    background: var(--surface-1);
  }
  .pulse-check {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    font-size: var(--text-sm);
    color: var(--text);
  }
  .pulse-check input {
    margin-top: 2px;
  }
  .pulse-check span {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .pulse-check em {
    font-style: normal;
    font-size: var(--text-xs);
    color: var(--text-faint);
    line-height: 1.5;
  }
  .pulse-pass {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .pulse-pass .lbl {
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .pulse-card {
    border-color: var(--accent-border);
    background: linear-gradient(135deg, rgba(var(--accent-rgb), 0.09), rgba(var(--accent-rgb), 0.03));
  }
  .pulse-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 30px;
    height: 30px;
    flex-shrink: 0;
    border-radius: var(--r-md);
    background: rgba(var(--accent-rgb), 0.16);
    border: 1px solid var(--accent-border);
    color: var(--accent-ink);
  }
  .pulse-actions {
    display: flex;
    align-items: center;
    gap: var(--sp-5);
    flex-wrap: wrap;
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
  .actions {
    display: flex;
    align-items: center;
    gap: var(--sp-5);
    flex-wrap: wrap;
    margin-top: var(--sp-1);
    padding-top: var(--sp-6);
    border-top: 1px solid var(--border);
  }
  .actions-hint {
    flex: 1 1 320px;
    min-width: 0;
  }
</style>
