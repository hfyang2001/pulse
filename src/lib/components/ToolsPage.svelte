<script lang="ts">
  import { app } from "../store.svelte";
  import Icon from "./Icon.svelte";
  import Select from "./Select.svelte";
  import { fixAndFormatJson, escapeJsonString, unescapeJsonString, parseLenientJson } from "../jsonFix";
  import { formatXmlText, xmlToJsonText, jsonToXmlText, escapeXml, unescapeXml, type ToolTextResult } from "../xmlTools";
  import { parseMyBatisLogs, formatSqlText, type MyBatisSqlEntry } from "../mybatis";

  type ToolTab = "json" | "xml" | "mybatis";
  let tab = $state<ToolTab>("json");

  // ===================== JSON 工具 =====================
  type JsonMode = "fix" | "minify" | "escape" | "unescape";
  let jsonMode = $state<JsonMode>("fix");
  let jsonInput = $state("");
  let jsonCandidateIndex = $state(0);
  let lastJsonInput = "";

  const jsonResult = $derived(fixAndFormatJson(jsonInput, jsonCandidateIndex));
  const candidateOptions = $derived(
    jsonResult.candidates.map((c, i) => ({
      value: String(i),
      label: `第 ${i + 1} 段（${c.length > 26 ? c.slice(0, 26) + "…" : c}）`,
    })),
  );

  $effect(() => {
    if (jsonInput !== lastJsonInput) {
      lastJsonInput = jsonInput;
      jsonCandidateIndex = 0;
    }
  });

  const jsonOutput = $derived.by((): string => {
    if (!jsonInput.trim()) return "";
    if (jsonMode === "fix") return jsonResult.ok ? jsonResult.formatted : "";
    if (jsonMode === "minify") {
      try {
        return JSON.stringify(JSON.parse(jsonInput.trim()));
      } catch {
        return JSON.stringify(parseLenientJson(jsonInput).value);
      }
    }
    if (jsonMode === "escape") return escapeJsonString(jsonInput);
    return unescapeJsonString(jsonInput);
  });

  const JSON_SAMPLE = `2026-12-29 10:25:01.223 [http-nio-8080-exec-5] INFO  c.example.OrderController - 收到下单请求 url=/api/buzz/getxxx?channel=wechat body={name: "张三(测试), age: 18, status: "OK", items: [{'sku':'SKU-001', qty:2,}, {'sku': 'SKU-002', qty: 1}], remark: "含，全角逗号：没问题", flag: True} 处理耗时=45ms`;

  // ===================== XML 工具 =====================
  let xmlInput = $state("");
  let xmlRootName = $state("root");
  let xmlActionLabel = $state("尚未执行转换");
  let xmlOut = $state<ToolTextResult>({ ok: true, result: "", note: "", error: "" });

  const XML_SAMPLE = `<order id="10086" channel="wechat"><user><name>张三</name><vip>true</vip></user><items><item sku="A1" qty="2"/><item sku="B2" qty="1"/></items><remark>备注 &amp; 说明</remark></order>`;

  function runXml(kind: "format" | "minify" | "toJson" | "toXml" | "escape" | "unescape") {
    xmlActionLabel = {
      format: "格式化 XML",
      minify: "压缩 XML（去除多余空白）",
      toJson: "XML 转 JSON",
      toXml: "JSON 转 XML",
      escape: "XML 特殊字符转义",
      unescape: "XML 特殊字符去转义",
    }[kind];
    if (kind === "format") xmlOut = formatXmlText(xmlInput, false);
    else if (kind === "minify") xmlOut = formatXmlText(xmlInput, true);
    else if (kind === "toJson") xmlOut = xmlToJsonText(xmlInput);
    else if (kind === "toXml") xmlOut = jsonToXmlText(xmlInput, xmlRootName.trim() || "root");
    else if (kind === "escape") xmlOut = { ok: true, result: escapeXml(xmlInput), note: "", error: "" };
    else xmlOut = { ok: true, result: unescapeXml(xmlInput), note: "", error: "" };
  }

  function swapXmlInputOutput() {
    if (!xmlOut.result) return;
    xmlInput = xmlOut.result;
    xmlOut = { ok: true, result: "", note: "", error: "" };
    xmlActionLabel = "结果已送回输入框，可继续执行下一步转换";
  }

  // ===================== MyBatis 日志解析 =====================
  let mybatisInput = $state("");
  let prettySql = $state(true);

  const mbResult = $derived(parseMyBatisLogs(mybatisInput));

  const MYBATIS_SAMPLE = `2026-12-29 10:30:15.101 [http-nio-8080-exec-3] DEBUG c.pulse.demo.OrderMapper.selectOrders - ==>  Preparing: SELECT id, order_no, status FROM orders
WHERE tenant_id = ? AND status = ? AND remark LIKE ?
2026-12-29 10:30:15.102 [http-nio-8080-exec-3] DEBUG c.pulse.demo.OrderMapper.selectOrders - ==> Parameters: 88(Long), PAID(String), %新,春(O'Reilly)%(String)
2026-12-29 10:30:15.105 [http-nio-8080-exec-3] DEBUG c.pulse.demo.OrderMapper.selectOrders - <==      Total: 2
2026-12-29 10:30:16.200 [http-nio-8080-exec-4] DEBUG c.pulse.demo.AccountMapper.updateBalance - ==> Preparing: UPDATE account SET balance = balance - ? WHERE user_id = ? AND version = ?
2026-12-29 10:30:16.201 [http-nio-8080-exec-4] DEBUG c.pulse.demo.AccountMapper.updateBalance - ==> Parameters: 19.9(BigDecimal), (null), 3(Integer)
2026-12-29 10:30:16.203 [http-nio-8080-exec-4] DEBUG c.pulse.demo.AccountMapper.updateBalance - <==    Updates: 1`;

  function displaySql(e: MyBatisSqlEntry): string {
    const withSemi = e.executableSql.replace(/;\s*$/, "") + ";";
    return prettySql ? formatSqlText(e.executableSql) + ";" : withSemi;
  }

  function copyAllSql() {
    if (mbResult.entries.length === 0) return;
    const all = mbResult.entries.map((e) => displaySql(e)).join("\n\n");
    void copyText(all, `已复制全部 ${mbResult.entries.length} 条可执行 SQL`);
  }

  async function copyText(t: string, msg = "已复制到剪贴板") {
    if (!t) return;
    try {
      await navigator.clipboard.writeText(t);
      app.toast(msg, "ok");
    } catch {
      app.toast("复制失败，请手动选择文本复制", "err");
    }
  }

  async function pasteClipboardTo(target: "json" | "xml" | "mybatis") {
    try {
      const text = await navigator.clipboard.readText();
      if (!text) {
        app.toast("剪贴板为空", "err");
        return;
      }
      if (target === "json") jsonInput = text;
      else if (target === "xml") xmlInput = text;
      else mybatisInput = text;
      app.toast("已从剪贴板粘贴到输入框", "ok");
    } catch {
      app.toast("读取剪贴板失败，可直接在输入框按 Ctrl+V", "err");
    }
  }

  function fmtCount(n: number): string {
    return n > 10000 ? (n / 10000).toFixed(1) + "w" : String(n);
  }
