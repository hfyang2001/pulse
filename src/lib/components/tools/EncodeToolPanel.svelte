<script lang="ts">
  import { untrack } from "svelte";
  import type { ToolId } from "../../toolkit/catalog";
  import DualToolLayout from "./DualToolLayout.svelte";
  import Select from "../Select.svelte";
  import { getToolState, textStat } from "./toolState.svelte";
  import {
    convertBase64, extractImageDataUrl, convertUrl, convertHex, convertUnicode, convertHtmlEntity, gzipConvert,
    type Base64Mode, type UrlMode,
  } from "../../toolkit/encodeTools";

  let { toolId }: { toolId: ToolId } = $props();

  const b64 = getToolState("enc-base64", () => ({
    input: "", mode: "encode" as Base64Mode, urlSafe: false, stripPad: false,
  }));
  const url = getToolState("enc-url", () => ({ input: "", mode: "encodeUriComp" as UrlMode }));
  const hex = getToolState("enc-hex", () => ({ input: "", toHex: true, sep: "", upper: false }));
  const uni = getToolState("enc-unicode", () => ({ input: "", toEscaped: true, scope: "nonAscii" as "nonAscii" | "all" }));
  const ent = getToolState("enc-entity", () => ({ input: "", toEscaped: true, fullNonAscii: false }));
  const gz = getToolState("enc-gzip", () => ({
    input: "", mode: "compress" as "compress" | "decompress", format: "gzip" as "gzip" | "deflate",
    output: "", note: "", error: "",
  }));

  const b64Res = $derived(convertBase64(b64.input, b64.mode, b64.urlSafe, b64.mode === "encode" && b64.stripPad));
  const b64ImgUrl = $derived(b64.input.trim() ? extractImageDataUrl(b64.input) : "");
  const urlRes = $derived(convertUrl(url.input, url.mode));
  const hexRes = $derived(convertHex(hex.input, hex.toHex, hex.sep, hex.upper));
  const uniRes = $derived(convertUnicode(uni.input, uni.toEscaped, uni.scope));
  const entRes = $derived(convertHtmlEntity(ent.input, ent.toEscaped, ent.fullNonAscii));

  let gzSeq = 0;
  $effect(() => {
    const inp = gz.input, m = gz.mode, fmt = gz.format;
    const seq = ++gzSeq;
    if (!inp.trim()) {
      untrack(() => { gz.output = ""; gz.note = ""; gz.error = ""; });
      return;
    }
    void gzipConvert(inp, m, fmt).then((res) => {
      if (seq !== gzSeq) return;
      untrack(() => { gz.output = res.output; gz.note = res.note; gz.error = res.error; });
    });
  });

  const B64_ENCODE_SAMPLE = "Hello, Pulse! 你好，接口报文 🚀";
  const B64_DECODE_SAMPLE = "eyJjb2RlIjowLCJkYXRhIjp7Im9yZGVySWQiOiJTTzIwMjcwMTAxMDAwMDEyMyJ9fQ==";
  const URL_SAMPLE = "redirect=https%253A%252F%252Fexample.com%252F%25E6%2594%25AF%25E4%25BB%2598%25E9%2587%258F%253Fx%253D1%2526y%253D2";
  const GZ_SAMPLE = "GET /api/v1/orders?status=PAID&page=1 HTTP/1.1\r\nHost: order.example.com\r\nContent-Type: application/json\r\n\r\n" + JSON.stringify({ orderId: "SO20270101001", status: "PAID" });
</script>

