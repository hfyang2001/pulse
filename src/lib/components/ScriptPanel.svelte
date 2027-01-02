<script lang="ts">
  import { untrack } from "svelte";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import Icon from "./Icon.svelte";
  import CodeEditor from "./CodeEditor.svelte";
  import { SCRIPT_SNIPPETS, type ScriptSnippet } from "../scriptSnippets";

  interface Props {
    interfaceId: string;
  }
  let { interfaceId }: Props = $props();

  const PRE_PLACEHOLDER = "// 请求发送前执行，例如：\n// pm.variables.set('traceId', 'req-' + Date.now());";
  const POST_PLACEHOLDER =
    "// 响应返回后执行，例如：\n// const json = pm.response.json();\n// pm.environment.set('token', json.data.token);";
  const EXAMPLE = `// SpringBoot 登录后置脚本示例：兼容 data.accessToken 并注入后续 Bearer
const body = pm.response.json();
const token = body.data && (body.data.accessToken || body.data.token);
if (!token) throw new Error("登录响应未返回 token");

pm.environment.set("token", token);
// 后续接口也可用「内置模板 → Bearer Token 自动注入」自动带上请求头
console.log("登录成功，token 已保存到当前环境");`;

  let pre = $state("");
  let post = $state("");
  let basePre = $state("");
  let basePost = $state("");
  let updatedAt = $state(0);
  let loaded = $state(false);
  void app.refreshNodeStatus(true);
  let loading = $state(false);
  let saving = $state(false);
  let loadError = $state<string | null>(null);
  let loadSeq = 0;

  const noInterface = $derived(!interfaceId || interfaceId.startsWith("quick:"));
  const dirty = $derived(loaded && (pre !== basePre || post !== basePost));

  $effect(() => {
    const id = interfaceId;
    untrack(() => {
      void load(id);
    });
  });

  async function load(id: string) {
    const seq = ++loadSeq;
    loaded = false;
    loading = false;
    loadError = null;
    if (!id || id.startsWith("quick:")) {
      pre = "";
      post = "";
      basePre = "";
      basePost = "";
      updatedAt = 0;
      return;
    }
    loading = true;
    try {
      const res = await api.getInterfaceScripts(id);
      if (seq !== loadSeq) return;
      const p = res?.preScript ?? "";
      const q = res?.postScript ?? "";
      pre = p;
      post = q;
      basePre = p;
      basePost = q;
      updatedAt = res?.updatedAt ?? 0;
      loaded = true;
    } catch (e) {
      if (seq === loadSeq) {
        loadError = errorText(e);
        app.toast("加载接口脚本失败：" + loadError, "err");
      }
    } finally {
      if (seq === loadSeq) loading = false;
    }
  }

  async function save() {
    const id = interfaceId;
    if (!id || id.startsWith("quick:") || !loaded || saving || !dirty) return;
    const sentPre = pre;
    const sentPost = post;
    saving = true;
    try {
      const res = await api.saveInterfaceScripts({
        interfaceId: id,
        preScript: sentPre,
        postScript: sentPost,
        updatedAt,
      });
      if (id === interfaceId) {
        basePre = sentPre;
        basePost = sentPost;
        updatedAt = res?.updatedAt ?? updatedAt;
      }
      app.toast("脚本已保存", "ok");
    } catch (e) {
      app.toast("保存脚本失败：" + errorText(e), "err");
    } finally {
      saving = false;
    }
  }

  let pickerStage = $state<"pre" | "post" | null>(null);
  let snippetQuery = $state("");
  let snippetCat = $state("全部");
  let previewId = $state<string | null>(null);

  const scriptVariables = $derived.by(() => {
    const keys = new Set<string>(["$timestamp", "$uuid", "$randomInt"]);
    for (const v of app.activeEnv?.variables ?? []) {
      const k = (v.key ?? "").trim();
      if (v.enabled && k) keys.add(k);
    }
    for (const ov of app.activeOverlayEnvs) {
      for (const v of ov.variables) {
        const k = (v.key ?? "").trim();
        if (v.enabled && k) keys.add(k);
      }
    }
    for (const v of app.variables) {
      const k = (v.key ?? "").trim();
      if (v.enabled && v.scope === "global" && k) keys.add(k);
    }
    return Array.from(keys);
  });

  const stageSnippets = $derived.by(() => {
    const list = SCRIPT_SNIPPETS.filter((sn) => sn.stage === pickerStage);
    const q = snippetQuery.trim().toLowerCase();
    return list.filter((sn) => {
      if (snippetCat !== "全部" && sn.category !== snippetCat) return false;
      if (!q) return true;
      return sn.title.toLowerCase().includes(q) || sn.summary.toLowerCase().includes(q) || sn.category.toLowerCase().includes(q);
    });
  });

  const stageCategories = $derived.by(() => {
    const set = new Set<string>();
    for (const sn of SCRIPT_SNIPPETS) if (sn.stage === pickerStage) set.add(sn.category);
    return ["全部", ...Array.from(set)];
  });

  function togglePicker(stage: "pre" | "post") {
    if (pickerStage === stage) {
      pickerStage = null;
      return;
    }
    pickerStage = stage;
    snippetQuery = "";
    snippetCat = "全部";
    previewId = null;
  }

  function insertSnippet(sn: ScriptSnippet) {
    if (sn.stage === "pre") {
      pre = pre.trim() ? pre.trimEnd() + "\n\n" + sn.code : sn.code;
    } else {
      post = post.trim() ? post.trimEnd() + "\n\n" + sn.code : sn.code;
    }
    app.toast("已追加模板「" + sn.title + "」，点击右上角保存后生效", "ok");
  }