</script>

<div class="tools-page">
  <header class="tp-head">
    <div class="tp-title">
      <span class="tp-ico"><Icon name="wrench" size={16} /></span>
      <h2>工具箱 Tools</h2>
      <span class="tp-sub">本地离线处理 · 数据不出本机</span>
    </div>
    <nav class="tp-tabs" aria-label="工具分类">
      <button type="button" class={["tp-tab", { active: tab === "json" }]} onclick={() => (tab = "json")}>
        <Icon name="braces" size={13} /> JSON 处理
      </button>
      <button type="button" class={["tp-tab", { active: tab === "xml" }]} onclick={() => (tab = "xml")}>
        <Icon name="code" size={13} /> XML 处理
      </button>
      <button type="button" class={["tp-tab", { active: tab === "mybatis" }]} onclick={() => (tab = "mybatis")}>
        <Icon name="database" size={13} /> MyBatis 日志解析
      </button>
    </nav>
  </header>

  {#if tab === "json"}
    <div class="tp-bar">
      <div class="seg tp-seg" role="group" aria-label="JSON 处理模式">
        <button type="button" class={{ active: jsonMode === "fix" }} onclick={() => (jsonMode = "fix")}>容错修复 + 格式化</button>
        <button type="button" class={{ active: jsonMode === "minify" }} onclick={() => (jsonMode = "minify")}>压缩</button>
        <button type="button" class={{ active: jsonMode === "escape" }} onclick={() => (jsonMode = "escape")}>字符串转义</button>
        <button type="button" class={{ active: jsonMode === "unescape" }} onclick={() => (jsonMode = "unescape")}>字符串去转义</button>
      </div>
      {#if jsonMode === "fix" && jsonResult.candidates.length > 1}
        <Select
          value={String(jsonResult.candidateIndex)}
          options={candidateOptions}
          onchange={(v) => (jsonCandidateIndex = Number(v))}
          width="270px"
          size="sm"
          searchable={false}
          ariaLabel="选择提取出的 JSON 片段"
        />
      {/if}
      <span class="tp-grow"></span>
      <button type="button" class="btn btn-ghost btn-sm" onclick={() => pasteClipboardTo("json")}>
        <Icon name="clipboardCheck" size={12} /> 粘贴剪贴板
      </button>
      <button type="button" class="btn btn-ghost btn-sm" onclick={() => (jsonInput = JSON_SAMPLE)}>载入混杂示例</button>
      <button type="button" class="btn btn-ghost btn-sm" onclick={() => (jsonInput = "")}>清空</button>
    </div>

    <div class="tp-split">
      <section class="tp-pane">
        <div class="pane-bar">
          <span class="pane-title">输入（支持混杂中文日志 / URL / 缺字符 / 非标准 JSON）</span>
          <span class="pane-meta mono">{fmtCount(jsonInput.length)} 字符</span>
        </div>
        <textarea
          class="tool-area mono"
          bind:value={jsonInput}
          placeholder={'粘贴任意 JSON 或混杂日志到这里，例如：\n接口 /api/buzz/getxxx 返回结果：{code:200, data:{list:[{id:1,name:"测试,甲"}]} 耗时:32ms'}
          spellcheck="false"
        ></textarea>
      </section>

      <section class="tp-pane">
        <div class="pane-bar">
          <span class="pane-title">{jsonMode === "fix" ? "修复后格式化结果" : "处理结果"}</span>
          <div class="pane-acts">
            {#if jsonMode === "fix"}
              <button type="button" class="btn btn-ghost btn-sm" onclick={() => void copyText(jsonResult.minified, "已复制压缩 JSON")} disabled={!jsonOutput}>复制压缩版</button>
            {/if}
            <button type="button" class="btn btn-subtle btn-sm" onclick={() => void copyText(jsonOutput)} disabled={!jsonOutput}>
              <Icon name="copy" size={12} /> 复制结果
            </button>
          </div>
        </div>
        {#if jsonMode === "fix" && jsonInput.trim() && (jsonResult.notes.length > 0 || jsonResult.error)}
          <div class="notes-strip">
            {#if jsonResult.error}
              <span class="note-err"><Icon name="warning" size={12} /> {jsonResult.error}</span>
            {:else}
              <span class="note-tag"><Icon name="checkCircle" size={11} /> 已自动修复并格式化</span>
              {#each jsonResult.notes as n (n)}<span class="note-pill">{n}</span>{/each}
            {/if}
          </div>
        {/if}
        <textarea class="tool-area mono out-area" readonly value={jsonOutput} placeholder="结果将实时显示在这里…" spellcheck="false"></textarea>
      </section>
    </div>
  {:else if tab === "xml"}
    <div class="tp-bar wrap-bar">
      <div class="btn-group">
        <button type="button" class="btn btn-primary btn-sm" onclick={() => runXml("format")}>格式化</button>
        <button type="button" class="btn btn-subtle btn-sm" onclick={() => runXml("minify")}>压缩</button>
        <button type="button" class="btn btn-subtle btn-sm" onclick={() => runXml("toJson")}>XML → JSON</button>
        <button type="button" class="btn btn-subtle btn-sm" onclick={() => runXml("toXml")}>JSON → XML</button>
      </div>
      <div class="xml-root-box">
        <span>根标签</span>
        <input class="input input-sm mono root-input" bind:value={xmlRootName} aria-label="JSON 转 XML 根标签名" />
      </div>
      <button type="button" class="btn btn-ghost btn-sm" onclick={() => runXml("escape")}>转义</button>
      <button type="button" class="btn btn-ghost btn-sm" onclick={() => runXml("unescape")}>去转义</button>
      <span class="tp-grow"></span>
      <button type="button" class="btn btn-ghost btn-sm" onclick={() => pasteClipboardTo("xml")}>粘贴剪贴板</button>
      <button type="button" class="btn btn-ghost btn-sm" onclick={() => (xmlInput = XML_SAMPLE)}>示例</button>
      <button type="button" class="btn btn-ghost btn-sm" onclick={() => (xmlInput = "")}>清空</button>
    </div>

    <div class="tp-split">
      <section class="tp-pane">
        <div class="pane-bar">
          <span class="pane-title">输入（XML 或 JSON）</span>
          <span class="pane-meta mono">{fmtCount(xmlInput.length)} 字符</span>
        </div>
        <textarea class="tool-area mono" bind:value={xmlInput} placeholder="粘贴 XML 或 JSON，点击上方按钮执行格式化 / 压缩 / 互转…" spellcheck="false"></textarea>
      </section>

      <section class="tp-pane">
        <div class="pane-bar">
          <span class="pane-title">输出 <span class="pane-act-lbl">· {xmlActionLabel}</span></span>
          <div class="pane-acts">
            <button type="button" class="btn btn-ghost btn-sm" onclick={swapXmlInputOutput} disabled={!xmlOut.result} title="将右侧结果放入左侧输入框继续处理">送回输入</button>
            <button type="button" class="btn btn-subtle btn-sm" onclick={() => void copyText(xmlOut.result)} disabled={!xmlOut.result}>
              <Icon name="copy" size={12} /> 复制结果
            </button>
          </div>
        </div>
        {#if xmlOut.note || xmlOut.error}
          <div class="notes-strip">
            {#if xmlOut.error}
              <span class="note-err"><Icon name="warning" size={12} /> {xmlOut.error}</span>
            {:else}
              <span class="note-tag"><Icon name="checkCircle" size={11} /> 转换成功</span>
              <span class="note-pill">{xmlOut.note}</span>
            {/if}
          </div>
        {/if}
        <textarea class="tool-area mono out-area" readonly value={xmlOut.result} placeholder="转换结果将显示在这里…" spellcheck="false"></textarea>
      </section>
    </div>
  {:else}
    <div class="tp-bar">
      <span class="mb-tip">自动识别 <code>==&gt; Preparing</code> / <code>==&gt; Parameters</code> / <code>&lt;== Total·Updates</code>，把 <code>?</code> 回填为可执行 SQL</span>
      <span class="tp-grow"></span>
      <button type="button" class="btn btn-ghost btn-sm" onclick={() => pasteClipboardTo("mybatis")}>粘贴剪贴板</button>
      <button type="button" class="btn btn-ghost btn-sm" onclick={() => (mybatisInput = MYBATIS_SAMPLE)}>载入示例</button>
      <button type="button" class="btn btn-ghost btn-sm" onclick={() => (mybatisInput = "")}>清空</button>
    </div>

    <div class="tp-split">
      <section class="tp-pane">
        <div class="pane-bar">
          <span class="pane-title">MyBatis 控制台日志</span>
          <span class="pane-meta mono">{fmtCount(mybatisInput.length)} 字符</span>
        </div>
        <textarea
          class="tool-area mono"
          bind:value={mybatisInput}
          placeholder={"粘贴 MyBatis 日志，例如：\n==>  Preparing: SELECT * FROM user WHERE id = ? AND status = ?\n==> Parameters: 1001(Long), ACTIVE(String)\n<==      Total: 1"}
          spellcheck="false"
        ></textarea>
      </section>

      <section class="tp-pane mb-pane">
        <div class="pane-bar">
          <span class="pane-title">解析结果（{mbResult.sqlCount} 条 SQL · 带参数 {mbResult.withParamsCount} 条 · 有返回统计 {mbResult.withResultCount} 条）</span>
          <div class="pane-acts">
            <button type="button" class={["btn btn-ghost btn-sm", { active: prettySql }]} onclick={() => (prettySql = !prettySql)}>
              {prettySql ? "切换单行 SQL" : "切换多行美化"}
            </button>
            <button type="button" class="btn btn-primary btn-sm" onclick={copyAllSql} disabled={mbResult.sqlCount === 0}>
              <Icon name="copy" size={12} /> 复制全部可执行 SQL
            </button>
          </div>
        </div>
        <div class="mb-results">
          {#if mbResult.entries.length === 0}
            <div class="mb-empty">
              <Icon name="database" size={26} />
              <p>粘贴 MyBatis 日志后自动解析</p>
              <span>支持多行 SQL、SpringBoot logback 时间戳/线程前缀、参数内含逗号或括号、空参数与 null、多条 SQL 连续块</span>
            </div>
          {:else}
            {#each mbResult.entries as e, i (e.id)}
              <div class="sql-card">
                <div class="sql-card-head">
                  <span class="sql-idx mono">#{i + 1}</span>
                  <span class="sql-stmt mono" title={e.statement}>{e.statement || "（未识别 Mapper 语句名）"}</span>
                  {#if e.result}<span class="sql-res">{e.result.replace("<==", "").trim()}</span>{/if}
                  <button type="button" class="btn btn-subtle btn-sm" onclick={() => void copyText(displaySql(e), "已复制第 " + (i + 1) + " 条 SQL")}>
                    <Icon name="copy" size={11} /> 复制 SQL
                  </button>
                </div>
                <pre class="sql-pre mono">{displaySql(e)}</pre>
                {#if e.params.length > 0}
                  <div class="param-list">
                    {#each e.params as p, pi (pi)}
                      <span class="param-chip mono" title={"原始：" + p.raw}>
                        ${pi + 1} = {p.value === "" ? "''" : p.value.length > 28 ? p.value.slice(0, 28) + "…" : p.value}
                        <em>{p.type}</em>
                      </span>
                    {/each}
                  </div>
                {:else}
                  <div class="param-none">无参数（SQL 中无可绑定占位参数）</div>
                {/if}
              </div>
            {/each}
          {/if}
        </div>
      </section>
    </div>
  {/if}
</div>

<style>
  .tools-page {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--panel);
  }
  .tp-head {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    height: 48px;
    padding: 0 16px;
    border-bottom: 1px solid var(--border);
  }
  .tp-title {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .tp-ico {
    display: inline-flex;
    color: var(--accent-ink);
  }
  .tp-title h2 {
    margin: 0;
    font-size: var(--text-lg);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
  }
  .tp-sub {
    font-size: var(--text-xs);
    color: var(--text-faint);
    margin-left: 6px;
  }
  .tp-tabs {
    display: flex;
    align-items: center;
    align-self: stretch;
    gap: 2px;
  }
  .tp-tab {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 14px;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-sm);
    cursor: pointer;
  }
  .tp-tab:hover {
    color: var(--text);
  }
  .tp-tab.active {
    color: var(--accent-ink);
    font-weight: var(--weight-medium);
  }
  .tp-tab::after {
    content: "";
    position: absolute;
    left: 10px;
    right: 10px;
    bottom: 0;
    height: 2px;
    background: var(--accent);
    opacity: 0;
  }
  .tp-tab.active::after {
    opacity: 1;
  }
  .tp-bar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--border);
    background: var(--panel-inset);
  }
  .wrap-bar {
    flex-wrap: wrap;
  }
  .tp-seg button {
    white-space: nowrap;
  }
  .tp-grow {
    flex: 1;
  }
  .btn-group {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .xml-root-box {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: var(--text-xs);
    color: var(--text-dim);
    margin-left: 6px;
  }
  .root-input {
    width: 84px;
  }
  .tp-split {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  }
  .tp-pane {
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    border-right: 1px solid var(--border);
  }
  .tp-pane:last-child {
    border-right: 0;
  }
  .pane-bar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    min-height: 38px;
    padding: 0 12px;
    border-bottom: 1px solid var(--border);
    background: var(--panel);
  }
  .pane-title {
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pane-act-lbl {
    color: var(--accent-ink);
    font-weight: 400;
  }
  .pane-meta {
    font-size: 11px;
    color: var(--text-faint);
    flex-shrink: 0;
  }
  .pane-acts {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }
  .tool-area {
    flex: 1;
    min-height: 0;
    width: 100%;
    resize: none;
    border: 0;
    padding: 12px 14px;
    background: var(--inset);
    color: var(--text-code);
    font-size: 12.5px;
    line-height: 1.6;
    outline: none;
    tab-size: 2;
  }
  .tool-area::placeholder {
    color: var(--text-faint);
  }
  .out-area {
    background: var(--panel-inset);
  }
  .notes-strip {
    flex-shrink: 0;
    max-height: 86px;
    overflow-y: auto;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
    padding: 7px 10px;
    border-bottom: 1px solid var(--border);
    background: var(--panel);
  }
  .note-tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    font-weight: var(--weight-medium);
    color: var(--ok);
  }
  .note-pill {
    display: inline-block;
    font-size: 11px;
    padding: 2px 6px;
    border-radius: 3px;
    background: var(--surface-2);
    color: var(--text-dim);
  }
  .note-err {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: var(--text-xs);
    color: var(--danger);
  }
  .mb-tip {
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .mb-tip code {
    font-family: var(--mono);
    color: var(--accent-ink);
  }
  .mb-results {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 10px 12px;
    background: var(--inset);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .mb-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: 100%;
    min-height: 240px;
    color: var(--text-faint);
    text-align: center;
  }
  .mb-empty p {
    margin: 4px 0 0;
    font-size: var(--text-base);
    color: var(--text-dim);
  }
  .mb-empty span {
    max-width: 420px;
    font-size: var(--text-xs);
    line-height: 1.6;
  }
  .sql-card {
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel);
    overflow: hidden;
  }
  .sql-card-head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border-bottom: 1px solid var(--border);
    background: var(--panel-inset);
  }
  .sql-idx {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--accent-ink);
  }
  .sql-stmt {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 11.5px;
    color: var(--text-dim);
  }
  .sql-res {
    flex-shrink: 0;
    font-size: 11px;
    padding: 1px 6px;
    border-radius: 3px;
    background: rgba(52, 211, 153, 0.1);
    color: var(--ok);
  }
  .sql-pre {
    margin: 0;
    padding: 10px 12px;
    font-size: 12px;
    line-height: 1.6;
    color: var(--text-code);
    white-space: pre-wrap;
    word-break: break-word;
    user-select: text;
  }
  .param-list {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    padding: 7px 10px;
    border-top: 1px solid var(--border);
  }
  .param-chip {
    font-size: 11px;
    padding: 2px 7px;
    border-radius: 3px;
    background: var(--surface-1);
    border: 1px solid var(--border);
    color: var(--text);
  }
  .param-chip em {
    font-style: normal;
    color: var(--text-faint);
    margin-left: 4px;
    font-size: 10.5px;
  }
  .param-none {
    padding: 5px 10px;
    font-size: 11px;
    color: var(--text-faint);
    border-top: 1px solid var(--border);
  }
</style>
