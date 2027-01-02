<script lang="ts">
  import { onDestroy, onMount, tick } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import type { KV, RealtimeEvent } from "../types";
  import Icon from "./Icon.svelte";
  import Select, { type SelectOption } from "./Select.svelte";
  import KVEditor from "./KVEditor.svelte";

  type Protocol = "sse" | "ws";
  type StreamItem = { kind: string; event: string; data: string; message: string; binary?: boolean; ts: number };

  const STORAGE_KEY = "pulse.realtime.v1";
  const PROTOCOL_OPTIONS: SelectOption[] = [
    { value: "sse", label: "SSE（Server-Sent Events）", icon: "activity" },
    { value: "ws", label: "WebSocket", icon: "zap" },
  ];
  const METHOD_OPTIONS: SelectOption[] = [
    { value: "GET", label: "GET" },
    { value: "POST", label: "POST" },
  ];

  let protocol = $state<Protocol>("sse");
  let url = $state("http://127.0.0.1:8080/events");
  let method = $state("GET");
  let headers = $state<KV[]>([{ key: "", value: "", enabled: true }]);
  let body = $state("");
  let envId = $state("");
  let headersOpen = $state(false);
  let connectionId = $state("");
  let status = $state<"idle" | "connecting" | "open" | "closed" | "error">("idle");
  let statusText = $state("未连接");
  let items = $state<StreamItem[]>([]);
  let outText = $state("");
  let sending = $state(false);
  let listEl: HTMLDivElement | undefined;
  let unlisteners: UnlistenFn[] = [];

  const connected = $derived(status === "open");
  const busy = $derived(status === "connecting" || status === "open");
  const activeHeaderCount = $derived(headers.filter((h) => h.enabled !== false && h.key.trim() !== "").length);
  const envOptions = $derived<SelectOption[]>([
    { value: "", label: "不使用环境变量", icon: "layers" },
    ...app.environments.map((e) => ({ value: e.id, label: e.name || "未命名环境" })),
  ]);

  onMount(async () => {
    loadSaved();
    unlisteners.push(await listen<RealtimeEvent>("pulse://sse-event", (e) => onEvent(e.payload)));
    unlisteners.push(await listen<RealtimeEvent>("pulse://ws-event", (e) => onEvent(e.payload)));
  });

  onDestroy(() => {
    for (const u of unlisteners) u();
    if (connectionId) void api.stopRealtime(connectionId).catch(() => {});
  });

  function newConnectionId(): string {
    return "rt-" + Math.random().toString(36).slice(2, 10) + Date.now().toString(36);
  }

  function loadSaved() {
    try {
      const raw = localStorage.getItem(STORAGE_KEY);
      if (!raw) return;
      const s = JSON.parse(raw) as { protocol?: string; url?: string; method?: string; headers?: KV[]; body?: string; envId?: string };
      if (s.protocol === "ws" || s.protocol === "sse") protocol = s.protocol;
      if (typeof s.url === "string") url = s.url;
      if (typeof s.method === "string") method = s.method;
      if (Array.isArray(s.headers) && s.headers.length) headers = s.headers;
      if (typeof s.body === "string") body = s.body;
      if (typeof s.envId === "string") envId = s.envId;
    } catch {
      /* ignore */
    }
  }

  function saveSaved() {
    try {
      localStorage.setItem(
        STORAGE_KEY,
        JSON.stringify({ protocol, url, method, headers: $state.snapshot(headers), body, envId }),
      );
    } catch {
      /* ignore */
    }
  }

  function push(item: StreamItem) {
    items = [...items.slice(-499), item];
    void tick().then(() => {
      if (listEl) listEl.scrollTop = listEl.scrollHeight;
    });
  }

  function onEvent(ev: RealtimeEvent) {
    if (!connectionId || ev.connectionId !== connectionId) return;
    if (ev.kind === "open") {
      status = "open";
      statusText = ev.message || (ev.status ? `已连接（HTTP ${ev.status}）` : "已连接");
      push({ kind: "open", event: ev.event, data: ev.data, message: statusText, ts: ev.ts });
      return;
    }
    if (ev.kind === "closed") {
      status = "closed";
      statusText = ev.message || "连接已关闭";
      push({ kind: "closed", event: ev.event, data: ev.data, message: statusText, ts: ev.ts });
      return;
    }
    if (ev.kind === "error") {
      status = "error";
      statusText = ev.message || "连接失败";
      push({ kind: "error", event: ev.event, data: ev.data, message: statusText, ts: ev.ts });
      return;
    }
    push({ kind: "message", event: ev.event || "message", data: ev.data, message: "", binary: ev.binary, ts: ev.ts });
  }

  function switchProtocol(p: Protocol) {
    if (busy) return;
    protocol = p;
    if (p === "ws" && url.startsWith("http://")) url = "ws://" + url.slice("http://".length);
    else if (p === "ws" && url.startsWith("https://")) url = "wss://" + url.slice("https://".length);
    else if (p === "sse" && url.startsWith("ws://")) url = "http://" + url.slice("ws://".length);
    else if (p === "sse" && url.startsWith("wss://")) url = "https://" + url.slice("wss://".length);
  }

  async function connect() {
    if (busy) return;
    const target = url.trim();
    if (!target) {
      app.toast("请输入 SSE 或 WebSocket 地址", "err");
      return;
    }
    saveSaved();
    connectionId = newConnectionId();
    items = [];
    status = "connecting";
    statusText = "连接中…";
    try {
      await api.startRealtime({
        connectionId,
        protocol,
        method: protocol === "sse" ? method : "GET",
        url: target,
        headers: ($state.snapshot(headers) as KV[]).filter((h) => h.enabled !== false && h.key.trim() !== ""),
        body: protocol === "sse" ? body : "",
        projectId: app.activeProjectId,
        envId: envId || null,
      });
    } catch (e) {
      status = "error";
      statusText = errorText(e);
      push({ kind: "error", event: "", data: "", message: statusText, ts: Date.now() });
      app.toast("连接失败：" + errorText(e), "err");
    }
  }

  async function disconnect() {
    if (!connectionId) return;
    try {
      await api.stopRealtime(connectionId);
    } catch {
      /* ignore */
    }
    status = "closed";
    statusText = "已主动断开";
    push({ kind: "closed", event: "", data: "", message: statusText, ts: Date.now() });
  }

  async function sendOut() {
    if (!connected) return;
    const text = outText;
    if (!text) return;
    sending = true;
    try {
      await api.sendRealtimeMessage(connectionId, text);
      push({ kind: "sent", event: "", data: text, message: "", ts: Date.now() });
      outText = "";
    } catch (e) {
      app.toast("发送失败：" + errorText(e), "err");
    } finally {
      sending = false;
    }
  }

  function onOutKeydown(e: KeyboardEvent) {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      void sendOut();
    }
  }

  function clearItems() {
    items = [];
  }

  function fmtTime(ts: number): string {
    const d = new Date(ts);
    const p = (n: number) => String(n).padStart(2, "0");
    return `${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}.${String(d.getMilliseconds()).padStart(3, "0")}`;
  }