</script>

<div class="sp">
  {#if noInterface}
    <div class="sp-empty">
      <span class="sp-empty-icon"><Icon name="terminal" size={18} /></span>
      <div class="sp-empty-text">
        <p class="sp-empty-title">保存接口后可配置前置 / 后置脚本</p>
        <p class="hint sp-empty-sub">当前是尚未保存的快捷请求，保存为接口后即可在此编写脚本。</p>
      </div>
    </div>
  {:else}
    {#if app.nodeStatus && !app.nodeStatus.available}
      <div class="node-env-bar" data-testid="script-panel-node-hint">
        <Icon name="info" size={13} />
        <span class="neb-txt">未检测到 Node.js：前置/后置脚本暂不能运行（普通接口调试与断言不受影响）。</span>
        <button type="button" class="btn btn-subtle btn-sm" data-testid="script-panel-open-node-guide" onclick={() => app.openNodeGuide()}>
          安装引导 / 指定 node.exe
        </button>
        <button type="button" class="btn btn-ghost btn-sm" onclick={() => app.refreshNodeStatus(true)}>重新检测</button>
      </div>
    {/if}
    <div class="sp-bar card">
      <span class="sp-bar-icon"><Icon name="terminal" size={14} /></span>
      <span class="sp-bar-title">接口脚本</span>
      {#if loading}
        <span class="tag"><span class="sp-dot pulse"></span>加载中…</span>
      {:else if loadError}
        <span class="tag danger"><Icon name="warning" size={11} /> 加载失败</span>
      {:else if dirty}
        <span class="tag warn"><span class="sp-dot"></span>未保存</span>
      {:else if loaded}
        <span class="tag ok"><Icon name="checkCircle" size={11} /> 已保存</span>
      {/if}
      <span class="sp-grow"></span>
      <button class="btn btn-primary btn-sm" onclick={save} disabled={!loaded || !dirty || saving}>
        <Icon name="save" size={12} /> {saving ? "保存中…" : "保存脚本"}
      </button>
    </div>

    {#if loadError}
      <div class="sp-err">
        <Icon name="warning" size={13} />
        <span class="sp-err-text">加载脚本失败：{loadError}</span>
        <button class="btn btn-ghost btn-sm" onclick={() => load(interfaceId)}>重试</button>
      </div>
    {/if}

    <section class="sp-block">
      <div class="sp-block-head">
        <span class="sp-step"><Icon name="send" size={12} /></span>
        <h4>前置脚本</h4>
        <span class="hint">发送前执行：可修改请求头 / Body / URL、生成签名（内置 JS 引擎，无需安装 Node.js，支持 crypto / Buffer / {"{{变量}}"}）</span>
        <button type="button" class={["btn btn-ghost btn-sm tpl-btn", { active: pickerStage === "pre" }]} onclick={() => togglePicker("pre")}>
          <Icon name="wand" size={12} /> 内置模板
        </button>
      </div>
      {#if pickerStage === "pre"}
        {@render templatePicker()}
      {/if}
      <div class={["sp-editor", { locked: loading || !loaded }]}>
        <CodeEditor
          value={pre}
          lang="javascript"
          variables={scriptVariables}
          placeholder={PRE_PLACEHOLDER}
          onChange={(v) => {
            if (!loading && loaded) pre = v;
          }}
        />
      </div>
    </section>

    <section class="sp-block">
      <div class="sp-block-head">
        <span class="sp-step"><Icon name="download" size={12} /></span>
        <h4>后置脚本</h4>
        <span class="hint">返回后执行：提取 Token / 分页数据、业务码断言、写回环境变量</span>
        <button type="button" class={["btn btn-ghost btn-sm tpl-btn", { active: pickerStage === "post" }]} onclick={() => togglePicker("post")}>
          <Icon name="wand" size={12} /> 内置模板
        </button>
      </div>
      {#if pickerStage === "post"}
        {@render templatePicker()}
      {/if}
      <div class={["sp-editor", { locked: loading || !loaded }]}>
        <CodeEditor
          value={post}
          lang="javascript"
          variables={scriptVariables}
          placeholder={POST_PLACEHOLDER}
          onChange={(v) => {
            if (!loading && loaded) post = v;
          }}
        />
      </div>
    </section>

    <section class="sp-doc card">
      <div class="sp-doc-head">
        <div class="sp-doc-title"><Icon name="doc" size={13} /><h4>API 说明</h4></div>
        <span class="hint">脚本在本机沙箱执行（单次超时 8 秒，可读写本机文件/网络）；请只运行可信来源的脚本，脚本抛错会标记本次请求失败</span>
      </div>

      <div class="sp-group">
        <div class="sp-group-title">变量</div>
        <div class="sp-api-item">
          <div class="sp-sigs">
            <code>pm.variables.get(key)</code>
            <code>pm.variables.set(key, value)</code>
          </div>
          <span class="sp-api-desc">本次请求内有效的临时变量（优先级最高）</span>
        </div>
        <div class="sp-api-item">
          <div class="sp-sigs">
            <code>pm.environment.get(key)</code>
            <code>pm.environment.set(key, value)</code>
          </div>
          <span class="sp-api-desc">读取 / 写回当前环境变量</span>
        </div>
        <div class="sp-api-item">
          <div class="sp-sigs">
            <code>pm.globals.get(key)</code>
            <code>pm.globals.set(key, value)</code>
          </div>
          <span class="sp-api-desc">读取 / 写回全局变量</span>
        </div>
      </div>

      <div class="sp-group">
        <div class="sp-group-title">请求修改（前置脚本直接生效）</div>
        <div class="sp-api-item">
          <div class="sp-sigs">
            <code>pm.request.setHeader(key, val)</code>
            <code>pm.request.headers.upsert(key, val)</code>
            <code>pm.request.headers.remove(key)</code>
            <code>pm.request.getHeader(key)</code>
          </div>
          <span class="sp-api-desc">读写请求头（不区分大小写）</span>
        </div>
        <div class="sp-api-item">
          <div class="sp-sigs">
            <code>pm.request.updateBody(objOrStr)</code>
            <code>pm.request.body = ...</code>
            <code>pm.request.url = ...</code>
          </div>
          <span class="sp-api-desc">updateBody 传对象时自动 JSON.stringify 并补 Content-Type</span>
        </div>
        <div class="sp-api-item">
          <div class="sp-sigs">
            <code>pm.response.status</code>
            <code>pm.response.headers</code>
            <code>pm.response.body</code>
            <code>pm.response.json()</code>
          </div>
          <span class="sp-api-desc">当前响应（仅后置脚本可用）</span>
        </div>
      </div>

      <div class="sp-group">
        <div class="sp-group-title">加解密与断言</div>
        <div class="sp-api-item">
          <div class="sp-sigs">
            <code>crypto.createHash('md5')</code>
            <code>crypto.createHmac('sha256', key)</code>
            <code>Buffer.from(str).toString('base64')</code>
          </div>
          <span class="sp-api-desc">内置 Node crypto / Buffer（MD5 / HMAC / AES 加解密、randomUUID）</span>
        </div>
        <div class="sp-api-item">
          <div class="sp-sigs">
            <code>pm.test('名称', () =&gt; ...)</code>
            <code>pm.expect(actual).toBe(expected)</code>
          </div>
          <span class="sp-api-desc">toBe / toEqual / toContain / toExist / toBeTruthy / toBeGreaterThan；失败会计入脚本错误</span>
        </div>
      </div>

      <div class="sp-group">
        <div class="sp-group-title">日志</div>
        <div class="sp-api-item">
          <div class="sp-sigs"><code>console.log(...)</code></div>
          <span class="sp-api-desc">输出到脚本日志，可在测试结果中查看</span>
        </div>
      </div>

      <div class="sp-example-wrap">
        <div class="sp-example-head"><Icon name="code" size={12} /><span>示例 · 后置脚本</span></div>
        <pre class="sp-example mono">{EXAMPLE}</pre>
      </div>

      <p class="sp-note hint">
        <span class="sp-note-icon"><Icon name="info" size={12} /></span>
        <span>请求 URL、请求头与请求体中的 <code>{"{{"}token{"}}"}</code> 等模板占位符会在发送前替换为变量值（包括前置脚本通过 pm.variables.set 写入的值）。</span>
      </p>
    </section>
  {/if}
</div>

{#snippet templatePicker()}
  <div class="tpl-picker">
    <div class="tpl-bar">
      <div class="tpl-search">
        <Icon name="search" size={12} />
        <input class="input input-sm" bind:value={snippetQuery} placeholder="搜索模板（如 Token、签名、分页）…" aria-label="搜索脚本模板" />
      </div>
      <button type="button" class="icon-btn sm" onclick={() => (pickerStage = null)} title="收起模板库" aria-label="收起模板库">
        <Icon name="close" size={13} />
      </button>
    </div>
    <div class="tpl-cats">
      {#each stageCategories as cat (cat)}
        <button type="button" class={["tpl-cat", { active: snippetCat === cat }]} onclick={() => (snippetCat = cat)}>{cat}</button>
      {/each}
    </div>
    {#if stageSnippets.length === 0}
      <p class="hint tpl-empty">没有匹配的模板</p>
    {:else}
      <div class="tpl-grid">
        {#each stageSnippets as sn (sn.id)}
          <div class="tpl-card">
            <div class="tpl-card-head">
              <span class="tpl-title">{sn.title}</span>
              <span class="tpl-cat-tag">{sn.category}</span>
            </div>
            <p class="tpl-desc">{sn.summary}</p>
            {#if previewId === sn.id}
              <pre class="tpl-preview mono">{sn.code}</pre>
            {/if}
            <div class="tpl-acts">
              <button type="button" class="btn btn-ghost btn-sm" onclick={() => (previewId = previewId === sn.id ? null : sn.id)}>
                {previewId === sn.id ? "收起代码" : "预览代码"}
              </button>
              <button type="button" class="btn btn-subtle btn-sm" onclick={() => insertSnippet(sn)}>
                <Icon name="plus" size={11} /> 追加插入
              </button>
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </div>
{/snippet}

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

  .sp {
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
    padding: 4px 10px 16px;
    min-height: 0;
  }
  .sp-empty {
    display: flex;
    align-items: center;
    gap: var(--sp-6);
    padding: var(--sp-9) var(--sp-8);
    border-radius: var(--r-lg);
    border: 1px dashed var(--border-strong);
    background: var(--panel-inset);
  }
  .sp-empty-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    flex-shrink: 0;
    border-radius: var(--r-md);
    border: 1px solid var(--accent-border);
    background: var(--accent-soft);
    color: var(--accent-ink);
  }
  .sp-empty-text {
    min-width: 0;
  }
  .sp-empty-title {
    margin: 0 0 3px;
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
  }
  .sp-empty-sub {
    margin: 0;
  }
  .sp-bar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--sp-4);
    padding: 7px 10px;
    border-radius: var(--r-lg);
  }
  .sp-bar-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    flex-shrink: 0;
    border-radius: var(--r-sm);
    border: 1px solid var(--accent-border);
    background: var(--accent-soft);
    color: var(--accent-ink);
  }
  .sp-bar-title {
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-tight);
    color: var(--text-strong);
    white-space: nowrap;
  }
  .sp-dot {
    width: 6px;
    height: 6px;
    flex-shrink: 0;
    border-radius: 50%;
    background: currentColor;
  }
  .sp-dot.pulse {
    animation: spPulse 1s var(--ease) infinite;
  }
  @keyframes spPulse {
    0%,
    100% {
      opacity: 0.35;
      transform: scale(0.8);
    }
    50% {
      opacity: 1;
      transform: scale(1);
    }
  }
  .sp-grow {
    flex: 1;
  }
  :global([data-theme="light"]) .sp-bar .tag.ok {
    color: #047857;
    border-color: rgba(5, 150, 105, 0.32);
    background: rgba(5, 150, 105, 0.1);
  }
  :global([data-theme="light"]) .sp-bar .tag.warn {
    color: #b45309;
    border-color: rgba(180, 83, 9, 0.32);
    background: rgba(217, 119, 6, 0.1);
  }
  :global([data-theme="light"]) .sp-bar .tag.danger {
    color: #be123c;
    border-color: rgba(190, 18, 60, 0.3);
    background: rgba(225, 29, 72, 0.08);
  }
  .sp-err {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    padding: 7px 10px;
    border-radius: var(--r-md);
    border: 1px solid rgba(251, 113, 133, 0.3);
    background: rgba(251, 113, 133, 0.09);
    color: var(--danger);
    font-size: var(--text-sm);
  }
  .sp-err-text {
    flex: 1;
    min-width: 0;
    word-break: break-word;
  }
  .sp-err .btn {
    flex-shrink: 0;
    color: var(--danger);
  }
  .sp-err .btn:hover {
    background: rgba(251, 113, 133, 0.14);
    color: var(--danger);
  }
  .sp-block {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .sp-block-head {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    flex-wrap: wrap;
  }
  .sp-step {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    flex-shrink: 0;
    border-radius: var(--r-xs);
    border: 1px solid var(--border);
    background: var(--surface-2);
    color: var(--text-dim);
  }
  .sp-block-head h4 {
    margin: 0;
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    white-space: nowrap;
  }
  .sp-block-head .hint {
    flex: 1;
    min-width: 0;
  }
  .sp-doc {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    padding: var(--sp-6);
    border-radius: var(--r-lg);
  }
  .sp-doc-head {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .sp-doc-title {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-dim);
  }
  .sp-doc-title h4 {
    margin: 0;
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
  }
  .sp-group {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: var(--sp-4);
    border-top: 1px solid var(--divider);
  }
  .sp-group-title {
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wider);
    text-transform: uppercase;
    color: var(--text-faint);
  }
  .sp-api-item {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 10px;
  }
  .sp-sigs {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 5px;
    min-width: 0;
  }
  .sp-sigs code {
    font-family: var(--mono);
    font-size: var(--text-xs);
    line-height: 1.6;
    padding: 2px 6px;
    border-radius: var(--r-xs);
    border: 1px solid var(--border);
    background: var(--surface-2);
    color: var(--ink-1);
    white-space: nowrap;
  }
  .sp-api-desc {
    font-size: var(--text-xs);
    line-height: 1.6;
    color: var(--text-dim);
  }
  .sp-example-wrap {
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--inset);
    overflow: hidden;
  }
  .sp-example-head {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 5px 10px;
    border-bottom: 1px solid var(--divider);
    background: var(--surface-1);
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    color: var(--text-faint);
  }
  .sp-example {
    margin: 0;
    padding: 9px 11px;
    background: transparent;
    color: var(--text-code);
    font-size: var(--text-sm);
    line-height: 1.65;
    white-space: pre;
    overflow: auto;
  }
  .sp-note {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    margin: 0;
  }
  .sp-note-icon {
    display: inline-flex;
    flex-shrink: 0;
    margin-top: 2px;
    color: var(--text-faint);
  }
  .sp-note code {
    font-family: var(--mono);
    font-size: var(--text-xs);
    padding: 0 4px;
    border-radius: var(--r-xs);
    border: 1px solid var(--border);
    background: var(--surface-2);
    color: var(--ink-1);
  }
  .sp-editor {
    height: 210px;
    display: flex;
    flex-direction: column;
  }
  .sp-editor :global(.editor-wrap) {
    flex: 1;
    min-height: 0;
    height: auto;
  }
  .sp-editor.locked {
    opacity: 0.6;
    pointer-events: none;
  }
  .sp-block-head .hint {
    flex: 1;
    min-width: 0;
    font-size: var(--text-xs);
  }
  .tpl-btn {
    flex-shrink: 0;
    color: var(--accent-ink);
  }
  .tpl-btn.active {
    background: var(--accent-soft);
    border-color: var(--accent-border);
  }
  .tpl-picker {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px;
    border: 1px solid var(--border-strong);
    border-radius: var(--r-md);
    background: var(--panel-inset);
  }
  .tpl-bar {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .tpl-search {
    position: relative;
    flex: 1;
    display: flex;
    align-items: center;
  }
  .tpl-search :global(svg) {
    position: absolute;
    left: 9px;
    color: var(--text-faint);
    pointer-events: none;
  }
  .tpl-search .input {
    padding-left: 27px;
  }
  .tpl-cats {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .tpl-cat {
    padding: 3px 9px;
    border: 1px solid transparent;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-xs);
    cursor: pointer;
  }
  .tpl-cat:hover {
    background: var(--hover);
    color: var(--text);
  }
  .tpl-cat.active {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }
  .tpl-empty {
    margin: 8px 0;
    text-align: center;
  }
  .tpl-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 8px;
  }
  .tpl-card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 11px;
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel);
  }
  .tpl-card-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .tpl-title {
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
  }
  .tpl-cat-tag {
    font-size: 10.5px;
    color: var(--text-faint);
    white-space: nowrap;
  }
  .tpl-desc {
    margin: 0;
    font-size: var(--text-xs);
    line-height: 1.5;
    color: var(--text-dim);
  }
  .tpl-preview {
    margin: 2px 0 0;
    max-height: 200px;
    overflow: auto;
    padding: 8px 10px;
    border-radius: var(--r-sm);
    background: var(--inset);
    border: 1px solid var(--border);
    font-size: 11px;
    line-height: 1.55;
    color: var(--text-code);
    white-space: pre;
  }
  .tpl-acts {
    display: flex;
    justify-content: flex-end;
    gap: 6px;
    margin-top: auto;
    padding-top: 2px;
  }
</style>
