<script lang="ts">
  import { onMount } from "svelte";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import Modal from "./Modal.svelte";
  import Select from "./Select.svelte";
  import Icon from "./Icon.svelte";
  import type { SelfTestItem, TestCase } from "../types";
  import { buildCandidatesFromProject, type GenSourceCandidate } from "../selftestReview";

  interface Props {
    reportId: string;
    items: SelfTestItem[];
    onClose: () => void;
    onDone: (created: SelfTestItem[]) => void;
  }
  let { reportId, items, onClose, onDone }: Props = $props();

  let mode = $state<"case" | "interface">("case");
  let cases = $state<TestCase[]>([]);
  let loadingCases = $state(false);
  let query = $state("");
  let folderFilter = $state("");
  let onlyMissing = $state(true);
  let picked = $state<Record<string, boolean>>({});
  let priority = $state("P1");
  let fixedCategory = $state("");
  let busy = $state(false);

  onMount(async () => {
    const pid = app.activeProjectId;
    if (!pid) return;
    loadingCases = true;
    try {
      cases = await api.listProjectCases(pid);
      // 默认勾选全部测试用例中未加入报告的
      const next: Record<string, boolean> = {};
      for (const c of cases) next["case:" + c.id] = true;
      picked = next;
    } catch (e) {
      app.toast("加载项目测试用例失败：" + errorText(e), "err");
    } finally {
      loadingCases = false;
    }
  });

  function folderNameOf(folderId: string | null): string {
    if (!folderId) return "未分目录";
    return app.folders.find((f) => f.id === folderId)?.name || "接口目录";
  }

  const allCandidates = $derived(
    mode === "case"
      ? buildCandidatesFromProject(app.interfaces, cases, folderNameOf).filter((c) => c.mode === "case")
      : buildCandidatesFromProject(app.interfaces, [], folderNameOf).filter((c) => c.mode === "interface"),
  );

  function isExisting(key: string, caseId: string, interfaceId: string): boolean {
    if (caseId) return items.some((it) => (it.steps ?? []).some((s) => s.caseId === caseId));
    if (interfaceId) return items.some((it) => (it.steps ?? []).some((s) => !s.caseId && s.interfaceId === interfaceId));
    void key;
    return false;
  }

  const folders = $derived(Array.from(new Set(allCandidates.map((c) => c.category))).sort((a, b) => a.localeCompare(b, "zh-CN")));
  const folderOptions = $derived([{ value: "", label: "全部目录" }, ...folders.map((f) => ({ value: f, label: f }))]);

  const visibleCands = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return allCandidates.filter((c) => {
      if (folderFilter && c.category !== folderFilter) return false;
      if (onlyMissing && isExisting(c.key, c.caseId, c.interfaceId)) return false;
      if (q && !(c.title + " " + c.method + " " + c.url + " " + c.category).toLowerCase().includes(q)) return false;
      return true;
    });
  });

  const selectedCandidates = $derived(allCandidates.filter((c) => picked[c.key] && !isExisting(c.key, c.caseId, c.interfaceId)));
  const selectedCount = $derived(selectedCandidates.length);
  const allVisibleChecked = $derived(visibleCands.length > 0 && visibleCands.every((c) => picked[c.key] && !isExisting(c.key, c.caseId, c.interfaceId)));

  function toggleAllVisible(on: boolean) {
    const next = { ...picked };
    for (const c of visibleCands) {
      if (!isExisting(c.key, c.caseId, c.interfaceId)) next[c.key] = on;
    }
    picked = next;
  }

  async function runGen(runNow: boolean) {
    if (!selectedCount || busy || !reportId) return;
    busy = true;
    try {
      const res = await app.generateSelftestScenarios(reportId, app.activeProjectId ?? "", selectedCandidates, {
        priority,
        fixedCategory: fixedCategory.trim(),
        existingItems: items,
        runImmediately: runNow,
      });
      app.toast(
        `已生成 ${res.created.length} 个自测场景${res.skipped ? `，自动跳过 ${res.skipped} 个已存在项` : ""}${runNow ? " 并完成实测与保存" : "，可点「一键实测」填充结果"}`,
        "ok",
      );
      onDone(res.created);
      onClose();
    } catch (e) {
      app.toast("生成失败：" + errorText(e), "err");
    } finally {
      busy = false;
    }
  }
</script>

