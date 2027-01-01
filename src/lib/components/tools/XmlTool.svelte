<script lang="ts">
  import Icon from "../Icon.svelte";
  import { formatXmlText, xmlToJsonText, jsonToXmlText, escapeXml, unescapeXml, type ToolTextResult } from "../../xmlTools";
  import { getToolState, copyToolText, pasteToolText, textStat } from "./toolState.svelte";

  const s = getToolState("legacy-xml", () => ({ input: "", rootName: "root", label: "尚未执行转换" }));
  let xmlOut = $state<ToolTextResult>({ ok: true, result: "", note: "", error: "" });

  const SAMPLE = `<order id="10086" channel="wechat"><user><name>张三</name><vip>true</vip></user><items><item sku="A1" qty="2"/><item sku="B2" qty="1"/></items><remark>备注 &amp; 说明</remark></order>`;

  function runXml(kind: "format" | "minify" | "toJson" | "toXml" | "escape" | "unescape") {
    s.label = { format: "格式化 XML", minify: "压缩 XML", toJson: "XML 转 JSON", toXml: "JSON 转 XML", escape: "转义特殊字符", unescape: "去转义" }[kind];
    if (kind === "format") xmlOut = formatXmlText(s.input, false);
    else if (kind === "minify") xmlOut = formatXmlText(s.input, true);
    else if (kind === "toJson") xmlOut = xmlToJsonText(s.input);
    else if (kind === "toXml") xmlOut = jsonToXmlText(s.input, s.rootName.trim() || "root");
    else if (kind === "escape") xmlOut = { ok: true, result: escapeXml(s.input), note: "", error: "" };
    else xmlOut = { ok: true, result: unescapeXml(s.input), note: "", error: "" };
  }
</script>

<div class="x-tool">
  <div class="x-bar">
    <div class="x-btns">
      <button type="button" class="btn btn-primary btn-sm" onclick={() => runXml("format")}>格式化</button>
      <button type="button" class="btn btn-subtle btn-sm" onclick={() => runXml("minify")}>压缩</button>
      <button type="button" class="btn btn-subtle btn-sm" onclick={() => runXml("toJson")}>XML → JSON</button>
      <button type="button" class="btn btn-subtle btn-sm" onclick={() => runXml("toXml")}>JSON → XML</button>
    </div>
    <span class="x-root-box"><span>根标签</span><input class="input input-sm mono x-root" bind:value={s.rootName} aria-label="JSON 转 XML 根标签名" /></span>
    <button type="button" class="btn btn-ghost btn-sm" onclick={() => runXml("escape")}>转义</button>
    <button type="button" class="btn btn-ghost btn-sm" onclick={() => runXml("unescape")}>去转义</button>
    <span class="x-grow"></span>
    <button type="button" class="btn btn-ghost btn-sm" onclick={() => void pasteToolText((t) => (s.input = t))}>粘贴剪贴板</button>
    <button type="button" class="btn btn-ghost btn-sm" onclick={() => { s.input = SAMPLE; runXml("format"); }}>示例</button>
    <button type="button" class="btn btn-ghost btn-sm" onclick={() => (s.input = "")}>清空</button>
  </div>

  <div class="x-split">
    <section class="x-pane">
      <div class="x-pane-bar"><span class="x-title">输入（XML 或 JSON）</span><span class="x-meta mono">{textStat(s.input)}</span></div>
      <textarea class="x-area mono" bind:value={s.input} placeholder="粘贴 XML 或 JSON，点击上方按钮执行格式化 / 压缩 / 互转…" spellcheck="false"></textarea>
    </section>
    <section class="x-pane">
      <div class="x-pane-bar">
        <span class="x-title">输出 <span class="x-act">· {s.label}</span></span>
        <div class="x-acts">
          <button type="button" class="btn btn-ghost btn-sm" onclick={() => { if (xmlOut.result) { s.input = xmlOut.result; xmlOut = { ok: true, result: "", note: "", error: "" }; } }} disabled={!xmlOut.result}>送回输入</button>
          <button type="button" class="btn btn-subtle btn-sm" onclick={() => void copyToolText(xmlOut.result)} disabled={!xmlOut.result}><Icon name="copy" size={12} /> 复制结果</button>
        </div>
      </div>
      {#if xmlOut.note || xmlOut.error}
        <div class="x-notes">
          {#if xmlOut.error}<span class="x-err"><Icon name="warning" size={12} /> {xmlOut.error}</span>
          {:else}<span class="x-tag"><Icon name="checkCircle" size={11} /> 转换成功</span><span class="x-pill">{xmlOut.note}</span>{/if}
        </div>
      {/if}
      <textarea class="x-area mono out" readonly value={xmlOut.result} placeholder="转换结果将显示在这里…" spellcheck="false"></textarea>
    </section>
  </div>
</div>

<style>
  .x-tool { flex: 1; min-width: 0; min-height: 0; display: flex; flex-direction: column; }
  .x-bar { flex-shrink: 0; display: flex; align-items: center; flex-wrap: wrap; gap: 6px; padding: 8px 12px; border-bottom: 1px solid var(--border); background: var(--panel-inset); }
  .x-btns { display: inline-flex; gap: 4px; }
  .x-root-box { display: inline-flex; align-items: center; gap: 5px; font-size: var(--text-xs); color: var(--text-dim); margin-left: 6px; }
  .x-root { width: 84px; }
  .x-grow { flex: 1; }
  .x-split { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); }
  .x-pane { min-width: 0; min-height: 0; display: flex; flex-direction: column; border-right: 1px solid var(--border); }
  .x-pane:last-child { border-right: 0; }
  .x-pane-bar { flex-shrink: 0; display: flex; align-items: center; justify-content: space-between; gap: 8px; min-height: 38px; padding: 0 12px; border-bottom: 1px solid var(--border); background: var(--panel); }
  .x-title { font-size: var(--text-xs); font-weight: var(--weight-medium); color: var(--text-dim); }
  .x-act { color: var(--accent-ink); }
  .x-meta { font-size: 11px; color: var(--text-faint); }
  .x-acts { display: flex; gap: 4px; }
  .x-area { flex: 1; min-height: 0; width: 100%; resize: none; border: 0; padding: 12px 14px; background: var(--inset); color: var(--text-code); font-family: var(--mono); font-size: 12.5px; line-height: 1.6; outline: none; }
  .x-area.out { background: var(--panel-inset); }
  .x-notes { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; padding: 7px 10px; border-bottom: 1px solid var(--border); }
  .x-tag { display: inline-flex; align-items: center; gap: 4px; font-size: 11px; color: var(--ok); }
  .x-pill { font-size: 11px; padding: 2px 6px; border-radius: 3px; background: var(--surface-2); color: var(--text-dim); }
  .x-err { font-size: var(--text-xs); color: var(--danger); }
</style>
