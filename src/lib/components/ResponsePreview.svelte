<script lang="ts">
  import { api, errorText } from "../api";
  import { fmtBytes } from "../format";
  import Icon from "./Icon.svelte";
  import type { ResponsePayload } from "../types";

  let {
    response,
    onSave,
    onSwitch,
  }: {
    response: ResponsePayload;
    onSave: () => void;
    onSwitch: (tab: "body" | "raw") => void;
  } = $props();

  type Kind = "image" | "html" | "pdf" | "xml" | "text" | "binary";

  const kind = $derived.by<Kind>(() => {
    const ct = (response.contentType || "").toLowerCase();
    const head = response.bodyPreview.trimStart().slice(0, 240).toLowerCase();
    if (ct.startsWith("image/")) return "image";
    if (ct.includes("pdf")) return "pdf";
    if (!response.isText) return "binary";
    if (ct.includes("text/html") || head.startsWith("<!doctype html") || head.startsWith("<html")) return "html";
    if (ct.includes("xml") || head.startsWith("<?xml")) return "xml";
    return "text";
  });

  const kindLabel = $derived.by(() => {
    switch (kind) {
      case "image":
        return "图片预览";
      case "html":
        return "HTML 渲染";
      case "pdf":
        return "PDF 预览";
      case "xml":
        return "XML";
      case "text":
        return "文本";
      default:
        return "二进制";
    }
  });

  let dataUrl = $state<string | null>(null);
  let loading = $state(false);
  let loadError = $state<string | null>(null);
  let loadedFor = "";

  function fetchB64(ref: string, mime: string, requestId: string) {
    loading = true;
    loadError = null;
    api
      .blobBase64(ref, 12 * 1024 * 1024)
      .then((b64) => {
        if (requestId !== loadedFor) return;
        dataUrl = "data:" + (mime || "application/octet-stream").split(";")[0] + ";base64," + b64;
      })
      .catch((e) => {
        if (requestId !== loadedFor) return;
        loadError = errorText(e);
      })
      .finally(() => {
        if (requestId === loadedFor) loading = false;
      });
  }

  $effect(() => {
    const r = response;
    const k = kind;
    if (r.requestId === loadedFor) return;
    loadedFor = r.requestId;
    dataUrl = null;
    loadError = null;
    loading = false;
    if (k === "image") {
      if (r.bodyB64) {
        dataUrl = "data:" + (r.contentType || "image/png").split(";")[0] + ";base64," + r.bodyB64;
      } else if (r.isText) {
        if (r.truncated) loadError = "SVG 内容较大已截断，无法直接预览，请另存为文件查看";
        else dataUrl = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(r.bodyPreview);
      } else if (r.bodyRef) {
        fetchB64(r.bodyRef, r.contentType || "image/png", r.requestId);
      } else {
        loadError = "没有可预览的图片数据";
      }
    } else if (k === "pdf") {
      if (r.bodyB64) {
        dataUrl = "data:application/pdf;base64," + r.bodyB64;
      } else if (r.bodyRef) {
        fetchB64(r.bodyRef, "application/pdf", r.requestId);
      } else {
        loadError = "没有可预览的 PDF 数据";
      }
    }
  });
</script>

