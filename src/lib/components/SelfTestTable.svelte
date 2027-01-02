<script lang="ts">
  import { tick } from "svelte";
  import { save } from "@tauri-apps/plugin-dialog";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import type { SelfTestItem, SelfTestStep } from "../types";
  import Icon from "./Icon.svelte";
  import Select from "./Select.svelte";
  import { uid } from "../format";
  import {
    buildSelftestTsv,
    itemStatusLabel,
    parseCasesFromClipboard,
    parseTsvGrid,
    priorityFromLabel,
  } from "../selftestTable";
  import { itemAssertSummary, itemEvidenceLabel } from "../selftestReview";

  interface Props {
    items: SelfTestItem[];
    reportId: string;
    reportName?: string;
    categories: string[];
    onOpenDetail: (it: SelfTestItem) => void;
    onRegisterFlush?: (fn: () => Promise<void>) => void;
    onPreviewImage: (url: string) => void;
  }
  let { items = $bindable(), reportId, reportName = "自测报告", categories, onOpenDetail, onRegisterFlush, onPreviewImage }: Props = $props();

  const PRI_OPTIONS = [
    { value: "P0", label: "P0", tone: "pri-tone-p0" },
    { value: "P1", label: "P1", tone: "pri-tone-p1" },
    { value: "P2", label: "P2", tone: "pri-tone-p2" },
    { value: "P3", label: "P3", tone: "pri-tone-p3" },
  ];
  const PRI_FULL = [
    { value: "P0", label: "P0（最高）" },
    { value: "P1", label: "P1（高）" },
    { value: "P2", label: "P2（中）" },
    { value: "P3", label: "P3（低）" },
  ];
  const STATUS_OPTIONS = [
    { value: "pending", label: "未执行", tone: "st-tone-pending" },
    { value: "pass", label: "通过", tone: "st-tone-pass" },
    { value: "partial", label: "部分通过", tone: "st-tone-partial" },
    { value: "fail", label: "不通过", tone: "st-tone-fail" },
    { value: "block", label: "阻塞", tone: "st-tone-block" },
  ];

  let searchQuery = $state("");
  let catFilter = $state("");
  let priFilter = $state("");
  let statusFilter = $state("");

  let autoSave = $state(localStorage.getItem("pulse.st.autosave") !== "0");
  let dirtyMap = $state<Record<string, boolean>>({});
  let savingMap = $state<Record<string, boolean>>({});
  let selected = $state<Record<string, boolean>>({});
  let drafts = $state<SelfTestItem[]>([]);

  let confirmBatchDel = $state(false);
  let rowDeleteConfirm = $state<Record<string, boolean>>({});
  let batchBusy = $state(false);
  let importOpen = $state(false);
  let importText = $state("");
  let importCat = $state("");
  let importPri = $state("P1");
  let importOverwriteCat = $state(false);
  let importing = $state(false);

  let fileInputEl = $state<HTMLInputElement | undefined>();
  let uploadRowKey = $state("");
  let localImgUrls = $state<Record<string, string>>({});

  let timers = new Map<string, ReturnType<typeof setTimeout>>();
  let flushing = $state(false);

  const allImgUrls = $derived({ ...localImgUrls });

  const visibleItems = $derived.by(() => {
    const q = searchQuery.trim().toLowerCase();
    return items.filter((it) => {
      if (catFilter && (it.category || "未分类") !== catFilter) return false;
      if (priFilter && it.priority !== priFilter) return false;
      if (statusFilter && it.status !== statusFilter) return false;
      if (q) {
        const hay = (it.title + " " + it.category + " " + it.note + " " + it.steps.map((s) => s.action + " " + s.expected + " " + s.actual).join(" ")).toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });
  });

  // 新建未落库草稿行始终追加在表格底部可见（避免刚输入的标题被搜索过滤隐藏）
  const visibleRows = $derived([...visibleItems, ...drafts]);

  const catOptions = $derived([
    { value: "", label: `全部分类（${items.length}）` },
    ...categories.map((c) => ({ value: c, label: c })),
  ]);
  const statusFilterOptions = $derived([{ value: "", label: "全部状态" }, ...STATUS_OPTIONS]);

  const dirtyCount = $derived(Object.values(dirtyMap).filter(Boolean).length);
  const selectedCount = $derived(Object.values(selected).filter(Boolean).length);
  const allVisibleSelected = $derived(visibleRows.length > 0 && visibleRows.every((r) => selected[r.id]));

  const importPreview = $derived.by(() => {
    const parsed = parseCasesFromClipboard(importText);
    return parsed.map((p) => ({
      ...p,
      category: importCat.trim() ? (importOverwriteCat || !p.category ? importCat.trim() : p.category) : p.category || "未分类",
      priority: p.priority || importPri || "P1",
    }));
  });

  let lastReportId: string | null = null;
  $effect(() => {
    const rid = reportId;
    if (lastReportId !== null && rid !== lastReportId) {
      drafts = [];
      dirtyMap = {};
      selected = {};
      searchQuery = "";
      catFilter = "";
      priFilter = "";
      statusFilter = "";
      for (const t of timers.values()) clearTimeout(t);
      timers.clear();
    }
    lastReportId = rid;
  });

  $effect(() => {
    // 注册导出/切换报告前的统一冲刷函数
    onRegisterFlush?.(flushAll);
  });

  function rowKey(r: SelfTestItem): string {
    return r.id;
  }

  function isDraft(r: SelfTestItem): boolean {
    return r.id.startsWith("draft-");
  }

  function clone<T>(v: T): T {
    return JSON.parse(JSON.stringify(v)) as T;
  }

  function newStepObj(): SelfTestStep {
    return { id: uid(), action: "", expected: "", actual: "", status: "pending", note: "", interfaceId: "", images: [] };
  }

  function makeBlankItem(category: string): SelfTestItem {
    return {
      id: "draft-" + uid(),
      reportId,
      projectId: app.activeProjectId ?? "",
      category: category || catFilter || categories[0] || "未分类",
      title: "",
      priority: priFilter || "P1",
      status: "pending",
      precondition: "",
      note: "",
      steps: [newStepObj()],
      sortOrder: 0,
      createdAt: 0,
      updatedAt: 0,
    };
  }

  function getStepField(r: SelfTestItem, field: "action" | "expected" | "actual"): string {
    if (!r.steps || r.steps.length === 0) return "";
    return r.steps.map((s) => s[field] ?? "").join("\n");
  }

  function setStepField(r: SelfTestItem, field: "action" | "expected" | "actual", text: string) {
    const lines = text.split("\n");
    if (!r.steps) r.steps = [];
    while (r.steps.length < lines.length) r.steps.push(newStepObj());
    // 行尾多余空步骤不保留（但至少保留 1 个步骤），保留原步骤的截图、接口绑定等信息
    r.steps.forEach((s, i) => {
      s[field] = lines[i] ?? "";
    });
    markDirty(r);
  }

  function autogrow(node: HTMLTextAreaElement) {
    const resize = () => {
      node.style.height = "auto";
      node.style.height = Math.min(Math.max(node.scrollHeight, 30), 200) + "px";
    };
    resize();
    node.addEventListener("input", resize);
    return () => node.removeEventListener("input", resize);
  }

  function markDirty(r: SelfTestItem) {
    const k = rowKey(r);
    dirtyMap[k] = true;
    if (autoSave) {
      const prev = timers.get(k);
      if (prev) clearTimeout(prev);
      timers.set(
        k,
        setTimeout(() => {
          timers.delete(k);
          void persistRow(r);
        }, 750),
      );
    }
  }

  function toggleAutoSave(v: boolean) {
    autoSave = v;
    localStorage.setItem("pulse.st.autosave", v ? "1" : "0");
    if (v) void flushAll();
  }

  async function persistRow(r: SelfTestItem): Promise<boolean> {
    const k = rowKey(r);
    if (savingMap[k]) return false;
    if (!r.title || !r.title.trim()) return false;
    savingMap[k] = true;
    const newRow = isDraft(r);
    try {
      const payload = clone(r);
      if (newRow) {
        payload.id = "";
        const maxSort = items.reduce((m, it) => Math.max(m, it.sortOrder || 0), 0);
        payload.sortOrder = maxSort + 1;
      }
      if (payload.steps.length === 0) payload.steps = [newStepObj()];
      const saved = await api.saveSelftestItem(payload);

      // 自动保存替换行时保留当前输入框焦点与光标位置
      const activeEl = document.activeElement as HTMLElement | null;
      const focusInfo =
        activeEl && activeEl.closest(`tr[data-rk="${CSS.escape(k)}"]`)
          ? {
              cell: (activeEl.closest("[data-cell]") as HTMLElement | null)?.dataset.cell ?? "",
              selStart: (activeEl as HTMLTextAreaElement).selectionStart,
              selEnd: (activeEl as HTMLTextAreaElement).selectionEnd,
            }
          : null;

      delete dirtyMap[k];
      if (newRow) {
        drafts = drafts.filter((d) => d.id !== k);
        items = [...items, saved];
        if (selected[k]) {
          delete selected[k];
          selected[saved.id] = true;
        }
        void loadImagesForItems([saved]);
        if (focusInfo && focusInfo.cell) {
          await tick();
          const sel = `tr[data-rk="${CSS.escape(saved.id)}"] [data-cell="${focusInfo.cell}"]`;
          const nextEl = document.querySelector(sel) as HTMLInputElement | HTMLTextAreaElement | null;
          if (nextEl) {
            nextEl.focus();
            try {
              nextEl.setSelectionRange(focusInfo.selStart, focusInfo.selEnd);
            } catch {
              /* select 元素不支持 setSelectionRange */
            }
          }
        }
      } else {
        const idx = items.findIndex((x) => x.id === saved.id);
        // 只更新时间戳，不替换对象引用，避免正在输入的行光标跳动
        if (idx >= 0) items[idx].updatedAt = saved.updatedAt;
      }
      return true;
    } catch (e) {
      app.toast("自动保存失败：" + errorText(e), "err");
      return false;
    } finally {
      savingMap[k] = false;
    }
  }

  async function flushAll() {
    if (flushing) return;
    flushing = true;
    try {
      for (const t of timers.values()) clearTimeout(t);
      timers.clear();
      // 多轮兜底保存过程中新增的编辑
      for (let pass = 0; pass < 4; pass++) {
        const targets = [...items, ...drafts].filter((r) => dirtyMap[rowKey(r)]);
        if (targets.length === 0) break;
        await Promise.all(targets.map((r) => persistRow(r)));
      }
    } finally {
      flushing = false;
    }
  }

  const selectedPersistedIds = $derived(Object.keys(selected).filter((id) => selected[id] && items.some((it) => it.id === id)));

  async function runTableBatch() {
    if (app.selftestRun.running || batchBusy) return;
    batchBusy = true;
    try {
      await flushAll();
      const ids = selectedPersistedIds.length > 0 ? selectedPersistedIds : visibleItems.filter((r) => !isDraft(r)).map((r) => r.id);
      if (!ids.length) {
        app.toast("当前筛选下没有可实测的场景，或场景只有未保存草稿", "err");
        return;
      }
      const res = await app.runSelftestItems(items, ids);
      const map = new Map(res.updated.map((u) => [u.id, u]));
      items = items.map((r) => map.get(r.id) ?? r);
      const dm = { ...dirtyMap };
      for (const u of res.updated) delete dm[u.id];
      dirtyMap = dm;
    } finally {
      batchBusy = false;
    }
  }

  // ===================== 截图：行内 Ctrl+V 与文件选择 =====================
  function rowImages(r: SelfTestItem): string[] {
    return (r.steps ?? []).flatMap((s) => s.images ?? []);
  }

  function removeRowImage(r: SelfTestItem, name: string) {
    for (const s of r.steps) s.images = s.images.filter((x) => x !== name);
    markDirty(r);
    void persistRow(r);
  }

  async function appendImagesToRow(r: SelfTestItem, files: File[]) {
    const imgs = files.filter((f) => f.type.startsWith("image/"));
    if (imgs.length === 0) return;
    if (!r.steps || r.steps.length === 0) r.steps = [newStepObj()];
    const target = r.steps[0];
    let added = 0;
    for (const f of imgs) {
      try {
        const dataUrl = await fileToDataUrl(f);
        const ext = (f.type.split("/")[1] || "png").replace("jpeg", "jpg");
        const savedName = await api.saveSelftestImage(dataUrl, ext);
        target.images.push(savedName);
        localImgUrls = { ...localImgUrls, [savedName]: dataUrl };
        added++;
      } catch (e) {
        app.toast("截图保存失败：" + errorText(e), "err");
      }
    }
    if (added > 0) {
      markDirty(r);
      await persistRow(r);
      app.toast(`已向「${r.title || "新行"}」添加 ${added} 张截图`, "ok");
    }
  }

  function fileToDataUrl(file: File): Promise<string> {
    return new Promise((resolve, reject) => {
      const r = new FileReader();
      r.onload = () => resolve(String(r.result || ""));
      r.onerror = () => reject(new Error("读取图片失败"));
      r.readAsDataURL(file);
    });
  }

  async function loadImagesForItems(list: SelfTestItem[]) {
    const missing = Array.from(new Set(list.flatMap((it) => rowImages(it)).filter((n) => n && !allImgUrls[n])));
    if (missing.length === 0) return;
    const entries: Record<string, string> = {};
    await Promise.all(
      missing.map(async (name) => {
        try {
          entries[name] = await api.getSelftestImage(name);
        } catch {
          /* ignore */
        }
      }),
    );
    localImgUrls = { ...localImgUrls, ...entries };
  }

  $effect(() => {
    void loadImagesForItems(visibleRows);
  });

  function pickImagesForRow(r: SelfTestItem) {
    uploadRowKey = rowKey(r);
    if (fileInputEl) {
      fileInputEl.value = "";
      fileInputEl.click();
    }
  }

  async function onFilesPicked(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const files = input.files ? Array.from(input.files) : [];
    const target = [...items, ...drafts].find((r) => rowKey(r) === uploadRowKey);
    if (target && files.length > 0) await appendImagesToRow(target, files);
  }

  async function onRowPaste(e: ClipboardEvent, r: SelfTestItem) {
    const cd = e.clipboardData;
    if (!cd) return;
    const imgFiles: File[] = [];
    for (let i = 0; i < cd.items.length; i++) {
      const it = cd.items[i];
      if (it.kind === "file" && it.type.startsWith("image/")) {
        const f = it.getAsFile();
        if (f) imgFiles.push(f);
      }
    }
    if (imgFiles.length > 0) {
      e.preventDefault();
      await appendImagesToRow(r, imgFiles);
      return;
    }
    // 剪贴板是多单元格 Excel 表格数据时：自动导入为新案例行，避免粘进单个文本框里挤成一团
    const text = cd.getData("text/plain") || "";
    if (text.includes("\t") && text.trim().includes("\n")) {
      const draftsParsed = parseCasesFromClipboard(text);
      if (draftsParsed.length > 0) {
        e.preventDefault();
        await importDrafts(draftsParsed, r.category || undefined);
      }
    }
  }

  async function pasteClipboardTextToRow(r: SelfTestItem) {
    try {
      const text = await navigator.clipboard.readText();
      if (!text.trim()) {
        app.toast("剪贴板中没有文本", "err");
        return;
      }
      const cur = getStepField(r, "actual");
      setStepField(r, "actual", cur.trim() ? cur.trimEnd() + "\n" + text : text);
      app.toast("已将剪贴板文本追加到该行「实际结果」", "ok");
    } catch {
      app.toast("读取剪贴板失败，请直接在单元格中按 Ctrl+V", "err");
    }
  }

  // ===================== 增删行与批量操作 =====================
  async function addBlankRows(count = 1, afterRow?: SelfTestItem) {
    const cat = catFilter || afterRow?.category || categories[0] || "未分类";
    const created: SelfTestItem[] = [];
    for (let i = 0; i < count; i++) created.push(makeBlankItem(cat));
    drafts = [...drafts, ...created];
    await tick();
    const first = created[0];
    const inp = document.querySelector(`tr[data-rk="${CSS.escape(first.id)}"] .cell-title`) as HTMLTextAreaElement | null;
    inp?.focus();
  }

  function onRowKeydown(e: KeyboardEvent, r: SelfTestItem) {
    if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
      e.preventDefault();
      void addBlankRows(1, r);
    }
  }

  async function deleteRow(r: SelfTestItem) {
    const k = rowKey(r);
    if (!rowDeleteConfirm[k]) {
      rowDeleteConfirm = { ...rowDeleteConfirm, [k]: true };
      setTimeout(() => {
        delete rowDeleteConfirm[k];
        rowDeleteConfirm = { ...rowDeleteConfirm };
      }, 3200);
      return;
    }
    delete rowDeleteConfirm[k];
    rowDeleteConfirm = { ...rowDeleteConfirm };
    const timer = timers.get(k);
    if (timer) clearTimeout(timer);
    delete dirtyMap[k];
    if (isDraft(r)) {
      drafts = drafts.filter((d) => d.id !== k);
    } else {
      try {
        await api.deleteSelftestItem(r.id);
        items = items.filter((it) => it.id !== r.id);
      } catch (e) {
        app.toast("删除失败：" + errorText(e), "err");
        return;
      }
    }
    delete selected[k];
    selected = { ...selected };
    app.toast("已删除该条案例", "ok");
  }

  function syncStepStatusForItem(it: SelfTestItem) {
    if (it.status === "partial") return;
    for (const s of it.steps) s.status = it.status === "pending" ? "pending" : it.status;
  }

  function onStatusChange(r: SelfTestItem, v: string) {
    r.status = v;
    syncStepStatusForItem(r);
    markDirty(r);
    void persistRow(r);
  }

  function toggleAllVisible(checked: boolean) {
    const next = { ...selected };
    for (const r of visibleRows) {
      if (checked) next[r.id] = true;
      else delete next[r.id];
    }
    selected = next;
  }

  function selectedRows(): SelfTestItem[] {
    return [...items, ...drafts].filter((r) => selected[r.id]);
  }

  async function batchSetStatus(st: string) {
    if (batchBusy) return;
    const rows = selectedRows();
    if (rows.length === 0) return;
    batchBusy = true;
    try {
      for (const r of rows) {
        r.status = st;
        syncStepStatusForItem(r);
        dirtyMap[rowKey(r)] = true;
        if (r.title.trim()) await persistRow(r);
      }
      app.toast(`已将 ${rows.length} 条案例标记为「${itemStatusLabel(st)}」`, "ok");
    } finally {
      batchBusy = false;
    }
  }

  async function batchDelete() {
    if (!confirmBatchDel) {
      confirmBatchDel = true;
      setTimeout(() => (confirmBatchDel = false), 3500);
      return;
    }
    confirmBatchDel = false;
    if (batchBusy) return;
    batchBusy = true;
    try {
      const rows = selectedRows();
      const ids = new Set(rows.map((r) => r.id));
      const persisted = rows.filter((r) => !isDraft(r));
      await Promise.all(persisted.map((r) => api.deleteSelftestItem(r.id)));
      items = items.filter((it) => !ids.has(it.id));
      drafts = drafts.filter((d) => !ids.has(d.id));
      selected = {};
      app.toast(`已删除 ${rows.length} 条案例`, "ok");
    } catch (e) {
      app.toast("批量删除失败：" + errorText(e), "err");
    } finally {
      batchBusy = false;
    }
  }

  // ===================== Excel 导入 / 复制 / CSV 导出 =====================
  function buildItemFromDraft(d: ReturnType<typeof parseCasesFromClipboard>[number], sortOrder: number): SelfTestItem {
    return {
      id: "",
      reportId,
      projectId: app.activeProjectId ?? "",
      category: d.category.trim() || catFilter || "未分类",
      title: d.title.trim(),
      priority: d.priority || "P1",
      status: d.steps.some((s) => s.status !== "pending") ? d.steps[0].status : "pending",
      precondition: d.precondition || "",
      note: d.note || "",
      steps: d.steps.map((s) => ({
        id: uid(),
        action: s.action,
        expected: s.expected,
        actual: s.actual,
        status: s.status || "pending",
        note: s.note || "",
        interfaceId: "",
        images: [],
      })),
      sortOrder,
      createdAt: 0,
      updatedAt: 0,
    };
  }

  async function importDrafts(draftsParsed: ReturnType<typeof parseCasesFromClipboard>, fallbackCat?: string) {
    if (importing || draftsParsed.length === 0) return;
    importing = true;
    try {
      await flushAll();
      let maxSort = items.reduce((m, it) => Math.max(m, it.sortOrder || 0), 0);
      const created: SelfTestItem[] = [];
      for (const d of draftsParsed) {
        const item = buildItemFromDraft(d, ++maxSort);
        if (!item.category.trim() || item.category === "未分类") item.category = fallbackCat || catFilter || item.category;
        const saved = await api.saveSelftestItem(item);
        created.push(saved);
      }
      items = [...items, ...created];
      app.toast(`已从表格数据导入 ${created.length} 条案例`, "ok");
    } catch (e) {
      app.toast("导入失败：" + errorText(e), "err");
    } finally {
      importing = false;
    }
  }

  async function readClipboardToImport() {
    try {
      const text = await navigator.clipboard.readText();
      importText = text || "";
      if (!text.trim()) app.toast("剪贴板为空，请先在 Excel 或文档里复制数据", "err");
    } catch {
      app.toast("读取剪贴板失败，请直接在下方框内按 Ctrl+V 粘贴", "err");
    }
  }

  async function confirmImport() {
    const list = importPreview;
    if (list.length === 0) return;
    importing = true;
    try {
      await flushAll();
      let maxSort = items.reduce((m, it) => Math.max(m, it.sortOrder || 0), 0);
      const created: SelfTestItem[] = [];
      for (const d of list) {
        if (!d.title.trim()) continue;
        const saved = await api.saveSelftestItem(buildItemFromDraft(d, ++maxSort));
        created.push(saved);
      }
      items = [...items, ...created];
      importOpen = false;
      importText = "";
      app.toast(`成功导入 ${created.length} 条自测案例`, "ok");
    } catch (e) {
      app.toast("导入失败：" + errorText(e), "err");
    } finally {
      importing = false;
    }
  }

  async function copyTableToExcel() {
    const rows = visibleRows;
    const tsv = buildSelftestTsv(rows);
    try {
      await navigator.clipboard.writeText(tsv);
      app.toast(`已复制 ${rows.length} 行（含表头），可直接粘贴到 Excel / 飞书表格`, "ok");
    } catch {
      app.toast("复制失败，请重试", "err");
    }
  }

  async function exportCsv() {
    try {
      await flushAll();
      const path = await save({
        defaultPath: `${(reportName || "自测报告").replace(/[\\/:*?"<>|]/g, "_")}.csv`,
        filters: [{ name: "CSV 表格（Excel 可直接打开）", extensions: ["csv"] }],
      });
      if (!path) return;
      const out = await api.exportSelftestCsv(reportId, path);
      app.toast("已导出 CSV（UTF-8 编码，双击可用 Excel 打开）：" + out, "ok");
    } catch (e) {
      app.toast("导出 CSV 失败：" + errorText(e), "err");
    }
  }

  function onGlobalKeydown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && (e.key === "s" || e.key === "S")) {
      e.preventDefault();
      void flushAll();
    }
    if (e.key === "Escape" && importOpen) {
      e.stopPropagation();
      importOpen = false;
    }
  }

  function priToneClass(p: string): string {
    return "pt-" + (p || "P1").toLowerCase();
  }

  function stToneClass(st: string): string {
    return "stc-" + st;
  }
