<script lang="ts">
  import Icon from "../Icon.svelte";
  import Select from "../Select.svelte";
  import { fixAndFormatJson, escapeJsonString, unescapeJsonString, parseLenientJson } from "../../jsonFix";
  import { getToolState, copyToolText, pasteToolText, textStat } from "./toolState.svelte";

  type JsonMode = "fix" | "minify" | "escape" | "unescape";
  const s = getToolState("legacy-json", () => ({ mode: "fix" as JsonMode, input: "", candidateIndex: 0 }));
  let lastInput = s.input;

  const jsonResult = $derived(fixAndFormatJson(s.input, s.candidateIndex));
  const candidateOptions = $derived(
    jsonResult.candidates.map((c, i) => ({ value: String(i), label: `第 ${i + 1} 段（${c.length > 26 ? c.slice(0, 26) + "…" : c}）` })),
  );

  $effect(() => {
    if (s.input !== lastInput) { lastInput = s.input; s.candidateIndex = 0; }
  });

  const jsonOutput = $derived.by((): string => {
    if (!s.input.trim()) return "";
    if (s.mode === "fix") return jsonResult.ok ? jsonResult.formatted : "";
    if (s.mode === "minify") {
      try { return JSON.stringify(JSON.parse(s.input.trim())); } catch { return JSON.stringify(parseLenientJson(s.input).value); }
    }
    if (s.mode === "escape") return escapeJsonString(s.input);
    return unescapeJsonString(s.input);
  });

  const SAMPLE = `2026-12-29 10:25:01.223 [http-nio-8080-exec-5] INFO  c.example.OrderController - 收到下单请求 url=/api/buzz/getxxx?channel=wechat body={name: "张三(测试), age: 18, status: "OK", items: [{'sku':'SKU-001', qty:2,}, {'sku': 'SKU-002', qty: 1}], remark: "含，全角逗号：没问题", flag: True} 处理耗时=45ms`;
</script>

<div class="j-tool">
  <div class="j-bar">
    <div class="seg">
      <button type="button" class={{ active: s.mode === "fix" }} onclick={() => (s.mode = "fix")}>容错修复 + 格式化</button>
      <button type="button" class={{ active: s.mode === "minify" }} onclick={() => (s.mode = "minify")}>压缩</button>
      <button type="button" class={{ active: s.mode === "escape" }} onclick={() => (s.mode = "escape")}>字符串转义</button>
      <button type="button" class={{ active: s.mode === "unescape" }} onclick={() => (s.mode = "unescape")}>字符串去转义</button>
    </div>
    {#if s.mode === "fix" && jsonResult.candidates.length > 1}
      <Select value={String(jsonResult.candidateIndex)} options={candidateOptions} onchange={(v) => (s.candidateIndex = Number(v))} width="270px" size="sm" searchable={false} ariaLabel="选择提取出的 JSON 片段" />
    {/if}
    <span class="j-grow"></span>
    <button type="button" class="btn btn-ghost btn-sm" onclick={() => void pasteToolText((t) => (s.input = t))}>粘贴剪贴板</button>
    <button type="button" class="btn btn-ghost btn-sm" onclick={() => (s.input = SAMPLE)}>载入混杂示例</button>
    <button type="button" class="btn btn-ghost btn-sm" onclick={() => (s.input = "")}>清空</button>
  </div>

  <div class="j-split">
    <section class="j-pane">
      <div class="j-pane-bar">
        <span class="j-title">输入（支持混杂中文日志 / URL / 缺字符 / 非标准 JSON）</span>
        <span class="j-meta mono">{textStat(s.input)}</span>
      </div>
      <textarea class="j-area mono" bind:value={s.input} placeholder={'粘贴任意 JSON 或混杂日志到这里，例如：\n接口 /api/buzz/getxxx 返回结果：{code:200, data:{list:[{id:1,name:"测试,甲"}]} 耗时:32ms'} spellcheck="false"></textarea>
    </section>

    <section class="j-pane">
      <div class="j-pane-bar">
        <span class="j-title">{s.mode === "fix" ? "修复后格式化结果" : "处理结果"}</span>
        <div class="j-acts">
          {#if s.mode === "fix"}
            <button type="button" class="btn btn-ghost btn-sm" onclick={() => void copyToolText(jsonResult.minified, "已复制压缩 JSON")} disabled={!jsonOutput}>复制压缩版</button>
          {/if}
          <button type="button" class="btn btn-subtle btn-sm" onclick={() => void copyToolText(jsonOutput)} disabled={!jsonOutput}>
            <Icon name="copy" size={12} /> 复制结果
          </button>
        </div>
      </div>
      {#if s.mode === "fix" && s.input.trim() && (jsonResult.notes.length > 0 || jsonResult.error)}
        <div class="j-notes">
          {#if jsonResult.error}
            <span class="j-err"><Icon name="warning" size={12} /> {jsonResult.error}</span>
          {:else}
            <span class="j-tag"><Icon name="checkCircle" size={11} /> 已自动修复并格式化</span>
            {#each jsonResult.notes as n (n)}<span class="j-pill">{n}</span>{/each}
          {/if}
        </div>
      {/if}
      <textarea class="j-area mono out" readonly value={jsonOutput} placeholder="结果将实时显示在这里…" spellcheck="false"></textarea>
    </section>
  </div>
</div>

<style>
  .j-tool { flex: 1; min-width: 0; min-height: 0; display: flex; flex-direction: column; }
  .j-bar { flex-shrink: 0; display: flex; align-items: center; flex-wrap: wrap; gap: 6px; padding: 8px 12px; border-bottom: 1px solid var(--border); background: var(--panel-inset); }
  .j-grow { flex: 1; }
  .j-split { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); }
  .j-pane { min-width: 0; min-height: 0; display: flex; flex-direction: column; border-right: 1px solid var(--border); }
  .j-pane:last-child { border-right: 0; }
  .j-pane-bar { flex-shrink: 0; display: flex; align-items: center; justify-content: space-between; gap: 8px; min-height: 38px; padding: 0 12px; border-bottom: 1px solid var(--border); background: var(--panel); }
  .j-title { font-size: var(--text-xs); font-weight: var(--weight-medium); color: var(--text-dim); }
  .j-meta { font-size: 10.5px; color: var(--text-faint); margin-left: auto; }
  .j-acts { display: flex; align-items: center; gap: 4px; margin-left: auto; }
  .j-area { flex: 1; min-height: 0; width: 100%; resize: none; border: 0; padding: 12px 14px; background: var(--inset); color: var(--text-code); font-family: var(--mono); font-size: 12.5px; line-height: 1.6; outline: none; tab-size: 2; }
  .j-area.out { background: var(--panel-inset); }
  .j-notes { flex-shrink: 0; max-height: 80px; overflow-y: auto; display: flex; flex-wrap: wrap; align-items: center; gap: 5px; padding: 7px 10px; border-bottom: 1px solid var(--border); background: var(--panel); }
  .j-tag { display: inline-flex; align-items: center; gap: 4px; font-size: 11px; color: var(--ok); font-weight: 500; }
  .j-pill { font-size: 11px; padding: 2px 6px; border-radius: 3px; background: var(--surface-2); color: var(--text-dim); }
  .j-err { display: inline-flex; align-items: center; gap: 5px; font-size: var(--text-xs); color: var(--danger); }
</style>