</script>

<div class="rt-page">
  <header class="rt-head">
    <div class="rt-title">
      <span class="rt-ico"><Icon name="zap" size={18} /></span>
      <div>
        <h2>实时调试</h2>
        <p>SSE 与 WebSocket 连接、消息收发与事件流查看；支持 URL 中使用 {'{{变量}}'}（选择环境后解析）</p>
      </div>
    </div>
    <div class="rt-status" data-status={status}>
      <i class="dot"></i>
      <span>{statusText}</span>
    </div>
  </header>

  <section class="rt-card rt-config" aria-label="连接配置">
    <div class="rt-row">
      <div class="rt-proto">
        <Select
          value={protocol}
          options={PROTOCOL_OPTIONS}
          onchange={(v) => switchProtocol(v === "ws" ? "ws" : "sse")}
          width="100%"
          searchable={false}
          ariaLabel="实时协议"
        />
      </div>
      <div class="rt-proto">
        <Select
          value={envId}
          options={envOptions}
          onchange={(v) => (envId = v)}
          width="100%"
          searchable={false}
          ariaLabel="变量环境"
        />
      </div>
      {#if protocol === "sse"}
        <div class="rt-method">
          <Select
            value={method}
            options={METHOD_OPTIONS}
            onchange={(v) => (method = v)}
            width="100%"
            searchable={false}
            ariaLabel="SSE 请求方法"
          />
        </div>
      {/if}
      <input
        class="input mono rt-url"
        bind:value={url}
        placeholder={protocol === "ws" ? "ws://127.0.0.1:8080/ws" : "http://127.0.0.1:8080/events"}
        spellcheck="false"
        autocomplete="off"
        aria-label="实时连接地址"
        disabled={busy}
      />
      {#if !busy}
        <button class="btn btn-primary rt-go" onclick={() => void connect()}>
          <Icon name="play" size={13} /> 连接
        </button>
      {:else}
        <button class="btn btn-danger rt-go" onclick={() => void disconnect()}>
          <Icon name="stop" size={13} /> 断开
        </button>
      {/if}
      <button
        class={["btn btn-ghost", { active: headersOpen }]}
        onclick={() => (headersOpen = !headersOpen)}
        title="展开 / 收起请求头"
      >
        <Icon name="sliders" size={13} /> 请求头{activeHeaderCount > 0 ? ` (${activeHeaderCount})` : ""}
      </button>
    </div>

    {#if headersOpen}
      <div class="rt-headers">
        <KVEditor rows={headers} onChange={() => {}} allowSecret={true} />
      </div>
    {/if}

    {#if protocol === "sse" && method === "POST"}
      <label class="rt-body">
        <span class="rt-lbl">POST 请求体</span>
        <textarea class="input mono" rows="3" bind:value={body} placeholder={'{"subscribe":"orders"}'} spellcheck="false" disabled={busy}></textarea>
      </label>
    {/if}

    <p class="rt-tip">
      {#if protocol === "ws"}
        WebSocket 握手后可在下方输入框发送消息（Enter 发送，Shift+Enter 换行）；服务端推送与主动发送会按时间顺序记录。
      {:else}
        SSE 连接建立后自动实时展示 <code>event</code> / <code>data</code> 事件流；服务端每推送一个事件即追加一条记录。
      {/if}
    </p>
  </section>

  <section class="rt-card rt-stream" aria-label="消息流">
    <div class="rt-stream-head">
      <div class="rt-stream-title">
        <Icon name="activity" size={14} />
        <span>消息流</span>
        <span class="pill">{items.length}</span>
      </div>
      <span style="flex: 1"></span>
      <button class="btn btn-ghost btn-sm" onclick={clearItems} disabled={items.length === 0}>
        <Icon name="trash" size={12} /> 清空
      </button>
    </div>

    <div class="rt-list" bind:this={listEl}>
      {#if items.length === 0}
        <div class="rt-empty">
          <div class="rt-empty-ic"><Icon name="zap" size={22} /></div>
          <p>{busy ? "等待消息…" : "还没有消息"}</p>
          <span>{busy ? "服务端推送或发送消息后会实时出现在这里" : "填写上方地址并点击「连接」开始实时调试"}</span>
        </div>
      {:else}
        {#each items as it, i (i)}
          {#if it.kind === "message" || it.kind === "sent"}
            <div class={["rt-item", { sent: it.kind === "sent" }]}>
              <div class="rt-item-meta">
                <span class="rt-time">{fmtTime(it.ts)}</span>
                <span class="rt-tag" data-kind={it.kind}>{it.kind === "sent" ? "发送" : it.event}</span>
                {#if it.binary}<span class="rt-tag">binary·base64</span>{/if}
              </div>
              <pre class="rt-data">{it.data}</pre>
            </div>
          {:else}
            <div class="rt-sys" data-kind={it.kind}>
              <span class="rt-time">{fmtTime(it.ts)}</span>
              <span>{it.message}</span>
            </div>
          {/if}
        {/each}
      {/if}
    </div>

    {#if protocol === "ws"}
      <div class="rt-send">
        <textarea
          class="input mono rt-send-input"
          bind:value={outText}
          placeholder={connected ? "输入要发送的消息（Enter 发送，Shift+Enter 换行）" : "连接后可发送消息"}
          spellcheck="false"
          rows="2"
          disabled={!connected}
          onkeydown={onOutKeydown}
        ></textarea>
        <button class="btn btn-primary" onclick={() => void sendOut()} disabled={!connected || sending || !outText}>
          <Icon name="send" size={13} /> 发送
        </button>
      </div>
    {/if}
  </section>
</div>

<style>
  .rt-page {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px 20px;
    overflow: hidden;
  }
  .rt-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-shrink: 0;
  }
  .rt-title {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .rt-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 34px;
    height: 34px;
    border-radius: var(--r-lg);
    background: var(--accent-soft);
    border: 1px solid var(--accent-border);
    color: var(--accent-ink);
    flex-shrink: 0;
  }
  .rt-title h2 {
    margin: 0;
    font-size: var(--text-lg);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
  }
  .rt-title p {
    margin: 2px 0 0;
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .rt-status {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border: 1px solid var(--border);
    border-radius: var(--r-full);
    background: var(--surface-1);
    font-size: var(--text-xs);
    color: var(--text-dim);
    white-space: nowrap;
    max-width: 46%;
  }
  .rt-status .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--text-faint);
    flex-shrink: 0;
  }
  .rt-status[data-status="connecting"] .dot {
    background: var(--warning);
  }
  .rt-status[data-status="open"] .dot {
    background: var(--success);
  }
  .rt-status[data-status="error"] .dot {
    background: var(--danger);
  }
  .rt-status[data-status="open"] {
    border-color: rgba(52, 211, 153, 0.4);
    color: var(--success);
  }
  .rt-status[data-status="error"] {
    border-color: rgba(251, 113, 133, 0.4);
    color: var(--danger);
  }
  .rt-card {
    border: 1px solid var(--border);
    border-radius: var(--r-xl);
    background: var(--surface-1);
    padding: 12px;
    min-width: 0;
  }
  .rt-config {
    display: flex;
    flex-direction: column;
    gap: 10px;
    flex-shrink: 0;
  }
  .rt-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .rt-proto {
    width: 210px;
    max-width: 100%;
  }
  .rt-method {
    width: 88px;
  }
  .rt-url {
    flex: 1;
    min-width: 220px;
    font-size: var(--text-sm);
  }
  .rt-go {
    min-width: 86px;
    justify-content: center;
  }
  .rt-headers {
    padding-top: 2px;
    max-height: 220px;
    overflow-y: auto;
  }
  .rt-body {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .rt-lbl {
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .rt-tip {
    margin: 0;
    font-size: var(--text-xs);
    color: var(--text-faint);
    line-height: var(--lh-loose);
  }
  .rt-tip code {
    font-family: var(--mono);
    font-size: var(--text-2xs);
    padding: 1px 4px;
    border-radius: var(--r-xs);
    background: var(--surface-2);
    border: 1px solid var(--border);
  }
  .rt-stream {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .rt-stream-head {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }
  .rt-stream-title {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
  }
  .rt-stream-title .pill {
    font-family: var(--mono);
    font-size: var(--text-2xs);
    padding: 1px 6px;
    border-radius: var(--r-full);
    background: var(--surface-2);
    color: var(--text-dim);
  }
  .rt-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-right: 2px;
  }
  .rt-empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    color: var(--text-faint);
    font-size: var(--text-xs);
    text-align: center;
    padding: 24px 12px;
  }
  .rt-empty-ic {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 44px;
    border-radius: var(--r-xl);
    border: 1px solid var(--border);
    background: var(--surface-2);
    color: var(--text-faint);
  }
  .rt-empty p {
    margin: 4px 0 0;
    font-size: var(--text-sm);
    color: var(--text-dim);
    font-weight: var(--weight-medium);
  }
  .rt-item {
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
    background: var(--surface-2);
  }
  .rt-item.sent {
    border-color: var(--accent-border);
    background: var(--accent-soft);
  }
  .rt-item-meta {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-bottom: 4px;
  }
  .rt-time {
    font-family: var(--mono);
    font-size: var(--text-2xs);
    color: var(--text-faint);
  }
  .rt-tag {
    font-family: var(--mono);
    font-size: var(--text-2xs);
    padding: 1px 6px;
    border-radius: var(--r-full);
    border: 1px solid var(--border);
    background: var(--surface-1);
    color: var(--text-dim);
  }
  .rt-tag[data-kind="sent"] {
    color: var(--accent-ink);
    border-color: var(--accent-border);
  }
  .rt-data {
    margin: 0;
    white-space: pre-wrap;
    word-break: break-word;
    font-family: var(--mono);
    font-size: var(--text-xs);
    line-height: 1.55;
    color: var(--text);
    max-height: 220px;
    overflow-y: auto;
  }
  .rt-sys {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 8px;
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .rt-sys[data-kind="error"] {
    color: var(--danger);
  }
  .rt-sys[data-kind="open"] {
    color: var(--success);
  }
  .rt-send {
    display: flex;
    align-items: flex-end;
    gap: 8px;
    flex-shrink: 0;
    padding-top: 8px;
    border-top: 1px solid var(--border);
  }
  .rt-send-input {
    flex: 1;
    min-width: 0;
    resize: none;
    font-size: var(--text-sm);
    line-height: 1.5;
  }
</style>
