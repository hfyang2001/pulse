<script lang="ts">
  import { onDestroy, tick, untrack } from "svelte";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import type { CommonScript } from "../types";
  import Icon from "./Icon.svelte";
  import { SPRINGBOOT_COMMON_LIBRARY } from "../scriptSnippets";

  const NEW_ID = "__new__";
  const CODE_MAX = 200000;

  void app.refreshNodeStatus(true);

  const CODE_PLACEHOLDER =
    "// 例如：定义可复用的工具函数\nfunction nowIso() {\n  return new Date().toISOString();\n}";

  const EXAMPLE_CODE = `// 公共脚本示例：为所有接口脚本提供工具函数
function nowIso() {
  return new Date().toISOString();
}
function bearer() {
  return 'Bearer ' + (pm.variables.get('token') || '');
}
`;

  let scripts = $state<CommonScript[]>([]);
  let loading = $state(false);
  let loadErr = $state<string | null>(null);
  let query = $state("");
  let selectedId = $state<string | null>(null);
  let saving = $state(false);
  let mutating = $state(false);

  // 编辑草稿
  let name = $state("");
  let description = $state("");
  let code = $state("");
  let enabled = $state(true);
  let baseName = $state("");
  let baseDescription = $state("");
  let baseCode = $state("");
  let baseEnabled = $state(true);

  let confirmDeleteId = $state<string | null>(null);
  let confirmTimer: number | null = null;
  let codeEl = $state<HTMLTextAreaElement | undefined>();

  let listSeq = 0;
  let opSeq = 0;

  const busy = $derived(saving || mutating);
  const isNew = $derived(selectedId === NEW_ID);
  const dirty = $derived.by(() => {
    if (selectedId === null) return false;
    if (selectedId === NEW_ID) return true;
    return (
      name !== baseName ||
      description !== baseDescription ||
      code !== baseCode ||
      enabled !== baseEnabled
    );
  });
  const currentIndex = $derived(
    selectedId === null || selectedId === NEW_ID ? -1 : scripts.findIndex((s) => s.id === selectedId),
  );
  const canMoveUp = $derived(currentIndex > 0 && !busy);
  const canMoveDown = $derived(currentIndex >= 0 && currentIndex < scripts.length - 1 && !busy);
  const confirmDelete = $derived(confirmDeleteId !== null && confirmDeleteId === selectedId);
  const codeTooLong = $derived(code.length > CODE_MAX);
  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return scripts;
    return scripts.filter(
      (s) =>
        (s.name ?? "").toLowerCase().includes(q) ||
        (s.description ?? "").toLowerCase().includes(q) ||
        (s.code ?? "").toLowerCase().includes(q),
    );
  });

  function lineCount(text: string): number {
    if (!text) return 0;
    return text.split("\n").length;
  }

  function sortScripts(list: CommonScript[]): CommonScript[] {
    return [...list].sort((a, b) => a.sortOrder - b.sortOrder || a.createdAt - b.createdAt);
  }

  function upsertLocal(saved: CommonScript) {
    const next = scripts.slice();
    const idx = next.findIndex((s) => s.id === saved.id);
    if (idx >= 0) next[idx] = saved;
    else next.push(saved);
    scripts = sortScripts(next);
  }

  function resetConfirm() {
    confirmDeleteId = null;
    if (confirmTimer !== null) {
      window.clearTimeout(confirmTimer);
      confirmTimer = null;
    }
  }

  function armDelete(id: string) {
    confirmDeleteId = id;
    if (confirmTimer !== null) window.clearTimeout(confirmTimer);
    confirmTimer = window.setTimeout(() => {
      confirmDeleteId = null;
      confirmTimer = null;
    }, 3500);
  }

  function resetDraft() {
    name = "";
    description = "";
    code = "";
    enabled = true;
    baseName = "";
    baseDescription = "";
    baseCode = "";
    baseEnabled = true;
  }

  function applySelect(s: CommonScript) {
    selectedId = s.id;
    name = s.name ?? "";
    description = s.description ?? "";
    code = s.code ?? "";
    enabled = s.enabled !== false;
    baseName = name;
    baseDescription = description;
    baseCode = code;
    baseEnabled = enabled;
    resetConfirm();
  }

  function selectScript(s: CommonScript) {
    if (busy) return;
    if (selectedId === s.id) return;
    applySelect(s);
  }

  async function loadScripts(pid: string | null): Promise<CommonScript[]> {
    const seq = ++listSeq;
    loadErr = null;
    if (!pid) {
      scripts = [];
      loading = false;
      return [];
    }
    loading = true;
    try {
      const list = await api.listCommonScripts(pid);
      if (seq !== listSeq) return [];
      const sorted = sortScripts(list);
      scripts = sorted;
      return sorted;
    } catch (e) {
      if (seq === listSeq) {
        const msg = errorText(e);
        loadErr = msg;
        app.toast("加载公共脚本失败：" + msg, "err");
      }
      return [];
    } finally {
      if (seq === listSeq) loading = false;
    }
  }

  $effect(() => {
    const pid = app.activeProjectId;
    untrack(() => {
      resetConfirm();
      opSeq++;
      saving = false;
      mutating = false;
      selectedId = null;
      resetDraft();
      query = "";
      void (async () => {
        const list = await loadScripts(pid);
        if (pid !== app.activeProjectId) return;
        if (selectedId === null && list.length > 0) applySelect(list[0]);
      })();
    });
  });

  async function refreshList() {
    if (loading || busy) return;
    const pid = app.activeProjectId;
    if (!pid) return;
    const keepId = selectedId;
    const keepDirty = dirty;
    const list = await loadScripts(pid);
    if (pid !== app.activeProjectId) return;
    if (keepId && keepId !== NEW_ID) {
      const found = list.find((s) => s.id === keepId);
      if (found) {
        if (!keepDirty) applySelect(found);
      } else {
        resetConfirm();
        selectedId = null;
        resetDraft();
      }
    }
  }

  function newScript() {
    if (busy) return;
    if (!app.activeProjectId) {
      app.toast("请先选择项目", "err");
      return;
    }
    resetConfirm();
    selectedId = NEW_ID;
    resetDraft();
  }

  function cancelNew() {
    if (saving) return;
    resetConfirm();
    if (scripts.length > 0) applySelect(scripts[0]);
    else {
      selectedId = null;
      resetDraft();
    }
  }

  async function insertExample() {
    if (busy || selectedId === null) return;
    if (code.trim() === "") {
      code = EXAMPLE_CODE;
    } else {
      code = code.replace(/\s+$/, "") + "\n\n" + EXAMPLE_CODE;
    }
    app.toast("已插入示例代码", "ok");
    await tick();
    codeEl?.focus();
  }

  async function onCodeKeydown(e: KeyboardEvent) {
    if (e.key !== "Tab" || e.shiftKey || e.ctrlKey || e.altKey || e.metaKey) return;
    const ta = e.currentTarget as HTMLTextAreaElement;
    e.preventDefault();
    const start = ta.selectionStart ?? code.length;
    const end = ta.selectionEnd ?? code.length;
    code = code.slice(0, start) + "  " + code.slice(end);
    const pos = start + 2;
    await tick();
    ta.selectionStart = pos;
    ta.selectionEnd = pos;
  }

  async function saveCurrent() {
    if (saving || mutating || selectedId === null) return;
    const pid = app.activeProjectId;
    if (!pid) {
      app.toast("请先选择项目", "err");
      return;
    }
    const trimmedName = name.trim();
    if (!trimmedName) {
      app.toast("请填写脚本名称", "err");
      return;
    }
    if (code.length > CODE_MAX) {
      app.toast("脚本代码过长：最多 " + CODE_MAX + " 字符，当前 " + code.length + " 字符", "err");
      return;
    }
    const existing = selectedId === NEW_ID ? null : scripts.find((s) => s.id === selectedId) ?? null;
    const newId = existing ? existing.id : crypto.randomUUID();
    const maxSort = scripts.reduce((m, s) => Math.max(m, s.sortOrder), -1);
    const payload: CommonScript = {
      id: newId,
      projectId: pid,
      name: trimmedName,
      description: description.trim(),
      code,
      enabled,
      sortOrder: existing ? existing.sortOrder : maxSort + 1,
      createdAt: existing ? existing.createdAt : 0,
      updatedAt: existing ? existing.updatedAt : 0,
    };
    const seq = ++opSeq;
    saving = true;
    try {
      const saved = await api.saveCommonScript(payload);
      if (seq !== opSeq || app.activeProjectId !== pid) return;
      upsertLocal(saved);
      applySelect(saved);
      app.toast("公共脚本已保存", "ok");
    } catch (e) {
      if (seq === opSeq && app.activeProjectId === pid) {
        app.toast("保存公共脚本失败：" + errorText(e), "err");
      }
    } finally {
      if (seq === opSeq) saving = false;
    }
  }

  let importingKit = $state(false);

  async function importSpringKit() {
    const pid = app.activeProjectId;
    if (!pid || importingKit) return;
    const existed = scripts.find((s) => s.name === SPRINGBOOT_COMMON_LIBRARY.name);
    if (existed) {
      applySelect(existed);
      app.toast("项目已包含该工具库，已为你选中（左侧可勾选启用）", "ok");
      return;
    }
    importingKit = true;
    try {
      const maxSort = scripts.reduce((m, s) => Math.max(m, s.sortOrder), -1);
      const payload: CommonScript = {
        id: crypto.randomUUID(),
        projectId: pid,
        name: SPRINGBOOT_COMMON_LIBRARY.name,
        description: SPRINGBOOT_COMMON_LIBRARY.description,
        code: SPRINGBOOT_COMMON_LIBRARY.code,
        enabled: true,
        sortOrder: maxSort + 1,
        createdAt: 0,
        updatedAt: 0,
      };
      const saved = await api.saveCommonScript(payload);
      upsertLocal(saved);
      applySelect(saved);
      app.toast("已添加 SpringBoot 工具库公共脚本，接口脚本里可直接调用 SpringHttp.*", "ok");
    } catch (e) {
      app.toast("导入失败：" + errorText(e), "err");
    } finally {
      importingKit = false;
    }
  }

  async function toggleEnabled(s: CommonScript, on: boolean) {
    if (saving || mutating) return;
    const pid = app.activeProjectId;
    if (!pid) return;
    const prev = s.enabled;
    const snapshot: CommonScript = { ...s, enabled: on };
    s.enabled = on;
    const seq = ++opSeq;
    mutating = true;
    try {
      const saved = await api.saveCommonScript(snapshot);
      if (seq !== opSeq || app.activeProjectId !== pid) return;
      upsertLocal(saved);
      if (selectedId === saved.id) {
        enabled = saved.enabled !== false;
        baseEnabled = enabled;
      }
      app.toast((saved.enabled ? "已启用公共脚本：" : "已停用公共脚本：") + (saved.name || s.name), "ok");
    } catch (e) {
      if (seq === opSeq && app.activeProjectId === pid) {
        s.enabled = prev;
        app.toast("切换公共脚本状态失败：" + errorText(e), "err");
      }
    } finally {
      if (seq === opSeq) mutating = false;
    }
  }

  async function moveSelected(dir: -1 | 1) {
    if (saving || mutating || selectedId === null || selectedId === NEW_ID) return;
    const pid = app.activeProjectId;
    if (!pid) return;
    const index = scripts.findIndex((s) => s.id === selectedId);
    const target = index + dir;
    if (index < 0 || target < 0 || target >= scripts.length) return;

    const a = scripts[index];
    const b = scripts[target];
    const updates: CommonScript[] = [];
    if (a.sortOrder === b.sortOrder) {
      // 排序值相等时无法通过交换区分，按当前数组顺序基于索引重排，保证移动结果稳定
      const next = scripts.map((s) => ({ ...s }));
      const tmp = next[index];
      next[index] = next[target];
      next[target] = tmp;
      next.forEach((s, i) => {
        if (s.sortOrder !== i) updates.push({ ...s, sortOrder: i });
      });
    } else {
      updates.push({ ...a, sortOrder: b.sortOrder });
      updates.push({ ...b, sortOrder: a.sortOrder });
    }

    const seq = ++opSeq;
    mutating = true;
    try {
      for (const upd of updates) {
        await api.saveCommonScript(upd);
        if (seq !== opSeq || app.activeProjectId !== pid) return;
      }
      const list = await api.listCommonScripts(pid);
      if (seq !== opSeq || app.activeProjectId !== pid) return;
      scripts = sortScripts(list);
      app.toast("已调整脚本顺序", "ok");
    } catch (e) {
      if (seq === opSeq && app.activeProjectId === pid) {
        app.toast("调整脚本顺序失败：" + errorText(e), "err");
        try {
          const list = await api.listCommonScripts(pid);
          if (seq === opSeq && app.activeProjectId === pid) scripts = sortScripts(list);
        } catch {
          /* 忽略重载失败 */
        }
      }
    } finally {
      if (seq === opSeq) mutating = false;
    }
  }

  async function onDeleteClick() {
    const id = selectedId;
    if (!id || id === NEW_ID) return;
    if (confirmDeleteId !== id) {
      armDelete(id);
      return;
    }
    resetConfirm();
    const pid = app.activeProjectId;
    if (!pid) return;
    const idx = scripts.findIndex((s) => s.id === id);
    const seq = ++opSeq;
    mutating = true;
    try {
      await api.deleteCommonScript(id);
      if (seq !== opSeq || app.activeProjectId !== pid) return;
      app.toast("公共脚本已删除", "ok");
      const list = await loadScripts(pid);
      if (seq !== opSeq || app.activeProjectId !== pid) return;
      const next = list[idx] ?? list[idx - 1] ?? null;
      if (next) {
        applySelect(next);
      } else {
        selectedId = null;
        resetDraft();
      }
    } catch (e) {
      if (seq === opSeq && app.activeProjectId === pid) {
        app.toast("删除公共脚本失败：" + errorText(e), "err");
      }
    } finally {
      if (seq === opSeq) mutating = false;
    }
  }

  onDestroy(() => {
    resetConfirm();
    listSeq++;
    opSeq++;
  });
