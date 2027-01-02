<script lang="ts">
  import { app } from "../store.svelte";
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";
  import Select, { type SelectOption } from "./Select.svelte";
  import { uid } from "../format";
  import type { Folder, KV, Variable } from "../types";

  type VTab = "global" | "folder" | "temp" | "common";

  interface VarRow {
    localId: string;
    id: string;
    key: string;
    value: string;
    description: string;
    enabled: boolean;
    /** 敏感变量：界面掩码显示，导出时可剔除 */
    secret: boolean;
    dirty: boolean;
    saving: boolean;
  }

  let tab = $state<VTab>("global");

  // ---------- 目录列表（扁平化层级路径） ----------
  const folderOptions = $derived.by(() => {
    const byId = new Map<string, Folder>(app.folders.map((f) => [f.id, f]));
    const pathOf = (f: Folder): string => {
      const names = [f.name || "未命名目录"];
      let cur: Folder | undefined = f;
      let guard = 0;
      while (cur?.parentId && guard++ < 100) {
        const p = byId.get(cur.parentId);
        if (!p) break;
        names.unshift(p.name || "未命名目录");
        cur = p;
      }
      return names.join(" / ");
    };
    return app.folders.map((f) => ({ id: f.id, label: pathOf(f) }));
  });

  const folderSelectOptions = $derived<SelectOption[]>(
    folderOptions.map((o) => ({ value: o.id, label: o.label, icon: "folder" })),
  );

  const initialFolderId = app.folders[0]?.id ?? "";
  let folderId = $state<string>(initialFolderId);

  function readRows(scope: "global" | "folder", ownerId: string): VarRow[] {
    return app.variables
      .filter((v) => v.scope === scope && (scope === "global" || v.ownerId === ownerId))
      .map((v) => ({
        localId: v.id || uid(),
        id: v.id,
        key: v.key,
        value: v.value,
        description: v.description ?? "",
        enabled: v.enabled !== false,
        secret: !!v.secret,
        dirty: false,
        saving: false,
      }));
  }

  let globalRows = $state<VarRow[]>(readRows("global", app.activeProjectId ?? ""));
  let folderRows = $state<VarRow[]>(initialFolderId ? readRows("folder", initialFolderId) : []);

  function onFolderChange(val: string) {
    folderId = val;
    folderRows = val ? readRows("folder", val) : [];
  }

  function addVarRow(rows: VarRow[]) {
    rows.push({
      localId: uid(),
      id: "",
      key: "",
      value: "",
      description: "",
      enabled: true,
      secret: false,
      dirty: true,
      saving: false,
    });
  }

  async function saveVarRow(row: VarRow, scope: "global" | "folder", ownerId: string) {
    if (row.saving) return;
    if (!row.key.trim()) {
      app.toast("变量名不能为空", "err");
      return;
    }
    if (scope === "folder" && !ownerId) {
      app.toast("请先选择目录", "err");
      return;
    }
    row.saving = true;
    const payload: Variable = {
      id: row.id,
      projectId: app.activeProjectId ?? "",
      scope,
      ownerId,
      key: row.key.trim(),
      value: row.value,
      description: row.description,
      enabled: row.enabled,
      secret: row.secret,
      sortOrder: 0,
      createdAt: 0,
      updatedAt: 0,
    };
    const saved = await app.saveVariable(payload);
    row.saving = false;
    if (!saved) return;
    row.id = saved.id;
    row.key = saved.key;
    row.value = saved.value;
    row.description = saved.description ?? "";
    row.enabled = saved.enabled !== false;
    row.secret = !!saved.secret;
    row.dirty = false;
  }

  async function removeVarRow(rows: VarRow[], index: number) {
    const row = rows[index];
    if (!row) return;
    if (!row.id) {
      rows.splice(index, 1);
      return;
    }
    const removed = await app.deleteVariable(row.id);
    if (!removed) return;
    const idx = rows.findIndex((r) => r.localId === row.localId);
    if (idx >= 0) rows.splice(idx, 1);
  }

  // ---------- 临时变量（仅内存） ----------
  function cloneKV(list: KV[]): KV[] {
    return (list ?? []).map((v) => ({
      key: v.key ?? "",
      value: v.value ?? "",
      enabled: v.enabled !== false,
      description: v.description ?? "",
      secret: !!v.secret,
    }));
  }

  let tempRows = $state<KV[]>(cloneKV(app.tempVars));

  function commitTemp() {
    app.saveTempVars($state.snapshot(tempRows) as KV[]);
  }

  function addTempRow() {
    tempRows.push({ key: "", value: "", enabled: true, description: "" });
    commitTemp();
  }

  function removeTempRow(index: number) {
    tempRows.splice(index, 1);
    commitTemp();
  }

  // ---------- 公共参数 ----------
  let commonParams = $state<KV[]>(cloneKV(app.projectCommon.params));
  let commonHeaders = $state<KV[]>(cloneKV(app.projectCommon.headers));
  let commonCookies = $state<KV[]>(cloneKV(app.projectCommon.cookies));
  let commonDirty = $state(false);
  let commonSaving = $state(false);

  function cleanKV(rows: KV[]): KV[] {
    return rows
      .filter((r) => r.key.trim() !== "")
      .map((r) => ({
        key: r.key.trim(),
        value: r.value ?? "",
        enabled: r.enabled !== false,
        description: r.description ?? "",
      }));
  }

  async function saveCommon() {
    if (commonSaving) return;
    commonSaving = true;
    const ok = await app.saveProjectCommon({
      projectId: app.activeProjectId ?? "",
      params: cleanKV($state.snapshot(commonParams) as KV[]),
      headers: cleanKV($state.snapshot(commonHeaders) as KV[]),
      cookies: cleanKV($state.snapshot(commonCookies) as KV[]),
      updatedAt: app.projectCommon.updatedAt ?? 0,
    });
    commonSaving = false;
    if (ok) {
      commonParams = cloneKV(app.projectCommon.params);
      commonHeaders = cloneKV(app.projectCommon.headers);
      commonCookies = cloneKV(app.projectCommon.cookies);
      commonDirty = false;
    }
  }

  const globalCount = $derived(app.variables.filter((v) => v.scope === "global").length);
  const folderCount = $derived(app.variables.filter((v) => v.scope === "folder").length);
  const tempCount = $derived(app.tempVars.filter((v) => v.key.trim() !== "").length);
