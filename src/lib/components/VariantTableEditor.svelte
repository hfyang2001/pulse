<script lang="ts">
  import { app } from "../store.svelte";
  import type { CaseVariant, RunItemDetail } from "../types";
  import Icon from "./Icon.svelte";
  import KVEditor from "./KVEditor.svelte";
  import Modal from "./Modal.svelte";
  import { HEADER_PRESETS } from "../headerPresets";
  import { fmtMs, statusTone } from "../format";
  import {
    applyPaste,
    blankVariant,
    buildColumns,
    collectVarKeys,
    getVariantCell,
    matrixToVariants,
    parseDelimited,
    setVariantCell,
    variantsToCsvText,
    variantsToMatrix,
  } from "../variantTable";

  interface Props {
    variants: CaseVariant[];
    defaultChannel?: string;
    runningVariants?: boolean;
    variantItems?: RunItemDetail[];
    onRunAll: () => void;
  }
  let { variants, defaultChannel = "", runningVariants = false, variantItems = [], onRunAll }: Props = $props();

  let mode = $state<"table" | "cards">("table");
  let expandedVars = $state<string[]>([]);
  let customBatchTags = $state("");
  let newColName = $state("");
  let importOpen = $state(false);
  let importText = $state("");
  let importHasHeader = $state(true);
  let importReplace = $state(false);
  let importFallbackVars = $state("");
  let fileInputEl = $state<HTMLInputElement | undefined>();

  const enabledVariantCount = $derived(variants.filter((v) => v.enabled !== false).length);
  const varKeys = $derived(collectVarKeys(variants));
  const columns = $derived(buildColumns(varKeys));

  function addVariant() {
    const v = blankVariant("参数组 " + (variants.length + 1), varKeys, variants[variants.length - 1]);
    if (!v.vars.some((kv) => kv.key)) v.vars.push({ key: "", value: "", enabled: true, description: "" });
    v.channel = defaultChannel;
    variants.push(v);
  }

  function removeVariant(vi: number) {
    variants.splice(vi, 1);
  }

  function toggleVarDetail(id: string) {
    expandedVars = expandedVars.includes(id) ? expandedVars.filter((x) => x !== id) : [...expandedVars, id];
  }

  function genCustomTagVariants() {
    const tags = customBatchTags
      .split(/[,，\n\s]+/)
      .map((t) => t.trim())
      .filter(Boolean);
    if (tags.length === 0) {
      app.toast("请先输入自定义标签（逗号或空格分隔），如：比亚迪, 吉利, 长城汽车", "err");
      return;
    }
    let added = 0;
    for (const tag of tags) {
      const exists = variants.some((v) => v.channel === tag || v.name === tag);
      if (exists) continue;
      const v = blankVariant(tag, varKeys, variants[variants.length - 1]);
      v.channel = tag;
      const chRow = v.vars.find((kv) => kv.key === "channel");
      if (chRow) chRow.value = tag;
      else v.vars.push({ key: "channel", value: tag, enabled: true, description: "标签变量（请求中可写 {{channel}}）" });
      variants.push(v);
      added++;
    }
    customBatchTags = "";
    app.toast(added > 0 ? `已新增 ${added} 组自定义标签参数` : "这些标签的参数组已存在", added > 0 ? "ok" : "err");
  }

  function addVarColumn() {
    const k = newColName.trim();
    if (!k) return;
    if (varKeys.includes(k)) {
      app.toast(`变量列「${k}」已存在`, "err");
      return;
    }
    for (const v of variants) {
      v.vars.push({ key: k, value: "", enabled: true, description: "" });
    }
    newColName = "";
  }

  function removeVarColumn(key: string) {
    for (const v of variants) {
      v.vars = v.vars.filter((kv) => (kv.key ?? "").trim() !== key);
    }
    app.toast(`已移除变量列「${key}」`, "ok");
  }

  function cellInput(e: Event): string {
    return e.currentTarget instanceof HTMLInputElement ? e.currentTarget.value : "";
  }

  function onCellPaste(e: ClipboardEvent, ri: number, ci: number) {
    const text = e.clipboardData?.getData("text/plain") ?? "";
    if (!text.includes("\t") && !text.includes("\n")) return; // 普通单值粘贴交给输入框默认行为
    e.preventDefault();
    const matrix = parseDelimited(text, text.includes("\t") ? "\t" : ",");
    if (matrix.length === 0) return;
    const res = applyPaste(variants, ri, ci, matrix, columns, varKeys);
    variants.splice(0, variants.length, ...res.variants);
    app.toast(`已粘贴 ${matrix.length} 行数据到参数表`, "ok");
  }

  function onCellKeydown(e: KeyboardEvent, ri: number, ci: number) {
    if (e.key !== "Enter") return;
    e.preventDefault();
    const next = document.querySelector(`input[data-vcell="${ri + 1}:${ci}"]`);
    if (next instanceof HTMLInputElement) {
      next.focus();
      next.select();
    } else {
      addVariant();
      setTimeout(() => {
        const n = document.querySelector(`input[data-vcell="${ri + 1}:${ci}"]`);
        if (n instanceof HTMLInputElement) n.focus();
      }, 30);
    }
  }

  const importPreview = $derived.by(() => {
    const text = importText.trim();
    if (!text) return { rows: 0, cols: 0 };
    const delim = text.includes("\t") ? "\t" : ",";
    const matrix = parseDelimited(importText, delim);
    if (matrix.length === 0) return { rows: 0, cols: 0 };
    return { rows: importHasHeader ? Math.max(0, matrix.length - 1) : matrix.length, cols: matrix[0]?.length ?? 0 };
  });

  function applyImport() {
    const text = importText.trim();
    if (!text) {
      app.toast("请先粘贴 Excel 表格内容或 CSV 文本", "err");
      return;
    }
    // 统一用 parseDelimited 自动识别 Tab / 逗号（含引号内换行）
    const delim = text.includes("\t") ? "\t" : ",";
    const matrix = parseDelimited(importText, delim);
    const fallback = importFallbackVars.split(/[,，\s]+/).map((s) => s.trim()).filter(Boolean);
    const created = matrixToVariants(matrix, importHasHeader, fallback);
    if (created.length === 0) {
      app.toast("未解析到有效的参数行", "err");
      return;
    }
    for (const v of created) {
      if (v.channel === "" && defaultChannel) v.channel = defaultChannel;
    }
    if (importReplace) variants.splice(0, variants.length, ...created);
    else variants.push(...created);
    importOpen = false;
    importText = "";
    app.toast(`${importReplace ? "已替换为" : "已追加"} ${created.length} 组参数`, "ok");
  }

  async function onCsvFile(e: Event) {
    if (!(e.currentTarget instanceof HTMLInputElement)) return;
    const file = e.currentTarget.files?.[0];
    if (!file) return;
    const text = await file.text();
    importText = text;
    importHasHeader = true;
    e.currentTarget.value = "";
  }

  function downloadCsv() {
    const exportCols = buildColumns(varKeys);
    const csv = variantsToCsvText(variants, exportCols);
    const blob = new Blob([csv], { type: "text/csv;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `参数组-${variants.length}组.csv`;
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 2000);
    app.toast(`已导出 ${variants.length} 组参数为 CSV（可直接用 Excel 打开）`, "ok");
  }

  async function copyAsTable() {
    const exportCols = buildColumns(varKeys);
    const matrix = variantsToMatrix(variants, exportCols);
    const header = exportCols.map((c) => c.label);
    const tsv = [header, ...matrix].map((r) => r.join("\t")).join("\n");
    try {
      await navigator.clipboard.writeText(tsv);
      app.toast("已复制参数表（可直接粘贴到 Excel）", "ok");
    } catch {
      app.toast("复制失败：剪贴板不可用", "err");
    }
  }

</script>

<div class="vte">
  <p class="vte-hint">
    为一个用例挂载多组入参（如不同渠道的 channel、同一渠道的金额边界值）。批量运行和「运行全部参数组」会把每组拆成独立测试项执行，断言与提取规则共用；表格模式下可直接从 Excel 复制多行多列粘贴进来。
  </p>

  <div class="vte-bar">
    <div class="vte-bar-left">
      <div class="seg-switch" role="tablist" aria-label="参数组编辑模式">
        <button type="button" class={["seg-btn", { active: mode === "table" }]} onclick={() => (mode = "table")} title="表格批量编辑，支持 Excel 粘贴">
          <Icon name="table" size={12} /> 表格批量
        </button>
        <button type="button" class={["seg-btn", { active: mode === "cards" }]} onclick={() => (mode = "cards")} title="按卡片编辑每组完整参数、Header、Body">
          <Icon name="layoutRows" size={12} /> 卡片详情
        </button>
      </div>
      <button type="button" class="btn btn-subtle btn-sm" onclick={addVariant}>
        <Icon name="plus" size={12} /> 添加参数组
      </button>
      <div class="custom-tag-gen">
        <input class="input input-sm ctag-in" bind:value={customBatchTags} placeholder="逗号分隔标签：比亚迪,吉利,长城" spellcheck="false" aria-label="自定义批量标签" />
        <button type="button" class="btn btn-ghost btn-sm" onclick={genCustomTagVariants} title="按输入的任意标签文本生成多组参数（自动写入 channel 临时变量）">
          按标签生成参数组
        </button>
      </div>
    </div>
    <div class="vte-bar-right">
      <button type="button" class="btn btn-ghost btn-sm" onclick={() => (importOpen = true)} title="粘贴 Excel / CSV 文本，或上传 CSV 文件批量生成参数组">
        <Icon name="upload" size={12} /> 导入 / 粘贴表格
      </button>
      <button type="button" class="btn btn-ghost btn-sm" onclick={copyAsTable} disabled={variants.length === 0} title="复制 TSV 表格到剪贴板，直接粘进 Excel">
        <Icon name="copy" size={12} /> 复制表格
      </button>
      <button type="button" class="btn btn-ghost btn-sm" onclick={downloadCsv} disabled={variants.length === 0} title="导出 UTF-8 BOM CSV 文件">
        <Icon name="download" size={12} /> 导出 CSV
      </button>
      <button
        type="button"
        class="btn btn-primary btn-sm"
        onclick={() => onRunAll()}
        disabled={runningVariants || enabledVariantCount === 0}
      >
        <Icon name="play" size={12} /> {runningVariants ? "执行中…" : `运行全部（${enabledVariantCount}）`}
      </button>
    </div>
  </div>

  {#if mode === "table"}
    <div class="vte-table-wrap">
      <table class="vte-table">
        <thead>
          <tr>
            <th class="col-en" title="启用该参数组">启</th>
            {#each columns as col (col.key)}
              <th class={["col-th", col.kind === "var" ? "col-var" : ""]}>
                <span class="th-in">{col.label}</span>
                {#if col.kind === "var"}
                  <button type="button" class="col-rm" onclick={() => removeVarColumn(col.key)} title="从所有参数组移除此变量列" aria-label="移除变量列 {col.key}">×</button>
                {/if}
              </th>
            {/each}
            <th class="col-op">操作</th>
          </tr>
        </thead>
        <tbody>
          {#if variants.length === 0}
            <tr>
              <td class="vte-empty" colspan={columns.length + 2}>
                暂无参数组。点击「添加参数组」、「按标签生成参数组」或「导入 / 粘贴表格」快速创建。
              </td>
            </tr>
          {:else}
            {#each variants as v, ri (v.id + ":" + ri)}
              <tr class={["vtr-row", { off: !v.enabled }]}>
                <td class="col-en"><input type="checkbox" bind:checked={v.enabled} aria-label="启用该参数组 {ri + 1}" /></td>
                {#each columns as col, ci (col.key)}
                  <td class={["col-td", col.kind === "var" ? "mono-td" : ""]}>
                    <input
                      class="vcell-in"
                      data-vcell={`${ri}:${ci}`}
                      value={getVariantCell(v, col)}
                      oninput={(e) => setVariantCell(v, col, cellInput(e))}
                      onpaste={(e) => onCellPaste(e, ri, ci)}
                      onkeydown={(e) => onCellKeydown(e, ri, ci)}
                      placeholder={col.kind === "var" ? "变量值" : col.label}
                      spellcheck="false"
                      title={col.kind === "var" ? `变量 {{${col.key}}} 的取值；支持 Excel 多单元格粘贴` : col.label}
                    />
                  </td>
                {/each}
                <td class="col-op">
                  <button type="button" class="icon-btn sm danger" onclick={() => removeVariant(ri)} title="删除该行" aria-label="删除参数组 {ri + 1}">
                    <Icon name="trash" size={13} />
                  </button>
                </td>
              </tr>
            {/each}
          {/if}
        </tbody>
      </table>
    </div>
    <div class="vte-table-foot">
      <div class="add-col-box">
        <input
          class="input input-sm ac-in"
          bind:value={newColName}
          placeholder="新变量列名，如 amount / orderId"
          spellcheck="false"
          aria-label="新增变量列名"
          onkeydown={(e) => { if (e.key === "Enter") { e.preventDefault(); addVarColumn(); } }}
        />
        <button type="button" class="btn btn-ghost btn-sm" onclick={addVarColumn} disabled={!newColName.trim()}>
          <Icon name="plus" size={11} /> 添加变量列
        </button>
      </div>
      <span class="foot-tip">提示：单元格内按 Ctrl+V 可直接粘贴 Excel 区域；按回车自动跳到下一行同一列。Body/Headers 的整体覆盖请切到「卡片详情」编辑。</span>
    </div>
  {:else if variants.length > 0}
    <div class="var-cards">
      {#each variants as v, vi (v.id + ":" + vi)}
        <div class={["var-card", { off: !v.enabled }]}>
          <div class="vc-head">
            <input type="checkbox" bind:checked={v.enabled} title="启用该参数组" aria-label="启用该参数组" />
            <input class="input input-sm vc-name" bind:value={v.name} placeholder="参数组名称，如 正常金额 / 边界0.01" aria-label="参数组名称" />
            <input class="input input-sm vc-ch mono" bind:value={v.channel} placeholder="渠道标签(可继承)" title="变体级渠道/标签（留空继承上方用例标签）" aria-label="变体渠道" />
            <button type="button" class="btn btn-ghost btn-sm vc-exp" onclick={() => toggleVarDetail(v.id)}>
              {expandedVars.includes(v.id) ? "收起参数" : "编辑参数"}
            </button>
            <button type="button" class="icon-btn sm danger" onclick={() => removeVariant(vi)} title="删除该参数组" aria-label="删除参数组">
              <Icon name="trash" size={13} />
            </button>
          </div>
          {#if expandedVars.includes(v.id)}
            <div class="vc-body">
              <div class="vc-block">
                <div class="vc-lbl">临时变量覆盖（推荐：直接驱动 URL / Header / Body 中的 {"{{变量}}"}）</div>
                <KVEditor rows={v.vars} allowBulk={false} keyPlaceholder="变量名，如 channel / amount / orderId" valuePlaceholder="变量值" />
              </div>
              <div class="vc-grid2">
                <div class="vc-block">
                  <div class="vc-lbl">Query 参数增量覆盖（同名 key 替换）</div>
                  <KVEditor rows={v.params} allowBulk={false} keyPlaceholder="Param" valuePlaceholder="Value" />
                </div>
                <div class="vc-block">
                  <div class="vc-lbl">请求头增量覆盖（同名忽略大小写合并）</div>
                  <KVEditor rows={v.headers} allowBulk={false} keyPlaceholder="Header" valuePlaceholder="Value" presets={HEADER_PRESETS} />
                </div>
              </div>
              <div class="vc-grid2">
                <label class="vc-block">
                  <span class="vc-lbl">Body 整体覆盖（可选，留空不覆盖）</span>
                  <textarea class="input vc-body-input mono" rows="4" bind:value={v.body} placeholder={"留空沿用接口 Body\n可填 JSON（支持 {{变量}}）"} spellcheck="false"></textarea>
                </label>
                <label class="vc-block">
                  <span class="vc-lbl">备注说明（可选）</span>
                  <textarea class="input vc-body-input" rows="4" bind:value={v.note} placeholder="这组参数测什么场景？如：边界金额 0.01、缺少收货地址字段" spellcheck="false"></textarea>
                </label>
              </div>
            </div>
          {/if}
        </div>
      {/each}
    </div>
  {:else}
    <div class="cards-empty">暂无参数组，点击上方「添加参数组」或「导入 / 粘贴表格」创建。</div>
  {/if}

  {#if variantItems.length > 0}
    <div class="vr-res">
      <div class="vr-head">
        <span>参数组名</span><span>状态</span><span>耗时</span><span>断言</span><span>失败原因 / 说明</span>
      </div>
      {#each variantItems as it (it.id)}
        <div class={["vr-row", { fail: !it.ok }]}>
          <span class="vr-name">
            <Icon name={it.ok ? "checkCircle" : "xCircle"} size={13} />
            <span>{it.name}</span>
          </span>
          <span class={["vr-status mono", "s-" + (it.status != null ? statusTone(it.status) : "err")]}>{it.status ?? "-"}</span>
          <span class="mono vr-ms">{fmtMs(it.totalMs)}</span>
          <span class="mono vr-as">{it.assertions.filter((a) => a.passed).length}/{it.assertions.length}</span>
          <span class="vr-msg" title={it.error ?? it.assertions.filter((a) => !a.passed).map((a) => a.message).join("；")}>
            {it.error ?? (it.ok ? "全部通过" : it.assertions.filter((a) => !a.passed).map((a) => a.message).join("；"))}
          </span>
        </div>
      {/each}
    </div>
  {/if}
</div>

{#if importOpen}
  <Modal title="导入 / 粘贴参数表格（CSV 或 Excel）" width={760} onclose={() => (importOpen = false)}>
    <div class="vi-body">
      <div class="vi-bar">
        <span class="vi-tip">直接在下方粘贴 Excel 复制区，或点击右侧选择本地 CSV 文件</span>
        <button type="button" class="btn btn-subtle btn-sm" onclick={() => fileInputEl?.click()}>
          <Icon name="upload" size={12} /> 选择 CSV 文件
        </button>
        <input bind:this={fileInputEl} type="file" accept=".csv,text/csv" style="display:none" onchange={onCsvFile} />
      </div>
      <textarea
        class="input vi-ta mono"
        rows="9"
        bind:value={importText}
        placeholder={"方式一：直接从 Excel 复制单元格区域，粘贴到这里（Tab 分隔，无需表头也可勾选首行为表头）：\n参数组名\tchannel\tamount\t备注\n比亚迪成功\tBYD\t1000\t正常授信\n吉利成功\tGEELY\t500\t正常授信\n\n方式二：粘贴 CSV 文本（支持中文或英文表头：参数组名/名称/name、标签/渠道/channel，其余列自动作为变量名）"}
        spellcheck="false"
        aria-label="粘贴参数表格文本"
      ></textarea>
      <div class="vi-opts">
        <label class="vi-opt"><input type="checkbox" bind:checked={importHasHeader} /> 首行是表头（推荐勾选，自动按列名映射变量）</label>
        <label class="vi-opt"><input type="radio" bind:group={importReplace} value={false} /> 追加到现有参数组</label>
        <label class="vi-opt"><input type="radio" bind:group={importReplace} value={true} /> 替换现有参数组</label>
        <span class="vi-preview">预览：{importPreview.rows} 行 × {importPreview.cols} 列</span>
      </div>
      {#if !importHasHeader}
        <label class="vi-fallback">
          <span>无表头时第 2 列起的变量列名（逗号分隔，可留空）：</span>
          <input class="input input-sm" bind:value={importFallbackVars} placeholder="如：channel, amount, userId" spellcheck="false" />
        </label>
      {/if}
    </div>
    {#snippet footer()}
      <button type="button" class="btn btn-ghost" onclick={() => (importOpen = false)}>取消</button>
      <button type="button" class="btn btn-primary" onclick={applyImport} disabled={importPreview.rows === 0}>
        <Icon name="check" size={13} /> 导入 {importPreview.rows} 组参数
      </button>
    {/snippet}
  </Modal>
{/if}

<style>
  .vte {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }
  .vte-hint {
    margin: 0;
    font-size: var(--text-xs);
    color: var(--text-dim);
    line-height: 1.6;
  }
  .vte-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
  }
  .vte-bar-left,
  .vte-bar-right {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }
  .seg-switch {
    display: inline-flex;
    border: 1px solid var(--border);
    border-radius: var(--r-sm, 6px);
    overflow: hidden;
    background: var(--surface-1);
  }
  .seg-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 26px;
    padding: 0 9px;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-xs);
    cursor: pointer;
  }
  .seg-btn.active {
    background: rgba(var(--accent-rgb), 0.14);
    color: var(--accent-ink);
    font-weight: var(--weight-medium);
  }
  .custom-tag-gen {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .ctag-in {
    width: 200px;
  }
  .vte-table-wrap {
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    overflow: auto;
    max-height: 380px;
    background: var(--surface-1);
  }
  .vte-table {
    width: 100%;
    border-collapse: collapse;
    table-layout: auto;
    font-size: var(--text-xs);
  }
  .vte-table thead {
    position: sticky;
    top: 0;
    z-index: 2;
    background: var(--panel-inset);
  }
  .col-th {
    height: 30px;
    padding: 0 8px;
    border-bottom: 1px solid var(--border);
    border-right: 1px solid var(--divider);
    color: var(--text-dim);
    font-weight: var(--weight-semibold);
    text-align: left;
    white-space: nowrap;
    min-width: 90px;
  }
  .col-th.col-var {
    color: var(--accent-ink);
    background: rgba(var(--accent-rgb), 0.05);
    min-width: 110px;
  }
  .th-in {
    margin-right: 4px;
  }
  .col-rm {
    border: 0;
    background: none;
    color: var(--text-faint);
    cursor: pointer;
    font-size: 13px;
    padding: 0 2px;
  }
  .col-rm:hover {
    color: var(--danger, #ef4444);
  }
  .col-en {
    width: 30px;
    text-align: center !important;
    padding: 0 4px !important;
  }
  .col-op {
    width: 38px;
    text-align: center;
    padding: 0 4px;
  }
  .col-td {
    padding: 0;
    border-bottom: 1px solid var(--divider);
    border-right: 1px solid var(--divider);
    min-width: 90px;
  }
  .col-td.mono-td {
    background: rgba(var(--accent-rgb), 0.02);
  }
  tr.off .col-td {
    opacity: 0.45;
  }
  .vcell-in {
    width: 100%;
    min-width: 90px;
    height: 29px;
    padding: 0 8px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--text);
    font-size: var(--text-xs);
    outline: none;
    box-sizing: border-box;
  }
  .vcell-in:focus {
    border-color: rgba(var(--accent-rgb), 0.7);
    background: var(--surface-2);
  }
  .vte-empty {
    padding: 24px 12px !important;
    text-align: center;
    color: var(--text-faint);
  }
  .vte-table-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
  }
  .add-col-box {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .ac-in {
    width: 190px;
  }
  .foot-tip {
    font-size: 11px;
    color: var(--text-faint);
  }
  .var-cards {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .var-card {
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel-inset);
    padding: 8px 10px;
  }
  .var-card.off {
    opacity: 0.62;
  }
  .vc-head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .vc-name {
    flex: 1;
    min-width: 120px;
  }
  .vc-ch {
    width: 130px;
  }
  .vc-body {
    margin-top: 10px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    border-top: 1px dashed var(--border);
    padding-top: 10px;
  }
  .vc-block {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .vc-lbl {
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .vc-grid2 {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }
  .vc-body-input {
    font-size: var(--text-sm);
  }
  .cards-empty {
    padding: 20px;
    text-align: center;
    color: var(--text-faint);
    border: 1px dashed var(--border);
    border-radius: var(--r-md);
    font-size: var(--text-xs);
  }
  .vr-res {
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    overflow: hidden;
  }
  .vr-head,
  .vr-row {
    display: grid;
    grid-template-columns: minmax(130px, 1.4fr) 56px 74px 52px minmax(140px, 2fr);
    align-items: center;
    gap: 8px;
    padding: 5px 10px;
    font-size: var(--text-xs);
  }
  .vr-head {
    background: var(--surface-1);
    color: var(--text-faint);
    font-weight: var(--weight-semibold);
  }
  .vr-row {
    border-top: 1px solid var(--divider);
  }
  .vr-name {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--ok, #10b981);
    overflow: hidden;
  }
  .vr-name span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text);
  }
  .vr-row.fail .vr-name {
    color: var(--err, #ef4444);
  }
  .vr-msg {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-dim);
  }

  .vi-body {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .vi-bar {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .vi-tip {
    flex: 1;
    color: var(--text-faint);
    font-size: var(--text-xs);
  }
  .vi-ta {
    font-family: var(--mono);
    font-size: var(--text-xs);
    resize: vertical;
  }
  .vi-opts {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 16px;
    font-size: var(--text-xs);
  }
  .vi-opt {
    display: flex;
    align-items: center;
    gap: 5px;
    cursor: pointer;
  }
  .vi-preview {
    margin-left: auto;
    color: var(--accent-ink);
  }
  .vi-fallback {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
</style>
