<script lang="ts">
  import { save } from "@tauri-apps/plugin-dialog";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import Icon from "./Icon.svelte";
  import Select from "./Select.svelte";
  import JsonTree from "./JsonTree.svelte";
  import RawView from "./RawView.svelte";
  import ResponsePreview from "./ResponsePreview.svelte";
  import { copyText, fmtBytes, fmtMs, formatXml, highlightXml, statusTone } from "../format";
  import type { JsonSearchHit, ResponsePayload, SaveResponseBodyPayload, SchemaCheckResult } from "../types";

  type Tab = "body" | "preview" | "raw" | "headers" | "cookies" | "request" | "check" | "console";

  let tab = $state<Tab>("body");
  let saving = $state(false);
  let searchQuery = $state("");
  let searchHits = $state<JsonSearchHit[]>([]);
  let searchBusy = $state(false);
  let searchError = $state<string | null>(null);
  let searchDone = $state(false);
  let searchOpen = $state(false);
  let reveal = $state<{ nodeId: number; ancestors: number[]; seq: number } | null>(null);
  let revealSeq = 0;
  let searchTimer: number | null = null;
  let markupHtml = $state<string | null>(null);
  let markupError = $state<string | null>(null);

  // ---------- 响应 Schema 校验 ----------
  let checkModelId = $state("");
  let checkBusy = $state(false);
  let checkError = $state<string | null>(null);
  let checkResult = $state<SchemaCheckResult | null>(null);

  const modelOptions = $derived(
    app.dataModels.map((m) => ({ value: m.id, label: m.name, hint: m.description || "JSON Schema" })),
  );

  $effect(() => {
    if (!checkModelId && app.dataModels.length > 0) checkModelId = app.dataModels[0].id;
  });

  async function runCheck() {
    const r = res;
    const model = app.dataModels.find((m) => m.id === checkModelId);
    if (!r || !model || checkBusy) return;
    checkBusy = true;
    checkError = null;
    try {
      checkResult = await api.validateJsonSchema(model.schemaJson, r.bodyPreview);
    } catch (e) {
      checkResult = null;
      checkError = errorText(e);
    } finally {
      checkBusy = false;
    }
  }

  const res = $derived(app.response);

  const bodyKind = $derived.by<"json" | "xml" | "html" | "text" | "preview" | "binary">(() => {
    const r = res;
    if (!r) return "text";
    const ct = (r.contentType || "").toLowerCase();
    const head = r.bodyPreview.trimStart().slice(0, 240).toLowerCase();
    if (r.isJson && r.jsonDocId) return "json";
    if (ct.startsWith("image/") || ct.includes("pdf")) return "preview";
    if (!r.isText) return "binary";
    if (ct.includes("text/html") || head.startsWith("<!doctype html") || head.startsWith("<html")) return "html";
    if (ct.includes("xml") || head.startsWith("<?xml")) return "xml";
    return "text";
  });

  const searchMode = $derived.by<"json" | "raw" | "none">(() => {
    const r = res;
    if (!r) return "none";
    if (tab === "raw") return r.isText || r.bodyPreview ? "raw" : "none";
    if (tab !== "body") return "none";
    if (r.isJson && r.jsonDocId) return "json";
    if (bodyKind === "text" || bodyKind === "binary" || r.jsonNote) return "raw";
    return "none";
  });

  const previewTabLabel = $derived("预览");
  // P2-2：按响应类型与内容降噪 —— JSON/纯文本不再重复展示「预览」，空 Cookies / 空 Console 不占页签
  const showPreviewTab = $derived(
    bodyKind === "preview" || bodyKind === "html" || bodyKind === "xml" || bodyKind === "binary",
  );
  const showCookiesTab = $derived((res?.responseCookies?.length ?? 0) > 0);
  const showConsoleTab = $derived((res?.consoleLogs?.length ?? 0) > 0);

  $effect(() => {
    if (app.response?.requestId) {
      tab = "body";
      checkResult = null;
      checkError = null;
      searchQuery = "";
      searchHits = [];
      searchError = null;
      searchDone = false;
      searchOpen = false;
      searchBusy = false;
      reveal = null;
      revealSeq = 0;
      if (searchTimer !== null) {
        clearTimeout(searchTimer);
        searchTimer = null;
      }
    }
  });

  $effect(() => {
    const r = res;
    const kind = bodyKind;
    if (!r || (kind !== "xml" && kind !== "html")) {
      markupHtml = null;
      markupError = null;
      return;
    }
    if (r.truncated) {
      markupHtml = null;
      markupError = null;
      return;
    }
    if (kind === "xml") {
      try {
        const formatted = formatXml(r.bodyPreview);
        markupHtml = highlightXml(formatted);
        markupError = null;
      } catch (e) {
        markupHtml = null;
        markupError = errorText(e);
      }
    } else {
      markupHtml = highlightXml(r.bodyPreview);
      markupError = null;
    }
  });

  async function runSearch(r: ResponsePayload, keyword: string) {
    if (!r.jsonDocId) return;
    searchBusy = true;
    searchError = null;
    try {
      const hits = await api.searchJsonDoc(r.jsonDocId, keyword);
      if (app.response?.requestId !== r.requestId || searchQuery.trim() !== keyword) return;
      searchHits = hits;
      searchDone = true;
      searchOpen = true;
    } catch (e) {
      if (app.response?.requestId !== r.requestId || searchQuery.trim() !== keyword) return;
      searchError = errorText(e);
      searchDone = true;
      searchHits = [];
      searchOpen = true;
    } finally {
      if (app.response?.requestId === r.requestId) searchBusy = false;
    }
  }

  $effect(() => {
    const keyword = searchQuery.trim();
    const r = res;
    const mode = searchMode;
    if (searchTimer !== null) {
      clearTimeout(searchTimer);
      searchTimer = null;
    }
    if (!keyword) {
      searchHits = [];
      searchDone = false;
      searchError = null;
      searchBusy = false;
      return;
    }
    if (mode !== "json" || !r) {
      searchHits = [];
      searchDone = false;
      searchError = null;
      searchBusy = false;
      return;
    }
    searchTimer = window.setTimeout(() => {
      searchTimer = null;
      void runSearch(r, keyword);
    }, 260);
    return () => {
      if (searchTimer !== null) {
        clearTimeout(searchTimer);
        searchTimer = null;
      }
    };
  });

  function onSearchKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      searchOpen = false;
      searchQuery = "";
      searchHits = [];
      searchDone = false;
      searchError = null;
      return;
    }
    if (e.key === "Enter") {
      e.preventDefault();
      const r = res;
      const keyword = searchQuery.trim();
      if (!r || !keyword || searchMode !== "json") return;
      if (searchTimer !== null) {
        clearTimeout(searchTimer);
        searchTimer = null;
      }
      void runSearch(r, keyword);
    }
  }

  function openHit(hit: JsonSearchHit) {
    revealSeq += 1;
    reveal = { nodeId: hit.nodeId, ancestors: [...hit.ancestors], seq: revealSeq };
    searchOpen = false;
  }

  function matchKindLabel(kind: string): string {
    if (kind === "key") return "键";
    if (kind === "value") return "值";
    return "键+值";
  }

  async function copyHeaders() {
    if (!res) return;
    const text = res.headers.map((h) => h.key + ": " + h.value).join("\n");
    if (await copyText(text)) app.toast("已复制响应头", "ok");
    else app.toast("复制失败：剪贴板不可用", "err");
  }

  async function copyRequestHeaders() {
    if (!res) return;
    const text = res.requestHeaders.map((h) => h.key + ": " + h.value).join("\n");
    if (await copyText(text)) app.toast("已复制请求头", "ok");
    else app.toast("复制失败：剪贴板不可用", "err");
  }

  async function copyFinalUrl() {
    if (!res) return;
    if (await copyText(res.finalUrl)) app.toast("已复制最终请求地址", "ok");
    else app.toast("复制失败：剪贴板不可用", "err");
  }

  async function copyRequestBody() {
    if (!res) return;
    if (res.requestBodyBinary) {
      app.toast("二进制请求体不支持复制文本", "err");
      return;
    }
    if (!res.requestBody) {
      app.toast("本次请求没有请求体", "err");
      return;
    }
    if (await copyText(res.requestBody)) app.toast(res.requestBodyTruncated ? "已复制请求体（截断内容）" : "已复制请求体", "ok");
    else app.toast("复制失败：剪贴板不可用", "err");
  }

  async function copyBody() {
    const r = res;
    if (!r) return;
    try {
      let text = r.bodyPreview;
      if (r.truncated) {
        if (!r.bodyRef) {
          app.toast("响应体较大且无法读取完整内容", "err");
          return;
        }
        let offset = 0;
        let acc = "";
        const maxBytes = 16 * 1024 * 1024;
        for (let i = 0; i < 32; i++) {
          const chunk = await api.readBlob(r.bodyRef, offset, 1024 * 1024);
          acc += chunk.data;
          offset = chunk.nextOffset;
          if (chunk.eof || acc.length >= maxBytes) break;
        }
        text = acc;
      }
      if (await copyText(text)) app.toast("已复制响应体", "ok");
      else app.toast("复制失败：剪贴板不可用", "err");
    } catch (e) {
      app.toast("复制失败：" + errorText(e), "err");
    }
  }

  function guessExt(r: ResponsePayload): string {
    const ct = (r.contentType || "").toLowerCase();
    if (r.isJson) return "json";
    if (ct.includes("html")) return "html";
    if (ct.includes("xml")) return "xml";
    if (ct.includes("css")) return "css";
    if (ct.includes("javascript")) return "js";
    if (ct.includes("pdf")) return "pdf";
    if (ct.includes("png")) return "png";
    if (ct.includes("jpeg") || ct.includes("jpg")) return "jpg";
    if (ct.includes("gif")) return "gif";
    if (ct.includes("webp")) return "webp";
    if (ct.includes("svg")) return "svg";
    if (ct.includes("plain")) return "txt";
    if (r.isText) return "txt";
    return "bin";
  }

  async function saveBody() {
    const r = res;
    if (!r || saving) return;
    saving = true;
    try {
      const base = (app.draft?.name?.trim() || "response").replace(/[\\/:*?"<>|]+/g, "_");
      const picked = await save({
        title: "保存响应体",
        defaultPath: base + "." + guessExt(r),
      });
      if (!picked || typeof picked !== "string") return;
      const payload: SaveResponseBodyPayload = {
        path: picked,
        bodyRef: r.bodyRef ?? null,
        bodyText: null,
        bodyB64: null,
      };
      if (!r.bodyRef) {
        if (r.isText) payload.bodyText = r.bodyPreview;
        else if (r.bodyB64) payload.bodyB64 = r.bodyB64;
        else {
          app.toast("没有可保存的响应体内容", "err");
          return;
        }
      }
      await api.saveResponseBody(payload);
      app.toast("响应体已保存：" + picked, "ok");
    } catch (e) {
      app.toast("保存失败：" + errorText(e), "err");
    } finally {
      saving = false;
    }
  }

  function openCookies() {
    void app.reloadCookies();
    app.modal = "cookies";
  }
</script>

<section class="resp">
  <div class="head">
    <div class="head-left">
      <span class="label">响应</span>
      {#if app.sending}
        <span class="sending-tag"><i></i><span>请求中</span><b class="num">{fmtMs(app.elapsedMs)}</b></span>
      {:else if res}
        <span class={["st-chip", "s-" + statusTone(res.status)]}>
          <i></i>
          <b class="num">{res.status}</b>
          {#if res.statusText}<span class="st-text">{res.statusText}</span>{/if}
        </span>
        <div class="metrics" role="group" aria-label="响应指标">
          <span class="metric" title="首字节时间：发出请求到收到响应头">
            <span class="m-ic"><Icon name="bolt" size={11} /></span>
            <span class="m-k">TTFB</span>
            <b class="m-v num">{fmtMs(res.ttfbMs)}</b>
          </span>
          <span class="metric" title="总耗时：含响应体下载">
            <span class="m-ic"><Icon name="clock" size={11} /></span>
            <span class="m-k">总耗时</span>
            <b class="m-v num">{fmtMs(res.totalMs)}</b>
          </span>
          <span class="metric" title="响应体大小">
            <span class="m-ic"><Icon name="download" size={11} /></span>
            <span class="m-k">大小</span>
            <b class="m-v num">{fmtBytes(res.sizeBytes)}</b>
          </span>
          <span class="metric" title="实际发送的请求体大小">
            <span class="m-ic"><Icon name="upload" size={11} /></span>
            <span class="m-k">请求大小</span>
            <b class="m-v num">{fmtBytes(res.requestSizeBytes)}</b>
          </span>
          {#if res.cookiesSaved > 0}
            <button
              class="metric metric-btn"
              onclick={openCookies}
              title={`本次响应已保存 ${res.cookiesSaved} 个 Cookie，点击查看`}
            >
              <span class="m-ic"><Icon name="cookie" size={11} /></span>
              <span class="m-k">Cookie</span>
              <b class="m-v num">+{res.cookiesSaved}</b>
            </button>
          {/if}
          <span class="metric metric-ver" title="HTTP 版本">
            <b class="m-v num">{res.version}</b>
          </span>
        </div>
        {#if res.timing}
          <div
            class="metrics timing"
            role="group"
            aria-label="连接耗时拆解"
            title="连接预探测：一次全新连接的 DNS / TCP / TLS 耗时，可能与实际请求（连接复用）略有差异"
          >
            {#if res.timing.dnsMs != null}
              <span class="metric"><span class="m-k">DNS</span><b class="m-v num">{fmtMs(res.timing.dnsMs)}</b></span>
            {/if}
            {#if res.timing.tcpMs != null}
              <span class="metric"><span class="m-k">TCP</span><b class="m-v num">{fmtMs(res.timing.tcpMs)}</b></span>
            {/if}
            {#if res.timing.tlsMs != null}
              <span class="metric"><span class="m-k">TLS</span><b class="m-v num">{fmtMs(res.timing.tlsMs)}</b></span>
            {/if}
          </div>
        {/if}
      {/if}
    </div>
    <div class="head-right">
      {#if res && !app.sending}
        <div class="head-acts">
          <button class="icon-btn sm" onclick={copyBody} title="复制响应体" aria-label="复制响应体">
            <Icon name="copy" size={14} />
          </button>
          <button class="icon-btn sm" onclick={saveBody} disabled={saving} title="保存响应体" aria-label="保存响应体">
            <Icon name="download" size={14} />
          </button>
        </div>
      {/if}
    </div>
  </div>

  {#if res && !app.sending}
    <div class="tabs" role="tablist" aria-label="响应内容视图">
      <button role="tab" aria-selected={tab === "body"} class={["tab", { active: tab === "body" }]} onclick={() => (tab = "body")}>
        Body
      </button>
      {#if showPreviewTab}
        <button role="tab" aria-selected={tab === "preview"} class={["tab", { active: tab === "preview" }]} onclick={() => (tab = "preview")}>
          {previewTabLabel}
        </button>
      {/if}
      <button role="tab" aria-selected={tab === "raw"} class={["tab", { active: tab === "raw" }]} onclick={() => (tab = "raw")}>
        原始
      </button>
      <button role="tab" aria-selected={tab === "headers"} class={["tab", { active: tab === "headers" }]} onclick={() => (tab = "headers")}>
        响应头<span class="pill">{res.headers.length}</span>
      </button>
      {#if showCookiesTab}
        <button role="tab" aria-selected={tab === "cookies"} class={["tab", { active: tab === "cookies" }]} onclick={() => (tab = "cookies")}>
          Cookies<span class="pill">{res.responseCookies.length}</span>
        </button>
      {/if}
      <button role="tab" aria-selected={tab === "request"} class={["tab", { active: tab === "request" }]} onclick={() => (tab = "request")}>
        实际请求<span class="pill">{res.requestHeaders.length}</span>
      </button>
      <button role="tab" aria-selected={tab === "check"} class={["tab", { active: tab === "check" }]} onclick={() => (tab = "check")} title="用数据模型的 JSON Schema 校验当前响应">
        校验{#if checkResult}<span class="pill">{checkResult.issues.length}</span>{/if}
      </button>
      {#if showConsoleTab}
        <button role="tab" aria-selected={tab === "console"} class={["tab", { active: tab === "console" }]} onclick={() => (tab = "console")} title="前后置脚本的 console 输出">
          Console<span class="pill">{res.consoleLogs.length}</span>
        </button>
      {/if}
    </div>
  {/if}

  {#if app.sending}
    <div class="state">
      <div class="state-icon loading">
        <div class="pulse-loader"><span></span><span></span><span></span><span></span><span></span></div>
      </div>
      <p class="state-title">正在等待响应…</p>
      <span class="sub">请求在独立的 Rust 异步任务中执行，可随时取消</span>
    </div>
  {:else if app.respCancelled}
    <div class="state">
      <div class="state-icon cancel"><Icon name="stop" size={20} /></div>
      <p class="state-title">请求已取消</p>
      <span class="sub">连接已中断，未产生历史记录</span>
    </div>
  {:else if app.respError}
    <div class="state">
      <div class="state-icon err"><Icon name="xCircle" size={22} /></div>
      <p class="state-title err-title">请求失败</p>
      <div class="err-box selectable">
        <span class="eb-ic"><Icon name="warning" size={13} /></span>
        <span>{app.respError}</span>
      </div>
      <span class="sub">检查 URL、网络连接，或环境变量是否已解析</span>
    </div>
  {:else if !res}
    <div class="state idle">
      <div class="state-icon idle"><Icon name="bolt" size={22} /></div>
      <p class="state-title">发送请求以查看响应</p>
      <span class="sub"><kbd>Ctrl</kbd><span>+</span><kbd>Enter</kbd> 发送 · 大响应体自动落盘 · JSON 由 Rust SIMD 解析</span>
    </div>
  {:else}
    {#if searchMode !== "none"}
      <div class="search-bar">
        <div class="search-wrap">
          <span class="search-ic"><Icon name="search" size={13} /></span>
          <input
            class="search-input"
            type="text"
            bind:value={searchQuery}
            onkeydown={onSearchKeydown}
            onfocus={() => {
              if (searchMode === "json" && searchDone) searchOpen = true;
            }}
            placeholder={searchMode === "json" ? "搜索 JSON 键或值（Enter 立即搜索）" : "在当前文本中查找并高亮（替换来高亮）"}
            aria-label="搜索响应体"
            spellcheck="false"
            autocomplete="off"
          />
          {#if searchBusy}
            <span class="search-busy">搜索中…</span>
          {:else if searchQuery}
            <button
              class="search-clear"
              onclick={() => {
                searchQuery = "";
                searchHits = [];
                searchDone = false;
                searchOpen = false;
                searchError = null;
              }}
              title="清空搜索"
              aria-label="清空搜索"
            >
              <Icon name="close" size={12} />
            </button>
          {/if}
          {#if searchMode === "json" && searchOpen && (searchDone || searchBusy || searchError)}
            <div class="search-panel ui-pop" role="listbox" aria-label="JSON 搜索结果">
              {#if searchError}
                <div class="search-state err">{searchError}</div>
              {:else if searchBusy && searchHits.length === 0}
                <div class="search-state">正在搜索…</div>
              {:else if searchHits.length === 0}
                <div class="search-state">未找到与「{searchQuery.trim()}」匹配的键或值</div>
              {:else}
                <div class="search-count">找到 <b class="num">{searchHits.length}</b> 处匹配（最多显示 200 条），点击定位到 JSON 树</div>
                {#each searchHits as hit (hit.nodeId)}
                  <button class="hit-row" role="option" aria-selected="false" onclick={() => openHit(hit)} title={hit.path}>
                    <span class={"hit-kind k-" + hit.matchKind}>{matchKindLabel(hit.matchKind)}</span>
                    <span class="hit-path mono">{hit.path}</span>
                    <span class="hit-prev mono">{hit.preview}</span>
                  </button>
                {/each}
              {/if}
            </div>
          {/if}
        </div>
      </div>
    {/if}

    {#if res.unresolved.length > 0}
      <div class="warn-bar">
        <span class="warn-ic"><Icon name="info" size={13} /></span>
        <span>未解析的变量：{"{{" + res.unresolved.join("}}、{{") + "}}"}</span>
        <em>请求已原样发出，可在「环境」中补充定义</em>
      </div>
    {/if}
    <div class="content">
      {#if tab === "body"}
        {#if res.isJson && res.jsonDocId}
          {#key res.jsonDocId}
            <JsonTree docId={res.jsonDocId} note={res.jsonNote} {reveal} />
          {/key}
        {:else if bodyKind === "xml" || bodyKind === "html"}
          {#if markupError}
            <div class="note note-err">
              <span class="note-ic"><Icon name="warning" size={13} /></span>
              <span>{markupError}，以下为原始内容</span>
            </div>
          {/if}
          {#if markupHtml}
            <pre class="markup-pre selectable">{@html markupHtml}</pre>
          {:else}
            <RawView response={res} query="" />
          {/if}
          {#if res.truncated}
            <div class="note">
              <span class="note-ic"><Icon name="info" size={13} /></span>
              <span>响应体较大，当前仅显示预览片段；完整内容请查看「原始」页签或另存为文件</span>
            </div>
          {/if}
        {:else if bodyKind === "preview" || bodyKind === "binary"}
          <ResponsePreview response={res} onSave={saveBody} onSwitch={(t) => (tab = t)} />
        {:else}
          {#if res.jsonNote}
            <div class="note">
              <span class="note-ic"><Icon name="info" size={13} /></span>
              <span>{res.jsonNote}</span>
            </div>
          {/if}
          <RawView response={res} query={searchMode === "raw" ? searchQuery : ""} />
        {/if}
      {:else if tab === "preview"}
        <ResponsePreview response={res} onSave={saveBody} onSwitch={(t) => (tab = t)} />
      {:else if tab === "raw"}
        <RawView response={res} query={searchQuery} />
      {:else if tab === "headers"}
        <div class="headers-view">
          <div class="hrow head-row"><span>Header</span><span>Value</span></div>
          {#each res.headers as h (h.key + "|" + h.value)}
            <div class="hrow"><span class="mono hk">{h.key}</span><span class="mono hv selectable">{h.value}</span></div>
          {/each}
          {#if res.headers.length === 0}
            <div class="blank">
              <div class="blank-ic"><Icon name="list" size={18} /></div>
              <p>响应未包含任何响应头</p>
              <span>服务端返回了空的响应头集合</span>
            </div>
          {/if}
          <div class="headers-actions">
            <button class="btn btn-sm btn-ghost" onclick={copyHeaders}><Icon name="copy" size={12} /> 复制响应头</button>
          </div>
        </div>
      {:else if tab === "cookies"}
        <div class="cookies-view">
          <div class="cookies-bar">
            <span class="cookies-title">
              <Icon name="cookie" size={13} />
              <span>本次响应 Set-Cookie</span>
              <span class="pill">{res.responseCookies.length}</span>
            </span>
            <button class="btn btn-sm btn-ghost" onclick={openCookies}><Icon name="cookie" size={12} /> 打开 Cookie 管理</button>
          </div>
          {#each res.responseCookies as c (c.name + "|" + c.domain + "|" + c.path)}
            <div class="crow">
              <div class="c-main">
                <span class="mono c-name">{c.name}</span>
                <span class="mono c-val selectable">{c.value}</span>
              </div>
              <div class="c-meta">
                <span>Domain <b class="mono">{c.domain || "—"}</b></span>
                <span>Path <b class="mono">{c.path || "/"}</b></span>
                {#if c.expiresAt != null}
                  <span>过期 <b class="num">{new Date(c.expiresAt).toLocaleString()}</b></span>
                {:else}
                  <span>会话 Cookie</span>
                {/if}
                {#if c.httpOnly}<span class="chip">HttpOnly</span>{/if}
                {#if c.secure}<span class="chip">Secure</span>{/if}
                {#if c.sameSite}<span class="chip">{c.sameSite}</span>{/if}
                {#if c.expired}
                  <span class="chip bad">已过期 · 未保存</span>
                {:else if c.stored}
                  <span class="chip ok">已保存</span>
                {/if}
              </div>
            </div>
          {:else}
            <div class="blank">
              <div class="blank-ic"><Icon name="cookie" size={18} /></div>
              <p>本次响应未包含 Set-Cookie 响应头</p>
              <span>服务端未通过该响应写入任何 Cookie</span>
            </div>
          {/each}
        </div>
      {:else if tab === "check"}
        <div class="check-view">
          <div class="check-bar">
            <span class="check-title"><Icon name="shield" size={13} /> 响应 Schema 校验</span>
            <Select
              value={checkModelId}
              options={modelOptions}
              onchange={(v) => (checkModelId = v)}
              size="sm"
              width="220px"
              placeholder="选择数据模型"
              ariaLabel="校验用的数据模型"
            />
            <button class="btn btn-primary btn-sm" onclick={runCheck} disabled={checkBusy || app.dataModels.length === 0}>
              <Icon name="check" size={12} /> {checkBusy ? "校验中…" : "校验当前响应"}
            </button>
          </div>
          {#if app.dataModels.length === 0}
            <div class="blank">
              <div class="blank-ic"><Icon name="database" size={18} /></div>
              <p>当前项目还没有数据模型</p>
              <span>在左侧「模型」模块创建 JSON Schema 后即可校验响应</span>
            </div>
          {:else if checkError}
            <div class="note note-err">
              <span class="note-ic"><Icon name="warning" size={13} /></span>
              <span>{checkError}</span>
            </div>
          {:else if checkResult}
            <div class={["check-summary", { ok: checkResult.ok }]}>
              <Icon name={checkResult.ok ? "checkCircle" : "xCircle"} size={15} />
              <span>{checkResult.ok ? "响应符合所选数据模型" : `发现 ${checkResult.issues.length} 处不匹配`}</span>
              {#if checkResult.truncated}<em>仅显示前 200 条</em>{/if}
            </div>
            {#if res.truncated}
              <div class="note">
                <span class="note-ic"><Icon name="info" size={13} /></span>
                <span>响应体较大，仅校验了预览片段（前 256 KB）</span>
              </div>
            {/if}
            {#if checkResult.issues.length > 0}
              <ul class="check-list">
                {#each checkResult.issues as issue, i (i)}
                  <li>
                    <span class="check-path mono">{issue.path}</span>
                    <span class="tag">{issue.keyword}</span>
                    <span class="check-msg">{issue.message}</span>
                  </li>
                {/each}
              </ul>
            {/if}
          {:else}
            <div class="blank">
              <div class="blank-ic"><Icon name="shield" size={18} /></div>
              <p>选择数据模型后点击「校验当前响应」</p>
              <span>支持 type / required / properties / items / enum / 数值与长度边界 / pattern / $ref / allOf·anyOf·oneOf</span>
            </div>
          {/if}
        </div>
      {:else if tab === "console"}
        <div class="console-view">
          {#if res.consoleLogs.length === 0}
            <div class="blank">
              <div class="blank-ic"><Icon name="terminal" size={18} /></div>
              <p>本次请求没有脚本输出</p>
              <span>在「脚本」页签的前置 / 后置脚本中使用 console.log 输出调试信息</span>
            </div>
          {:else}
            <ol class="console-list mono selectable">
              {#each res.consoleLogs as line, i (i)}
                <li><span class="ln num">{i + 1}</span><span class="txt">{line}</span></li>
              {/each}
            </ol>
          {/if}
        </div>
      {:else}
        <div class="headers-view">
          <div class="sub-title first">实际请求地址</div>
          <div class="final-url mono selectable">{res.requestUrl || res.finalUrl}</div>
          {#if res.finalUrl && res.requestUrl && res.finalUrl !== res.requestUrl}
            <div class="sub-title">重定向后最终地址</div>
            <div class="final-url mono selectable">{res.finalUrl}</div>
          {/if}
          <div class="sub-title">实际发送的请求体{res.requestBodySize > 0 ? `（${fmtBytes(res.requestBodySize)}）` : ""}</div>
          {#if res.requestBodyBinary}
            <div class="final-url mono req-empty">（二进制请求体，{fmtBytes(res.requestBodySize)}，不显示内容）</div>
          {:else if res.requestBody}
            <pre class="req-body mono selectable">{res.requestBody}</pre>
            {#if res.requestBodyTruncated}
              <div class="req-note">请求体较大，仅显示前 {fmtBytes(res.requestBody.length)}（共 {fmtBytes(res.requestBodySize)}）</div>
            {/if}
          {:else}
            <div class="final-url mono req-empty">（无请求体）</div>
          {/if}
          <div class="sub-title">实际发送的请求头（{res.requestHeaders.length}）</div>
          <div class="hrow head-row"><span>Header</span><span>Value</span></div>
          {#each res.requestHeaders as h (h.key + "|" + h.value)}
            <div class="hrow"><span class="mono hk">{h.key}</span><span class="mono hv selectable">{h.value}</span></div>
          {/each}
          <div class="sub-title">请求体大小</div>
          <div class="final-url mono num">{fmtBytes(res.requestSizeBytes)}</div>
          {#if res.unresolved.length > 0}
            <div class="sub-title">未解析变量</div>
            <div class="final-url mono">{res.unresolved.join("、")}</div>
          {/if}
          <div class="headers-actions">
            <button class="btn btn-sm btn-ghost" onclick={copyRequestBody} disabled={res.requestBodyBinary || !res.requestBody}><Icon name="copy" size={12} /> 复制请求体</button>
            <button class="btn btn-sm btn-ghost" onclick={copyRequestHeaders}><Icon name="copy" size={12} /> 复制请求头</button>
            <button class="btn btn-sm btn-ghost" onclick={copyFinalUrl}><Icon name="link" size={12} /> 复制最终 URL</button>
          </div>
        </div>
      {/if}
    </div>
  {/if}
</section>

<style>
  .resp {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  /* ---------- status header ---------- */
  .head {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-5);
    flex-wrap: wrap;
    min-height: 46px;
    padding: 8px 10px 8px 14px;
  }
  .head-left {
    flex: 1;
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    flex-wrap: wrap;
    row-gap: var(--sp-3);
    min-width: 0;
  }
  .head-right {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    flex-shrink: 0;
  }
  .head-acts {
    display: inline-flex;
    align-items: center;
    gap: 1px;
    padding: 2px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-1);
  }
  .head-acts .icon-btn {
    width: 24px;
    height: 24px;
  }
  .label {
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    color: var(--text-faint);
    white-space: nowrap;
  }
  .st-chip {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-3);
    height: 24px;
    padding: 0 8px;
    border-radius: var(--r-sm);
    border: 1px solid transparent;
    background: var(--surface-2);
    font-family: var(--mono);
    font-size: var(--text-xs);
    white-space: nowrap;
  }
  .st-chip i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: currentColor;
    box-shadow: 0 0 8px currentColor;
    flex-shrink: 0;
  }
  .st-chip b {
    font-size: var(--text-base);
    font-weight: var(--weight-bold);
    line-height: 1;
    letter-spacing: 0.01em;
  }
  .st-text {
    max-width: 132px;
    overflow: hidden;
    text-overflow: ellipsis;
    font-family: var(--font);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    opacity: 0.85;
  }
  .st-chip.s-ok {
    background: rgba(52, 211, 153, 0.12);
    border-color: rgba(52, 211, 153, 0.3);
  }
  .st-chip.s-redirect {
    background: rgba(56, 189, 248, 0.12);
    border-color: rgba(56, 189, 248, 0.3);
  }
  .st-chip.s-client {
    background: rgba(251, 191, 36, 0.12);
    border-color: rgba(251, 191, 36, 0.3);
  }
  .st-chip.s-server {
    background: rgba(251, 113, 133, 0.12);
    border-color: rgba(251, 113, 133, 0.3);
  }
  .st-chip.s-idle {
    background: var(--surface-2);
    border-color: var(--border);
  }
  .metrics {
    display: inline-flex;
    align-items: stretch;
    height: 24px;
    min-width: 0;
    max-width: 100%;
    border-radius: var(--r-sm);
    border: 1px solid var(--border);
    background: var(--surface-1);
    overflow-x: auto;
    scrollbar-width: none;
  }
  .metrics::-webkit-scrollbar {
    display: none;
  }
  .metric {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 0 8px;
    border: none;
    background: transparent;
    color: var(--text-faint);
    font-size: var(--text-xs);
    white-space: nowrap;
    flex-shrink: 0;
  }
  .metric + .metric {
    border-left: 1px solid var(--divider);
  }
  .m-ic {
    display: inline-flex;
    align-items: center;
    color: var(--text-faint);
    opacity: 0.75;
  }
  .m-k {
    color: var(--text-faint);
    font-size: var(--text-2xs);
    font-weight: var(--weight-medium);
    letter-spacing: 0.02em;
  }
  .m-v {
    font-family: var(--mono);
    font-weight: var(--weight-semibold);
    color: var(--text);
  }
  .metric-ver .m-v {
    color: var(--text-dim);
    font-weight: var(--weight-medium);
  }
  .metric-btn {
    cursor: pointer;
    color: var(--accent-ink);
    background: rgba(var(--accent-rgb), 0.09);
    font-family: var(--font);
    transition: background var(--dur-1) var(--ease);
  }
  .metric-btn .m-ic,
  .metric-btn .m-k {
    color: inherit;
    opacity: 0.85;
  }
  .metric-btn .m-v {
    color: inherit;
  }
  .metric-btn:hover {
    background: rgba(var(--accent-rgb), 0.2);
  }
  .metric-btn:focus-visible {
    outline: 2px solid rgba(var(--accent-rgb), 0.55);
    outline-offset: -2px;
  }
  .sending-tag {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 24px;
    padding: 0 9px;
    border-radius: var(--r-sm);
    background: rgba(var(--accent-rgb), 0.12);
    border: 1px solid rgba(var(--accent-rgb), 0.28);
    color: var(--accent-ink);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
  }
  .sending-tag i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: currentColor;
    animation: blink 1s ease-in-out infinite;
  }
  .sending-tag b {
    font-family: var(--mono);
    font-weight: var(--weight-semibold);
  }
  @keyframes blink {
    50% {
      opacity: 0.25;
    }
  }
  /* ---------- tabs ---------- */
  .tabs {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 0 10px;
    border-bottom: 1px solid var(--border);
    overflow-x: auto;
    scrollbar-width: none;
  }
  .tabs::-webkit-scrollbar {
    display: none;
  }
  .tab {
    position: relative;
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 34px;
    padding: 0 11px;
    border: none;
    border-radius: var(--r-md) var(--r-md) 0 0;
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    white-space: nowrap;
    cursor: pointer;
    transition: color var(--dur-1) var(--ease), background var(--dur-1) var(--ease);
  }
  .tab::after {
    content: "";
    position: absolute;
    left: 9px;
    right: 9px;
    bottom: -1px;
    height: 2px;
    border-radius: 2px;
    background: var(--grad-line);
    box-shadow: 0 0 12px rgba(var(--accent-rgb), 0.8);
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
  .tab .pill {
    pointer-events: none;
  }
  .tab.active .pill {
    background: rgba(var(--accent-rgb), 0.22);
    color: var(--accent-ink);
  }
  /* ---------- search ---------- */
  .search-bar {
    flex-shrink: 0;
    padding: 6px 12px;
    border-bottom: 1px solid var(--border);
    background: rgba(var(--tint), 0.015);
  }
  .search-wrap {
    position: relative;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 8px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--inset);
    transition: border-color var(--dur-1) var(--ease), box-shadow var(--dur-2) var(--ease);
  }
  .search-wrap:hover {
    border-color: var(--border-strong);
  }
  .search-wrap:focus-within {
    border-color: rgba(var(--accent-rgb), 0.6);
    box-shadow: var(--ring);
  }
  .search-ic {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--text-faint);
  }
  .search-input {
    flex: 1;
    min-width: 0;
    height: 100%;
    border: none;
    background: transparent;
    color: var(--text);
    font-family: inherit;
    font-size: var(--text-sm);
    outline: none;
  }
  .search-input::placeholder {
    color: var(--text-faint);
  }
  .search-busy {
    flex-shrink: 0;
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .search-clear {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    padding: 0;
    border: none;
    border-radius: var(--r-sm);
    background: var(--surface-3);
    color: var(--text-dim);
    cursor: pointer;
    flex-shrink: 0;
    transition: background var(--dur-1) var(--ease), color var(--dur-1) var(--ease);
  }
  .search-clear:hover {
    background: rgba(var(--accent-rgb), 0.2);
    color: var(--accent-ink);
  }
  .search-panel {
    position: absolute;
    top: calc(100% + 6px);
    left: 0;
    right: 0;
    z-index: var(--z-popover);
    max-height: 300px;
    overflow-y: auto;
    padding: 6px;
    animation: popIn var(--dur-2) var(--ease-out);
  }
  @keyframes popIn {
    from {
      opacity: 0;
      transform: translateY(-4px) scale(0.99);
    }
  }
  .search-state {
    padding: 12px 10px;
    text-align: center;
    color: var(--text-faint);
    font-size: var(--text-sm);
  }
  .search-state.err {
    color: var(--danger);
  }
  :global([data-theme="light"]) .search-state.err {
    color: #be123c;
  }
  .search-count {
    padding: 4px 8px 6px;
    color: var(--text-faint);
    font-size: var(--text-xs);
  }
  .search-count b {
    color: var(--text-dim);
    font-family: var(--mono);
  }
  .hit-row {
    display: grid;
    grid-template-columns: auto minmax(0, 1.1fr) minmax(0, 1fr);
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 6px 8px;
    border: none;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text-dim);
    text-align: left;
    cursor: pointer;
    font-family: inherit;
    font-size: var(--text-xs);
    transition: background var(--dur-1) var(--ease);
  }
  .hit-row:hover {
    background: rgba(var(--accent-rgb), 0.14);
  }
  .hit-kind {
    display: inline-flex;
    align-items: center;
    height: 18px;
    padding: 0 6px;
    border-radius: var(--r-xs);
    border: 1px solid var(--accent-border);
    background: var(--accent-soft);
    color: var(--accent-ink);
    font-size: var(--text-2xs);
    font-weight: var(--weight-medium);
    flex-shrink: 0;
  }
  .hit-kind.k-value {
    border-color: rgba(52, 211, 153, 0.3);
    background: rgba(52, 211, 153, 0.1);
    color: var(--syn-string);
  }
  .hit-kind.k-both {
    border-color: rgba(251, 191, 36, 0.32);
    background: rgba(251, 191, 36, 0.1);
    color: var(--syn-escape);
  }
  .hit-path {
    color: var(--syn-key);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hit-prev {
    color: var(--text-code);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* ---------- bars ---------- */
  .warn-bar {
    flex-shrink: 0;
    display: flex;
    align-items: flex-start;
    gap: 6px;
    flex-wrap: wrap;
    padding: 7px 14px;
    border-bottom: 1px solid rgba(251, 191, 36, 0.2);
    background: rgba(251, 191, 36, 0.08);
    color: var(--text);
    font-size: var(--text-xs);
    line-height: var(--lh-base);
  }
  .warn-ic {
    display: inline-flex;
    flex-shrink: 0;
    margin-top: 1px;
    color: var(--warn);
  }
  :global([data-theme="light"]) .warn-ic {
    color: #b45309;
  }
  .warn-bar em {
    font-style: normal;
    color: var(--text-faint);
  }
  .note {
    flex-shrink: 0;
    display: flex;
    align-items: flex-start;
    gap: 6px;
    padding: 6px 14px;
    background: var(--surface-1);
    border-bottom: 1px solid var(--border);
    color: var(--text-dim);
    font-size: var(--text-xs);
    line-height: var(--lh-base);
  }
  .note-ic {
    display: inline-flex;
    flex-shrink: 0;
    margin-top: 1px;
    color: var(--text-faint);
  }
  .note-err {
    background: rgba(251, 191, 36, 0.08);
    border-bottom-color: rgba(251, 191, 36, 0.2);
    color: var(--text);
  }
  .note-err .note-ic {
    color: var(--warn);
  }
  :global([data-theme="light"]) .note-err .note-ic {
    color: #b45309;
  }
  .content {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  /* ---------- schema check ---------- */
  .check-view {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    padding: var(--sp-5) var(--sp-6);
    overflow-y: auto;
  }
  .check-bar {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    flex-wrap: wrap;
  }
  .check-title {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
  }
  .check-summary {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    border-radius: var(--r-md);
    border: 1px solid rgba(251, 113, 133, 0.3);
    background: rgba(251, 113, 133, 0.08);
    color: var(--danger);
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
  }
  .check-summary.ok {
    border-color: rgba(52, 211, 153, 0.3);
    background: rgba(52, 211, 153, 0.08);
    color: var(--ok);
  }
  .check-summary em {
    margin-left: auto;
    font-style: normal;
    font-size: var(--text-xs);
    opacity: 0.8;
  }
  .check-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .check-list li {
    display: flex;
    align-items: baseline;
    gap: 8px;
    padding: 7px 10px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-1);
    font-size: var(--text-xs);
  }
  .check-path {
    flex-shrink: 0;
    color: var(--syn-key);
  }
  .check-msg {
    min-width: 0;
    color: var(--text);
    overflow-wrap: anywhere;
  }
  /* ---------- console ---------- */
  .console-view {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    padding: var(--sp-5) var(--sp-6);
    overflow-y: auto;
  }
  .console-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--text-sm);
    line-height: 1.6;
  }
  .console-list li {
    display: flex;
    gap: 10px;
    padding: 3px 8px;
    border-radius: var(--r-sm);
  }
  .console-list li:hover {
    background: var(--hover);
  }
  .console-list .ln {
    flex-shrink: 0;
    min-width: 22px;
    text-align: right;
    color: var(--text-faint);
  }
  .console-list .txt {
    min-width: 0;
    color: var(--text-code);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .metrics.timing {
    border-style: dashed;
  }
  .markup-pre {
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: 12px 14px 24px;
    overflow: auto;
    font-family: var(--mono);
    font-size: var(--text-sm);
    line-height: 1.65;
    color: var(--text-code);
    white-space: pre;
    tab-size: 2;
    user-select: text;
  }
  .markup-pre :global(.x-tag) {
    color: var(--syn-keyword);
  }
  .markup-pre :global(.x-attr) {
    color: var(--syn-prop);
  }
  .markup-pre :global(.x-str) {
    color: var(--syn-string);
  }
  .markup-pre :global(.x-com) {
    color: var(--syn-comment);
    font-style: italic;
  }
  .markup-pre :global(.x-punc) {
    color: var(--syn-punct);
  }
  /* ---------- states ---------- */
  .state {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--sp-3);
    padding: var(--sp-9);
    text-align: center;
    animation: fadeIn var(--dur-3) var(--ease);
  }
  @keyframes fadeIn {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }
  .state-title {
    margin: 0;
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-tight);
    color: var(--text);
  }
  .state.idle .state-title {
    color: var(--text-dim);
    font-weight: var(--weight-medium);
  }
  .state .sub {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    flex-wrap: wrap;
    max-width: 440px;
    font-size: var(--text-xs);
    line-height: var(--lh-base);
    color: var(--text-faint);
  }
  .state-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 48px;
    height: 48px;
    margin-bottom: 2px;
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--grad-soft);
    color: var(--accent-ink);
    box-shadow: 0 8px 26px rgba(var(--accent-rgb), 0.18), inset 0 1px 0 rgba(var(--tint), 0.1);
  }
  .state-icon.idle {
    background: var(--surface-1);
    color: var(--text-dim);
    box-shadow: none;
  }
  .state-icon.err {
    background: rgba(251, 113, 133, 0.1);
    border-color: rgba(251, 113, 133, 0.28);
    color: var(--danger);
    box-shadow: none;
  }
  :global([data-theme="light"]) .state-icon.err {
    color: #be123c;
  }
  .state-icon.cancel {
    background: var(--surface-2);
    color: var(--text-dim);
    box-shadow: none;
  }
  .state-icon.loading {
    width: 58px;
    height: 46px;
    padding: 0 12px;
    background: var(--surface-1);
    box-shadow: none;
  }
  .state-title.err-title {
    color: var(--danger);
  }
  :global([data-theme="light"]) .state-title.err-title {
    color: #be123c;
  }
  .err-box {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    max-width: 640px;
    max-height: 180px;
    overflow: auto;
    padding: 9px 12px;
    border-radius: var(--r-md);
    border: 1px solid rgba(251, 113, 133, 0.22);
    border-left: 3px solid var(--danger);
    background: rgba(251, 113, 133, 0.07);
    color: var(--text);
    font-family: var(--mono);
    font-size: var(--text-sm);
    line-height: 1.6;
    text-align: left;
    white-space: pre-wrap;
    word-break: break-word;
    user-select: text;
  }
  .eb-ic {
    display: inline-flex;
    flex-shrink: 0;
    margin-top: 2px;
    color: var(--danger);
  }
  :global([data-theme="light"]) .eb-ic {
    color: #be123c;
  }
  .pulse-loader {
    display: flex;
    align-items: flex-end;
    gap: 3px;
    height: 26px;
  }
  .pulse-loader span {
    width: 4px;
    border-radius: 3px;
    background: var(--grad-line-v);
    transform-origin: bottom;
    animation: pulsebar 1.05s ease-in-out infinite;
  }
  .pulse-loader span:nth-child(1) { height: 12px; animation-delay: -0.9s; }
  .pulse-loader span:nth-child(2) { height: 20px; animation-delay: -0.75s; }
  .pulse-loader span:nth-child(3) { height: 26px; animation-delay: -0.6s; }
  .pulse-loader span:nth-child(4) { height: 18px; animation-delay: -0.45s; }
  .pulse-loader span:nth-child(5) { height: 10px; animation-delay: -0.3s; }
  @keyframes pulsebar {
    0%, 100% { transform: scaleY(0.35); opacity: 0.6; }
    50% { transform: scaleY(1); opacity: 1; }
  }
  /* ---------- headers / request ---------- */
  .headers-view {
    flex: 1;
    overflow-y: auto;
    padding: 8px 14px 20px;
  }
  .hrow {
    display: grid;
    grid-template-columns: minmax(120px, 220px) minmax(0, 1fr);
    gap: 12px;
    padding: 6px 8px;
    border-radius: var(--r-sm);
    font-size: var(--text-sm);
    line-height: 1.55;
    transition: background var(--dur-1) var(--ease);
  }
  .hrow:hover {
    background: var(--surface-1);
  }
  .head-row {
    position: sticky;
    top: 0;
    z-index: 1;
    margin-bottom: 2px;
    padding: 8px 8px 6px;
    border-radius: 0;
    border-bottom: 1px solid var(--divider);
    background: var(--popover-solid);
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    text-transform: uppercase;
    color: var(--text-faint);
  }
  .head-row:hover {
    background: var(--popover-solid);
  }
  .hk {
    color: var(--syn-key);
    word-break: break-all;
  }
  .hv {
    color: var(--text-code);
    white-space: pre-wrap;
    word-break: break-all;
  }
  .sub-title {
    margin: 16px 8px 6px;
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    text-transform: uppercase;
    color: var(--text-faint);
  }
  .sub-title.first {
    margin-top: 4px;
  }
  .final-url {
    padding: 7px 10px;
    border-radius: var(--r-sm);
    border: 1px solid var(--border);
    background: var(--surface-1);
    font-size: var(--text-sm);
    color: var(--syn-cyan-soft);
    word-break: break-all;
    user-select: text;
  }
  .req-body {
    margin: 0;
    padding: 9px 10px;
    max-height: 260px;
    overflow: auto;
    border-radius: var(--r-sm);
    border: 1px solid var(--border);
    background: var(--surface-1);
    font-size: var(--text-sm);
    line-height: 1.55;
    color: var(--text);
    white-space: pre-wrap;
    word-break: break-word;
    user-select: text;
  }
  .req-empty {
    color: var(--text-faint);
    font-size: var(--text-sm);
  }
  .req-note {
    margin: 6px 8px 0;
    font-size: var(--text-2xs);
    color: var(--text-faint);
  }
  .headers-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    margin-top: 14px;
    padding: 0 4px;
  }
  .blank {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 36px 16px;
    text-align: center;
    color: var(--text-faint);
  }
  .blank-ic {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    margin-bottom: 2px;
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
    color: var(--text-faint);
  }
  .blank p {
    margin: 0;
    font-size: var(--text-base);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .blank span {
    max-width: 320px;
    font-size: var(--text-xs);
    line-height: var(--lh-base);
    color: var(--text-faint);
  }
  /* ---------- cookies ---------- */
  .cookies-view {
    flex: 1;
    overflow-y: auto;
    padding: 10px 14px 20px;
  }
  .cookies-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-bottom: 10px;
  }
  .cookies-title {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .crow {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-bottom: 8px;
    padding: 10px 12px;
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
    transition: border-color var(--dur-1) var(--ease), background var(--dur-1) var(--ease);
  }
  .crow:hover {
    border-color: var(--border-strong);
    background: var(--surface-2);
  }
  .c-main {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
    font-size: var(--text-sm);
  }
  .c-name {
    flex-shrink: 0;
    color: var(--syn-key);
    font-weight: var(--weight-semibold);
  }
  .c-val {
    min-width: 0;
    color: var(--text-code);
    overflow-wrap: anywhere;
  }
  .c-meta {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .c-meta b {
    color: var(--text-dim);
    font-weight: var(--weight-medium);
  }
  .chip {
    display: inline-flex;
    align-items: center;
    height: 18px;
    padding: 0 6px;
    border-radius: var(--r-xs);
    border: 1px solid var(--border);
    background: var(--surface-2);
    color: var(--text-dim);
    font-size: var(--text-2xs);
    font-weight: var(--weight-medium);
  }
  .chip.ok {
    border-color: rgba(52, 211, 153, 0.3);
    background: rgba(52, 211, 153, 0.1);
    color: var(--ok);
  }
  .chip.bad {
    border-color: rgba(251, 113, 133, 0.32);
    background: rgba(251, 113, 133, 0.1);
    color: var(--danger);
  }
  :global([data-theme="light"]) .chip.ok {
    color: #047857;
  }
  :global([data-theme="light"]) .chip.bad {
    color: #be123c;
  }

  /* ---------- workbench refinement overrides ---------- */
  .resp {
    background: var(--panel);
    border: 0;
    border-radius: 0;
    box-shadow: none;
  }
  .head {
    min-height: 38px;
    padding: 4px 14px 2px;
    gap: 10px;
    flex-wrap: nowrap;
    overflow: hidden;
  }
  .head-left {
    flex-wrap: nowrap;
    gap: 12px;
    overflow: hidden;
  }
  .label {
    display: none;
  }
  .st-chip {
    height: 22px;
    padding: 0;
    border: 0;
    background: none !important;
    gap: 6px;
  }
  .st-chip i {
    display: none;
  }
  .st-chip b {
    font-size: 13px;
    font-weight: 600;
  }
  .st-text {
    font-size: var(--text-xs);
    opacity: 0.85;
  }
  .metrics {
    height: 22px;
    border: 0;
    background: none;
    border-radius: 0;
  }
  .metrics.timing {
    display: inline-flex;
  }
  .metric {
    padding: 0;
    gap: 5px;
  }
  .metric + .metric {
    border-left: 0;
    padding-left: 12px;
    position: relative;
  }
  .metric + .metric::before {
    content: "";
    position: absolute;
    left: 5px;
    top: 7px;
    width: 1px;
    height: 8px;
    background: var(--border-strong);
  }
  .m-ic {
    display: none;
  }
  .m-k {
    font-size: 11px;
  }
  .m-v {
    font-size: 11.5px;
    font-weight: 500;
    color: var(--text);
  }
  .head-acts {
    border: 0;
    background: none;
    padding: 0;
  }
  .tabs {
    padding: 0 10px;
    gap: 1px;
  }
  .tab {
    height: 32px;
    padding: 0 10px;
  }
  .tab::after {
    left: 9px;
    right: 9px;
    height: 2px;
    border-radius: 0;
    background: var(--accent);
    box-shadow: none;
    transform: none;
  }
  .tab.active {
    color: var(--accent-ink);
  }

  /* ---------- empty state refinement ---------- */
  .state-icon {
    box-shadow: none !important;
    border-color: var(--border) !important;
    background: var(--surface-1) !important;
    color: var(--text-faint) !important;
  }
  .state-title {
    font-weight: var(--weight-semibold) !important;
    letter-spacing: 0 !important;
  }

  .tabs {
    flex-wrap: nowrap;
  }
  @media (max-width: 1500px) {
    .metrics.timing {
      display: none;
    }
  }
</style>