{#snippet candRow(c: GenSourceCandidate, exists: boolean)}
  <label class={["sg-row", { picked: picked[c.key] && !exists, disabled: exists }]}>
    <input type="checkbox" disabled={exists} checked={!exists && !!picked[c.key]} onchange={(e) => { picked = { ...picked, [c.key]: e.currentTarget.checked }; }} />
    <span class="sg-method mono">{c.method}</span>
    <div class="sg-row-main">
      <div class="sg-row-t1">
        <strong>{c.title}</strong>
        <span class="sg-tag">{c.category}</span>
        {#if exists}<span class="sg-exists">已在报告中</span>{/if}
      </div>
      <div class="sg-row-url mono">{c.url || "/"}</div>
      <div class="sg-row-exp">预期：{c.expected}</div>
    </div>
  </label>
{/snippet}

<Modal title="从接口 / 测试用例生成自测场景" width={900} onclose={onClose}>
  <div class="sg-wrap" data-testid="selftest-gen-modal">
    <div class="sg-top-row">
      <div class="sg-seg" role="group" aria-label="生成维度">
        <button type="button" class={["sg-seg-btn", { on: mode === "case" }]} data-testid="gen-mode-case" onclick={() => { mode = "case"; picked = Object.fromEntries(cases.map((c) => ["case:" + c.id, true])); }}>
          按测试用例生成（带断言，推荐）
        </button>
        <button type="button" class={["sg-seg-btn", { on: mode === "interface" }]} data-testid="gen-mode-iface" onclick={() => { mode = "interface"; picked = Object.fromEntries(app.interfaces.map((i) => ["iface:" + i.id, true])); }}>
          按接口生成（未绑用例仅校验状态码）
        </button>
      </div>
      <label class="sg-dedup">
        <input type="checkbox" bind:checked={onlyMissing} /> 只看报告中还没有的
      </label>
    </div>

    <div class="sg-filters">
      <input class="input input-sm sg-search" bind:value={query} placeholder="搜索用例/接口名、URL、目录…" aria-label="搜索候选项" />
      <Select value={folderFilter} options={folderOptions} onchange={(v) => (folderFilter = v)} width="150px" size="sm" searchable={false} ariaLabel="按目录筛选候选" />
      <span class="sg-f-sp"></span>
      <span class="sg-f-lbl">默认优先级</span>
      <Select value={priority} options={[{ value: "P0", label: "P0" }, { value: "P1", label: "P1" }, { value: "P2", label: "P2" }, { value: "P3", label: "P3" }]} onchange={(v) => (priority = v)} width="70px" size="sm" searchable={false} ariaLabel="生成默认优先级" />
      <input class="input input-sm sg-cat-in" bind:value={fixedCategory} placeholder="统一分类(空=按目录)" aria-label="统一分类名称" />
    </div>

    <div class="sg-list-bar">
      <label class="sg-all-lbl">
        <input type="checkbox" checked={allVisibleChecked} onchange={(e) => toggleAllVisible(e.currentTarget.checked)} />
        全选当前显示（{visibleCands.length} 项）
      </label>
      <span class="sg-picked-hint">已选未重复项 <b class="mono">{selectedCount}</b> 项 · 分类将自动取接口所属目录</span>
    </div>

    <div class="sg-list" data-testid="selftest-gen-list">
      {#if loadingCases}
        <p class="sg-empty">正在加载项目测试用例…</p>
      {:else}
        {#each visibleCands as c (c.key)}
          {@render candRow(c, isExisting(c.key, c.caseId, c.interfaceId))}
        {:else}
          <p class="sg-empty">{onlyMissing ? "这些候选项都已经生成到当前报告了（可取消「只看报告中还没有的」查看）。" : "没有匹配的可选候选项。"}</p>
        {/each}
      {/if}
    </div>
  </div>

  {#snippet footer()}
    <button type="button" class="btn btn-ghost" onclick={onClose} disabled={busy}>取消</button>
    <button type="button" class="btn btn-subtle" data-testid="gen-only-btn" disabled={!selectedCount || busy} onclick={() => void runGen(false)}>
      仅生成场景（{selectedCount}）
    </button>
    <button type="button" class="btn btn-primary" data-testid="gen-and-run-btn" disabled={!selectedCount || busy} onclick={() => void runGen(true)}>
      {busy ? "生成/实测中…" : `生成并立即实测（${selectedCount}）`}
    </button>
  {/snippet}
</Modal>

<style>
  .sg-wrap {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .sg-top-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }
  .sg-seg {
    display: inline-flex;
    gap: 4px;
    padding: 3px;
    border-radius: 8px;
    background: var(--panel-inset);
    border: 1px solid var(--border);
  }
  .sg-seg-btn {
    height: 28px;
    padding: 0 12px;
    border: none;
    border-radius: 6px;
    background: transparent;
    color: var(--text-dim);
    font-size: 12px;
    cursor: pointer;
  }
  .sg-seg-btn.on {
    background: var(--accent-soft);
    color: var(--accent-ink);
    font-weight: 600;
  }
  .sg-dedup {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    color: var(--text-dim);
    cursor: pointer;
  }
  .sg-filters {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .sg-search {
    flex: 1;
    min-width: 120px;
  }
  .sg-f-sp {
    flex: 0.5;
  }
  .sg-f-lbl {
    font-size: 11.5px;
    color: var(--text-dim);
    white-space: nowrap;
  }
  .sg-cat-in {
    width: 145px;
  }
  .sg-list-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 12px;
    color: var(--text-dim);
    padding: 4px 2px;
  }
  .sg-all-lbl {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
    font-weight: 500;
    color: var(--text);
  }
  .sg-list {
    max-height: 390px;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: 9px;
    background: var(--panel-inset);
    padding: 4px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .sg-row {
    display: flex;
    align-items: flex-start;
    gap: 9px;
    padding: 8px 10px;
    border-radius: 7px;
    border: 1px solid transparent;
    cursor: pointer;
  }
  .sg-row:hover {
    background: var(--surface-1);
  }
  .sg-row.picked {
    background: var(--accent-soft);
    border-color: var(--accent-border);
  }
  .sg-row.disabled {
    opacity: 0.55;
    cursor: default;
  }
  .sg-row input[type="checkbox"] {
    margin-top: 3px;
  }
  .sg-method {
    font-size: 10.5px;
    font-weight: 700;
    color: var(--accent-2);
    background: var(--surface-2);
    padding: 2px 6px;
    border-radius: 4px;
    margin-top: 1px;
    flex-shrink: 0;
  }
  .sg-row-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .sg-row-t1 {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12.5px;
  }
  .sg-tag {
    font-size: 10.5px;
    padding: 1px 6px;
    border-radius: 4px;
    background: var(--surface-2);
    color: var(--text-dim);
  }
  .sg-exists {
    font-size: 10.5px;
    color: var(--warn);
  }
  .sg-row-url {
    font-size: 11px;
    color: var(--text-faint);
  }
  .sg-row-exp {
    font-size: 11px;
    color: var(--text-dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sg-empty {
    padding: 20px;
    text-align: center;
    color: var(--text-faint);
    font-size: 12px;
  }
</style>