</script>

<div class="sl">
  <aside class="lib-list" aria-label="公共脚本列表">
    <div class="list-head">
      <span class="list-title">
        <span class="list-ico"><Icon name="code" size={13} /></span>
        公共脚本
        <span class="pill num">{scripts.length}</span>
      </span>
      <button
        type="button"
        class="icon-btn sm"
        onclick={() => void refreshList()}
        disabled={loading || !app.activeProjectId}
        title="刷新"
        aria-label="刷新公共脚本列表"
      >
        <span class={["spin-wrap", { spinning: loading }]}><Icon name="refresh" size={14} /></span>
      </button>
    </div>

    <div class="list-search">
      <Icon name="search" size={13} />
      <input
        bind:value={query}
        placeholder="搜索名称、说明或代码…"
        aria-label="搜索公共脚本"
        spellcheck="false"
        autocomplete="off"
      />
      {#if query}
        <button type="button" class="search-clear" onclick={() => (query = "")} title="清空搜索" aria-label="清空搜索">
          <Icon name="close" size={11} />
        </button>
      {/if}
    </div>

    <button
      type="button"
      class="btn btn-primary btn-sm new-btn"
      onclick={newScript}
      disabled={!app.activeProjectId || busy}
    >
      <Icon name="plus" size={13} /> 新建公共脚本
    </button>
    <button
      type="button"
      class="btn btn-sm kit-btn"
      onclick={() => void importSpringKit()}
      disabled={!app.activeProjectId || busy || importingKit}
      title="一键添加 SpringHttp 工具库（Bearer / 租户 / MD5 / HMAC / AES / 业务解包），随后接口脚本写 SpringHttp.bearer() 一行即可"
    >
      <Icon name="wand" size={12} /> {importingKit ? "导入中…" : "内置 SpringBoot 工具库"}
    </button>

    {#if loadErr}
      <div class="list-err" title={loadErr}>
        <Icon name="warning" size={12} />
        <span>{loadErr}</span>
        <button
          type="button"
          class="icon-btn sm err-retry"
          onclick={() => void refreshList()}
          title="重试"
          aria-label="重试加载公共脚本"
        >
          <Icon name="refresh" size={12} />
        </button>
      </div>
    {/if}

    {#if loading && scripts.length === 0}
      <div class="list-loading" aria-label="正在加载公共脚本">
        <span class="skeleton sk-row"></span>
        <span class="skeleton sk-row"></span>
        <span class="skeleton sk-row"></span>
      </div>
    {:else if !app.activeProjectId}
      <div class="list-empty">
        <span class="empty-ico"><Icon name="layers" size={18} /></span>
        <p class="empty-title">请先选择项目</p>
        <p class="hint">选择项目后即可管理该项目的公共脚本</p>
      </div>
    {:else if scripts.length === 0}
      <div class="list-empty">
        <span class="empty-ico"><Icon name="code" size={18} /></span>
        <p class="empty-title">暂无公共脚本</p>
        <p class="hint">点击上方「新建公共脚本」编写可复用的工具函数</p>
      </div>
    {:else if filtered.length === 0}
      <div class="list-empty">
        <span class="empty-ico"><Icon name="search" size={18} /></span>
        <p class="empty-title">没有匹配的脚本</p>
        <p class="hint">试试其他关键词</p>
        <button type="button" class="btn btn-ghost btn-sm" onclick={() => (query = "")}>清空搜索</button>
      </div>
    {:else}
      <div class="items-scroll">
        {#each filtered as s (s.id)}
          <div class={["sc-item", { active: selectedId === s.id }]}>
            <button type="button" class="sc-main" onclick={() => selectScript(s)} title={s.name || "未命名脚本"}>
              <span class={["sc-dot", { on: s.enabled }]} aria-hidden="true"></span>
              <span class="sc-txt">
                <span class="sc-name">{s.name || "未命名脚本"}</span>
                <span class="sc-meta num">{lineCount(s.code ?? "")} 行 · {(s.code ?? "").length} 字符</span>
              </span>
              {#if selectedId === s.id && dirty}
                <span class="sc-unsaved" title="有未保存的修改"></span>
              {/if}
            </button>
            <label class="switch sc-switch" title={s.enabled ? "点击停用" : "点击启用"}>
              <input
                type="checkbox"
                checked={s.enabled}
                aria-label={s.enabled ? "停用公共脚本 " + (s.name || "未命名脚本") : "启用公共脚本 " + (s.name || "未命名脚本")}
                onchange={(e) => void toggleEnabled(s, e.currentTarget.checked)}
                disabled={busy}
              />
              <span class="track"></span>
            </label>
          </div>
        {/each}
      </div>
    {/if}
  </aside>

  <section class="lib-editor">
    {#if app.nodeStatus && !app.nodeStatus.available}
      <div class="node-env-bar" data-testid="library-node-hint">
        <Icon name="info" size={13} />
        <span class="neb-txt">公共脚本库在本机 Node.js 中执行，当前未检测到 Node.js（纯接口调试与断言不受影响）。</span>
        <button type="button" class="btn btn-subtle btn-sm" data-testid="library-open-node-guide" onclick={() => app.openNodeGuide()}>
          安装 Node.js / 指定路径
        </button>
        <button type="button" class="btn btn-ghost btn-sm" onclick={() => app.refreshNodeStatus(true)}>重新检测</button>
      </div>
    {/if}
    <div class="doc-card card">
      <div class="doc-head">
        <span class="doc-ico"><Icon name="info" size={13} /></span>
        <h4>公共脚本如何生效</h4>
      </div>
      <ul class="doc-list">
        <li>
          启用后会按排序顺序拼接在接口<b>「前置脚本 / 后置脚本」之前</b>执行，所有脚本在同一个沙箱中运行，定义的函数与变量可被接口脚本直接调用。<b>公共脚本等同本机代码，请只使用可信来源的脚本。</b>
        </li>
        <li>
          启用后对项目内所有接口生效；修改后对之后新执行的请求生效。单次执行超时 <b>8 秒</b>，脚本抛错会使本次请求失败。
        </li>
      </ul>
      <div class="doc-api">
        <span class="doc-api-title">可用 API</span>
        <div class="doc-chips">
          <code>pm.request</code>
          <code>pm.response</code>
          <code>pm.variables</code>
          <code>pm.environment</code>
          <code>pm.globals</code>
          <code>pm.variables.replaceIn()</code>
          <code>console.*</code>
        </div>
      </div>
    </div>

    {#if !app.activeProjectId}
      <div class="ed-empty">
        <span class="empty-ico"><Icon name="layers" size={20} /></span>
        <p class="empty-title">请先选择项目</p>
        <p class="hint">选择项目后即可创建与管理公共脚本</p>
      </div>
    {:else if selectedId === null}
      <div class="ed-empty">
        {#if loading}
          <span class="spin"><Icon name="loader" size={16} /></span>
          <p class="empty-title">正在加载公共脚本…</p>
        {:else}
          <span class="empty-ico"><Icon name="terminal" size={20} /></span>
          <p class="empty-title">{scripts.length === 0 ? "还没有公共脚本" : "选择左侧脚本，或新建一个公共脚本"}</p>
          <p class="hint">
            {scripts.length === 0 ? "创建公共脚本，集中定义接口脚本可复用的工具函数" : "公共脚本会在接口前置 / 后置脚本之前执行，同一沙箱共享函数"}
          </p>
          <button type="button" class="btn btn-primary" onclick={newScript} disabled={busy}>
            <Icon name="plus" size={13} /> 新建公共脚本
          </button>
        {/if}
      </div>
    {:else}
      <div class="ed-panel">
        <div class="ed-head">
          <div class="ed-title">
            <span class="ed-ico"><Icon name="terminal" size={15} /></span>
            <div class="ed-title-txt">
              <h4>{isNew ? "新建公共脚本" : name.trim() || "未命名脚本"}</h4>
              <span class="ed-sub">{isNew ? "尚未保存" : enabled ? "已启用 · 对所有接口生效" : "已停用 · 不参与执行"}</span>
            </div>
            {#if saving}
              <span class="tag"><span class="spin"><Icon name="loader" size={11} /></span>保存中…</span>
            {:else if dirty}
              <span class="tag warn"><span class="dirty-dot" aria-hidden="true"></span>未保存</span>
            {:else}
              <span class="tag ok"><Icon name="checkCircle" size={11} /> 已保存</span>
            {/if}
          </div>
          <div class="ed-actions">
            <button
              type="button"
              class="icon-btn sm"
              onclick={() => void moveSelected(-1)}
              disabled={!canMoveUp}
              title="上移"
              aria-label="上移公共脚本"
            >
              <Icon name="arrowUp" size={14} />
            </button>
            <button
              type="button"
              class="icon-btn sm"
              onclick={() => void moveSelected(1)}
              disabled={!canMoveDown}
              title="下移"
              aria-label="下移公共脚本"
            >
              <Icon name="arrowDown" size={14} />
            </button>
            <span class="ed-sep" aria-hidden="true"></span>
            <button
              type="button"
              class="btn btn-ghost btn-sm"
              onclick={insertExample}
              disabled={busy}
              title="代码为空时填入示例代码，已有代码时追加到末尾"
            >
              <Icon name="sparkles" size={13} /> 插入示例
            </button>
            {#if isNew}
              <button type="button" class="btn btn-ghost btn-sm" onclick={cancelNew} disabled={saving}>
                <Icon name="close" size={13} /> 取消
              </button>
            {:else}
              <button
                type="button"
                class={["btn", "btn-sm", confirmDelete ? "btn-danger" : "btn-ghost"]}
                onclick={onDeleteClick}
                disabled={busy}
              >
                <Icon name={confirmDelete ? "warning" : "trash"} size={13} /> {confirmDelete ? "确认删除？" : "删除"}
              </button>
            {/if}
            <button type="button" class="btn btn-primary btn-sm" onclick={saveCurrent} disabled={busy || !dirty}>
              {#if saving}
                <span class="spin"><Icon name="loader" size={12} /></span>
              {:else}
                <Icon name="save" size={12} />
              {/if}
              {saving ? "保存中…" : "保存"}
            </button>
          </div>
        </div>

        <div class="ed-form">
          <label class="field">
            <span class="field-lbl">名称 <i aria-hidden="true">*</i></span>
            <input
              class="input"
              bind:value={name}
              placeholder="例如：通用请求工具"
              aria-label="脚本名称"
              spellcheck="false"
              autocomplete="off"
              disabled={saving}
            />
          </label>
          <label class="field">
            <span class="field-lbl">描述</span>
            <input
              class="input"
              bind:value={description}
              placeholder="可选：说明该脚本提供哪些工具函数"
              aria-label="脚本描述"
              spellcheck="false"
              autocomplete="off"
              disabled={saving}
            />
          </label>
          <label class="switch ed-switch">
            <input type="checkbox" bind:checked={enabled} aria-label="启用公共脚本" disabled={saving} />
            <span class="track"></span>
            <span class="ed-switch-txt">
              <b>启用此公共脚本</b>
              <span class="hint">启用后按排序顺序在接口前置 / 后置脚本之前执行</span>
            </span>
          </label>
          <div class="code-field">
            <div class="code-head">
              <label class="field-lbl" for="sl-code">脚本代码</label>
              <span class={["code-count", "num", { over: codeTooLong }]}>{code.length} / {CODE_MAX} 字符</span>
            </div>
            <textarea
              id="sl-code"
              bind:this={codeEl}
              class="code-area mono"
              bind:value={code}
              spellcheck="false"
              autocomplete="off"
              autocapitalize="off"
              aria-label="公共脚本代码"
              placeholder={CODE_PLACEHOLDER}
              onkeydown={onCodeKeydown}
              disabled={saving}
            ></textarea>
            <span class="hint code-tip">在顶层作用域定义的函数和变量可被当前请求的接口脚本直接调用；在编辑区内按 Tab 插入两个空格。</span>
          </div>
        </div>
      </div>
    {/if}
  </section>
</div>

<style>
  .node-env-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 10px;
    margin-bottom: 8px;
    border-radius: var(--r-sm);
    border: 1px solid rgba(245, 158, 11, 0.32);
    background: rgba(245, 158, 11, 0.08);
    color: var(--text);
    font-size: 12px;
  }
  .neb-txt {
    flex: 1;
    min-width: 0;
  }

  @keyframes sl-spin {
    to {
      transform: rotate(360deg);
    }
  }
  .spin {
    display: inline-flex;
    animation: sl-spin 0.9s linear infinite;
  }
  .spin-wrap {
    display: inline-flex;
  }
  .spin-wrap.spinning {
    animation: sl-spin 0.9s linear infinite;
  }

  .sl {
    height: 100%;
    min-height: 0;
    display: grid;
    grid-template-columns: 284px minmax(0, 1fr);
    gap: var(--sp-6);
  }
  .lib-list {
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    padding: var(--sp-4);
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
  }
  .list-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    padding: var(--sp-1) var(--sp-2) var(--sp-3);
    border-bottom: 1px solid var(--divider);
  }
  .list-title {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-3);
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    color: var(--text-dim);
  }
  .list-ico {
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
  .list-search {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    height: 32px;
    padding: 0 var(--sp-4);
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-1);
    color: var(--text-faint);
    transition:
      border-color var(--dur-1) var(--ease),
      box-shadow var(--dur-2) var(--ease),
      background var(--dur-1) var(--ease);
  }
  .list-search:hover {
    border-color: var(--border-strong);
  }
  .list-search:focus-within {
    border-color: rgba(var(--accent-rgb), 0.65);
    background: var(--surface-2);
    box-shadow: var(--ring);
  }
  .list-search input {
    flex: 1;
    min-width: 0;
    height: 100%;
    border: 0;
    background: transparent;
    color: var(--text);
    font-size: var(--text-sm);
    outline: none;
  }
  .list-search input::placeholder {
    color: var(--text-faint);
  }
  .search-clear {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    flex-shrink: 0;
    padding: 0;
    border: 0;
    border-radius: var(--r-full);
    background: var(--surface-3);
    color: var(--text-dim);
    cursor: pointer;
    transition:
      background var(--dur-1) var(--ease),
      color var(--dur-1) var(--ease);
  }
  .search-clear:hover {
    background: var(--hover);
    color: var(--text);
  }
  .new-btn {
    width: 100%;
  }
  .kit-btn {
    width: 100%;
    margin-top: 6px;
  }
  .list-err {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-3) var(--sp-4);
    border-radius: var(--r-sm);
    background: rgba(251, 113, 133, 0.1);
    border: 1px solid rgba(251, 113, 133, 0.25);
    color: var(--danger);
    font-size: var(--text-xs);
  }
  .list-err span {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .err-retry {
    flex-shrink: 0;
    color: var(--danger);
  }
  .list-loading {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-2);
  }
  .sk-row {
    display: block;
    height: 52px;
    border-radius: var(--r-md);
  }
  .list-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-9) var(--sp-5);
    text-align: center;
  }
  .empty-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    border-radius: var(--r-lg);
    background: var(--surface-2);
    border: 1px solid var(--border);
    color: var(--text-faint);
  }
  .empty-title {
    margin: 0;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .list-empty .hint,
  .ed-empty .hint {
    margin: 0;
  }
  .items-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding-right: var(--sp-1);
  }
  .sc-item {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-2) var(--sp-3) var(--sp-2) var(--sp-2);
    border-radius: var(--r-md);
    border: 1px solid transparent;
    background: transparent;
    transition:
      background var(--dur-1) var(--ease),
      border-color var(--dur-1) var(--ease);
  }
  .sc-item::before {
    content: "";
    position: absolute;
    left: 0;
    top: 8px;
    bottom: 8px;
    width: 2.5px;
    border-radius: var(--r-full);
    background: var(--grad-line-v);
    opacity: 0;
    transform: scaleY(0.4);
    transition:
      opacity var(--dur-2) var(--ease),
      transform var(--dur-2) var(--ease);
  }
  .sc-item:hover {
    background: var(--hover);
  }
  .sc-item.active {
    background: rgba(var(--accent-rgb), 0.13);
    border-color: rgba(var(--accent-rgb), 0.32);
    box-shadow: inset 0 1px 0 rgba(var(--tint), 0.06);
  }
  .sc-item.active::before {
    opacity: 1;
    transform: scaleY(1);
  }
  .sc-main {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    flex: 1;
    min-width: 0;
    padding: var(--sp-2) var(--sp-2);
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }
  .sc-main:focus-visible {
    outline: none;
    box-shadow: var(--ring);
  }
  .sc-dot {
    width: 7px;
    height: 7px;
    flex-shrink: 0;
    border-radius: var(--r-full);
    background: var(--text-faint);
    opacity: 0.55;
    transition:
      background var(--dur-1) var(--ease),
      box-shadow var(--dur-2) var(--ease),
      opacity var(--dur-1) var(--ease);
  }
  .sc-dot.on {
    background: var(--ok);
    opacity: 1;
    box-shadow: 0 0 0 3px rgba(52, 211, 153, 0.16);
  }
  .sc-txt {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1;
    min-width: 0;
  }
  .sc-name {
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sc-item.active .sc-name {
    color: var(--text-strong);
    font-weight: var(--weight-semibold);
  }
  .sc-meta {
    font-size: var(--text-2xs);
    color: var(--text-faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sc-unsaved {
    width: 6px;
    height: 6px;
    flex-shrink: 0;
    border-radius: var(--r-full);
    background: var(--warn);
  }
  .sc-switch {
    flex-shrink: 0;
  }
  .sc-switch input:disabled + .track {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .lib-editor {
    min-height: 0;
    overflow-y: auto;
    padding-right: var(--sp-2);
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
  }
  .doc-card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-4) var(--sp-5);
  }
  .doc-head {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
  }
  .doc-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    flex-shrink: 0;
    border-radius: var(--r-sm);
    background: var(--accent-soft);
    border: 1px solid var(--accent-border);
    color: var(--accent-ink);
  }
  .doc-head h4 {
    margin: 0;
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
  }
  .doc-list {
    margin: 0;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: var(--text-xs);
    line-height: var(--lh-base);
    color: var(--text-dim);
  }
  .doc-list b {
    color: var(--text);
    font-weight: var(--weight-semibold);
  }
  .doc-api {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    flex-wrap: wrap;
  }
  .doc-api-title {
    padding-top: 2px;
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    color: var(--text-faint);
    white-space: nowrap;
  }
  .doc-chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .doc-chips code {
    display: inline-flex;
    align-items: center;
    height: 20px;
    padding: 0 6px;
    border-radius: var(--r-xs);
    border: 1px solid var(--border);
    background: var(--inset);
    color: var(--text-code);
    font-family: var(--mono);
    font-size: var(--text-2xs);
    white-space: nowrap;
  }

  .ed-empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--sp-4);
    padding: 56px 20px;
    text-align: center;
    border: 1px dashed var(--border-strong);
    border-radius: var(--r-lg);
    background: var(--surface-1);
  }
  .ed-empty .empty-title {
    font-size: var(--text-md);
    color: var(--text-dim);
  }
  .ed-panel {
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
  }
  .ed-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-4);
    flex-wrap: wrap;
    padding: var(--sp-4) var(--sp-5);
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
  }
  .ed-title {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    min-width: 0;
    flex-wrap: wrap;
  }
  .ed-ico {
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
  }
  .ed-title-txt {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .ed-title-txt h4 {
    margin: 0;
    max-width: 240px;
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    line-height: var(--lh-tight);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ed-sub {
    font-size: var(--text-2xs);
    color: var(--text-faint);
    white-space: nowrap;
  }
  .ed-title .tag {
    flex-shrink: 0;
    height: 20px;
    font-size: var(--text-2xs);
  }
  .dirty-dot {
    display: inline-block;
    width: 6px;
    height: 6px;
    border-radius: var(--r-full);
    background: currentColor;
  }
  .ed-actions {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    flex-wrap: wrap;
  }
  .ed-sep {
    width: 1px;
    height: 18px;
    background: var(--divider);
    margin: 0 2px;
  }
  .ed-form {
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
    padding: var(--sp-5) var(--sp-6);
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }
  .field-lbl {
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    color: var(--text-dim);
  }
  .field-lbl i {
    margin-left: 2px;
    font-style: normal;
    color: var(--danger);
  }
  .ed-switch {
    align-items: flex-start;
    gap: var(--sp-4);
    padding: var(--sp-4);
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-2);
  }
  .ed-switch .track {
    margin-top: 2px;
  }
  .ed-switch-txt {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .ed-switch-txt b {
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--text);
  }
  .code-field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .code-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
  }
  .code-count {
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .code-count.over {
    color: var(--danger);
    font-weight: var(--weight-semibold);
  }
  .code-area {
    width: 100%;
    min-height: 280px;
    height: clamp(280px, 40vh, 480px);
    padding: var(--sp-4) var(--sp-5);
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--inset);
    color: var(--text-code);
    font-family: var(--mono);
    font-size: var(--text-sm);
    line-height: var(--lh-loose);
    tab-size: 2;
    resize: vertical;
    outline: none;
    transition:
      border-color var(--dur-1) var(--ease),
      box-shadow var(--dur-2) var(--ease),
      background var(--dur-1) var(--ease);
  }
  .code-area::placeholder {
    color: var(--text-faint);
  }
  .code-area:hover {
    border-color: var(--border-strong);
  }
  .code-area:focus {
    border-color: rgba(var(--accent-rgb), 0.65);
    background: var(--surface-1);
    box-shadow: var(--ring);
  }
  .code-area:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }
  .code-tip {
    display: block;
  }

  @media (max-width: 860px) {
    .sl {
      grid-template-columns: 224px minmax(0, 1fr);
      gap: var(--sp-4);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .spin,
    .spin-wrap.spinning {
      animation: none;
    }
    .list-search,
    .search-clear,
    .sc-item,
    .sc-item::before,
    .sc-dot,
    .code-area {
      transition: none;
    }
  }
</style>