</script>

<svelte:window onkeydown={onGlobalKeydown} />
<input bind:this={fileInputEl} type="file" accept="image/*" multiple style="display:none" onchange={onFilesPicked} />

<div class="tbl-page">
  <div class="tb-toolbar">
    <div class="tb-filters">
      <div class="tb-search">
        <Icon name="search" size={12} />
        <input bind:value={searchQuery} placeholder="搜索用例名称 / 步骤 / 预期 / 结果…" aria-label="搜索表格案例" />
      </div>
      <Select value={catFilter} options={catOptions} onchange={(v) => (catFilter = v)} width="136px" size="sm" ariaLabel="按分类筛选" />
      <div class="pri-group">
        {#each ["", "P0", "P1", "P2", "P3"] as p (p)}
          <button type="button" class={["pg-btn", { active: priFilter === p }, p ? priToneClass(p) : ""]} onclick={() => (priFilter = p)}>{p || "全部"}</button>
        {/each}
      </div>
      <Select value={statusFilter} options={statusFilterOptions} onchange={(v) => (statusFilter = v)} width="104px" size="sm" searchable={false} ariaLabel="按执行结果筛选" />
    </div>

    <div class="tb-actions">
      <button
        type="button"
        class="btn btn-primary btn-sm"
        data-testid="table-run-selftest-btn"
        onclick={() => void runTableBatch()}
        disabled={app.selftestRun.running || !items.length}
        title={selectedPersistedIds.length ? `执行选中的 ${selectedPersistedIds.length} 条场景下所有已绑定用例/接口的步骤（自动判定与保存）` : "执行当前筛选下全部场景中的接口/用例步骤（自动判定与保存）"}
      >
        <Icon name="play" size={12} /> {app.selftestRun.running ? `实测中 ${app.selftestRun.done}/${app.selftestRun.total}` : selectedPersistedIds.length > 0 ? `实测所选 (${selectedPersistedIds.length})` : "一键实测"}
      </button>
      {#if app.selftestRun.running}
        <button type="button" class="btn btn-ghost btn-sm" onclick={() => app.cancelSelftestRun()} title={app.selftestRun.currentLabel}>停止</button>
      {/if}
      <button type="button" class="btn btn-subtle btn-sm" onclick={() => { importOpen = true; }} title="从 Excel、飞书或需求文档批量粘贴导入多条自测案例">
        <Icon name="upload" size={12} /> Excel 导入
      </button>
      <button type="button" class="btn btn-ghost btn-sm" onclick={copyTableToExcel} title="复制当前筛选出的全部案例（带表头，可直接 Ctrl+V 粘贴到 Excel / 飞书）">
        <Icon name="copy" size={12} /> 复制到 Excel
      </button>
      <button type="button" class="btn btn-ghost btn-sm" onclick={exportCsv} title="导出 CSV 文件（UTF-8 BOM，Excel 可直接双击打开）">
        <Icon name="download" size={12} /> 导出 CSV
      </button>
      <label class="autosave-lbl" title="开启后单元格编辑停止 0.75 秒自动保存到数据库；关闭后可手动点「保存全部」">
        <input type="checkbox" checked={autoSave} onchange={(e) => toggleAutoSave(e.currentTarget.checked)} />
        自动保存
      </label>
      <button type="button" class={["btn btn-sm", { "btn-primary": dirtyCount > 0, "btn-ghost": dirtyCount === 0 }]} onclick={() => void flushAll()} disabled={flushing || dirtyCount === 0}>
        <Icon name="save" size={12} /> {dirtyCount > 0 ? `保存全部 (${dirtyCount})` : "全部已保存"}
      </button>
    </div>
  </div>

  {#if selectedCount > 0}
    <div class="batch-bar">
      <span class="bb-cnt">已选 <b class="mono">{selectedCount}</b> 条</span>
      <span class="bb-sep"></span>
      <span class="bb-lbl">批量设为：</span>
      <button type="button" class="btn btn-sm bb-pass" onclick={() => void batchSetStatus("pass")} disabled={batchBusy}>通过</button>
      <button type="button" class="btn btn-sm bb-fail" onclick={() => void batchSetStatus("fail")} disabled={batchBusy}>不通过</button>
      <button type="button" class="btn btn-sm" onclick={() => void batchSetStatus("block")} disabled={batchBusy}>阻塞</button>
      <button type="button" class="btn btn-ghost btn-sm" onclick={() => void batchSetStatus("pending")} disabled={batchBusy}>重置未执行</button>
      <span class="bb-sep"></span>
      <button type="button" class={["btn btn-sm", { "btn-danger": confirmBatchDel, "btn-ghost": !confirmBatchDel }]} onclick={() => void batchDelete()} disabled={batchBusy}>
        <Icon name="trash" size={12} /> {confirmBatchDel ? "确认删除所选？" : "批量删除"}
      </button>
      <button type="button" class="btn btn-ghost btn-sm bb-clear" onclick={() => (selected = {})}>取消选择</button>
    </div>
  {/if}

  <div class="table-scroll">
    <table class="st-table">
      <colgroup>
        <col style="width: 36px" />
        <col style="width: 42px" />
        <col style="width: 108px" />
        <col style="width: 78px" />
        <col style="min-width: 170px" />
        <col style="min-width: 200px" />
        <col style="min-width: 175px" />
        <col style="min-width: 210px" />
        <col style="width: 124px" />
        <col style="width: 108px" />
        <col style="min-width: 125px" />
        <col style="width: 88px" />
      </colgroup>
      <thead>
        <tr>
          <th class="c-chk">
            <input
              type="checkbox"
              checked={allVisibleSelected}
              indeterminate={selectedCount > 0 && !allVisibleSelected}
              onchange={(e) => toggleAllVisible(e.currentTarget.checked)}
              title="全选当前显示的行"
              aria-label="全选当前显示的行"
            />
          </th>
          <th class="c-no">#</th>
          <th>分类</th>
          <th>优先级</th>
          <th>场景 / 用例名称 <i class="req-star">*</i></th>
          <th>测试步骤<span class="th-sub">（换行分步）</span></th>
          <th>预期结果</th>
          <th>实际结果 / 验证记录</th>
          <th>截图（Ctrl+V）</th>
          <th>执行结果</th>
          <th>备注</th>
          <th class="c-ops">操作</th>
        </tr>
      </thead>
      <tbody>
        {#each visibleRows as r, idx (r.id)}
          <tr
            data-rk={rowKey(r)}
            class={["st-tr", { selected: selected[r.id], draft: isDraft(r) }]}
            onpaste={(e) => void onRowPaste(e, r)}
            onkeydown={(e) => onRowKeydown(e, r)}
          >
            <td class="c-chk">
              <input
                type="checkbox"
                checked={Boolean(selected[r.id])}
                onchange={(e) => {
                  selected[r.id] = e.currentTarget.checked;
                }}
                aria-label="选择该行"
              />
            </td>
            <td class="c-no mono">
              <span>{idx + 1}</span>
              {#if isDraft(r) || dirtyMap[r.id]}
                <span class="dirty-dot" title={isDraft(r) ? "新行，填写场景名称后自动保存（或点保存全部）" : "有未保存修改"}></span>
              {/if}
            </td>
            <td data-cell="category">
              <input
                class="cell-in"
                bind:value={r.category}
                oninput={() => markDirty(r)}
                onblur={() => void persistRow(r)}
                placeholder="分类"
                list="st-cat-datalist"
                aria-label="分类"
              />
            </td>
            <td data-cell="priority">
              <Select value={r.priority} options={PRI_OPTIONS} onchange={(v) => { r.priority = v || "P1"; markDirty(r); void persistRow(r); }} width="68px" size="sm" searchable={false} ariaLabel="优先级" />
            </td>
            <td data-cell="title">
              <textarea
                class="cell-ta cell-title"
                rows="1"
                {@attach autogrow}
                bind:value={r.title}
                oninput={() => markDirty(r)}
                onblur={() => void persistRow(r)}
                placeholder="输入案例名称…"
                aria-label="场景或用例名称"
              ></textarea>
            </td>
            <td data-cell="action">
              <textarea
                class="cell-ta mono-ta"
                rows="1"
                {@attach autogrow}
                value={getStepField(r, "action")}
                oninput={(e) => setStepField(r, "action", e.currentTarget.value)}
                placeholder={"第 1 步操作…\n第 2 步操作…"}
                aria-label="测试步骤"
              ></textarea>
            </td>
            <td data-cell="expected">
              <textarea
                class="cell-ta"
                rows="1"
                {@attach autogrow}
                value={getStepField(r, "expected")}
                oninput={(e) => setStepField(r, "expected", e.currentTarget.value)}
                placeholder="预期结果…"
                aria-label="预期结果"
              ></textarea>
            </td>
            <td data-cell="actual" class="actual-cell">
              <div class="actual-head-btns">
                <button type="button" class="mini-paste" onclick={() => void pasteClipboardTextToRow(r)} title="把剪贴板文本追加到该行实际结果">贴文本</button>
              </div>
              <textarea
                class="cell-ta"
                rows="1"
                {@attach autogrow}
                value={getStepField(r, "actual")}
                oninput={(e) => setStepField(r, "actual", e.currentTarget.value)}
                placeholder="粘贴验证结果 / 实测现象，或 Ctrl+V 贴截图…"
                aria-label="实际结果"
              ></textarea>
            </td>
            <td data-cell="images" class="img-cell">
              {@render rowImgsCell(r)}
            </td>
            <td data-cell="status" class="st-td">
              <Select value={r.status} options={STATUS_OPTIONS} onchange={(v) => onStatusChange(r, v)} width="94px" size="sm" searchable={false} ariaLabel="执行结果" />
              {#if itemEvidenceLabel(r).kind !== "none"}
                <div
                  class={["st-ev-mini", "evm-" + itemEvidenceLabel(r).kind]}
                  title={itemEvidenceLabel(r).kind === "manual" ? "手工标记通过：没有接口/用例执行证据，评审会看到「手工标记」标识" : "来自接口/用例真实执行"}
                >
                  {itemEvidenceLabel(r).kind === "case"
                    ? `实测${itemAssertSummary(r) ? " · 断言 " + itemAssertSummary(r) : ""}`
                    : itemEvidenceLabel(r).kind === "interface"
                      ? `直跑 HTTP ${r.steps.find((s) => s.execSource === "interface")?.httpStatus || ""}`
                      : "手工标记"}
                </div>
              {/if}
            </td>
            <td data-cell="note">
              <textarea
                class="cell-ta"
                rows="1"
                {@attach autogrow}
                bind:value={r.note}
                oninput={() => markDirty(r)}
                onblur={() => void persistRow(r)}
                placeholder="备注…"
                aria-label="备注"
              ></textarea>
            </td>
            <td class="c-ops">
              <button type="button" class="row-btn" onclick={() => void onOpenDetail(r)} title="在卡片详情中编辑（接口绑定与执行回填、分步状态、步骤排序）">详情</button>
              <button type="button" class={["row-btn del", { confirm: rowDeleteConfirm[r.id] }]} onclick={() => void deleteRow(r)} title="删除该行">
                {rowDeleteConfirm[r.id] ? "确认" : "删除"}
              </button>
            </td>
          </tr>
        {/each}
        {#if visibleRows.length === 0}
          <tr>
            <td colspan="12" class="empty-cell">
              <p>{items.length === 0 ? "还没有自测案例——点击下方「新增一行」逐条填写，或点「Excel 导入」从现有表格批量导入" : "没有符合筛选条件的案例"}</p>
            </td>
          </tr>
        {/if}
      </tbody>
    </table>

    <datalist id="st-cat-datalist">
      {#each categories as c (c)}
        <option value={c}></option>
      {/each}
    </datalist>
  </div>

  <div class="tb-footer">
    <div class="foot-left">
      <button type="button" class="btn btn-subtle btn-sm" onclick={() => void addBlankRows(1)} disabled={!reportId}>
        <Icon name="plus" size={12} /> 新增一行
      </button>
      <button type="button" class="btn btn-ghost btn-sm" onclick={() => void addBlankRows(5)} disabled={!reportId} title="一次追加 5 个空白行，方便快速搭建 20+ 条自测表">
        +5 行
      </button>
    </div>
    <span class="foot-info">
      显示 <b class="mono">{visibleRows.length}</b> / 共 <b class="mono">{items.length}</b> 条
      <span class="dot-sep">·</span> Tab 切换单元格 · Ctrl+Enter 新增一行 · Ctrl+S 立即保存全部 · 在任意行内 Ctrl+V 可粘贴截图
    </span>
  </div>
</div>

{#if importOpen}
  <div class="imp-mask">
    <button type="button" class="imp-backdrop" aria-label="关闭导入窗口" onclick={() => (importOpen = false)}></button>
    <div class="imp-dialog" role="dialog" aria-label="从 Excel 批量导入自测案例">
      <div class="imp-head">
        <h3>从 Excel / 文档批量导入自测案例</h3>
        <button type="button" class="icon-btn sm" onclick={() => (importOpen = false)} aria-label="关闭导入窗口" title="关闭">
          <Icon name="close" size={14} />
        </button>
      </div>
      <div class="imp-body">
        <div class="imp-tips">
          <p>支持三种粘贴格式（自动识别）：</p>
          <ul>
            <li><b>Excel 多列复制</b>：支持带表头自动识别列名（分类/模块、优先级、场景/用例名称、步骤、预期、实际结果、备注、状态），无表头按「分类｜优先级｜名称｜步骤｜预期｜实际｜备注」顺序；</li>
            <li><b>单列或纯文本列表</b>：每行一条案例名称，自动去掉「1. 」「1、」序号前缀。</li>
          </ul>
        </div>
        <div class="imp-bar">
          <button type="button" class="btn btn-subtle btn-sm" onclick={readClipboardToImport}>
            <Icon name="copy" size={12} /> 读取剪贴板内容
          </button>
          <input class="input input-sm imp-cat" bind:value={importCat} placeholder="统一指定分类（可选）" aria-label="导入默认分类" />
          {#if importCat.trim()}
            <label class="chk-lbl"><input type="checkbox" bind:checked={importOverwriteCat} /> 覆盖数据里的分类</label>
          {/if}
          <span class="imp-pri-lbl">默认优先级</span>
          <Select value={importPri} options={PRI_FULL} onchange={(v) => (importPri = v || "P1")} width="104px" size="sm" searchable={false} ariaLabel="默认优先级" />
        </div>
        <textarea
          class="input imp-ta mono"
          rows="6"
          bind:value={importText}
          placeholder={"也可以直接在此框按 Ctrl+V 粘贴。\n示例（带表头 Tab 分隔）：\n分类\t优先级\t场景名称\t操作步骤\t预期结果\n登录模块\tP0\t微信渠道正常登录\t输入正确账号密码点击登录\t登录成功返回 token"}
          aria-label="粘贴导入数据"
        ></textarea>

        {#if importPreview.length > 0}
          <div class="imp-preview">
            <div class="ip-title">识别预览：共 <b class="mono">{importPreview.length}</b> 条案例（下方展示前 10 条）</div>
            <div class="ip-table-wrap">
              <table class="ip-table">
                <thead><tr><th>#</th><th>分类</th><th>优先级</th><th>案例名称</th><th>步骤数</th></tr></thead>
                <tbody>
                  {#each importPreview.slice(0, 10) as d, i (i)}
                    <tr>
                      <td class="mono">{i + 1}</td>
                      <td>{d.category}</td>
                      <td class={priToneClass(d.priority)}>{d.priority}</td>
                      <td class="ip-title-cell" title={d.title}>{d.title}</td>
                      <td class="mono">{d.steps.length}</td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          </div>
        {/if}
      </div>
      <div class="imp-foot">
        <button type="button" class="btn btn-ghost btn-sm" onclick={() => (importOpen = false)}>取消</button>
        <button type="button" class="btn btn-primary btn-sm" onclick={() => void confirmImport()} disabled={importing || importPreview.length === 0}>
          <Icon name="plus" size={12} /> {importing ? "导入中…" : `导入 ${importPreview.length} 条案例`}
        </button>
      </div>
    </div>
  </div>
{/if}

{#snippet imgThumbs(r: SelfTestItem, imgs: string[])}
  {#if imgs.length > 0}
    <div class="mini-thumbs">
      {#each imgs.slice(0, 3) as name (name)}
        {#if allImgUrls[name]}
          <button type="button" class="mthumb-btn" onclick={() => onPreviewImage(allImgUrls[name])} title="查看截图大图" aria-label="查看截图大图">
            <img src={allImgUrls[name]} alt="截图" />
          </button>
        {/if}
      {/each}
      {#if imgs.length > 3}<span class="more-img mono">+{imgs.length - 3}</span>{/if}
    </div>
  {/if}
{/snippet}

{#snippet rowImgsCell(r: SelfTestItem)}
  {@render imgThumbs(r, rowImages(r))}
  <div class="img-acts">
    <button type="button" class="mini-btn" onclick={() => pickImagesForRow(r)} title="选择本地图片添加截图">选图</button>
    <button
      type="button"
      class="mini-btn"
      onclick={(e) => (e.currentTarget as HTMLButtonElement).focus()}
      title="先点此按钮聚焦，再按 Ctrl+V 粘贴截图（也可直接在行内任意处按 Ctrl+V）"
    >贴图</button>
    {#if rowImages(r).length > 0}
      <button
        type="button"
        class="mini-btn danger"
        onclick={() => removeRowImage(r, rowImages(r)[rowImages(r).length - 1])}
        title="移除该行最后一张截图"
      >减图</button>
    {/if}
  </div>
{/snippet}

<style>
  .tbl-page {
    flex: 1;
    min-height: 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    background: var(--panel);
  }
  .tb-toolbar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding: 7px 12px;
    border-bottom: 1px solid var(--border);
    background: var(--panel-inset);
  }
  .tb-filters,
  .tb-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .tb-search {
    position: relative;
    display: flex;
    align-items: center;
    width: 230px;
  }
  .tb-search :global(svg) {
    position: absolute;
    left: 8px;
    color: var(--text-faint);
  }
  .tb-search input {
    width: 100%;
    height: 28px;
    padding: 0 8px 0 26px;
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    background: var(--inset);
    color: var(--text);
    font-size: var(--text-xs);
    outline: none;
  }
  .tb-search input:focus {
    border-color: var(--accent);
  }
  .pri-group {
    display: inline-flex;
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    overflow: hidden;
  }
  .pg-btn {
    height: 26px;
    min-width: 30px;
    padding: 0 7px;
    border: 0;
    border-right: 1px solid var(--border);
    background: var(--panel);
    color: var(--text-dim);
    font-size: 11px;
    cursor: pointer;
  }
  .pg-btn:last-child {
    border-right: 0;
  }
  .pg-btn:hover {
    background: var(--hover);
  }
  .pg-btn.active {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }
  .pt-p0 { color: #ef4444 !important; }
  .pt-p1 { color: #f97316 !important; }
  .pt-p2 { color: #3b82f6 !important; }
  .pt-p3 { color: var(--text-dim) !important; }
  /* 亮色主题下 P0–P2 使用深色阶，避免浅底上低对比 */
  :global([data-theme="light"]) .pt-p0 { color: #dc2626 !important; }
  :global([data-theme="light"]) .pt-p1 { color: #c2410c !important; }
  :global([data-theme="light"]) .pt-p2 { color: #2563eb !important; }

  .autosave-lbl {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11.5px;
    color: var(--text-dim);
    cursor: pointer;
    user-select: none;
    white-space: nowrap;
    margin-left: 2px;
  }

  .batch-bar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 12px;
    background: var(--accent-soft);
    border-bottom: 1px solid rgba(var(--accent-rgb), 0.25);
  }
  .bb-cnt {
    font-size: var(--text-xs);
    color: var(--accent-ink);
  }
  .bb-sep {
    width: 1px;
    height: 14px;
    margin: 0 4px;
    background: var(--border-strong);
  }
  .bb-lbl {
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .bb-pass {
    color: var(--ok);
  }
  .bb-fail {
    color: var(--danger);
  }
  .bb-clear {
    margin-left: auto;
  }

  .table-scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
    position: relative;
  }
  .st-table {
    width: 100%;
    min-width: 1660px;
    border-collapse: separate;
    border-spacing: 0;
    table-layout: fixed;
  }
  .st-table thead th {
    position: sticky;
    top: 0;
    z-index: 12;
    height: 32px;
    padding: 0 7px;
    background: var(--panel-inset);
    border-bottom: 1px solid var(--border-strong);
    border-right: 1px solid var(--border);
    text-align: left;
    font-size: 11px;
    font-weight: var(--weight-semibold);
    color: var(--text-dim);
    white-space: nowrap;
  }
  .st-table thead th:last-child {
    border-right: 0;
  }
  .th-sub {
    font-weight: 400;
    font-size: 10px;
    color: var(--text-faint);
    margin-left: 2px;
  }
  .req-star {
    color: var(--danger);
    font-style: normal;
  }
  .c-chk {
    text-align: center !important;
    padding: 0 4px !important;
  }
  .c-no {
    text-align: center !important;
    color: var(--text-faint);
    font-size: 11px;
  }

  .st-tr {
    background: var(--panel);
  }
  .st-tr:hover {
    background: var(--hover);
  }
  .st-tr.selected {
    background: rgba(var(--accent-rgb), 0.07);
  }
  .st-tr.draft {
    background: rgba(251, 191, 36, 0.035);
  }
  .st-table td {
    position: relative;
    padding: 3px 4px;
    vertical-align: top;
    border-bottom: 1px solid var(--border-subtle, var(--border));
    border-right: 1px solid var(--border-subtle, var(--border));
    min-width: 0;
  }
  .st-table td:last-child {
    border-right: 0;
  }
  .dirty-dot {
    display: inline-block;
    width: 5px;
    height: 5px;
    margin-left: 3px;
    border-radius: 50%;
    background: var(--warn);
    vertical-align: middle;
  }

  .cell-in,
  .cell-ta {
    display: block;
    width: 100%;
    min-height: 28px;
    padding: 5px 6px;
    border: 1px solid transparent;
    border-radius: var(--r-xs);
    background: transparent;
    color: var(--text);
    font-size: 12px;
    font-family: var(--font);
    line-height: 1.45;
    outline: none;
    resize: none;
    overflow-y: auto;
    transition: background var(--dur-1) var(--ease), border-color var(--dur-1) var(--ease);
  }
  .mono-ta {
    font-family: var(--font);
  }
  .cell-in:hover,
  .cell-ta:hover {
    background: rgba(var(--accent-rgb), 0.04);
  }
  .cell-in:focus,
  .cell-ta:focus {
    background: var(--inset);
    border-color: var(--accent);
  }
  .cell-title {
    font-weight: var(--weight-medium);
    color: var(--text-strong);
  }
  .cell-ta::placeholder,
  .cell-in::placeholder {
    color: var(--text-faint);
    opacity: 0.65;
  }
  .actual-head-btns {
    position: absolute;
    right: 6px;
    bottom: 5px;
    opacity: 0;
    pointer-events: none;
  }
  .actual-cell:hover .actual-head-btns {
    opacity: 1;
    pointer-events: auto;
  }
  .mini-paste {
    padding: 1px 5px;
    border-radius: 3px;
    border: 1px solid var(--border);
    background: var(--panel-inset);
    color: var(--accent-ink);
    font-size: 10px;
    cursor: pointer;
  }

  .img-cell {
    padding: 3px 4px !important;
  }
  .mini-thumbs {
    display: flex;
    align-items: center;
    gap: 3px;
    flex-wrap: wrap;
    margin-bottom: 3px;
  }
  .mthumb-btn {
    width: 30px;
    height: 24px;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 3px;
    overflow: hidden;
    cursor: zoom-in;
    background: var(--inset);
  }
  .mthumb-btn img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .more-img {
    font-size: 10px;
    color: var(--text-dim);
  }
  .img-acts {
    display: flex;
    gap: 2px;
    flex-wrap: wrap;
  }
  .mini-btn {
    padding: 1px 4px;
    border: 1px solid var(--border);
    border-radius: 3px;
    background: var(--panel-inset);
    color: var(--text-dim);
    font-size: 10px;
    line-height: 1.5;
    cursor: pointer;
    white-space: nowrap;
  }
  .mini-btn:hover {
    color: var(--accent-ink);
    border-color: rgba(var(--accent-rgb), 0.4);
  }
  .mini-btn.danger:hover {
    color: var(--danger);
  }

  .c-ops {
    white-space: nowrap;
    text-align: center !important;
  }
  .row-btn {
    padding: 3px 4px;
    border: 0;
    border-radius: 3px;
    background: transparent;
    color: var(--text-dim);
    font-size: 11px;
    cursor: pointer;
  }
  .row-btn:hover {
    background: var(--surface-2);
    color: var(--accent-ink);
  }
  .row-btn.del:hover,
  .row-btn.del.confirm {
    color: var(--danger);
  }
  .row-btn.del.confirm {
    font-weight: 600;
    background: rgba(244, 63, 94, 0.12);
  }

  .empty-cell {
    text-align: center;
    padding: 42px 20px !important;
    color: var(--text-faint);
    font-size: var(--text-sm);
  }

  .tb-footer {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding: 6px 12px;
    border-top: 1px solid var(--border);
    background: var(--panel-inset);
  }
  .foot-left {
    display: flex;
    gap: 6px;
  }
  .foot-info {
    font-size: 11px;
    color: var(--text-faint);
  }
  .foot-info b {
    color: var(--text-dim);
  }
  .dot-sep {
    margin: 0 5px;
  }

  /* ---------- Import dialog ---------- */
  .imp-mask {
    position: fixed;
    inset: 0;
    z-index: 190;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
  }
  .imp-backdrop {
    position: absolute;
    inset: 0;
    border: 0;
    background: rgba(6, 9, 14, 0.6);
    cursor: default;
  }
  .imp-dialog {
    position: relative;
    z-index: 1;
    width: min(760px, 92vw);
    max-height: 88vh;
    display: flex;
    flex-direction: column;
    border-radius: var(--r-lg);
    border: 1px solid var(--border-strong);
    background: var(--panel);
    box-shadow: var(--shadow-lg);
    overflow: hidden;
  }
  .imp-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 44px;
    padding: 0 14px 0 18px;
    border-bottom: 1px solid var(--border);
  }
  .imp-head h3 {
    margin: 0;
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
  }
  .imp-body {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px 18px;
    overflow-y: auto;
  }
  .imp-tips {
    padding: 8px 10px;
    border-radius: var(--r-sm);
    background: var(--panel-inset);
    border: 1px solid var(--border);
    font-size: var(--text-xs);
    color: var(--text-dim);
    line-height: 1.6;
  }
  .imp-tips p {
    margin: 0 0 3px;
    color: var(--text);
  }
  .imp-tips ul {
    margin: 0;
    padding-left: 16px;
  }
  .imp-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .imp-cat {
    width: 180px;
  }
  .chk-lbl,
  .imp-pri-lbl {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .imp-ta {
    resize: vertical;
    font-size: 12px;
    line-height: 1.55;
  }
  .ip-title {
    font-size: var(--text-xs);
    color: var(--text-dim);
    margin-bottom: 5px;
  }
  .ip-table-wrap {
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    overflow: hidden;
  }
  .ip-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 11.5px;
  }
  .ip-table th {
    background: var(--panel-inset);
    text-align: left;
    padding: 5px 8px;
    font-weight: var(--weight-medium);
    color: var(--text-dim);
    border-bottom: 1px solid var(--border);
  }
  .ip-table td {
    padding: 4px 8px;
    border-bottom: 1px solid var(--border-subtle, var(--border));
    color: var(--text);
  }
  .ip-title-cell {
    max-width: 320px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .imp-foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 10px 18px;
    border-top: 1px solid var(--border);
    background: var(--panel-inset);
  }
  .st-ev-mini {
    margin-top: 4px;
    font-size: 10px;
    line-height: 1.3;
    padding: 1px 5px;
    border-radius: 4px;
    display: inline-block;
    white-space: nowrap;
  }
  .evm-case {
    background: rgba(56, 189, 248, 0.14);
    color: var(--accent-2);
  }
  .evm-interface {
    background: rgba(167, 139, 250, 0.15);
    color: #a78bfa;
  }
  :global([data-theme="light"]) .evm-interface {
    color: #6d28d9;
  }
  .evm-manual {
    background: rgba(229, 174, 56, 0.12);
    color: var(--warn);
  }
</style>