<div class="pv">
  <div class="pv-bar">
    <span class="tag accent pv-kind">{kindLabel}</span>
    <span class="pv-ct mono truncate" title={response.contentType}>{response.contentType || "未知类型"}</span>
    <span class="pv-size num">{fmtBytes(response.sizeBytes)}</span>
    {#if kind === "html"}
      <span class="tag pv-sandbox" title="HTML 在禁用脚本的 sandbox iframe 中渲染">
        <Icon name="shield" size={11} /> 沙箱隔离
      </span>
    {/if}
    <span class="pv-grow"></span>
    <button class="btn btn-ghost btn-sm pv-save" onclick={onSave} title="将响应体另存为文件">
      <Icon name="download" size={13} /> 另存为
    </button>
  </div>
  <div class="pv-body">
    {#if kind === "image"}
      {#if loading}
        <div class="pv-state">
          <div class="pv-card">
            <div class="pv-ico loading"><Icon name="loader" size={22} /></div>
            <p class="pv-title">正在载入图片…</p>
            <span class="pv-desc">正在从本地落盘文件读取图片数据</span>
          </div>
        </div>
      {:else if loadError}
        <div class="pv-state">
          <div class="pv-card">
            <div class="pv-ico err"><Icon name="image" size={22} /></div>
            <p class="pv-title">无法预览图片</p>
            <span class="pv-desc err-text">{loadError}</span>
            <div class="pv-actions">
              <button class="btn btn-sm" onclick={onSave}><Icon name="download" size={12} /> 另存为文件</button>
            </div>
          </div>
        </div>
      {:else if dataUrl}
        <div class="img-stage"><img src={dataUrl} alt="响应图片预览" /></div>
      {:else}
        <div class="pv-state">
          <div class="pv-card">
            <div class="pv-ico"><Icon name="image" size={22} /></div>
            <p class="pv-title">没有可预览的图片数据</p>
            <span class="pv-desc">响应体为空或未包含可识别的图片二进制内容</span>
            <div class="pv-actions">
              <button class="btn btn-sm" onclick={onSave}><Icon name="download" size={12} /> 另存为文件</button>
            </div>
          </div>
        </div>
      {/if}
    {:else if kind === "pdf"}
      {#if loading}
        <div class="pv-state">
          <div class="pv-card">
            <div class="pv-ico loading"><Icon name="loader" size={22} /></div>
            <p class="pv-title">正在载入 PDF…</p>
            <span class="pv-desc">正在从本地落盘文件读取 PDF 数据</span>
          </div>
        </div>
      {:else if loadError}
        <div class="pv-state">
          <div class="pv-card">
            <div class="pv-ico err"><Icon name="doc" size={22} /></div>
            <p class="pv-title">无法预览 PDF</p>
            <span class="pv-desc err-text">{loadError}</span>
            <div class="pv-actions">
              <button class="btn btn-sm" onclick={onSave}><Icon name="download" size={12} /> 另存为文件</button>
            </div>
          </div>
        </div>
      {:else if dataUrl}
        <iframe class="pdf-frame" src={dataUrl} title="PDF 预览"></iframe>
      {:else}
        <div class="pv-state">
          <div class="pv-card">
            <div class="pv-ico"><Icon name="doc" size={22} /></div>
            <p class="pv-title">PDF 响应</p>
            <span class="pv-desc">共 {fmtBytes(response.sizeBytes)}，可另存为文件后使用本地阅读器打开</span>
            <div class="pv-actions">
              <button class="btn btn-sm" onclick={onSave}><Icon name="download" size={12} /> 另存为文件</button>
            </div>
          </div>
        </div>
      {/if}
    {:else if kind === "html"}
      {#if response.truncated}
        <div class="pv-warn">
          <span class="warn-ic"><Icon name="warning" size={13} /></span>
          <span>HTML 较大（{fmtBytes(response.sizeBytes)}），预览仅使用响应预览片段，完整内容请另存为文件</span>
        </div>
      {/if}
      <iframe class="html-frame" sandbox="" srcdoc={response.bodyPreview} title="HTML 预览（脚本已禁用）"></iframe>
    {:else if kind === "xml"}
      <div class="pv-state">
        <div class="pv-card">
          <div class="pv-ico"><Icon name="eye" size={22} /></div>
          <p class="pv-title">XML 响应</p>
          <span class="pv-desc">可在「Body」中查看格式化与高亮结果，或在「原始」中搜索</span>
          <div class="pv-actions">
            <button class="btn btn-sm" onclick={() => onSwitch("body")}>查看 Body</button>
            <button class="btn btn-sm btn-ghost" onclick={() => onSwitch("raw")}>查看原始</button>
          </div>
        </div>
      </div>
    {:else if kind === "text"}
      <div class="pv-state">
        <div class="pv-card">
          <div class="pv-ico"><Icon name="eye" size={22} /></div>
          <p class="pv-title">文本响应</p>
          <span class="pv-desc">请切换到「Body」或「原始」页签查看与搜索文本内容</span>
          <div class="pv-actions">
            <button class="btn btn-sm" onclick={() => onSwitch("body")}>查看 Body</button>
            <button class="btn btn-sm btn-ghost" onclick={() => onSwitch("raw")}>查看原始</button>
          </div>
        </div>
      </div>
    {:else}
      <div class="pv-state">
        <div class="pv-card">
          <div class="pv-ico"><Icon name="box" size={22} /></div>
          <p class="pv-title">二进制响应</p>
          <span class="pv-desc mono">{response.contentType || "application/octet-stream"} · {fmtBytes(response.sizeBytes)}</span>
          <span class="pv-desc">无法在应用内直接预览，可另存为文件后使用本地工具打开</span>
          <div class="pv-actions">
            <button class="btn btn-sm" onclick={onSave}><Icon name="download" size={12} /> 另存为文件</button>
          </div>
        </div>
      </div>
    {/if}
  </div>
</div>

<style>
  .pv {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .pv-bar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    min-height: 38px;
    padding: 4px 10px 4px 14px;
    border-bottom: 1px solid var(--border);
    background: rgba(var(--tint), 0.012);
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .pv-kind {
    flex-shrink: 0;
    gap: 4px;
  }
  .pv-ct {
    color: var(--text-faint);
    font-size: var(--text-xs);
    max-width: 42%;
  }
  .pv-size {
    color: var(--text-faint);
    font-family: var(--mono);
    font-size: var(--text-xs);
    flex-shrink: 0;
  }
  .pv-sandbox {
    flex-shrink: 0;
    gap: 4px;
    color: var(--text-dim);
  }
  .pv-grow {
    flex: 1;
  }
  .pv-save {
    flex-shrink: 0;
    color: var(--text-dim);
  }
  .pv-body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .img-stage {
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: var(--sp-7);
    overflow: auto;
    background: repeating-conic-gradient(rgba(var(--tint), 0.03) 0% 25%, transparent 0% 50%) 50% / 18px 18px;
  }
  .img-stage img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--inset);
    box-shadow: var(--shadow-md);
  }
  .html-frame,
  .pdf-frame {
    flex: 1;
    min-height: 0;
    width: 100%;
    border: none;
    background: #ffffff;
  }
  .pv-warn {
    flex-shrink: 0;
    display: flex;
    align-items: flex-start;
    gap: 6px;
    padding: 6px 14px;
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
  .pv-state {
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: var(--sp-9);
    overflow: auto;
  }
  .pv-card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--sp-3);
    max-width: 460px;
    padding: var(--sp-8) var(--sp-9);
    text-align: center;
    border-radius: var(--r-xl);
    border: 1px solid var(--border);
    background: var(--surface-1);
    box-shadow: var(--shadow-xs);
    animation: cardIn var(--dur-3) var(--ease-out);
  }
  @keyframes cardIn {
    from {
      opacity: 0;
      transform: translateY(4px) scale(0.985);
    }
  }
  .pv-ico {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 46px;
    height: 46px;
    margin-bottom: 2px;
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--grad-soft);
    color: var(--accent-ink);
    box-shadow: 0 8px 24px rgba(var(--accent-rgb), 0.16), inset 0 1px 0 rgba(var(--tint), 0.1);
  }
  .pv-ico.err {
    background: rgba(251, 113, 133, 0.1);
    border-color: rgba(251, 113, 133, 0.28);
    color: var(--danger);
    box-shadow: none;
  }
  :global([data-theme="light"]) .pv-ico.err {
    color: #be123c;
  }
  .pv-ico.loading {
    background: var(--surface-2);
    box-shadow: none;
  }
  .pv-ico.loading :global(svg) {
    animation: spin 0.9s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .pv-title {
    margin: 0;
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-tight);
    color: var(--text-strong);
  }
  .pv-desc {
    max-width: 380px;
    font-size: var(--text-sm);
    line-height: var(--lh-base);
    color: var(--text-dim);
  }
  .pv-desc.mono {
    font-family: var(--mono);
    font-size: var(--text-xs);
    word-break: break-all;
  }
  .pv-desc.err-text {
    color: var(--danger);
  }
  :global([data-theme="light"]) .pv-desc.err-text {
    color: #be123c;
  }
  .pv-actions {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--sp-3);
    flex-wrap: wrap;
    margin-top: var(--sp-3);
  }
</style>
