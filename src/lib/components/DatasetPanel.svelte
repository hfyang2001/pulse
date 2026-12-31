<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import type { TestDataset } from "../types";
  import { parseCsv, toCsv } from "../csv";
  import Icon from "./Icon.svelte";

  let datasets = $state<TestDataset[]>([]);
  let loading = $state(false);
  let listErr = $state<string | null>(null);
  let search = $state("");
  let selectedId = $state<string | null>(null);

  let draftOpen = $state(false);
  let draftId = $state<string | null>(null);
  let draftName = $state("");
  let draftDescription = $state("");
  let columns = $state<string[]>([]);
  let rows = $state<string[][]>([]);
  let createdAt = 0;
  let updatedAt = 0;
  let dirty = $state(false);
  let saving = $state(false);

  let importOpen = $state(false);
  let importArm = $state(false);
  let csvText = $state("");

  let pendingSwitchId = $state<string | null>(null);
  let newArmed = $state(false);
  let armTimer: number | null = null;

  let armedDeleteId = $state<string | null>(null);
  let deleteTimer: number | null = null;

  let listSeq = 0;
  let destroyed = false;

  const filtered = $derived.by(() => {
    const q = search.trim().toLowerCase();
    if (!q) return datasets;
    return datasets.filter(
      (d) => d.name.toLowerCase().includes(q) || (d.description ?? "").toLowerCase().includes(q),
    );
  });
  const colCount = $derived(columns.length);
  const rowCount = $derived(rows.length);
  const hasProject = $derived(app.activeProjectId !== null);

  function inputValue(e: Event): string {
    const t = e.currentTarget;
    if (t instanceof HTMLInputElement || t instanceof HTMLTextAreaElement) return t.value;
    return "";
  }

  function touch() {
    dirty = true;
    importArm = false;
  }

  function onNameInput(e: Event) {
    draftName = inputValue(e);
    touch();
  }

  function onDescInput(e: Event) {
    draftDescription = inputValue(e);
    touch();
  }

  function onSearchInput(e: Event) {
    search = inputValue(e);
  }

  function onCsvInput(e: Event) {
    csvText = inputValue(e);
    importArm = false;
  }

  function onColumnInput(ci: number, e: Event) {
    if (ci < 0 || ci >= columns.length) return;
    columns[ci] = inputValue(e);
    touch();
  }

  function onCellInput(ri: number, ci: number, e: Event) {
    if (ri < 0 || ri >= rows.length || ci < 0 || ci >= columns.length) return;
    rows[ri][ci] = inputValue(e);
    touch();
  }

  function colLabel(ci: number): string {
    const name = columns[ci]?.trim() ?? "";
    return name === "" ? "col" + (ci + 1) : name;
  }

  function clearArmTimer() {
    if (armTimer !== null) {
      window.clearTimeout(armTimer);
      armTimer = null;
    }
  }

  function clearDiscardArm() {
    pendingSwitchId = null;
    newArmed = false;
    clearArmTimer();
  }

  function armDiscard() {
    clearArmTimer();
    armTimer = window.setTimeout(() => {
      pendingSwitchId = null;
      newArmed = false;
      armTimer = null;
    }, 3500);
  }

  function resetDeleteArm() {
    armedDeleteId = null;
    if (deleteTimer !== null) {
      window.clearTimeout(deleteTimer);
      deleteTimer = null;
    }
  }

  function armDelete(id: string) {
    if (deleteTimer !== null) window.clearTimeout(deleteTimer);
    armedDeleteId = id;
    deleteTimer = window.setTimeout(() => {
      armedDeleteId = null;
      deleteTimer = null;
    }, 3500);
  }

  function clearDraft() {
    draftOpen = false;
    selectedId = null;
    draftId = null;
    draftName = "";
    draftDescription = "";
    columns = [];
    rows = [];
    createdAt = 0;
    updatedAt = 0;
    dirty = false;
    importOpen = false;
    importArm = false;
    csvText = "";
  }

  function loadDraft(d: TestDataset) {
    selectedId = d.id;
    draftId = d.id;
    draftName = d.name ?? "";
    draftDescription = d.description ?? "";
    const srcCols = Array.isArray(d.columns) ? d.columns : [];
    columns = srcCols.map((c) => String(c ?? ""));
    const width = columns.length;
    rows = (Array.isArray(d.rows) ? d.rows : []).map((r) => {
      const out: string[] = [];
      for (let i = 0; i < width; i++) out.push(r && r[i] != null ? String(r[i]) : "");
      return out;
    });
    createdAt = d.createdAt ?? 0;
    updatedAt = d.updatedAt ?? 0;
    draftOpen = true;
    dirty = false;
    importOpen = false;
    importArm = false;
    csvText = "";
  }

  function selectNow(d: TestDataset) {
    clearDiscardArm();
    loadDraft(d);
  }

  function createNew() {
    clearDiscardArm();
    selectedId = null;
    draftOpen = true;
    draftId = null;
    draftName = "";
    draftDescription = "";
    columns = [];
    rows = [];
    createdAt = 0;
    updatedAt = 0;
    dirty = false;
    importOpen = false;
    importArm = false;
    csvText = "";
  }

  function onSelect(d: TestDataset) {
    if (draftOpen && draftId === d.id) {
      if (pendingSwitchId) clearDiscardArm();
      return;
    }
    if (dirty && draftOpen) {
      if (pendingSwitchId === d.id) {
        selectNow(d);
      } else {
        newArmed = false;
        pendingSwitchId = d.id;
        armDiscard();
      }
      return;
    }
    selectNow(d);
  }

  function onNewClick() {
    if (dirty && draftOpen) {
      if (newArmed) {
        createNew();
      } else {
        pendingSwitchId = null;
        newArmed = true;
        armDiscard();
      }
      return;
    }
    createNew();
  }

  async function loadDatasets(pid: string | null) {
    const seq = ++listSeq;
    listErr = null;
    if (!pid) {
      datasets = [];
      loading = false;
      return;
    }
    loading = true;
    try {
      const list = await api.listDatasets(pid);
      if (seq !== listSeq || destroyed) return;
      datasets = Array.isArray(list) ? list : [];
      if (draftId && !datasets.some((d) => d.id === draftId)) {
        clearDraft();
      }
      if (selectedId && !datasets.some((d) => d.id === selectedId)) {
        selectedId = null;
      }
      if (pendingSwitchId && !datasets.some((d) => d.id === pendingSwitchId)) {
        pendingSwitchId = null;
      }
    } catch (e) {
      if (seq === listSeq && !destroyed) {
        listErr = errorText(e);
        app.toast("加载数据集失败：" + listErr, "err");
      }
    } finally {
      if (seq === listSeq) loading = false;
    }
  }

  $effect(() => {
    const pid = app.activeProjectId;
    untrack(() => {
      listSeq++;
      resetDeleteArm();
      clearDiscardArm();
      clearDraft();
      datasets = [];
      search = "";
      loading = false;
      void loadDatasets(pid);
    });
  });

  function uniqueColumnName(base: string, used: Set<string>): string {
    if (!used.has(base)) {
      used.add(base);
      return base;
    }
    let n = 2;
    while (used.has(base + "_" + n)) n++;
    const name = base + "_" + n;
    used.add(name);
    return name;
  }

  function normalizedColumns(): { cols: string[]; changed: boolean } {
    const used = new Set<string>();
    let changed = false;
    const cols = columns.map((c, i) => {
      const trimmed = c.trim();
      if (trimmed === "") changed = true;
      const base = trimmed === "" ? "col" + (i + 1) : trimmed;
      const unique = uniqueColumnName(base, used);
      if (unique !== c) changed = true;
      return unique;
    });
    return { cols, changed };
  }

  function addColumn() {
    const used = new Set(columns.map((c) => c.trim()));
    let n = columns.length + 1;
    let name = "col" + n;
    while (used.has(name)) {
      n++;
      name = "col" + n;
    }
    columns.push(name);
    for (const r of rows) r.push("");
    touch();
  }

  function removeColumn(ci: number) {
    if (ci < 0 || ci >= columns.length) return;
    columns.splice(ci, 1);
    for (const r of rows) r.splice(ci, 1);
    touch();
  }

  function addRow() {
    if (columns.length === 0) return;
    rows.push(columns.map(() => ""));
    touch();
  }

  function duplicateLastRow() {
    if (columns.length === 0 || rows.length === 0) return;
    const last = rows[rows.length - 1];
    rows.push(columns.map((_, i) => last[i] ?? ""));
    touch();
  }

  function removeRow(ri: number) {
    if (ri < 0 || ri >= rows.length) return;
    rows.splice(ri, 1);
    touch();
  }

  function toggleImport() {
    importOpen = !importOpen;
    importArm = false;
  }

  function closeImport() {
    importOpen = false;
    importArm = false;
  }

  function applyImport() {
    if (csvText.trim() === "") {
      app.toast("请先粘贴 CSV 内容", "err");
      return;
    }
    try {
      const parsed = parseCsv(csvText);
      if (parsed.length === 0) {
        app.toast("CSV 解析失败：未找到有效数据", "err");
        return;
      }
      const used = new Set<string>();
      const cols = parsed[0].map((h, i) => {
        const t = h.trim();
        const base = t === "" ? "col" + (i + 1) : t;
        return uniqueColumnName(base, used);
      });
      if (cols.length === 0) {
        app.toast("CSV 解析失败：未找到列名", "err");
        return;
      }
      const dataRows = parsed.slice(1).map((r) => cols.map((_, i) => r[i] ?? ""));
      const hasContent = columns.length > 0 || rows.length > 0;
      if (hasContent && !importArm) {
        importArm = true;
        return;
      }
      columns = cols;
      rows = dataRows;
      importArm = false;
      importOpen = false;
      csvText = "";
      dirty = true;
      app.toast("已导入 CSV：" + cols.length + " 列 × " + dataRows.length + " 行", "ok");
    } catch (e) {
      app.toast("CSV 解析失败：" + errorText(e), "err");
    }
  }

  async function copyCsv() {
    if (columns.length === 0) {
      app.toast("暂无可复制的列", "err");
      return;
    }
    const { cols } = normalizedColumns();
    const text = toCsv(cols, rows);
    try {
      if (!navigator.clipboard || typeof navigator.clipboard.writeText !== "function") {
        throw new Error("当前环境不支持剪贴板");
      }
      await navigator.clipboard.writeText(text);
      app.toast("已复制 CSV（" + rows.length + " 行 × " + cols.length + " 列）", "ok");
    } catch (e) {
      app.toast("复制 CSV 失败：" + errorText(e), "err");
    }
  }

  async function save() {
    if (saving) return;
    const pid = app.activeProjectId;
    if (!pid) {
      app.toast("请先选择项目", "err");
      return;
    }
    const name = draftName.trim();
    if (!name) {
      app.toast("请输入数据集名称", "err");
      return;
    }
    if (columns.length === 0) {
      app.toast("至少需要一列，请添加列或导入 CSV", "err");
      return;
    }
    const { cols, changed } = normalizedColumns();
    const fixedRows = rows.map((r) => cols.map((_, i) => (r && r[i] != null ? String(r[i]) : "")));
    columns = cols;
    rows = fixedRows;
    const payload: TestDataset = {
      id: draftId ?? crypto.randomUUID(),
      projectId: pid,
      name,
      description: draftDescription.trim(),
      columns: cols,
      rows: fixedRows,
      createdAt: draftId ? createdAt : 0,
      updatedAt: draftId ? updatedAt : 0,
    };
    saving = true;
    try {
      const saved = await api.saveDataset(payload);
      if (destroyed || app.activeProjectId !== pid) return;
      const exists = datasets.some((d) => d.id === saved.id);
      datasets = exists
        ? datasets.map((d) => (d.id === saved.id ? saved : d))
        : [saved, ...datasets];
      clearDiscardArm();
      loadDraft(saved);
      app.toast(changed ? "数据集已保存（已自动整理列名）" : "数据集已保存", "ok");
    } catch (e) {
      if (!destroyed) app.toast("保存数据集失败：" + errorText(e), "err");
    } finally {
      saving = false;
    }
  }

  async function onDelete(id: string) {
    if (armedDeleteId !== id) {
      armDelete(id);
      return;
    }
    resetDeleteArm();
    const wasDraft = draftId === id;
    const idx = datasets.findIndex((d) => d.id === id);
    try {
      await api.deleteDataset(id);
      app.toast("数据集已删除", "ok");
    } catch (e) {
      app.toast("删除数据集失败：" + errorText(e), "err");
      return;
    }
    if (destroyed) return;
    datasets = datasets.filter((d) => d.id !== id);
    if (wasDraft) {
      clearDiscardArm();
      clearDraft();
    }
    await loadDatasets(app.activeProjectId);
    if (destroyed) return;
    if (wasDraft && datasets.length > 0) {
      const nextIdx = Math.min(idx < 0 ? 0 : idx, datasets.length - 1);
      const next = datasets[nextIdx];
      if (next) selectNow(next);
    }
  }

  onDestroy(() => {
    destroyed = true;
    listSeq++;
    clearArmTimer();
    if (deleteTimer !== null) {
      window.clearTimeout(deleteTimer);
      deleteTimer = null;
    }
  });