</script>

<Modal title="变量与公共参数" width={880} onclose={() => (app.modal = null)}>
  <div class="tabs" role="tablist">
    <button class={["tab", { active: tab === "global" }]} role="tab" aria-selected={tab === "global"} onclick={() => (tab = "global")}>
      <Icon name="globe" size={14} /> 全局变量 <span class="pill">{globalCount}</span>
    </button>
    <button class={["tab", { active: tab === "folder" }]} role="tab" aria-selected={tab === "folder"} onclick={() => (tab = "folder")}>
      <Icon name="folder" size={14} /> 目录变量 <span class="pill">{folderCount}</span>
    </button>
    <button class={["tab", { active: tab === "temp" }]} role="tab" aria-selected={tab === "temp"} onclick={() => (tab = "temp")}>
      <Icon name="clock" size={14} /> 临时变量 <span class="pill">{tempCount}</span>
    </button>
    <button class={["tab", { active: tab === "common" }]} role="tab" aria-selected={tab === "common"} onclick={() => (tab = "common")}>
      <Icon name="layers" size={14} /> 公共参数
    </button>
  </div>

  <div class="callout">
    <Icon name="info" size={14} />
    <div class="callout-body">
      <div class="callout-head">变量优先级（高 → 低）</div>
      <div class="callout-chain">
        <span>临时变量</span><i>›</i><span>目录变量</span><i>›</i><span>环境变量</span><i>›</i><span>全局变量</span><i>›</i><span>内置动态变量</span>
      </div>
      <p class="callout-note">
        在 URL / Header / Auth / Body 中用 <code>{"{{变量名}}"}</code> 引用；变量值可嵌套引用其他变量（最多 10 层，循环引用会被检测并保留原样）。
      </p>
    </div>
  </div>

  {#if tab === "global"}
    <p class="tab-tip">全局变量属于当前项目，保存到本地 SQLite；对项目内所有请求生效。</p>
    {@render varTable(globalRows, "global", app.activeProjectId ?? "", "globe", "全局")}
  {:else if tab === "folder"}
    <div class="folder-bar">
      <label class="lbl" for="vm-folder">选择目录</label>
      {#if folderOptions.length === 0}
        <span class="no-folder">当前项目还没有目录，请先在左侧接口树中新建目录后再配置目录变量。</span>
      {:else}
        <Select
          value={folderId}
          options={folderSelectOptions}
          onchange={onFolderChange}
          width="320px"
          ariaLabel="选择目录"
          id="vm-folder"
        />
      {/if}
    </div>
    {#if folderOptions.length === 0}
      <div class="empty">
        <span class="empty-ico"><Icon name="folder" size={18} /></span>
        <div class="empty-title">暂无目录可选</div>
        <div class="empty-sub">先在左侧接口树中新建目录，再为目录配置专属变量。</div>
      </div>
    {:else}
      <p class="tab-tip">目录变量仅对所选目录（及其子目录）下的接口生效，优先级高于环境变量。</p>
      {@render varTable(folderRows, "folder", folderId, "folder", "目录")}
    {/if}
  {:else if tab === "temp"}
    <p class="tab-tip">临时变量仅保存在本次会话内存中，不写入数据库，关闭或重启应用后清空；发送请求时优先级最高。</p>
    <div class="kv">
      {#if tempRows.length === 0}
        <div class="empty">
          <span class="empty-ico"><Icon name="clock" size={18} /></span>
          <div class="empty-title">还没有临时变量</div>
          <div class="empty-sub">点击下方「新增临时变量」创建，仅本次会话有效。</div>
        </div>
      {:else}
        <div class="kv-head">
          <span class="c-en">启用</span>
          <span>键</span>
          <span>值</span>
          <span>描述</span>
          <span class="c-en" title="敏感值：掩码显示，导出时可剔除">敏感</span>
          <span class="c-act">操作</span>
        </div>
        {#each tempRows as row, i (i)}
          <div class={["kv-row", { off: !row.enabled }]}>
            <span class="c-en"><input type="checkbox" bind:checked={row.enabled} onchange={commitTemp} aria-label="启用临时变量" /></span>
            <input class="cell" placeholder="变量名，如 token" value={row.key} oninput={(e) => { row.key = e.currentTarget.value; commitTemp(); }} spellcheck="false" autocomplete="off" aria-label="变量名" />
            <input class="cell" type={row.secret ? "password" : "text"} placeholder="变量值" value={row.value} oninput={(e) => { row.value = e.currentTarget.value; commitTemp(); }} spellcheck="false" autocomplete="off" aria-label="变量值" />
            <input class="cell desc" placeholder="说明（可选）" value={row.description ?? ""} oninput={(e) => { row.description = e.currentTarget.value; commitTemp(); }} spellcheck="false" autocomplete="off" aria-label="描述" />
            <span class="c-en"><input type="checkbox" checked={!!row.secret} onchange={(e) => { row.secret = e.currentTarget.checked; commitTemp(); }} aria-label="敏感变量" title="敏感值：掩码显示，导出时可剔除" /></span>
            <span class="row-act">
              <button class="icon-btn sm danger del" onclick={() => removeTempRow(i)} title="删除该临时变量" aria-label="删除该临时变量">
                <Icon name="trash" size={13} />
              </button>
            </span>
          </div>
        {/each}
      {/if}
      <button class="add-row" onclick={addTempRow}><Icon name="plus" size={13} /> 新增临时变量</button>
    </div>
    <p class="hint">编辑即时生效并同步到当前会话的请求变量表（无需保存按钮）。</p>
  {:else}
    <p class="tab-tip">
      公共参数在当前项目内所有请求中生效：同名 <b>Header</b> / <b>Query</b> 以请求自身设置为准（覆盖公共值）；公共 <b>Cookie</b>（键=名称，值=值）会合并到 <code>Cookie</code> 请求头。修改后点击「保存公共参数」持久化。
    </p>
    <div class="sub-sec">
      <div class="section-title"><Icon name="list" size={13} /> 公共 Query 参数 <span class="pill">{commonParams.length}</span></div>
      {@render kvTable(commonParams, "参数名", "参数值")}
    </div>
    <div class="sub-sec">
      <div class="section-title"><Icon name="layers" size={13} /> 公共 Header <span class="pill">{commonHeaders.length}</span></div>
      {@render kvTable(commonHeaders, "Header 名", "Header 值")}
    </div>
    <div class="sub-sec">
      <div class="section-title"><Icon name="cookie" size={13} /> 公共 Cookie <span class="pill">{commonCookies.length}</span></div>
      {@render kvTable(commonCookies, "Cookie 名称", "Cookie 值")}
    </div>
    <div class="common-foot">
      <span class={["save-state", { dirty: commonDirty }]}>
        {#if commonDirty}<i class="dot"></i> 有未保存的修改{:else}<Icon name="checkCircle" size={13} /> 所有修改已保存{/if}
      </span>
      <span style="flex: 1"></span>
      <button class="btn btn-primary" onclick={saveCommon} disabled={commonSaving || !commonDirty}>
        <Icon name="save" size={13} /> {commonSaving ? "保存中…" : "保存公共参数"}
      </button>
    </div>
  {/if}

  {#snippet footer()}
    <span class="foot-project"><Icon name="box" size={13} /> 项目：<b>{app.activeProject?.name ?? "未选择"}</b></span>
    <span style="flex: 1"></span>
    <button class="btn btn-ghost" onclick={() => (app.modal = null)}>关闭</button>
  {/snippet}
</Modal>

{#snippet varTable(rows: VarRow[], scope: "global" | "folder", ownerId: string, emptyIcon: string, scopeName: string)}
  <div class="kv">
    {#if rows.length === 0}
      <div class="empty">
        <span class="empty-ico"><Icon name={emptyIcon} size={18} /></span>
        <div class="empty-title">还没有{scopeName}变量</div>
        <div class="empty-sub">点击下方「新增变量」创建，保存后对该{scopeName === "全局" ? "项目内所有接口" : "目录下的接口"}生效。</div>
      </div>
    {:else}
      <div class="kv-head">
        <span class="c-en">启用</span>
        <span>键</span>
        <span>值</span>
        <span>描述</span>
        <span class="c-en" title="敏感值：掩码显示，导出时可剔除">敏感</span>
        <span class="c-act">操作</span>
      </div>
      {#each rows as row, i (row.localId)}
        <div class={["kv-row", { off: !row.enabled }]}>
          <span class="c-en"><input type="checkbox" bind:checked={row.enabled} onchange={() => (row.dirty = true)} aria-label="启用变量" /></span>
          <input class="cell" placeholder="变量名，如 baseUrl" value={row.key} oninput={(e) => { row.key = e.currentTarget.value; row.dirty = true; }} spellcheck="false" autocomplete="off" aria-label="变量名" />
          <input class="cell" type={row.secret ? "password" : "text"} placeholder="变量值" value={row.value} oninput={(e) => { row.value = e.currentTarget.value; row.dirty = true; }} spellcheck="false" autocomplete="off" aria-label="变量值" />
          <input class="cell desc" placeholder="说明（可选）" value={row.description} oninput={(e) => { row.description = e.currentTarget.value; row.dirty = true; }} spellcheck="false" autocomplete="off" aria-label="描述" />
          <span class="c-en"><input type="checkbox" checked={row.secret} onchange={(e) => { row.secret = e.currentTarget.checked; row.dirty = true; }} aria-label="敏感变量" title="敏感值：掩码显示，导出时可剔除" /></span>
          <span class="row-act">
            <button
              class={["icon-btn sm save-btn", { active: row.dirty }]}
              onclick={() => saveVarRow(row, scope, ownerId)}
              disabled={row.saving || !row.dirty}
              title={row.dirty ? "保存该变量" : "已保存"}
              aria-label="保存该变量"
            >
              <Icon name="save" size={13} />
            </button>
            <button class="icon-btn sm danger del" onclick={() => removeVarRow(rows, i)} title="删除该变量" aria-label="删除该变量">
              <Icon name="trash" size={13} />
            </button>
          </span>
        </div>
      {/each}
    {/if}
    <button class="add-row" onclick={() => addVarRow(rows)}><Icon name="plus" size={13} /> 新增变量</button>
  </div>
{/snippet}

{#snippet kvTable(rows: KV[], keyPh: string, valPh: string)}
  <div class="kv">
    {#if rows.length === 0}
      <div class="empty slim">
        <span class="empty-ico"><Icon name="list" size={16} /></span>
        <div class="empty-sub">暂无条目，点击下方「添加一行」开始配置。</div>
      </div>
    {:else}
      <div class="kv-head">
        <span class="c-en">启用</span>
        <span>键</span>
        <span>值</span>
        <span>描述</span>
        <span class="c-en" title="敏感值：掩码显示，导出时可剔除">敏感</span>
        <span class="c-act">操作</span>
      </div>
      {#each rows as row, i (i)}
        <div class={["kv-row", { off: !row.enabled }]}>
          <span class="c-en"><input type="checkbox" bind:checked={row.enabled} onchange={() => (commonDirty = true)} aria-label="启用" /></span>
          <input class="cell" placeholder={keyPh} value={row.key} oninput={(e) => { row.key = e.currentTarget.value; commonDirty = true; }} spellcheck="false" autocomplete="off" aria-label={keyPh} />
          <input class="cell" type={row.secret ? "password" : "text"} placeholder={valPh} value={row.value} oninput={(e) => { row.value = e.currentTarget.value; commonDirty = true; }} spellcheck="false" autocomplete="off" aria-label={valPh} />
          <input class="cell desc" placeholder="说明（可选）" value={row.description ?? ""} oninput={(e) => { row.description = e.currentTarget.value; commonDirty = true; }} spellcheck="false" autocomplete="off" aria-label="描述" />
          <span class="c-en"><input type="checkbox" checked={!!row.secret} onchange={(e) => { row.secret = e.currentTarget.checked; commonDirty = true; }} aria-label="敏感参数" title="敏感值：掩码显示，导出时可剔除" /></span>
          <span class="row-act">
            <button class="icon-btn sm danger del" onclick={() => { rows.splice(i, 1); commonDirty = true; }} title="删除" aria-label="删除该条目">
              <Icon name="trash" size={13} />
            </button>
          </span>
        </div>
      {/each}
    {/if}
    <button class="add-row" onclick={() => { rows.push({ key: "", value: "", enabled: true, description: "" }); commonDirty = true; }}><Icon name="plus" size={13} /> 添加一行</button>
  </div>
{/snippet}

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
  .tab.active .pill {
    background: rgba(var(--accent-rgb), 0.22);
    color: var(--accent-ink);
  }
  .callout {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-4);
    padding: var(--sp-5) var(--sp-6);
    margin-bottom: var(--sp-6);
    border-radius: var(--r-lg);
    border: 1px solid rgba(var(--accent-rgb), 0.2);
    background: linear-gradient(135deg, rgba(var(--accent-rgb), 0.09), rgba(var(--accent-rgb), 0.04));
    color: var(--text-dim);
  }
  .callout > :global(svg) {
    flex-shrink: 0;
    margin-top: 2px;
    color: var(--accent-ink);
  }
  .callout-body {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .callout-head {
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    color: var(--text);
  }
  .callout-chain {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px;
    font-size: var(--text-xs);
    color: var(--accent-ink);
    font-weight: var(--weight-medium);
  }
  .callout-chain i {
    font-style: normal;
    color: var(--text-faint);
  }
  .callout-note {
    margin: 2px 0 0;
    font-size: var(--text-xs);
    line-height: var(--lh-loose);
    color: var(--text-dim);
  }
  .tab-tip {
    margin: 0 0 var(--sp-6);
    font-size: var(--text-sm);
    line-height: var(--lh-loose);
    color: var(--text-dim);
  }
  .tab-tip b {
    color: var(--text);
    font-weight: var(--weight-semibold);
  }
  code {
    font-family: var(--mono);
    font-size: var(--text-xs);
    padding: 1px 5px;
    border-radius: var(--r-xs);
    background: rgba(var(--tint), 0.07);
    color: var(--accent-ink);
  }
  .folder-bar {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    margin-bottom: var(--sp-6);
  }
  .lbl {
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
    white-space: nowrap;
  }
  .no-folder {
    font-size: var(--text-sm);
    color: var(--text-faint);
  }
  .kv {
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
    background: var(--surface-1);
    overflow: hidden;
  }
  .kv-head,
  .kv-row {
    display: grid;
    grid-template-columns: 34px minmax(100px, 0.9fr) minmax(120px, 1.2fr) minmax(88px, 0.8fr) 40px 60px;
    gap: var(--sp-4);
    align-items: center;
  }
  .kv-head {
    height: 30px;
    padding: 0 var(--sp-5);
    background: var(--surface-2);
    border-bottom: 1px solid var(--border);
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    text-transform: uppercase;
    color: var(--text-faint);
  }
  .c-en {
    display: flex;
    justify-content: center;
  }
  .c-act {
    text-align: center;
  }
  .kv-row {
    padding: 2px var(--sp-5);
    border-bottom: 1px solid var(--divider);
    transition: background var(--dur-1) var(--ease);
  }
  .kv-row:last-of-type {
    border-bottom: none;
  }
  .kv-row:hover,
  .kv-row:focus-within {
    background: var(--hover);
  }
  .kv-row.off .cell {
    opacity: 0.45;
    text-decoration: line-through;
  }
  .kv-row.off .desc {
    text-decoration: none;
  }
  .cell {
    width: 100%;
    min-width: 0;
    height: 30px;
    padding: 0 8px;
    border-radius: var(--r-sm);
    border: 1px solid transparent;
    background: transparent;
    color: var(--text);
    font-family: var(--mono);
    font-size: var(--text-sm);
    outline: none;
    transition: border-color var(--dur-1) var(--ease), background var(--dur-1) var(--ease),
      box-shadow var(--dur-2) var(--ease);
  }
  .cell.desc {
    font-family: var(--font);
    color: var(--text-dim);
  }
  .cell::placeholder {
    color: var(--text-faint);
    font-family: var(--font);
  }
  .cell:hover {
    background: var(--surface-2);
  }
  .cell:focus {
    border-color: rgba(var(--accent-rgb), 0.6);
    background: var(--surface-2);
    box-shadow: var(--ring);
  }
  .row-act {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 2px;
  }
  .row-act .del {
    opacity: 0;
    transition: opacity var(--dur-1) var(--ease);
  }
  .kv-row:hover .row-act .del,
  .kv-row:focus-within .row-act .del,
  .row-act .del:focus-visible {
    opacity: 1;
  }
  .save-btn.active {
    color: var(--accent-ink);
    background: rgba(var(--accent-rgb), 0.16);
    border-color: rgba(var(--accent-rgb), 0.34);
  }
  .add-row {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    height: 34px;
    padding: 0 var(--sp-7);
    border: none;
    border-top: 1px solid var(--divider);
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    text-align: left;
    cursor: pointer;
    transition: color var(--dur-1) var(--ease), background var(--dur-1) var(--ease);
  }
  .empty + .add-row {
    border-top: 1px solid var(--border);
  }
  .add-row:hover {
    color: var(--accent-ink);
    background: rgba(var(--accent-rgb), 0.07);
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 26px 16px;
    text-align: center;
  }
  .empty.slim {
    flex-direction: row;
    justify-content: center;
    padding: 16px;
  }
  .empty-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 34px;
    height: 34px;
    border-radius: var(--r-lg);
    background: var(--surface-2);
    border: 1px solid var(--border);
    color: var(--text-faint);
    margin-bottom: 2px;
  }
  .empty-title {
    font-size: var(--text-base);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .empty-sub {
    font-size: var(--text-xs);
    line-height: var(--lh-base);
    color: var(--text-faint);
    max-width: 380px;
  }
  .hint {
    margin: var(--sp-5) 0 0;
  }
  .sub-sec {
    margin-bottom: var(--sp-7);
  }
  .sub-sec .section-title {
    margin-bottom: var(--sp-4);
  }
  .common-foot {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    margin-top: var(--sp-7);
    padding-top: var(--sp-6);
    border-top: 1px solid var(--border);
  }
  .save-state {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .save-state.dirty {
    color: var(--warn);
    font-weight: var(--weight-medium);
  }
  .save-state .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--warn);
    box-shadow: 0 0 8px rgba(251, 191, 36, 0.75);
  }
  .foot-project {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .foot-project b {
    color: var(--text-dim);
    font-weight: var(--weight-medium);
  }
</style>