{#if toolId === "base64"}
  <DualToolLayout
    inputValue={b64.input}
    outputValue={b64Res.output}
    onInput={(v) => (b64.input = v)}
    inputTitle="输入（Base64 字符串或待编码文本）"
    outputTitle={b64.mode === "encode" ? "Base64 编码结果" : "解码结果"}
    note={b64.input.trim() ? b64Res.note : ""}
    error={b64Res.error}
    inputPlaceholder={b64.mode === "encode" ? "输入任意中文或英文文本…" : "粘贴 Base64 字符串（支持 URL-safe 与 data:image/... 前缀）…"}
    onSwap={() => { b64.input = b64Res.output; b64.mode = b64.mode === "encode" ? "decode" : "encode"; }}
    swapLabel="逆向转换"
    sample={b64.mode === "encode" ? B64_ENCODE_SAMPLE : B64_DECODE_SAMPLE}
  >
    {#snippet options()}
      <div class="seg">
        <button type="button" class={{ active: b64.mode === "encode" }} onclick={() => (b64.mode = "encode")}>编码（文本 → Base64）</button>
        <button type="button" class={{ active: b64.mode === "decode" }} onclick={() => (b64.mode = "decode")}>解码（Base64 → 文本）</button>
      </div>
      <label class="opt-check"><input type="checkbox" bind:checked={b64.urlSafe} /> URL-safe（+→-，/→_）</label>
      {#if b64.mode === "encode"}
        <label class="opt-check"><input type="checkbox" bind:checked={b64.stripPad} /> 去除末尾 =</label>
      {/if}
    {/snippet}
    {#snippet outputCustom()}
      {#if b64.mode === "decode" && b64ImgUrl}
        <div class="img-preview-box">
          <div class="img-preview-label">检测到图片数据 · 预览</div>
          <div class="img-preview-stage">
            <img src={b64ImgUrl} alt="Base64 图片预览" />
          </div>
        </div>
      {/if}
      <textarea class="b64-out-area mono" readonly value={b64Res.output} placeholder="解码后的文本或 Hex 将显示在这里…" spellcheck="false"></textarea>
    {/snippet}
  </DualToolLayout>
{:else if toolId === "url"}
  <DualToolLayout
    inputValue={url.input}
    outputValue={urlRes.output}
    onInput={(v) => (url.input = v)}
    inputTitle="输入（URL / Query 参数 / 编码串）"
    outputTitle={url.mode.startsWith("encode") || url.mode === "form" ? "编码结果" : "解码结果"}
    note={url.input.trim() ? urlRes.note : ""}
    error={urlRes.error}
    sample={url.mode.startsWith("encode") ? "https://api.example.com/notify?orderNo=SO10086&channel=微信支付" : URL_SAMPLE}
    onSwap={() => {
      url.input = urlRes.output;
      url.mode = url.mode.startsWith("encode") || url.mode === "form" ? "decode" : "encodeUriComp";
    }}
    swapLabel="逆向转换"
  >
    {#snippet options()}
      <span class="opt-lbl">模式</span>
      <Select
        value={url.mode}
        options={[
          { value: "encodeUriComp", label: "encodeURIComponent（参数值编码）" },
          { value: "encodeUri", label: "encodeURI（保留 :/?& 结构）" },
          { value: "form", label: "表单编码（空格 → +）" },
          { value: "decode", label: "URL 解码（decodeURIComponent）" },
          { value: "decodeForm", label: "表单解码（+ 还原为空格）" },
          { value: "autoDecodeLoop", label: "智能循环解码（日志多层编码还原）" },
        ]}
        onchange={(v) => (url.mode = v as UrlMode)}
        width="270px"
        size="sm"
        searchable={false}
        ariaLabel="URL 编码解码模式"
      />
    {/snippet}
  </DualToolLayout>
{:else if toolId === "hex"}
  <DualToolLayout
    inputValue={hex.input}
    outputValue={hexRes.output}
    onInput={(v) => (hex.input = v)}
    inputTitle={hex.toHex ? "输入文本" : "输入十六进制字节"}
    outputTitle={hex.toHex ? "Hex 输出" : "文本输出"}
    note={hex.input.trim() ? hexRes.note : ""}
    error={hexRes.error}
    sample={hex.toHex ? "Pulse-密钥-2027" : "50 75 6c 73 65 20 e5 bc 80 e5 8f 91 e8 80 85 e5 b7 a5 e5 85 b7"}
    onSwap={() => { hex.input = hexRes.output; hex.toHex = !hex.toHex; }}
    swapLabel="逆向转换"
  >
    {#snippet options()}
      <div class="seg">
        <button type="button" class={{ active: hex.toHex }} onclick={() => (hex.toHex = true)}>文本 → Hex</button>
        <button type="button" class={{ active: !hex.toHex }} onclick={() => (hex.toHex = false)}>Hex → 文本</button>
      </div>
      {#if hex.toHex}
        <Select
          value={hex.sep}
          options={[{ value: "", label: "连续无分隔（如 4e55）" }, { value: " ", label: "空格分隔（如 4e 55）" }, { value: ":", label: "冒号分隔（如 4e:55）" }]}
          onchange={(v) => (hex.sep = v)}
          width="190px"
          size="sm"
          searchable={false}
          ariaLabel="Hex 分隔符"
        />
        <label class="opt-check"><input type="checkbox" bind:checked={hex.upper} /> 大写 A-F</label>
      {/if}
    {/snippet}
  </DualToolLayout>
{:else if toolId === "unicode"}
  <DualToolLayout
    inputValue={uni.input}
    outputValue={uniRes.output}
    onInput={(v) => (uni.input = v)}
    inputTitle="输入"
    outputTitle={uni.toEscaped ? "Unicode 转义结果" : "还原后文本"}
    note={uni.input.trim() ? uniRes.note : ""}
    sample="中文日志 \u4e2d\u6587 与 Emoji \ud83d\ude80"
    onSwap={() => { uni.input = uniRes.output; uni.toEscaped = !uni.toEscaped; }}
    swapLabel="逆向转换"
  >
    {#snippet options()}
      <div class="seg">
        <button type="button" class={{ active: uni.toEscaped }} onclick={() => (uni.toEscaped = true)}>文本 → \uXXXX 转义</button>
        <button type="button" class={{ active: !uni.toEscaped }} onclick={() => (uni.toEscaped = false)}>\uXXXX → 文本</button>
      </div>
      {#if uni.toEscaped}
        <Select
          value={uni.scope}
          options={[{ value: "nonAscii", label: "仅非 ASCII（中文/Emoji）" }, { value: "all", label: "全部字符都转义" }]}
          onchange={(v) => (uni.scope = v as "nonAscii" | "all")}
          width="215px"
          size="sm"
          searchable={false}
          ariaLabel="Unicode 转义范围"
        />
      {/if}
    {/snippet}
  </DualToolLayout>
{:else if toolId === "html-entity"}
  <DualToolLayout
    inputValue={ent.input}
    outputValue={entRes.output}
    onInput={(v) => (ent.input = v)}
    inputTitle="输入 HTML 文本或实体"
    outputTitle="转换结果"
    note={ent.input.trim() ? entRes.note : ""}
    sample={'<div class="msg">你好 & "朋友" <b>粗体</b></div>'}
    onSwap={() => { ent.input = entRes.output; ent.toEscaped = !ent.toEscaped; }}
    swapLabel="逆向转换"
  >
    {#snippet options()}
      <div class="seg">
        <button type="button" class={{ active: ent.toEscaped }} onclick={() => (ent.toEscaped = true)}>转义（防 XSS / 存入 HTML）</button>
        <button type="button" class={{ active: !ent.toEscaped }} onclick={() => (ent.toEscaped = false)}>反转义（实体 → 字符）</button>
      </div>
      {#if ent.toEscaped}
        <label class="opt-check"><input type="checkbox" bind:checked={ent.fullNonAscii} /> 中文也转为实体</label>
      {/if}
    {/snippet}
  </DualToolLayout>
{:else if toolId === "gzip"}
  <DualToolLayout
    inputValue={gz.input}
    outputValue={gz.output}
    onInput={(v) => (gz.input = v)}
    inputTitle={gz.mode === "compress" ? "原始文本" : "Gzip 压缩后的 Base64"}
    outputTitle={gz.mode === "compress" ? "压缩后的 Base64" : "解压还原内容"}
    note={gz.note}
    error={gz.error}
    sample={GZ_SAMPLE}
    outputMeta={gz.output ? textStat(gz.output) : ""}
    onSwap={() => {
      gz.input = gz.output;
      gz.mode = gz.mode === "compress" ? "decompress" : "compress";
    }}
    swapLabel="压缩 / 解压互切"
  >
    {#snippet options()}
      <div class="seg">
        <button type="button" class={{ active: gz.mode === "compress" }} onclick={() => (gz.mode = "compress")}>压缩（文本 → Base64）</button>
        <button type="button" class={{ active: gz.mode === "decompress" }} onclick={() => (gz.mode = "decompress")}>解压（Base64 → 文本）</button>
      </div>
      <Select
        value={gz.format}
        options={[{ value: "gzip", label: "gzip 格式（HTTP Content-Encoding: gzip）" }, { value: "deflate", label: "deflate 格式" }]}
        onchange={(v) => (gz.format = v as "gzip" | "deflate")}
        width="275px"
        size="sm"
        searchable={false}
        ariaLabel="压缩格式"
      />
    {/snippet}
  </DualToolLayout>
{/if}

<style>
  .opt-check {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: var(--text-xs);
    color: var(--text-dim);
    cursor: pointer;
    user-select: none;
  }
  .opt-check input { accent-color: var(--accent); margin: 0; }
  .opt-lbl { font-size: var(--text-xs); color: var(--text-dim); }
  .img-preview-box {
    flex-shrink: 0;
    border-bottom: 1px solid var(--border);
    background: var(--panel);
    display: flex;
    flex-direction: column;
  }
  .img-preview-label {
    padding: 6px 12px 0;
    font-size: 11px;
    color: var(--ok);
  }
  .img-preview-stage {
    padding: 8px 12px;
    display: flex;
    align-items: center;
    justify-content: center;
    max-height: 180px;
    overflow: auto;
    background-image: linear-gradient(45deg, var(--surface-1) 25%, transparent 25%),
      linear-gradient(-45deg, var(--surface-1) 25%, transparent 25%),
      linear-gradient(45deg, transparent 75%, var(--surface-1) 75%),
      linear-gradient(-45deg, transparent 75%, var(--surface-1) 75%);
    background-size: 16px 16px;
  }
  .img-preview-stage img {
    max-height: 150px;
    max-width: 100%;
    object-fit: contain;
    border-radius: var(--r-sm);
  }
  .b64-out-area {
    flex: 1;
    min-height: 0;
    width: 100%;
    resize: none;
    border: 0;
    padding: 12px 14px;
    background: var(--panel-inset);
    color: var(--text-code);
    font-family: var(--mono);
    font-size: 12.5px;
    line-height: 1.65;
    outline: none;
  }
</style>