</script>

<div class="dp">
  <div class="tip" role="note">
    <span class="tip-ico"><Icon name="info" size={13} /></span>
    <span class="tip-txt">
      数据集列名可在请求中以 <code>{"{{列名}}"}</code> 引用；在场景或测试计划中选择数据集后按行迭代，每行作为一组临时变量（最高优先级）。
    </span>
  </div>

  <div class="dp-body">
    <aside class="ds-list" aria-label="数据集列表">
      <div class="list-head">
        <span class="list-title">
          <span class="list-ico"><Icon name="database" size={13} /></span>
          数据集
          <span class="pill num">{filtered.length}</span>
        </span>
        <button
          type="button"
          class="icon-btn sm"
          onclick={() => loadDatasets(app.activeProjectId)}
          disabled={loading || !hasProject}
          title="刷新数据集列表"
          aria-label="刷新数据集列表"
        >
          <span class={["spin-wrap", { spinning: loading }]}><Icon name="refresh" size={14} /></span>
        </button>
      </div>

      <div class="list-tools">
        <button
          type="button"
          class={["btn btn-sm new-btn", newArmed ? "btn-danger" : "btn-subtle"]}
          onclick={onNewClick}
          disabled={!hasProject}
          title={hasProject ? "新建数据集" : "请先选择项目"}
        >
          <Icon name={newArmed ? "warning" : "plus"} size={13} />
          {newArmed ? "确认新建（放弃修改）" : "新建数据集"}
        </button>
        <div class="search">
          <Icon name="search" size={13} />
          <input
            class="search-input"
            type="text"
            placeholder="搜索名称或描述"
            value={search}
            oninput={onSearchInput}
            spellcheck="false"
            autocomplete="off"
            aria-label="搜索数据集"
          />
        </div>
      </div>

      {#if listErr}
        <div class="list-err" title={listErr}><Icon name="warning" size={12} /> <span>{listErr}</span></div>
      {/if}

      {#if !hasProject}
        <div class="list-empty">
          <span class="empty-ico"><Icon name="database" size={18} /></span>
          <p class="empty-title">请先选择项目</p>
          <p class="hint">选择项目后可管理该项目的数据集</p>
        </div>
      {:else if loading && datasets.length === 0}
        <div class="list-loading">
          <span class="skeleton sk-row"></span>
          <span class="skeleton sk-row"></span>
          <span class="skeleton sk-row"></span>
        </div>
      {:else if datasets.length === 0}
        <div class="list-empty">
          <span class="empty-ico"><Icon name="database" size={18} /></span>
          <p class="empty-title">暂无数据集</p>
          <p class="hint">点击「新建数据集」，或新建后从 CSV 导入数据</p>
        </div>
      {:else if filtered.length === 0}
        <div class="list-empty">
          <span class="empty-ico"><Icon name="search" size={18} /></span>
          <p class="empty-title">没有匹配的数据集</p>
          <p class="hint">试试其他关键词</p>
        </div>
      {:else}
        <div class="ds-scroll">
          {#each filtered as d (d.id)}
            <div class={["ds-item", { active: selectedId === d.id }]}>
              <button
                type="button"
                class="ds-main"
                onclick={() => onSelect(d)}
                title={d.name || "未命名数据集"}
              >
                <span class="ds-ico"><Icon name="database" size={14} /></span>
                <span class="ds-body">
                  <span class="ds-name">{d.name || "未命名数据集"}</span>
                  <span class="ds-meta num">{d.columns.length} 列 × {d.rows.length} 行</span>
                  {#if d.description}<span class="ds-desc">{d.description}</span>{/if}
                </span>
              </button>
              <button
                type="button"
                class={["ds-del", { confirm: armedDeleteId === d.id }]}
                onclick={() => onDelete(d.id)}
                title={armedDeleteId === d.id ? "再次点击确认删除数据集" : "删除数据集"}
                aria-label={armedDeleteId === d.id ? "确认删除数据集" : "删除数据集 " + (d.name || "")}
              >
                {#if armedDeleteId === d.id}
                  <Icon name="warning" size={11} /> 确认删除
                {:else}
                  <Icon name="trash" size={13} />
                {/if}
              </button>
            </div>
          {/each}
        </div>
      {/if}
    </aside>

    <section class="ds-edit">
      {#if !draftOpen}
        <div class="ed-empty">
          <span class="empty-ico"><Icon name="database" size={20} /></span>
          <p class="empty-title">
            {!hasProject ? "请先选择项目" : datasets.length === 0 ? "还没有数据集" : "选择左侧的数据集进行编辑"}
          </p>
          <p class="hint">
            {!hasProject
              ? "在顶部选择或创建一个项目后再管理测试数据集"
              : "可以点击「新建数据集」，再手动添加列与行，或从 CSV 导入表格数据"}
          </p>
          {#if hasProject}
            <button type="button" class="btn btn-subtle btn-sm" onclick={onNewClick}>
              <Icon name="plus" size={12} /> 新建数据集
            </button>
          {/if}
        </div>
      {:else}
        <div class="ed-head">
          <div class="ed-title">
            <span class="ed-ico"><Icon name="database" size={15} /></span>
            <div class="ed-title-txt">
              <h4 title={draftName.trim() || "未命名数据集"}>{draftName.trim() || "未命名数据集"}</h4>
              <div class="ed-sub">
                <span class="ed-stat num"><Icon name="grid" size={11} /> {colCount} 列 × {rowCount} 行</span>
                {#if draftId === null}
                  <span class="tag accent"><Icon name="sparkles" size={10} /> 新数据集</span>
                {/if}
                {#if dirty}
                  <span class="tag warn"><Icon name="edit" size={10} /> 未保存</span>
                {:else if draftId !== null}
                  <span class="tag ok"><Icon name="checkCircle" size={10} /> 已保存</span>
                {/if}
              </div>
            </div>
          </div>
          <div class="ed-actions">
            <button
              type="button"
              class={["btn btn-sm", importOpen ? "btn-subtle" : "btn-ghost"]}
              onclick={toggleImport}
              aria-expanded={importOpen}
            >
              <Icon name="upload" size={13} /> 导入 CSV
              <span class={["imp-caret", { open: importOpen }]}><Icon name="chevronDown" size={12} /></span>
            </button>
            <button
              type="button"
              class="btn btn-subtle btn-sm"
              onclick={copyCsv}
              disabled={columns.length === 0}
              title={columns.length === 0 ? "请先添加列或导入 CSV" : "复制当前列为 CSV 到剪贴板"}
            >
              <Icon name="copy" size={13} /> 复制 CSV
            </button>
            <button type="button" class="btn btn-primary btn-sm" onclick={save} disabled={saving}>
              {#if saving}
                <span class="spin"><Icon name="loader" size={13} /></span>
              {:else}
                <Icon name="save" size={13} />
              {/if}
              {saving ? "保存中…" : "保存"}
            </button>
          </div>
        </div>

        {#if dirty && (pendingSwitchId || newArmed)}
          <div class="discard-banner" role="status">
            <Icon name="warning" size={13} />
            <span>
              {newArmed
                ? "当前数据集有未保存的修改，再次点击「新建数据集」将放弃这些修改。"
                : "当前数据集有未保存的修改，再次点击左侧同一数据集将放弃修改并切换。"}
            </span>
          </div>
        {/if}

        {#if importOpen}
          <section class="import-panel">
            <div class="imp-head">
              <span class="section-title"><Icon name="upload" size={12} /> 从 CSV 导入</span>
              <span class="imp-warn"><Icon name="warning" size={11} /> 导入会替换当前列与行</span>
            </div>
            <textarea
              class="input mono imp-ta"
              rows="6"
              placeholder={"粘贴 CSV 内容，例如：\nname,email\ndemo,demo@example.com"}
              value={csvText}
              oninput={onCsvInput}
              spellcheck="false"
              aria-label="粘贴 CSV 内容"
            ></textarea>
            <div class="imp-foot">
              <span class="hint">
                第一行作为列名（去首尾空白，空列名自动命名为 colN，重复列名自动追加后缀），其余行作为数据行；支持双引号包裹及引号内的逗号、换行。
              </span>
              <div class="imp-actions">
                {#if importArm}
                  <span class="imp-confirm"><Icon name="warning" size={11} /> 再次点击将替换当前列与行</span>
                {/if}
                <button type="button" class="btn btn-ghost btn-sm" onclick={closeImport}>取消</button>
                <button
                  type="button"
                  class={["btn btn-sm", importArm ? "btn-danger" : "btn-subtle"]}
                  onclick={applyImport}
                  disabled={csvText.trim() === ""}
                >
                  <Icon name={importArm ? "warning" : "check"} size={12} />
                  {importArm ? "确认替换当前列与行？" : "解析并导入"}
                </button>
              </div>
            </div>
          </section>
        {/if}

        <div class="meta-grid">
          <label class="field">
            <span class="f-lbl">名称 <em class="f-req">*</em></span>
            <input
              class="input"
              type="text"
              placeholder="例如：登录测试数据"
              value={draftName}
              oninput={onNameInput}
              maxlength="80"
              aria-label="数据集名称"
            />
          </label>
          <label class="field">
            <span class="f-lbl">描述</span>
            <input
              class="input"
              type="text"
              placeholder="可选，说明数据集用途"
              value={draftDescription}
              oninput={onDescInput}
              aria-label="数据集描述"
            />
          </label>
        </div>

        <section class="ed-sec">
          <div class="sec-head">
            <span class="section-title"><Icon name="sliders" size={12} /> 列 <span class="pill num">{colCount}</span></span>
            <div class="sec-actions">
              <button type="button" class="btn btn-ghost btn-sm" onclick={addColumn} title="添加一列">
                <Icon name="plus" size={12} /> 添加列
              </button>
            </div>
          </div>
          {#if columns.length === 0}
            <div class="cols-empty">
              <Icon name="sliders" size={14} />
              <span>还没有列。点击「添加列」定义列名，或展开「导入 CSV」从表格数据快速生成。</span>
            </div>
          {:else}
            <div class="cols-grid">
              {#each columns as _col, ci (ci)}
                <div class="col-item">
                  <span class="col-idx num" title={"第 " + (ci + 1) + " 列"}>{ci + 1}</span>
                  <input
                    class="input input-sm col-input"
                    type="text"
                    value={columns[ci]}
                    oninput={(e) => onColumnInput(ci, e)}
                    placeholder={"col" + (ci + 1)}
                    aria-label={"第 " + (ci + 1) + " 列列名"}
                    spellcheck="false"
                  />
                  <button
                    type="button"
                    class="icon-btn sm danger"
                    onclick={() => removeColumn(ci)}
                    title="删除此列（同步删除所有行对应单元格）"
                    aria-label={"删除第 " + (ci + 1) + " 列"}
                  >
                    <Icon name="trash" size={13} />
                  </button>
                </div>
              {/each}
            </div>
          {/if}
        </section>

        <section class="ed-sec">
          <div class="sec-head">
            <span class="section-title"><Icon name="grid" size={12} /> 数据行 <span class="pill num">{rowCount}</span></span>
            <div class="sec-actions">
              <button
                type="button"
                class="btn btn-ghost btn-sm"
                onclick={duplicateLastRow}
                disabled={columns.length === 0 || rows.length === 0}
                title="复制最后一行为新行"
              >
                <Icon name="copy" size={12} /> 复制末行
              </button>
              <button
                type="button"
                class="btn btn-subtle btn-sm"
                onclick={addRow}
                disabled={columns.length === 0}
                title={columns.length === 0 ? "请先添加列" : "在末尾添加一行"}
              >
                <Icon name="plus" size={12} /> 添加行
              </button>
            </div>
          </div>

          {#if columns.length === 0}
            <div class="grid-empty dashed">
              <Icon name="grid" size={16} />
              <span>添加列后即可在此录入数据，也可以从 CSV 导入。</span>
            </div>
          {:else}
            <div class="grid-wrap">
              <table class="grid">
                <thead>
                  <tr>
                    <th class="rn-head" aria-label="行号">#</th>
                    {#each columns as _col, ci (ci)}
                      <th class="col-head"><span class="th-txt" title={colLabel(ci)}>{colLabel(ci)}</span></th>
                    {/each}
                    <th class="act-head" aria-label="操作"></th>
                  </tr>
                </thead>
                <tbody>
                  {#each rows as _row, ri (ri)}
                    <tr>
                      <td class="rn-cell num">{ri + 1}</td>
                      {#each columns as _c, ci (ci)}
                        <td class="cell-td">
                          <input
                            class="cell-input"
                            type="text"
                            value={rows[ri][ci] ?? ""}
                            oninput={(e) => onCellInput(ri, ci, e)}
                            placeholder="…"
                            aria-label={"第 " + (ri + 1) + " 行 " + colLabel(ci)}
                            spellcheck="false"
                          />
                        </td>
                      {/each}
                      <td class="act-cell">
                        <button
                          type="button"
                          class="icon-btn sm danger"
                          onclick={() => removeRow(ri)}
                          title="删除此行"
                          aria-label={"删除第 " + (ri + 1) + " 行"}
                        >
                          <Icon name="trash" size={13} />
                        </button>
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
              {#if rows.length === 0}
                <div class="grid-empty">
                  <Icon name="grid" size={16} />
                  <span>暂无数据行，点击「添加行」录入或展开「导入 CSV」</span>
                </div>
              {/if}
            </div>
          {/if}
        </section>
      {/if}
    </section>
  </div>
</div>

<style>
  @keyframes dp-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @keyframes dp-in {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }
  .spin {
    display: inline-flex;
    animation: dp-spin 0.9s linear infinite;
  }
  .spin-wrap {
    display: inline-flex;
  }
  .spin-wrap.spinning {
    animation: dp-spin 0.9s linear infinite;
  }

  .dp {
    height: 100%;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
  }
  .tip {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-4);
    flex-shrink: 0;
    padding: var(--sp-4) var(--sp-5);
    border-radius: var(--r-md);
    border: 1px solid var(--accent-border);
    background: var(--accent-soft);
    color: var(--text-dim);
    font-size: var(--text-xs);
    line-height: var(--lh-base);
  }
  .tip-ico {
    display: inline-flex;
    flex-shrink: 0;
    margin-top: 1px;
    color: var(--accent-ink);
  }
  .tip-txt {
    min-width: 0;
    word-break: break-word;
  }
  .tip code {
    font-family: var(--mono);
    font-size: var(--text-xs);
    padding: 1px 5px;
    border-radius: var(--r-xs);
    background: var(--surface-2);
    border: 1px solid var(--border);
    color: var(--accent-ink);
    white-space: nowrap;
  }

  .dp-body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 284px minmax(0, 1fr);
    gap: var(--sp-6);
  }

  /* ---------- 左侧列表 ---------- */
  .ds-list {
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
  .list-tools {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: 0 var(--sp-1);
  }
  .new-btn {
    width: 100%;
    justify-content: center;
  }
  .search {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    height: 30px;
    padding: 0 var(--sp-4);
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--panel-inset);
    color: var(--text-faint);
    transition:
      border-color var(--dur-1) var(--ease),
      box-shadow var(--dur-2) var(--ease);
  }
  .search:focus-within {
    border-color: rgba(var(--accent-rgb), 0.55);
    box-shadow: var(--ring);
    color: var(--accent-ink);
  }
  .search-input {
    flex: 1;
    min-width: 0;
    height: 100%;
    border: 0;
    background: transparent;
    color: var(--text);
    font-size: var(--text-sm);
    outline: none;
  }
  .search-input::placeholder {
    color: var(--text-faint);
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
    overflow: hidden;
  }
  .list-err span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .list-loading {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-2);
  }
  .sk-row {
    display: block;
    height: 58px;
    border-radius: var(--r-md);
  }
  .list-empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--sp-3);
    padding: var(--sp-8) var(--sp-5);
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
  .list-empty .hint {
    margin: 0;
  }
  .ds-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding-right: var(--sp-1);
  }
  .ds-item {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding-right: var(--sp-3);
    border-radius: var(--r-md);
    border: 1px solid transparent;
    transition:
      background var(--dur-1) var(--ease),
      border-color var(--dur-1) var(--ease);
  }
  .ds-item:hover {
    background: var(--hover);
  }
  .ds-item.active {
    background: rgba(var(--accent-rgb), 0.13);
    border-color: rgba(var(--accent-rgb), 0.32);
  }
  .ds-item.active::before {
    content: "";
    position: absolute;
    left: 0;
    top: 8px;
    bottom: 8px;
    width: 2.5px;
    border-radius: var(--r-full);
    background: var(--grad-line-v);
  }
  .ds-main {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: flex-start;
    gap: var(--sp-4);
    padding: var(--sp-4) var(--sp-3) var(--sp-4) var(--sp-5);
    border: 0;
    border-radius: var(--r-md);
    background: transparent;
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }
  .ds-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 26px;
    height: 26px;
    flex-shrink: 0;
    border-radius: var(--r-sm);
    background: var(--surface-2);
    border: 1px solid var(--border);
    color: var(--text-dim);
    transition:
      color var(--dur-1) var(--ease),
      border-color var(--dur-1) var(--ease);
  }
  .ds-item.active .ds-ico {
    background: var(--accent-soft);
    border-color: var(--accent-border);
    color: var(--accent-ink);
  }
  .ds-body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .ds-name {
    font-size: var(--text-base);
    font-weight: var(--weight-medium);
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ds-item.active .ds-name {
    color: var(--text-strong);
    font-weight: var(--weight-semibold);
  }
  .ds-meta {
    font-size: var(--text-2xs);
    color: var(--text-faint);
    font-family: var(--mono);
    white-space: nowrap;
  }
  .ds-desc {
    font-size: var(--text-xs);
    color: var(--text-faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ds-del {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 3px;
    width: 26px;
    height: 26px;
    padding: 0;
    border-radius: var(--r-sm);
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-faint);
    font-size: var(--text-2xs);
    font-weight: var(--weight-medium);
    cursor: pointer;
    opacity: 0.6;
    transition:
      background var(--dur-1) var(--ease),
      color var(--dur-1) var(--ease),
      opacity var(--dur-1) var(--ease),
      width var(--dur-2) var(--ease);
  }
  .ds-item:hover .ds-del,
  .ds-del:focus-visible {
    opacity: 1;
  }
  .ds-del:hover {
    background: rgba(251, 113, 133, 0.14);
    color: var(--danger);
  }
  .ds-del.confirm {
    width: auto;
    padding: 0 var(--sp-4);
    opacity: 1;
    background: rgba(251, 113, 133, 0.16);
    border-color: rgba(251, 113, 133, 0.35);
    color: var(--danger);
    white-space: nowrap;
  }

  /* ---------- 右侧编辑区 ---------- */
  .ds-edit {
    min-height: 0;
    min-width: 0;
    overflow-y: auto;
    padding-right: var(--sp-2);
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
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
  }
  .ed-empty .hint {
    margin: 0;
    max-width: 380px;
  }

  .ed-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-5);
    flex-wrap: wrap;
    padding: var(--sp-5) var(--sp-6);
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
  }
  .ed-title {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    min-width: 0;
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
    gap: 3px;
    min-width: 0;
  }
  .ed-title-txt h4 {
    margin: 0;
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    line-height: var(--lh-tight);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 360px;
  }
  .ed-sub {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    flex-wrap: wrap;
  }
  .ed-sub .tag {
    height: 19px;
    font-size: var(--text-2xs);
    gap: 3px;
  }
  .ed-stat {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-xs);
    color: var(--text-faint);
    white-space: nowrap;
  }
  .ed-actions {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    flex-wrap: wrap;
  }
  .imp-caret {
    display: inline-flex;
    transition: transform var(--dur-2) var(--ease);
  }
  .imp-caret.open {
    transform: rotate(180deg);
  }
  .spin {
    margin-right: 2px;
  }

  .discard-banner {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    padding: var(--sp-4) var(--sp-5);
    border-radius: var(--r-md);
    border: 1px solid rgba(251, 191, 36, 0.32);
    background: rgba(251, 191, 36, 0.1);
    color: var(--warn);
    font-size: var(--text-xs);
    line-height: var(--lh-base);
    animation: dp-in var(--dur-2) var(--ease-out);
  }

  .import-panel {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    padding: var(--sp-5) var(--sp-6);
    border-radius: var(--r-lg);
    border: 1px solid var(--accent-border);
    background: var(--surface-1);
    animation: dp-in var(--dur-2) var(--ease-out);
  }
  .imp-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-4);
    flex-wrap: wrap;
  }
  .imp-warn {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-xs);
    color: var(--warn);
    white-space: nowrap;
  }
  .imp-ta {
    width: 100%;
    min-height: 108px;
    font-family: var(--mono);
    font-size: var(--text-sm);
    line-height: var(--lh-base);
    resize: vertical;
  }
  .imp-foot {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
  }
  .imp-actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--sp-3);
    flex-wrap: wrap;
  }
  .imp-confirm {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    margin-right: auto;
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    color: var(--danger);
  }

  .meta-grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.5fr);
    gap: var(--sp-5);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }
  .f-lbl {
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .f-req {
    color: var(--danger);
    font-style: normal;
  }

  .ed-sec {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    padding: var(--sp-5) var(--sp-6);
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
  }
  .sec-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-4);
    flex-wrap: wrap;
  }
  .sec-actions {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }

  .cols-empty {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-5) var(--sp-5);
    border-radius: var(--r-md);
    border: 1px dashed var(--border-strong);
    color: var(--text-faint);
    font-size: var(--text-sm);
    line-height: var(--lh-base);
  }
  .cols-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(210px, 1fr));
    gap: var(--sp-3);
  }
  .col-item {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--panel-inset);
    transition:
      border-color var(--dur-1) var(--ease),
      box-shadow var(--dur-2) var(--ease);
  }
  .col-item:focus-within {
    border-color: rgba(var(--accent-rgb), 0.55);
    box-shadow: var(--ring);
  }
  .col-idx {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    flex-shrink: 0;
    border-radius: var(--r-xs);
    background: var(--surface-2);
    border: 1px solid var(--border);
    font-size: var(--text-2xs);
    font-family: var(--mono);
    color: var(--text-faint);
  }
  .col-input {
    flex: 1;
    min-width: 0;
    height: 26px;
    padding: 0 var(--sp-2);
    border-color: transparent;
    background: transparent;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
  }
  .col-input:hover {
    border-color: var(--border);
    background: var(--surface-1);
  }
  .col-input:focus {
    border-color: transparent;
    box-shadow: none;
    background: transparent;
  }

  .grid-wrap {
    overflow: auto;
    max-height: 48vh;
    min-height: 0;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--panel-inset);
  }
  .grid {
    width: max-content;
    min-width: 100%;
    border-collapse: separate;
    border-spacing: 0;
    font-size: var(--text-sm);
  }
  .grid th,
  .grid td {
    box-sizing: border-box;
    padding: 0;
    text-align: left;
    vertical-align: middle;
  }
  .grid thead th {
    position: sticky;
    top: 0;
    z-index: 2;
    height: 34px;
    padding: 0 var(--sp-4);
    background: var(--popover-solid);
    border-bottom: 1px solid var(--border-strong);
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--text-dim);
    white-space: nowrap;
  }
  .grid tbody td {
    border-bottom: 1px solid var(--divider);
    background: transparent;
  }
  .grid tbody tr:last-child td {
    border-bottom: 0;
  }
  .rn-head {
    left: 0;
    z-index: 3 !important;
    width: 40px;
    min-width: 40px;
    text-align: center !important;
    color: var(--text-faint) !important;
    font-family: var(--mono);
  }
  .rn-cell {
    position: sticky;
    left: 0;
    z-index: 1;
    width: 40px;
    min-width: 40px;
    height: 34px;
    text-align: center !important;
    background: var(--popover-solid) !important;
    border-right: 1px solid var(--divider);
    font-family: var(--mono);
    font-size: var(--text-2xs);
    color: var(--text-faint);
  }
  .col-head {
    width: 164px;
    min-width: 164px;
    max-width: 164px;
    border-right: 1px solid var(--divider);
  }
  .th-txt {
    display: block;
    max-width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cell-td {
    width: 164px;
    min-width: 164px;
    max-width: 164px;
    height: 34px;
    border-right: 1px solid var(--divider);
  }
  .cell-input {
    display: block;
    width: 100%;
    height: 33px;
    padding: 0 var(--sp-4);
    border: 0;
    background: transparent;
    color: var(--text);
    font-size: var(--text-sm);
    outline: none;
    transition: background var(--dur-1) var(--ease);
  }
  .cell-input::placeholder {
    color: var(--text-faint);
    opacity: 0.55;
  }
  .cell-input:hover {
    background: var(--hover);
  }
  .cell-input:focus {
    background: var(--accent-soft);
    box-shadow: inset 0 0 0 1.5px rgba(var(--accent-rgb), 0.62);
  }
  .act-head {
    right: 0;
    z-index: 3 !important;
    width: 42px;
    min-width: 42px;
    border-left: 1px solid var(--divider);
  }
  .act-cell {
    position: sticky;
    right: 0;
    z-index: 1;
    width: 42px;
    min-width: 42px;
    height: 34px;
    text-align: center !important;
    background: var(--popover-solid) !important;
    border-left: 1px solid var(--divider);
  }
  .act-cell .icon-btn {
    margin: 0 auto;
  }
  .grid-empty {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--sp-3);
    padding: var(--sp-7) var(--sp-6);
    color: var(--text-faint);
    font-size: var(--text-sm);
    line-height: var(--lh-base);
    text-align: center;
  }
  .grid-empty.dashed {
    border: 1px dashed var(--border-strong);
    border-radius: var(--r-md);
    background: var(--surface-1);
  }

  @media (max-width: 860px) {
    .dp-body {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: 200px minmax(0, 1fr);
    }
    .meta-grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .spin,
    .spin-wrap.spinning {
      animation: none;
    }
    .discard-banner,
    .import-panel {
      animation: none;
    }
    .ds-item,
    .ds-del,
    .ds-ico,
    .imp-caret,
    .search,
    .col-item,
    .cell-input {
      transition: none;
    }
  }
</style>
